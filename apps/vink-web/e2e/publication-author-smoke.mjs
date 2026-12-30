import { Wire } from './page-wire.mjs';
import { collectElementAccessibility } from './visual-evidence.mjs';
import { reviewImages } from './review-images-smoke.mjs';
import { replacedPictures } from './image-acceptance-smoke.mjs';
import { replaceHeading, withHeading } from './document.mjs';
// PUB-AUTHOR-WEB-01 browser scenario: the author's whole path through the real Web, against the
// real App, the real Identity process and scratch PostgreSQL (docs/domains/publication/author-publication-design.md).
//
// Three real people are signed in at the same time, each in its own browser context (its own cookie
// jar): the author, a scoped reviewer and an admin. Sign-in goes through the
// email-code form (codes are read from Identity's local outbox: the only non-production part).
// The admin registers with a password and signs in to Vink Admin with both factors (#747 Q14).
// The admin seat is granted through the operator CLI (`vink-app admin add`); pausing the
// automatic evaluator, writing, saving, tagging, submitting, approving/rejecting and withdrawing
// use the author UI or the authorized moderation API. No principal is a fixture, no publication row is inserted, no
// approval is faked.
//
// Fault injection only delays or drops real traffic: an answer that the server did commit is
// dropped on the way back (`Fetch.failRequest` at the response stage), a request is held before
// it reaches the server, an expired session is real (sign-out in another tab). Nothing synthetic
// stands in for a success. Every outcome is read back from the server (state/draft/public reads)
// and not from the page's own words.

import { chooseAudience as choose, closeSheet, openPanel } from './editor-panel.mjs';
import { execFileSync } from 'node:child_process';
import { rename } from 'node:fs/promises';
import { EDITOR_READY, HYDRATED, STANDING, account, mailedCode, fabricate, fill, openAccount, q, registrationProof, signIn, signOut } from './auth-smoke.mjs';
import { createContrastMeasure } from './auth-r3-smoke.mjs';
import { ageStaffSessions, shortenStaffSessions, checkStaffLayout } from './staff-session.mjs';
import { paragraphs } from './document.mjs';
import { holdEditorDebounce } from './editor-autosave.mjs';
import { literaryFirstUse, literaryPopulated, seedLiteraryDrafts } from './literary-review-smoke.mjs';
import { staffRedirects } from './canonical-urls-smoke.mjs';
import { adminMembers } from './admin-members-smoke.mjs';

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

const TITLE_1 = '[Mẫu] Mưa tháng Mười — bản một';
const LINE_1A = 'Dòng đầu của bản một, ỹ ỷ ữ ợ Đ đ, chu\u031b\u0303.';
const LINE_1B = 'Khổ thứ hai của bản một.';
const BODY_1 = `## Bến cũ\n\n${LINE_1A}\n\n## Mưa đêm\n\n${LINE_1B}`;
const TITLE_2 = '[Mẫu] Mưa tháng Mười — bản hai';
const PRIVATE_SECTION = 'Riêng trong bản nháp';
const LINE_2 = `### ${PRIVATE_SECTION}\n\nDòng thêm của bản hai.`;
const FORM_TAG = 'Tản văn';
const PUBLICATION = '#publication';

// ---- small helpers -----------------------------------------------------------------------

export const call = async (page, path, init) => {
  if (page.fetch) {
    const response = await page.fetch(path, init);
    return { status: response.status, etag: response.headers.get('etag'), cache: response.headers.get('cache-control'), body: await response.json().catch(() => null) };
  }
  return page.eval(`fetch(${JSON.stringify(path)}, ${JSON.stringify(init ?? {})}).then(async (r) => ({ status: r.status, etag: r.headers.get('etag'), cache: r.headers.get('cache-control'), body: await r.json().catch(() => null) }))`);
};
export const post = (page, path, body) => call(page, path, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
const stateOf = async (page, work) => (await call(page, `/api/v1/works/${work}/publication/state`)).body;
const phase = (page) => page.eval(`document.querySelector('${PUBLICATION}')?.dataset.phase ?? null`);
const waitPhase = (page, wanted, what, timeout) =>
  page.waitFor(`document.querySelector('${PUBLICATION}')?.dataset.phase === ${JSON.stringify(wanted)}`, what ?? `publication ${wanted}`, timeout);
const panelText = (page) => page.eval(`document.querySelector('${PUBLICATION}')?.innerText ?? ''`);
/** The one button that saves, sends or takes back (#1435), and what a press of it does. */
const primary = (page) => page.eval(`document.querySelector('#save')?.innerText ?? null`);
const PRESSES = (action) => `document.querySelector('#save:not([aria-disabled=true]) [data-action=${action}]')`;
async function press(page) {
  await closeSheet(page);
  await page.click('#save');
}
/** Saves the draft and nothing else, whatever the audience: ⌘S or Ctrl+S. */
const saveDraft = (page) => page.key('s', page.mod);
/** A revision under review, or public, is sent again only after an edit: write one, then press. */
async function reviseAndPress(page, mark = ' .') {
  await page.typeInBody(mark);
  await page.waitFor(PRESSES('submit'), 'an edit can be saved and sent');
  await press(page);
}
/** #1435 AC-01: one button at the top saves or sends; the panel holds none of its own. */
const oneButton = (page) => page.eval(`(() => {
  const says = /^(Lưu|Gửi|Đang chờ duyệt|Đang công khai|Chuyển riêng tư)/;
  const at = (root) => [...document.querySelectorAll(root + ' button')].filter(b => says.test(b.innerText.trim())).map(b => b.id);
  return at('#editor-toolbar').join() === 'save' && at('#editor-panel-content').length === 0;
})()`);
// R3 refreshes on returning to a visible tab, with a two-second cooldown.
// Observe the actual GET so a prior visibility event cannot consume the test's return.
async function refreshOnReturn(page) {
  let observed = false;
  const listener = (m) => {
    if (m.sessionId === page.sessionId && m.method === 'Network.requestWillBeSent' &&
        m.params.request.method === 'GET' && new URL(m.params.request.url).pathname.endsWith('/publication/state')) observed = true;
  };
  page.cdp.listeners.push(listener);
  try {
    await page.send('Page.bringToFront');
    const deadline = Date.now() + 6000;
    while (!observed && Date.now() < deadline) {
      await page.eval("window.dispatchEvent(new Event('focus'))");
      await sleep(120);
    }
    if (!observed) throw new Error('publication state was not read on return');
  } finally {
    page.cdp.listeners = page.cdp.listeners.filter((item) => item !== listener);
  }
}

const storedText = (draft) => draft.document.source;
const publicRead = async (base, work) => {
  const response = await fetch(`${base}/api/v1/works/${work}/publication`);
  return { status: response.status, etag: response.headers.get('etag'), body: response.status === 200 ? await response.json() : null };
};

// Preserve the existing fixture API for the other publication consumers.
export { Wire };

export async function enter(page, ctx, address, penName) {
  await openAccount(page, ctx.base, 'anonymous');
  await signIn(page, ctx, address, { newNativeAccount: true });
  await page.waitFor(`${STANDING} === 'needs_principal' && ${q('#pen-name')}`, `pen-name step for ${address}`);
  await fill(page, '#pen-name', penName);
  await page.click('#pen-name-save');
  await page.waitFor(`${STANDING} === 'active'`, `active account ${penName}`);
  return (await account(page)).body.principal_id;
}

/** #747 Q14: Vink Admin needs a password and the verified address, so an admin registers
 * through Product with both (an email-code-only account has no password to prove). */
export async function enterAdmin(page, ctx, address, penName) {
  const local = address.split('@')[0].toLowerCase().replace(/[^a-z0-9]/g, '');
  const password = 'mat-khau-quan-tri-' + local.slice(-8) + '-2026';
  await openAccount(page, ctx.base, 'anonymous');
  await page.waitFor(q('#use-registration'), 'registration entry for ' + address);
  await page.click('#use-registration');
  await registrationProof(page, ctx.args.outbox, address, ctx.seen);
  if (!await page.eval(`(() => {
    const fields = document.querySelectorAll('#password-register input:not([readonly]):not([type=hidden])');
    return fields.length === 1 && fields[0].id === 'password-register-password' && fields[0].type === 'password';
  })()`)) throw new Error('#1476 AC-01: expected just the new password after email verification');
  await fill(page, '#password-register-password', password);
  await page.click('#password-register-submit');
  await page.waitFor(`${STANDING} === 'needs_principal' && ${q('#pen-name')}`, `pen-name step for ${address}`);
  await fill(page, '#pen-name', penName);
  await page.click('#pen-name-save');
  await page.waitFor(`${STANDING} === 'active'`, `active account ${penName}`);
  const principal = (await account(page)).body.principal_id;
  return { principal, staff: { password, email: address } };
}

export async function newDraft(page, base, title, body, beforeWriting) {
  await page.goto(`${base}/desk`);
  await page.waitFor(`${HYDRATED} && ${q('#create-draft')}`, 'the desk');
  await page.click('#create-draft');
  await page.waitFor(EDITOR_READY, 'local editor');
  if (beforeWriting) await beforeWriting(page);
  await page.typeInBody('# ' + title + '\n\n' + body);
  await page.waitFor(`location.pathname !== '/desk/new' && document.querySelector('${PUBLICATION}')`, 'publication region after first draft');
  const work = await page.eval(`location.pathname.split('/').pop()`);

  return work;
}

// Independent counts for #1436. The moderator has no queue access yet at this point.
function publicationCounts(work) {
  const db = new URL(process.env.DATABASE_URL);
  if (!['127.0.0.1', 'localhost', '[::1]'].includes(db.hostname) ||
      db.pathname !== '/vink_verify_web_publication' || !/^[0-9a-f-]{36}$/.test(work)) {
    throw new Error('Expected a local publication scratch database and a work UUID');
  }
  const result = execFileSync('psql', ['-XAtq', '-v', 'ON_ERROR_STOP=1', '-v', 'work=' + work], {
    env: {
      ...process.env, PGDATABASE: db.pathname.slice(1), PGHOST: db.hostname.replace(/^\[(.*)\]$/, '$1'),
      PGPORT: db.port, PGUSER: decodeURIComponent(db.username), PGPASSWORD: decodeURIComponent(db.password),
    },
    input: `SELECT (SELECT count(*) FROM revisions WHERE work_id = :'work'),
                   (SELECT count(*) FROM work_metadata_snapshots WHERE work_id = :'work'),
                   (SELECT count(*) FROM moderation_cases WHERE work_id = :'work');`,
    encoding: 'utf8', stdio: ['pipe', 'pipe', 'pipe'],
  });
  const [revisions, metadata, cases] = result.trim().split('|').map(Number);
  return { revisions, metadata, cases };
}

/** #533: drive the actual editor and count publication writes independently of its copy. */
async function submissionStructure(author, base, check) {
  let pending;
  {
    const format = 'markdown';
    await author.goto(base + '/desk');
    await author.waitFor(HYDRATED + " && document.querySelector('#create-draft')", 'draft format');
    await author.click('#create-draft');
    await author.waitFor(EDITOR_READY, 'local editor');
    await author.typeInBody('Mưa');
    await author.waitStatus('saved');
    await author.waitFor("document.querySelector('#publication')?.dataset.phase === 'ready'", 'first private draft');
    const id = await author.eval("location.pathname.split('/').pop()");
    await author.viewport(1440, 900);
    const saves = new Wire(author);
    await choose(author, 'public');
    const assertPrivate = async (kind, count) => {
      const state = await stateOf(author, id);
      const facts = {
        writes: saves.count('PUT', '/drafts/' + id),
        snapshots: saves.count('POST', '/snapshots'),
        submissions: saves.count('POST', '/publication/request-public'),
        ...publicationCounts(id),
      };
      console.log('1436 private ' + kind, JSON.stringify(facts));
      check(facts.writes === count && facts.snapshots === 0 && facts.submissions === 0 &&
        facts.revisions === 0 && facts.metadata === 0 && facts.cases === 0 &&
        state.revisions.length === 0 && state.audience === 'private' && !state.pointer && !state.intent,
        kind + ' only saves the private draft even with Công khai selected');
    };
    await author.typeInBody(' rơi');
    await author.waitStatus('saved');
    await assertPrivate('autosave', 1);
    await author.typeInBody(' nhẹ');
    await author.key('s', author.mod);
    await author.waitStatus('saved');
    await assertPrivate('shortcut', 2);
    await author.typeInBody(' trên hiên.');
    check(await author.eval("document.querySelector('#audience-visibility-public').checked"), 'public choice remains selected');
    await author.click('#back-to-desk');
    await author.waitFor("location.pathname === '/desk'", 'private flush before leaving');
    await assertPrivate('departure', 3);
    await saves.close();
    await author.goto(base + '/desk/' + id);
    await author.waitFor(EDITOR_READY + " && document.querySelector('#publication')?.dataset.phase === 'ready'", 'reopen private draft');
    check(await author.body() === 'Mưa rơi nhẹ trên hiên.', 'three private writes reload exactly');
    await author.eval("{const v=document.querySelector('.cm-content').cmTile.root.view;v.dispatch({changes:{from:0,to:v.state.doc.length}})}");
    await author.waitFor(EDITOR_READY + " && document.querySelector('#publication')?.dataset.phase === 'ready'", 'new editor and publication facts');
    const work = await author.eval("location.pathname.split('/').pop()");
    await openPanel(author);
    const summary = "document.querySelector('#submission-summary').textContent.trim()";
    await choose(author, 'public');
    await author.waitFor(PRESSES('submit'), 'explicit submit enabled');
    check(await author.eval(summary) === '' && await oneButton(author), format + ' quiet on audience selection, one button');
    const wire = new Wire(author);
    await press(author);
    await author.waitFor("document.querySelector('#editor-toolbar').innerText.includes('Hãy nhập tiêu đề hoặc nội dung')", 'a blank page says why nothing was kept');
    check(wire.count('POST', '/snapshots') === 0 && wire.count('PUT', '/drafts/' + work) === 0 && await author.eval("document.activeElement.matches('.cm-content')"),
      'a blank page sends nothing and puts the cursor in the text');
    // One visible mark is enough to keep a draft, and is neither a title nor words to read.
    await author.typeInBody('…');
    await author.eval("document.querySelector('#save').focus()");
    await author.key('Enter');
    await author.waitFor(summary + " === 'Đã lưu nháp. Thêm tên bài và nội dung để gửi duyệt.'", 'the draft is kept and all issues come from one press');
    check((await author.draft(work)).document.source === '…', 'the unfinished draft is stored');
    const field = '.cm-content';
    check(await author.eval(`document.activeElement.matches(${JSON.stringify(field)})`), format + ' first field focused');
    check(await author.eval("document.querySelector('.cm-content').getAttribute('aria-describedby').includes('submission-body-errors')"), 'body description linked');
    check(await author.eval(`document.querySelector('#publication-live').getAttribute('role') === 'status' && document.querySelector('#publication-live').textContent.trim().length > 0`), 'one polite announcement for the failed attempt');
    {
      // Resizing and opening the panel can move focus. Check the cue at the failed submit.
      check(await author.eval(`(() => {
        const body = document.querySelector('.vk-editor-body');
        return body.matches(':focus-within') && getComputedStyle(body).outlineStyle === 'none' && getComputedStyle(body, '::before').content === 'none';
      })()`), 'focused invalid Markdown body keeps focus with only the caret');
      await matrix(author, 'missing-submission', check);
      await author.eval("document.querySelector('.cm-content').cmTile.root.view.dispatch({changes:{from:0,to:1}})");
      await author.typeInBody('# Mưa\n\n![ảnh](a.jpg)\n<!-- kín -->');
    }
    await author.waitFor(summary + " === 'Đã lưu nháp. Viết thêm nội dung để gửi duyệt.'", 'only corrected title clears');
    await press(author);
    check(await author.eval("document.activeElement.matches('.cm-content')"), 'body focused for title-only draft');
    const privateState = await stateOf(author, work);
    check(wire.count('POST', '/snapshots') === 0 && wire.count('POST', '/publication/request-public') === 0 && privateState.revisions.length === 0 && !privateState.intent, 'invalid press never captures or submits');
    await author.typeInBody('\n\nu\u031b\u0301');
    await author.waitFor(summary + " === ''", 'short poem clears final error');
    check(wire.count('POST', '/snapshots') === 0, 'correction does not submit');
    wire.drop = { method: 'POST', suffix: '/snapshots' };
    await wire.enable();
    await press(author);
    await waitPhase(author, 'uncertain', 'stored snapshot with lost response');
    await author.click('#publication-retry');
    await waitPhase(author, 'reconciled', 'short poem submitted after snapshot replay', 30000);
    const confirmed = await stateOf(author, work);
    const counts = publicationCounts(work);
    check(counts.revisions === 1 && counts.metadata === 1 && counts.cases === 1,
      'explicit submission alone creates one revision, metadata snapshot and review case');
    check(confirmed.revisions.length === 1 && confirmed.revisions[0].moderation === 'pending' && !confirmed.pointer && confirmed.intent?.revision_id === confirmed.revisions[0].revision_id &&
      wire.count('POST', '/snapshots') === 2 && wire.count('POST', '/publication/request-public') === 1, format + ' one revision and one reviewed intent');
    check((await author.draft(work)).document.source.endsWith('u\u031b\u0301'), 'NFD poem roundtrips exactly');
    await wire.close();
    pending ??= work;
  }
  return pending;
}

/** #1153 AC-01: a submission the server acknowledged returns the author to Bàn viết once, without
 * opening Kiểm duyệt or waiting for review. Returns what the row and page show there. */
export async function returnedToDesk(page, work, what = 'the submission') {
  // VDR-DESK-TABS@r1: the way back opens the tab the author last had in this page (the default
  // after a reload). A work never public lists under “Bản nháp”, a public one under “Đã đăng”.
  const settled = `document.querySelector('[data-testid=draft-content]')?.getAttribute('aria-busy') === 'false' &&
    document.querySelector('#draft-row-${work}, [data-testid=draft-row], [data-testid=desk-tab-empty]')`;
  await page.waitFor(`location.pathname === '/desk' && ['', '?tab=drafts'].includes(location.search) && ${settled}`, `${what} returns to Bàn viết`, 30000);
  if (!await page.eval(`Boolean(document.querySelector('#draft-row-${work}'))`)) {
    await page.click(await page.eval(`document.querySelector('#desk-tab-drafts')?.getAttribute('aria-selected') === 'true' ? '#desk-tab-published' : '#desk-tab-drafts'`));
    await page.waitFor(`document.querySelector('#draft-row-${work}') && document.querySelector('[data-testid=draft-content]')?.getAttribute('aria-busy') === 'false'`, `${what} lists under its tab`);
  }
  return page.eval(`({
    review: Boolean(document.querySelector('#desk-review[open]')),
    editor: Boolean(document.querySelector('.cm-editor, #publication')),
    published: document.querySelector('#desk-tab-published')?.getAttribute('aria-selected') === 'true',
    note: document.querySelector('#draft-row-${work} [data-testid=author-work-note]')?.innerText ?? '',
    status: document.querySelector('#draft-row-${work} .vk-author-work__status')?.innerText ?? '',
  })`);
}

export async function pickFormTag(page) {
  await page.waitFor("document.querySelector('#work-tags-form-select')?.options.length > 1", 'form tags from the catalog');
  await openPanel(page);
  await page.eval(`
    const select = document.querySelector('#work-tags-form-select');
    select.value = [...select.options].find(option => option.textContent === 'Tản văn').value;
    select.dispatchEvent(new Event('change', { bubbles: true }));`);
  await page.waitFor(`document.querySelector('#work-info')?.dataset.tagStatus === 'unsaved' && document.querySelector('[data-testid=tag-status]')?.textContent === 'Chưa lưu thẻ'`, 'the chosen tag is unsaved');
}

async function openCase(mod, work, revision) {
  const queue = await call(mod, '/api/v1/moderation/works/queue');
  const item = queue.body.find(c => c.work_id === work && c.revision_id === revision);
  if (!item) throw new Error(`no queued case for revision ${revision}`);
  const detail = await call(mod, `/api/v1/moderation/works/cases/${item.id}`);
  if (detail.status !== 200 || detail.body.revision_id !== revision) throw new Error('wrong review snapshot');
  return detail.body;
}

async function conclude(mod, item, verdict, reason) {
  const path = `/api/v1/moderation/works/cases/${item.id}`;
  const claim = await post(mod, path + '/claim', { expected_version: item.version });
  if (claim.status !== 200) throw new Error(`claim: ${claim.status}`);
  const result = await post(mod, path + '/conclude', { expected_version: claim.body.version, verdict, reason });
  if (result.status !== 200) throw new Error(`conclude: ${result.status}`);
}

async function retiredRoutes(page, base, role, check) {
  const id = 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa';
  const panel = '[data-panel="error:not-found"]';
  const reads = new Wire(page);
  try {
    await page.goto(base + '/me');
    await page.waitFor(HYDRATED, 'account hydration');
    for (const path of ['/members', '/feedback', '/system', '/moderation/works/' + id,
      '/kiem-duyet', '/kiem-duyet/ca/' + id, '/kiem-duyet/phan-doi/' + id]) {
      const direct = await page.eval(`fetch(${JSON.stringify(path)}).then(async r => ({ status: r.status, html: await r.text() }))`);
      check(direct.status === 404 && !/id="(?:moderation-(?:home|case|appeal)|case-queue|author-profile-heading)"/.test(direct.html),
        `${role}: direct ${path} returns 404 without staff or profile content`);
      await page.eval(`(() => { const a = document.createElement('a'); a.href = ${JSON.stringify(path)}; document.body.append(a); a.click(); a.remove(); })()`);
      await page.waitFor(`location.pathname === ${JSON.stringify(path)} && document.querySelector('${panel}')`, role + ' sees product NotFound');
      await page.click(panel + ' a');
      await page.waitFor(`location.pathname === '/' && ${HYDRATED}`, 'return from retired URL');
    }
    check(!reads.requests.some(r => r.path.includes('/moderation/') || r.path.startsWith('/api/v1/authors/kiem-duyet')),
      role + ' makes no staff API or author lookup on the retired routes');
  } finally {
    await reads.close();
  }
}

async function productLedger(page, base, standing, role, check) {
  const paths = [];
  const listener = message => {
    if (message.sessionId === page.sessionId && message.method === 'Network.requestWillBeSent') {
      paths.push(new URL(message.params.request.url).pathname);
    }
  };
  page.cdp.listeners.push(listener);
  try {
    await openAccount(page, base, standing);
    const count = path => paths.filter(candidate => candidate === path).length;
    const ledger = { session: count('/api/v1/auth/session'), fallback: count('/api/v1/auth/session/account'),
      staff: paths.filter(path => path.startsWith('/api/v1/staff/') || path.includes('vink-admin')).length };
    console.log('  #746 Product hydrate ' + role + ' ' + JSON.stringify(ledger));
    check(ledger.session === 1 && ledger.fallback === 0 && ledger.staff === 0,
      role + ' reads one session and loads only Product assets');
  } finally {
    page.cdp.listeners = page.cdp.listeners.filter(item => item !== listener);
  }
}

// Autofill can update a native input without dispatching input or change.
async function setNativeValues(page, prefix, values) {
  await page.eval(`(() => {
    for (const [field, value] of Object.entries(${JSON.stringify(values)})) {
      document.getElementById(${JSON.stringify(prefix + '-')} + field).value = value;
    }
  })()`);
}

// Both factors through the real Vink Admin form (including the reauth dialog).
async function adminSignIn(page, prefix, account, ctx) {
  await page.waitFor(q('#' + prefix + '-password'), 'Vink Admin password step (' + prefix + ')');
  await setNativeValues(page, prefix, prefix === 'reauth'
    ? { password: account.password } : { email: account.email, password: account.password });
  await page.click('#' + prefix + '-submit');
  await page.waitFor(q('#' + prefix + '-code'), 'Vink Admin code step (' + prefix + ')');
  await setNativeValues(page, prefix, { code: await mailedCode(ctx.args.outbox, account.email, ctx.seen) });
  await page.click('#' + prefix + '-code-submit');
}

async function adminAuthLayout(page, check, step) {
  await page.send('Page.bringToFront');
  // The code step slides in from the right; measure it once it rests.
  await page.eval("Promise.allSettled(document.querySelector('.vk-admin-sign-in').getAnimations().map(animation => animation.finished))");
  const failures = [];
  for (const theme of ['light', 'dark']) {
    await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: theme }] });
    for (const scale of [100, 150, 200]) {
      const widths = scale === 100 ? [320, 390, 599, 600, 834, 1440] : [320, 390, 834, 1440];
      for (const width of widths) {
        const height = width < 800 ? 844 : 900;
        await page.viewport(width, height);
        await page.eval(`document.documentElement.style.fontSize = '${scale}%'`);
        const layout = await page.eval(`(() => {
          const form = document.querySelector('.vk-admin-sign-in');
          const panel = document.querySelector('.vk-admin-auth-panel');
          const heading = form.querySelector('h1');
          const controls = [...form.querySelectorAll('input, button')];
          const fits = controls.every(node => {
            const rect = node.inputMode === 'numeric'
              ? node.parentElement.getBoundingClientRect() : node.getBoundingClientRect();
            return rect.left >= 0 && rect.right <= innerWidth + 1 && rect.height >= 44 &&
              (node.tagName !== 'BUTTON' || node.scrollWidth <= node.clientWidth + 1);
          });
          const stack = form.querySelector('form > .vk-ui-stack');
          const gap = parseFloat(getComputedStyle(stack).rowGap);
          const rootSize = parseFloat(getComputedStyle(document.documentElement).fontSize);
          return {
            fits: document.documentElement.scrollWidth <= innerWidth && fits,
            formGap: Math.abs(gap - rootSize * 1.25) < 0.5,
            phase: form.dataset.step === '${step}' && !form.querySelector('.vk-ui-compact-stepper') &&
              heading?.textContent.trim() === ${JSON.stringify(step === 'password' ? 'Đăng nhập quản trị' : 'Nhập mã email')},
            borderless: getComputedStyle(panel).borderTopWidth === '0px',
          };
        })()`);
        if (!layout.fits || !layout.phase || !layout.borderless) failures.push(`${width}/${theme}/${scale}`);
        if (!layout.formGap) failures.push(`${width}/${theme}/${scale}/form gap`);
        if (scale === 100 && [390, 599, 600, 1440].includes(width)) {
          const geometry = await page.eval(`(() => {
            const panel = document.querySelector('.vk-admin-auth-panel');
            const rect = panel.getBoundingClientRect();
            const css = getComputedStyle(panel);
            const mobile = innerWidth < 600;
            const expectedWidth = mobile ? innerWidth - 40 : 440;
            const expectedTop = mobile ? 48 : Math.min(innerHeight * 0.2, 180);
            const matchesSurface = mobile ? css.backgroundColor === 'rgba(0, 0, 0, 0)'
              : css.borderTopLeftRadius === '16px';
            return matchesSurface && Math.abs(rect.width - expectedWidth) < 1 &&
              Math.abs(rect.top + scrollY - expectedTop) < 1;
          })()`);
          if (!geometry) failures.push(`${width}/${theme}/artboard geometry`);
        }
        if (scale === 100 && [390, 1440].includes(width)) {
          await page.waitFor(`(() => {
            const wordmark = document.querySelector('.vk-admin-auth-brand img');
            return wordmark?.naturalHeight > 0 &&
              new URL(wordmark.currentSrc).pathname === '/vink-admin-web-brand-${theme}.svg';
          })()`, `D0 wordmark loads on the Admin origin in ${theme}`);
          const contrast = await page.eval(`(async () => {
            const ratio = (${createContrastMeasure.toString()})();
            const panel = document.querySelector('.vk-admin-auth-panel');
            const surface = getComputedStyle(panel).backgroundColor;
            const canvas = getComputedStyle(panel.closest('main')).backgroundColor;
            const background = surface === 'rgba(0, 0, 0, 0)' ? canvas : surface;
            await Promise.allSettled(panel.getAnimations({ subtree: true }).map(animation => animation.finished));
            const dark = ratio(background, 'white') > ratio(background, 'black');
            return dark === ${theme === 'dark'} && [...panel.querySelectorAll('.vk-ui-field--underline')].every(field => {
              const input = field.querySelector('input');
              const label = getComputedStyle(field.querySelector('label'));
              const css = getComputedStyle(input);
              const positions = [...field.querySelectorAll('.vk-ui-otp__indicators > span')];
              const segmented = positions.length > 0;
              const edge = segmented ? getComputedStyle(positions[0]).borderBottomColor
                : css.boxShadow.match(/rgba?\\([^)]+\\)/)?.[0];
              const icon = input.parentElement.querySelector(':scope > .vk-ui-icon');
              const rects = positions.map(node => node.getBoundingClientRect());
              const segments = !segmented || (rects.length === 6 && css.boxShadow === 'none' &&
                css.borderBottomWidth === '0px' && rects.every(({width, height, left}, index) =>
                  height >= 1 && Math.abs(width - rects[0].width) <= 1 &&
                  (index === 0 || left > rects[index - 1].right)));
              return segments && edge && ratio(edge, background) >= 3 &&
                ratio(label.color, background) >= 4.5 && ratio(css.color, background) >= 4.5 &&
                (!icon || ratio(getComputedStyle(icon).color, background) >= 3);
            });
          })()`);
          if (!contrast) failures.push(`${width}/${theme}/contrast`);
          await page.capture(`admin-d0-${step}-${width}-${theme}`, {
            state: step,
            target: step === 'password' ? '#staff-sign-in-email' : '#staff-sign-in-code',
            boundary: 'Admin CSR · App + Identity + PostgreSQL scratch',
          });
        }
      }
    }
  }
  await page.send('Emulation.setEmulatedMedia', { features: [] });
  await page.eval(`document.documentElement.style.fontSize = ''; scrollTo(0, 0)`);
  await page.viewport(390, 844);
  check(failures.length === 0, `Admin D0 ${step} fits 320/390/834/1440 at 100/150/200%, plus the 599/600 breakpoint, in light/dark (${failures.join(', ') || 'all'})`);
}

const ADMIN = "document.querySelector('#admin-session')";
const adminState = (page, state) => page.waitFor(ADMIN + '?.dataset.state === ' + JSON.stringify(state),
  'Vink Admin session: ' + state);
const adminReads = page => page.eval('Number(' + ADMIN + '.dataset.reads)');

/** A fresh two-factor sign-in from Hệ thống before a sensitive admin command (#747 Q14). */
async function reauthenticate(page, account, ctx, check) {
  await page.goto(process.env.VINK_STAFF_ORIGIN + '/system');
  await adminState(page, 'active');
  await page.waitFor(q('#staff-reauthenticate'), 'Hệ thống session panel');
  await page.click('#staff-reauthenticate');
  await page.waitFor("document.querySelector('#reauth-dialog')?.open && document.activeElement?.id === 'reauth-password'", 'reauthentication dialog');
  check(await page.eval("document.querySelector('#reauth-dialog-context').textContent.trim() === 'Thao tác nhạy cảm cần bạn xác thực trong 5 phút gần nhất.'"),
    'without a waiting operation the dialog says why it asks');
  await page.key('Escape');
  await page.waitFor("document.activeElement?.id === 'staff-reauthenticate'", 'Escape restores focus to the launcher');
  await page.key('Enter');
  await adminSignIn(page, 'reauth', account, ctx);
  await page.waitFor("document.querySelector('#staff-session-facts') && document.body.innerText.includes('Đã xác thực lại')",
    'reauthentication renewed the Staff session');
  check(true, 'Hệ thống re-authenticates with both factors');
}

async function checkAdminNavigation(page, width, check) {
  await page.viewport(width, 844);
  const nav = width < 760 ? '#admin-bottom-nav' : '#admin-rail';
  const focus = "document.activeElement?.id === 'main'";
  const groups = [
    ['members', '/members'], ['moderation', '/moderation'],
    ['feedback', '/feedback'], ['system', '/system'],
  ];
  check(await page.eval(`innerWidth === ${width} && document.documentElement.scrollWidth <= innerWidth &&
    document.querySelector('${nav} [data-destination=members]').getClientRects().length > 0`),
    `Admin fits at ${width}px with the expected navigation`);
  for (const [group, path] of [...groups.slice(1), groups[0]]) {
    const link = `${nav} [data-destination=${group}]`;
    const focused = `document.activeElement.matches('${link}:focus-visible')`;
    // Start before the whole navigation, including the rail toggle and any scroll container.
    await page.eval(`document.querySelector('a[href="#main"]').focus()`);
    for (let index = 0; index < 18 && !await page.eval(focused); index++) {
      await page.key('Tab');
    }
    check(await page.eval(focused),
      `keyboard reaches ${group} at ${width}px`);
    await page.key('Enter');
    await page.waitFor(`location.pathname === '${path}' && ${focus}`, `route and main focus for ${group} at ${width}px`);
    check(await page.eval(`document.querySelector('${link}').getAttribute('aria-current') === 'page'`),
      `current group follows the keyboard at ${width}px`);
  }
  await page.eval('history.back()');
  await page.waitFor(`location.pathname === '/system' && ${focus}`, `Back restores Hệ thống and focus at ${width}px`);
  check(true, `Back restores Hệ thống and focus at ${width}px`);
}

// The two Vink Admin documents share the Product admin's browser context (and cookie jar).
// Chrome sends each host's HttpOnly cookies itself. Only the real local mail is read here.
async function qualifyStaffBrowser(product, openTab, ctx, account, principal, check) {
  const origin = process.env.VINK_STAFF_ORIGIN;
  const session = '/api/v1/staff/auth/session';
  const first = await openTab();
  const second = await openTab();
  const staffWire = new Wire(first);
  // A deep link while signed out: the app asks for the sign-in in place and keeps the URL.
  await staffRedirects(origin, check);
  await first.viewport(390, 844);
  await first.goto(origin + '/thanh-vien', origin + '/members'); // Legacy bookmark before MFA.
  await adminState(first, 'anonymous');
  for (const [path, expected] of [['/', 200], ['/moderation', 200], ['/vink-admin-web.css', 200],
    ['/missing.js', 404], ['/api/v1/staff/auth/session', 200]]) {
    for (const method of ['GET', 'HEAD']) {
      const response = await fetch(origin + path, {method});
      check(response.status === expected && response.headers.get('x-robots-tag')?.includes('noindex'),
        method + ' Admin noindex ' + path);
      if (method === 'GET' && response.headers.get('content-type')?.startsWith('text/html')) {
        const doc = await response.text();
        check(await first.eval(`new DOMParser().parseFromString(${JSON.stringify(doc)}, 'text/html')
          .head.querySelector('meta[name="robots"]')?.content.includes('noindex')`), 'Admin HTML noindex ' + path);
      }
    }
  }
  const headers = await first.eval(`fetch('/moderation').then(r => ({
    csp: r.headers.get('content-security-policy'), type: r.headers.get('content-type'),
    frame: r.headers.get('x-frame-options'), robots: r.headers.get('x-robots-tag') }))`);
  check(headers.csp.includes("script-src 'self' 'wasm-unsafe-eval'") &&
    headers.csp.includes("style-src 'self'") && !headers.csp.includes('unsafe-inline') &&
    headers.type.startsWith('text/html') && headers.frame === 'DENY' && headers.robots?.includes('noindex'),
    'Vink Admin routes fall back to its own HTML with a strict script and style policy');
  check(await first.eval(String.raw`!performance.getEntriesByType('resource').some(entry =>
      /\/pkg\/|vink_bg\.wasm|vink-editor|vink\.css/.test(new URL(entry.name).pathname))`),
    'Vink Admin loads none of the Product artifacts');
  await first.waitFor(q('#staff-sign-in-email'), 'Vink Admin sign-in form');
  await checkStaffLayout(first, 'staff-sign-in', check);
  await adminAuthLayout(first, check, 'password');
  const loginRequests = () => staffWire.requests.filter(entry => entry.path === '/api/v1/staff/auth/login').length;
  const completionRequests = () => staffWire.requests.filter(entry => entry.path === '/api/v1/staff/auth/sign-in/complete').length;
  await first.click('#staff-sign-in-submit');
  await first.waitFor(`document.activeElement?.id === 'staff-sign-in-email' &&
    document.activeElement.getAttribute('aria-invalid') === 'true' &&
    document.getElementById(document.activeElement.getAttribute('aria-describedby')) !== null`, 'missing email receives focus and an inline error');
  check(loginRequests() === 0, 'empty credentials are reported locally');

  await setNativeValues(first, 'staff-sign-in', { email: account.email, password: account.password });
  await first.click('#staff-sign-in-password-reveal');
  check(await first.eval(`document.querySelector('#staff-sign-in-password')?.type === 'text'`), 'password reveal keeps the native input');
  await first.click('#staff-sign-in-password-reveal');
  await first.eval(`(() => {
    const name = document.querySelector('#staff-sign-in-email');
    name.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true }));
    name.form.requestSubmit();
  })()`);
  check(loginRequests() === 0, 'native values alone and a submit during composition send no request');
  await first.eval(`document.querySelector('#staff-sign-in-email')
    .dispatchEvent(new CompositionEvent('compositionend', { bubbles: true }))`);
  await first.eval(`(() => {
    const password = document.querySelector('#staff-sign-in-password');
    window.d0PasswordInput = password;
    password.form.requestSubmit();
    password.form.requestSubmit();
  })()`);
  await first.waitFor(q('#staff-sign-in-code'), 'Vink Admin code step');
  await first.waitFor("document.activeElement?.id === 'staff-sign-in-code'", 'email code receives focus');
  check(loginRequests() === 1 && await first.eval(`window.d0PasswordInput.value === '' &&
    !window.d0PasswordInput.isConnected && !!delete window.d0PasswordInput`),
    'DOM-only password is submitted once and cleared from the detached input');
  check((await call(first, session)).body.state === 'anonymous', 'a password alone opens no Staff session');
  check(await first.eval(`(() => {
    const code = document.querySelector('#staff-sign-in-code');
    return code.inputMode === 'numeric' && code.autocomplete === 'one-time-code' &&
      code.form.querySelectorAll('input').length === 1 &&
      code.parentElement.querySelectorAll('.vk-ui-otp__indicators > span').length === 6 &&
      /^Hết hạn lúc [0-2]\\d:[0-5]\\d$/.test(document.querySelector('#staff-sign-in-expires').textContent) &&
      document.querySelector('#staff-sign-in-expires').getBoundingClientRect().top >= code.parentElement.getBoundingClientRect().bottom;
  })()`), 'OTP has one native input, six visual positions and a projected local expiry below them');
  await adminAuthLayout(first, check, 'code');
  await first.click('#staff-sign-in-code-submit');
  check(completionRequests() === 0 && await first.eval(`document.querySelector('#staff-sign-in-code')
    .getAttribute('aria-invalid') === 'true'`), 'incomplete OTP has an inline error and sends no request');
  const staffCode = await mailedCode(ctx.args.outbox, account.email, ctx.seen);
  await setNativeValues(first, 'staff-sign-in', { code: staffCode === '000000' ? '000001' : '000000' });
  await first.click('#staff-sign-in-code-submit');
  await first.waitFor(`document.querySelector('#staff-sign-in-code-error')?.textContent.includes('Mã không đúng')`, 'wrong OTP has a field error');
  await setNativeValues(first, 'staff-sign-in', { code: staffCode.slice(0, 3) + ' ' + staffCode.slice(3) });
  check(completionRequests() === 1, 'DOM-only code changes wait for explicit confirmation');
  await first.eval(`(() => {
    const code = document.querySelector('#staff-sign-in-code');
    window.d0CodeInput = code;
    code.form.requestSubmit();
    code.form.requestSubmit();
  })()`);
  await adminState(first, 'active');
  check(completionRequests() === 2 && await first.eval(`window.d0CodeInput.value === '' &&
    !window.d0CodeInput.isConnected && !!delete window.d0CodeInput`),
    'DOM-only OTP confirms once, clears the detached input and opens the authorized page');
  const protobuf = 'application/protobuf';
  const passwordPath = '/api/v1/staff/auth/login';
  const completePath = '/api/v1/staff/auth/sign-in/complete';
  const automationPath = '/api/v1/staff/moderation/automation';
  const modePath = automationPath + '/mode';
  const binaryRequest = (wire, path) => wire.requests.some((entry) => entry.path === path && entry.contentType === protobuf);
  const binaryResponse = (wire, path, status) => wire.responses.some((entry) =>
    entry.path === path && entry.status === status && entry.contentType === protobuf && entry.cache === 'no-store');
  check(binaryRequest(staffWire, passwordPath) && binaryRequest(staffWire, completePath),
    'Admin WASM sends both login factors using the Staff Protobuf binding');
  check(binaryResponse(staffWire, passwordPath, 202) && binaryResponse(staffWire, completePath, 200) &&
    binaryResponse(staffWire, session, 200), 'Staff login and session negotiate Protobuf and keep no-store');
  await staffWire.close();
  check(await first.eval("location.pathname") === '/members', 'the deep link survives the two-factor sign-in');
  const projection = (await call(first, session)).body;
  check(projection.staff.principal_id === principal, 'Staff projection belongs to the same principal as Product');
  check(Date.parse(projection.session.expires_at) - Date.parse(projection.session.authenticated_at) === 8 * 3600 * 1000 &&
    Date.parse(projection.session.recent_until) - Date.parse(projection.session.authenticated_at) === 5 * 60 * 1000,
    'a Staff session lasts eight hours and admits sensitive operations for five minutes');
  await checkAdminNavigation(first, 390, check);
  await checkAdminNavigation(first, 1440, check);
  await second.goto(origin + '/system/audit-log');
  await adminState(second, 'active');
  check(await second.eval("document.querySelector('#admin-page-title')?.textContent.trim()") === 'Nhật ký' &&
    await second.eval("document.querySelector('#admin-rail [data-destination=system]')?.getAttribute('aria-current')") === 'page',
    'a direct URL opens its page with its group current');
  await second.goto(origin + '/khong-co');
  await adminState(second, 'active');
  check(await second.eval("document.querySelector('#admin-page-title')?.textContent.trim()") === 'Không tìm thấy trang này',
    'an unknown Admin route shows the Admin not-found state');
  await second.click('#not-found-home');
  await second.waitFor("location.pathname === '/' && document.querySelector('#overview-page')", '404 leads to Tổng quan');
  check(true, '#1353 AC-01: “Về Tổng quan” leaves the not-found page');
  await first.click('#admin-rail [data-destination=moderation]');
  await first.waitFor("location.pathname === '/moderation' && document.querySelector('#automation-mode')",
    'the router opens Kiểm duyệt & AI with the real automation state');
  check((await call(first, '/api/v1/staff/moderation/automation')).status === 200,
    'Staff WASM document reaches the real admin router');

  // #747 Q14 on the real stack: a session signed in ten minutes ago may still pause automation
  // (MOD-14 emergency stop), but resuming asks for both factors again and is then applied once.
  check(ageStaffSessions(10) >= 1, 'the scratch Staff session is outside the reauthentication window');
  const mode = () => first.eval("document.querySelector('#automation-mode')?.dataset.mode");
  const settledAutomation = "document.querySelector('#automation-status')?.dataset.reading === 'false'";
  const confirmMode = async (button, what) => {
    await first.click(button);
    await first.waitFor("document.querySelector('#automation-confirm')?.open", 'confirmation for ' + what);
    await fill(first, '#automation-reason', 'verify web #747 ' + what);
    await first.click('#automation-confirm-action');
  };
  if (await mode() === 'enabled') {
    await confirmMode('#automation-pause', 'pause');
    await first.waitFor("document.querySelector('#automation-mode')?.dataset.mode === 'paused' && " + settledAutomation, 'paused by a stale session');
    check(true, 'a stale Staff session still pauses automation (MOD-14)');
  }
  const wire = new Wire(first);
  try {
    await confirmMode('#automation-resume', 'cancelled resume');
    await first.waitFor("document.querySelector('#reauth-dialog')?.open", 'step-up before cancellation');
    await first.key('Escape');
    await first.waitFor("!document.querySelector('#reauth-dialog')?.open", 'step-up closes on Escape');
    check(wire.count('POST', modePath) === 1 && await mode() === 'paused',
      'cancelled step-up leaves the automation unchanged');
  } finally { await wire.close(); }
  const resume = new Wire(first);
  try {
    const prior = (await call(second, automationPath)).body.version;
    await confirmMode('#automation-resume', 'resume');
    await first.waitFor("document.querySelector('#reauth-dialog')?.open && " + q('#reauth-password'),
      'the reauthentication dialog after the refusal');
    check(await mode() === 'paused', 'a refused resume changed nothing');
    await adminSignIn(first, 'reauth', account, ctx);
    await first.waitFor("document.querySelector('#automation-mode')?.dataset.mode === 'enabled' && " + settledAutomation,
      'the confirmed resume is sent once after the new sign-in');
    check(resume.count('POST', modePath) === 2 && resume.count('GET', automationPath) === 2 &&
      (await call(second, automationPath)).body.version === prior + 1,
      'one refused and one admitted resume, a version check before it and a read-back after it, one database transition');
    check(binaryRequest(resume, modePath) && binaryResponse(resume, modePath, 403) &&
      binaryResponse(resume, modePath, 200), 'the browser reads both the typed step-up refusal and binary success');
  } finally { await resume.close(); }
  const version = (await call(first, automationPath)).body.version;
  const lostAck = new Wire(first);
  try {
    lostAck.drop = { method: 'POST', suffix: modePath };
    lostAck.holdResponse = { method: 'GET', suffix: automationPath };
    await lostAck.enable(['*' + modePath, '*' + automationPath]);
    await confirmMode('#automation-pause', 'pause after lost acknowledgement');
    await lostAck.heldAnswer();
    check(await first.eval("!document.querySelector('#automation-pause, #automation-resume')"),
      'no write action is offered before the reconciliation read returns');
    await lostAck.releaseAnswer();
    await first.waitFor("document.querySelector('#automation-mode')?.dataset.mode === 'paused' && " + settledAutomation, 'a fresh read reconciles the committed pause');
    check(lostAck.dropped === 1 && lostAck.count('POST', modePath) === 1 && lostAck.count('GET', automationPath) === 1,
      'the lost ACK triggers a read and never a second write');
  } finally { await lostAck.close(); }
  const stale = await post(first, modePath, { expected_version: version, mode: 'paused', reason: 'verify staff stale version' });
  check(stale.status === 409 && (await call(first, automationPath)).body.version === version + 1,
    'the JSON compatibility caller sees the stale version and the database retained a single transition');

  // This process owns the local scratch socket. Identity stays alive so restoration is exact.
  const socket = process.env.VINK_IDENTITY_SOCKET;
  const signal = (page, channel) => page.eval(`(() => { const channel = new BroadcastChannel(${JSON.stringify(channel)}); channel.postMessage('changed'); channel.close(); })()`);
  await rename(socket, socket + '.offline');
  try {
    check((await call(first, session)).status === 503, 'real Identity outage is a dependency error');
    await signal(second, 'vink-admin-session');
    await adminState(first, 'unavailable');
    check(await first.eval("!document.querySelector('#admin-rail') && document.body.innerText.includes('Chưa kiểm tra được phiên') && document.querySelector('#staff-read')?.textContent.trim() === 'Thử lại'"),
      'after a reported cookie change an unavailable check withholds the Staff shell');
  } finally { await rename(socket + '.offline', socket); }
  await signal(second, 'vink-admin-session');
  await adminState(first, 'active');
  check((await call(first, session, { headers: { Authorization: 'Bearer fixture' } })).status === 422,
    'App refuses an ambiguous browser request');
  await first.goto(origin + '/system');
  await adminState(first, 'active');
  await first.waitFor(q('#staff-logout'), 'Staff logout is mounted');
  await first.send('Page.bringToFront');
  await first.send('Emulation.setFocusEmulationEnabled', { enabled: false });
  await second.send('Page.bringToFront');
  await first.waitFor('document.hidden', 'Staff tab left the foreground');
  const visibleWire = new Wire(first);
  const visibleBefore = await adminReads(first);
  visibleWire.holdResponse = {method: 'GET', suffix: session};
  await visibleWire.enable(['*' + session]);
  await first.send('Page.bringToFront');
  await visibleWire.heldAnswer();
  check(await first.eval(`(() => {
    const button = document.querySelector('#staff-logout');
    return button && !button.dispatchEvent(new MouseEvent('click', {bubbles:true, cancelable:true}));
  })()`), 'a Staff command cannot run before the visible check resolves');
  await visibleWire.releaseAnswer();
  await first.waitFor('Number(' + ADMIN + '.dataset.reads) > ' + visibleBefore, 'visible Staff tab checks authority');
  await first.eval("for (let i=0;i<4;i++) document.dispatchEvent(new Event('visibilitychange'))");
  await sleep(200);
  console.log('#1120 Staff visible', visibleWire.count('GET', session));
  check(visibleWire.count('GET', session) === 1, 'one Staff check for one real visibility transition');
  await visibleWire.close();
  await first.send('Emulation.setFocusEmulationEnabled', { enabled: true });
  const tabs = new Wire(first);
  try {
    const initial = await adminReads(first);
    await signal(second, 'vink-session');
    // Same-origin positive control fences the negative namespace test.
    await signal(second, 'vink-admin-session');
    await first.waitFor('Number(' + ADMIN + '.dataset.reads) > ' + initial, 'Admin channel is live');
    check(tabs.count('GET', session) === 1, 'only the Admin namespace caused a refresh');
    await second.goto(origin + '/system');
    await adminState(second, 'active');
    tabs.holdResponse = { method: 'GET', suffix: session };
    await tabs.enable(['*' + session]);
    const before = await adminReads(first);
    const beforeLogout = await adminReads(second);
    await signal(second, 'vink-admin-session');
    await tabs.heldAnswer();
    // signal() uses a separate BroadcastChannel, so the sending tab also refreshes.
    // Its Staff shell disappears while checking. Keep the first tab's answer held.
    await second.waitFor(`Number(${ADMIN}.dataset.reads) > ${beforeLogout} &&
      ${ADMIN}.dataset.state === 'active' && ${q('#staff-logout')}`,
      'the second tab has refreshed its Staff session and can sign out');
    await second.click('#staff-logout');
    await adminState(second, 'anonymous');
    await adminState(first, 'anonymous');
    await tabs.releaseAnswer();
    await first.waitFor('Number(' + ADMIN + '.dataset.reads) >= ' + (before + 2), 'both real Staff reads have settled');
    check(await first.eval(ADMIN + '.dataset.state') === 'anonymous', 'a late active Staff answer cannot restore the old session');
    check((await call(product, '/api/v1/auth/session')).body.principal_id === principal,
      'Staff logout preserves the Product principal');
  } finally { await tabs.close(); }
  await adminSignIn(first, 'staff-sign-in', account, ctx);
  await adminState(first, 'active');
  check((await call(product, '/api/v1/auth/session', {method: 'DELETE'})).status === 204,
    'Product logs out independently');
  check((await call(first, session)).body.staff.principal_id === principal,
    'Product logout preserves the Staff session');

  const oldRead = new Wire(first);
  const cli = (action) => execFileSync(process.env.VINK_E2E_APP_BIN,
    ['admin', action, principal, 'Scratch verify web Staff authority refresh'],
    { env: process.env, stdio: 'pipe' });
  await first.click('#admin-rail [data-destination=feedback]');
  await first.waitFor("location.pathname === '/feedback'", 'enter a different Admin group');
  oldRead.holdResponse = { method: 'GET', suffix: automationPath };
  await oldRead.enable(['*' + automationPath]);
  await first.click('#admin-rail [data-destination=moderation]');
  await oldRead.heldAnswer();
  cli('remove');
  try {
    await signal(second, 'vink-admin-session');
    await adminState(first, 'ineligible');
    await oldRead.releaseAnswer();
    await first.eval('new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
    check(await first.eval("!document.querySelector('#automation-mode, #admin-rail')"),
      'a late automation read cannot restore Staff data after the seat is lost');
  } finally {
    cli('add');
    await oldRead.close();
  }
  await signal(second, 'vink-admin-session');
  await adminState(first, 'active');
  check(shortenStaffSessions(account.email) >= 1, 'scratch Identity set a near-term Staff deadline');
  const beforeExpiry = await adminReads(first);
  await signal(second, 'vink-admin-session');
  await first.waitFor('Number(' + ADMIN + '.dataset.reads) > ' + beforeExpiry + ' && ' + ADMIN + '.dataset.state === "active"',
    'the Admin read the shortened Staff deadline');
  await adminState(first, 'expired');
  check(await first.eval("!document.querySelector('#automation-mode, #admin-rail')"),
    'expired Staff session clears automation and the shell');
  check(await first.eval("document.querySelector('#staff-expired-title')?.textContent.trim() === 'Phiên quản trị đã hết' && !document.querySelector('#staff-expired-unsent')"),
    '#1353 AC-07: an ended session with nothing typed says only that it ended');
  await first.click('#staff-sign-in-again');
  await adminSignIn(first, 'staff-sign-in', account, ctx);
  await adminState(first, 'active');
  check(await first.eval("location.pathname === '/moderation'"), 'expired session keeps the deep link through MFA');
  return first;
}

export async function publicationAuthor(page, { args, check, openPage }) {
  if (!args.outbox) throw new Error('phase publication-author needs --outbox');
  if (!process.env.VINK_E2E_APP_BIN) throw new Error('phase publication-author needs VINK_E2E_APP_BIN (the operator CLI that seats the admin)');
  const base = args.base;
  const ctx = { args, base, seen: new Set() };
  const stamp = Date.now().toString(36);
  const author = page;
  console.log('Publication author (PUB-AUTHOR-WEB-01): three real people, real Identity:');

  // ---- three real people, each with its own session --------------------------------------------
  // The author; an admin who only does setup (pauses the evaluator, grants work moderation); and
  // a moderator who holds that grant and gives every verdict through the API. An admin's own
  // verdict would be final and not appealable (MOD-10), so the moderator is not the admin.
  const contexts = [];
  for (let i = 0; i < 2; i++) contexts.push((await page.cdp.send('Target.createBrowserContext', { disposeOnDetach: false })).browserContextId);
  const admin = await openPage(contexts[0]);
  const mod = await openPage(contexts[1]);
  await productLedger(author, base, 'anonymous', 'Guest', check);
  await retiredRoutes(author, base, 'guest', check);
  check((await call(author, '/api/v1/moderation/works/queue')).status === 401, 'guest cannot read the staff queue');
  const principalA = await enter(author, ctx, `tac-gia-${stamp}@vi-du.vn`, 'Tác giả [Mẫu]');
  const { principal: principalAdmin, staff: adminAccount } =
    await enterAdmin(admin, ctx, `quan-tri-${stamp}@vi-du.vn`, 'Quản trị [Mẫu]');
  const principalM = await enter(mod, ctx, `nguoi-duyet-${stamp}@vi-du.vn`, 'Người duyệt [Mẫu]');
  check(new Set([principalA, principalAdmin, principalM]).size === 3, 'the author, the admin and the moderator are three real principals with separate sessions');
  await productLedger(admin, base, 'active', 'Member', check);
  // Setup through the operator CLI (the admin seat has no web way to be granted).
  execFileSync(process.env.VINK_E2E_APP_BIN, ['admin', 'add', principalAdmin, 'verify web PUB-AUTHOR-WEB-01'], { env: process.env, stdio: 'pipe' });
  await retiredRoutes(admin, base, 'admin', check);
  await retiredRoutes(author, base, 'author', check);
  check((await call(author, '/api/v1/moderation/works/queue')).status === 403, 'an ordinary author cannot read the staff queue');
  check((await call(admin, '/api/v1/moderation/automation')).status === 404, 'the old automation route is retired');
  check((await call(admin, '/api/v1/moderation/works/queue')).status === 403, 'the Product session cannot use the admin seat');
  const staff = await qualifyStaffBrowser(admin, () => openPage(contexts[0]), ctx, adminAccount, principalAdmin, check);
  await adminMembers(staff, {
    base,
    openTab: () => openPage(contexts[0]),
    ctx,
    account: adminAccount,
    principalAdmin,
    principalA,
    authorPage: author,
    Wire,
    call,
    check,
  });
  const mode = await call(staff, '/api/v1/staff/moderation/automation');
  check(mode.status === 200, 'the authenticated admin can read automation');
  if (mode.body.mode !== 'paused') {
    const paused = await post(staff, '/api/v1/staff/moderation/automation/mode', {
      expected_version: mode.body.version, mode: 'paused', reason: 'verify web PUB-AUTHOR-WEB-01',
    });
    check(paused.status === 200 && paused.body.mode === 'paused', 'the admin pauses automation via the authorized API');
  }

  await literaryFirstUse(author, { base, call, check });
  const fixtures = await seedLiteraryDrafts(author, call);
  const pending = await submissionStructure(author, base, check);
  await productLedger(await openPage(), base, 'active', 'Author', check);

  // ---- AC-01: write, tag, submit, approve, read ------------------------------------------------
  console.log('  author writes, tags and submits from Bàn viết:');
  await author.viewport(1440,900);
  const outline = `## Bến cũ\n\n${LINE_1A}\n\n## Mưa đêm`;
  const work = await newDraft(author, base, TITLE_1, outline, async (page) => {
    await openPanel(page);
    await page.waitFor("document.querySelector('#work-tags-form-select')?.options.length > 2", 'local forms before typing');
    await page.eval(`(() => {
      const select = document.querySelector('#work-tags-form-select');
      select.value = [...select.options].find(o => o.value && o.textContent !== 'Tản văn').value;
      select.dispatchEvent(new Event('change', {bubbles:true}));
    })()`);
    await page.waitFor("document.querySelector('.vk-local-tags')", 'local draft classification');
  });
  await author.waitFor("document.querySelector('#work-info[data-tag-status=saved]')", 'initial form saved');
  const firstForm = await author.eval("document.querySelector('#work-tags-form-select').value");
  await author.goto(`${base}/desk/${work}/read`);
  await author.waitFor(`${HYDRATED} && document.querySelector('#draft-read-content h2') &&
    document.querySelector('.vk-read-rail a')?.checkVisibility()`, 'private preview before submission');
  check(await author.eval(`[...document.querySelectorAll('.vk-read-rail a')].map(a => a.innerText).join('|') === 'Đầu bài|Bến cũ|Mưa đêm'`),
    'the private preview lists both chapters from this draft');
  await author.click('#draft-read-actions-trigger');
  await author.waitFor("document.querySelector('#draft-read-actions [data-key=edit]')?.checkVisibility()", 'edit from the draft menu');
  await author.click('#draft-read-actions [data-key=edit]');
  await author.waitFor(`${EDITOR_READY} && document.querySelector('#work-tags-form-select')?.value === ${JSON.stringify(firstForm)}`,
    'the same form reopens after reading the draft');
  check(firstForm && await author.body() === `# ${TITLE_1}\n\n${outline}`, 'reopening preserves every line before submission');
  await reauthenticate(staff, adminAccount, ctx, check);
  execFileSync(process.env.VINK_E2E_APP_BIN,
    ['moderator', 'appoint', principalM, 'never', 'Publication author fixture'],
    { env: process.env, stdio: 'pipe' });
  const staffEntry = await openPage(contexts[1]);
  await staffEntry.goto(process.env.VINK_STAFF_ORIGIN + '/moderation');
  await adminState(staffEntry, 'anonymous');
  check(await staffEntry.eval("location.pathname === '/moderation' && !!document.querySelector('#staff-sign-in-email') && !document.querySelector('#admin-rail')"),
    'a Moderator signed in on Product sees sign-in at the Staff deep link');
  const gatedSession = await call(staffEntry, '/api/v1/staff/auth/session');
  check(gatedSession.status === 200 && gatedSession.body.state === 'anonymous' &&
    (await call(staffEntry, '/api/v1/staff/moderation/automation')).status === 401,
    'the Moderator Product session opens neither Staff session nor Staff data');

  const textBefore = await author.draft(work);
  const tagsBefore = (await call(author, `/api/v1/drafts/${work}/tags`)).body;
  check(tagsBefore.form && tagsBefore.form.label !== FORM_TAG, 'initial selection saved before its replacement');
  const wire = new Wire(author);
  const writes = () => ({
    text: wire.count('PUT', `/drafts/${work}`),
    tags: wire.count('PUT', `/drafts/${work}/tags`),
    snapshot: wire.count('POST', '/snapshots'),
    submit: wire.count('POST', '/publication/request-public'),
  });
  await holdEditorDebounce(author);
  await pickFormTag(author);
  await author.waitFor(`document.querySelector('${PUBLICATION}')?.dataset.phase === 'ready'`, 'the region has read the state');
  check(await author.eval("document.querySelector('#audience-visibility-public').checked && !document.querySelector('#publication-status') && document.querySelector('#publication-note').innerText === 'Người khác đọc được sau khi bài được duyệt.'"),
    'a new draft starts on Công khai and says when others can read it');
  const before = await stateOf(author, work);
  check(before.audience === 'private' && before.revisions.length === 0 && !before.pointer, 'the server shows a private draft with no revision before the submission');
  // Both edits remain pending until the explicit press. The real shared 3 s
  // timer runs in submissionStructure and editorAutosave.
  await author.typeInBody(`\n\n${LINE_1B}`);
  const original = await author.body();
  const row = '#outline-jump-' + original.indexOf('## Bến cũ');
  await openPanel(author, 'outline');
  await author.waitFor(`document.querySelector('${row}')`, 'unsaved public candidate outline');
  await author.eval(`document.querySelector('${row}').focus()`);
  await author.key('ArrowDown', 1);
  check(await author.body() === `# ${TITLE_1}\n\n## Mưa đêm\n\n${LINE_1B}\n\n## Bến cũ\n\n${LINE_1A}`,
    'chapter moves with Vietnamese text before submission');
  await author.eval("document.querySelector('.cm-content').cmTile.root.view.focus()");
  await author.key('z', author.mod);
  check(await author.body() === original, 'one Undo restores the exact manuscript before submission');
  await choose(author, 'public');
  await author.waitFor(`${PRESSES('submit')} && document.querySelector('#save').innerText === 'Lưu và gửi duyệt'`, 'unsaved text and tags: the action says it saves first');
  check(await author.status() === 'unsaved' && await oneButton(author), 'one button for the unsaved revision');
  await choose(author, 'private');
  await author.waitFor(`${PRESSES('draft')} && document.querySelector('#save').innerText === 'Lưu' && document.querySelector('#publication-note').innerText === 'Chỉ mình bạn đọc được.'`, 'a private draft is only saved');
  await choose(author, 'public');
  await author.waitFor(PRESSES('submit'), 'back to sending');
  const readsBeforePress = wire.count('GET', '/publication/state');
  const early = writes();
  check(Object.values(early).every(count => count === 0), `#1435 AC-02 choosing an audience sends nothing ${JSON.stringify(early)}`);
  await press(author);
  await author.eval('window.__restoreEditorClock?.()');
  const landed = await returnedToDesk(author, work, 'the first submission');
  check(!landed.review && !landed.editor && landed.status.includes('chờ duyệt'), '#1153 AC-01 the acknowledged submission lands on Bàn viết with the pending status, without opening Kiểm duyệt');
  await sleep(500);
  check(await author.eval("location.pathname === '/desk'") && wire.count('GET', '/publication/state') === readsBeforePress, '#1153 AC-01 it returns once and does not wait for the review or reread the state');
  await author.eval('history.back()');
  await author.waitFor(`location.pathname === '/desk/${work}' && ${EDITOR_READY} && document.querySelector('${PUBLICATION}')?.dataset.phase === 'ready'`, '#1153 Back reopens the editor');
  check(wire.count('POST', '/publication/request-public') === 1 && wire.count('POST', '/snapshots') === 1, '#1153 AC-01 Back does not send the work again');
  await openPanel(author);
  await author.waitFor("document.querySelector('#save[aria-disabled=true] [data-action=waiting]')", 'nothing to send while the same words wait');
  check(await primary(author) === 'Đang chờ duyệt' && await oneButton(author), '#1435 AC-01 the waiting work says so on its one button');
  const submitted = await stateOf(author, work);
  const draft = await author.draft(work);
  const tagsNow = (await call(author, `/api/v1/drafts/${work}/tags`)).body;
  const total = writes();
  check(Object.values(total).every(count => count === 1),
    `one press: one text save, one tag save, one snapshot, one request-public ${JSON.stringify(total)}`);
  check(draft.version === textBefore.version + 1 && tagsNow.version === tagsBefore.version + 1,
    `one version step each: text ${textBefore.version} → ${draft.version}, tags ${tagsBefore.version} → ${tagsNow.version}`);
  for (const suffix of [`/drafts/${work}`, `/drafts/${work}/tags`, '/snapshots', '/publication/request-public']) {
    check(wire.requests.some((request) => request.path.endsWith(suffix) && request.contentType === 'application/protobuf'),
      `browser sends Protobuf for ${suffix}`);
  }
  check(submitted.revisions.length === 1 && submitted.revisions[0].title === TITLE_1 && submitted.revisions[0].moderation === 'pending' && submitted.intent?.revision_id === submitted.revisions[0].revision_id && !submitted.pointer, 'the server holds exactly one revision with the typed title, pending, and it is the intent; nothing is public yet');
  check(draft.title === TITLE_1 && storedText(draft) === '# ' + TITLE_1 + '\n\n' + BODY_1 && Boolean(submitted.revisions[0].metadata_snapshot_id) && tagsNow.form, 'the revision froze the saved text and is bound to the saved tags');
  const r1 = submitted.revisions[0].revision_id;
  check(!(await panelText(author)).includes('Đang công khai'), 'while pending the region does not say the work is public');
  await wire.close();
  await refreshInvariant(author, check);
  await matrix(author, 'pending', check);

  console.log('  the moderator approves it from the human queue:');
  const firstCase = await openCase(mod, work, r1);
  check(firstCase.title === TITLE_1 && firstCase.document.source.includes(LINE_1A), 'the reviewer reads the exact submitted title and lines');
  await conclude(mod, firstCase, 'approved', 'Phù hợp chính sách (verify web)');

  console.log('  the author reads the result; Explore and the reader show that revision:');
  check((await publicRead(base, work)).status === 200, 'the work is public after the approval');
  await refreshOnReturn(author);
  await author.waitFor(`document.querySelector('#publication-status')?.innerText === 'Đang công khai'`, 'the region reads the approval from the server');
  const approved = await stateOf(author, work);
  check(approved.pointer?.revision_id === r1 && approved.revisions[0].moderation === 'approved', 'the server pointer is the captured revision and it is approved');
  const publication = await publicRead(base, work);
  check(publication.body.title === TITLE_1 && JSON.stringify(paragraphs(publication.body.document).map((b) => b.lines)) === JSON.stringify([['# ' + TITLE_1], ['## Bến cũ'], [LINE_1A], ['## Mưa đêm'], [LINE_1B]]) && publication.body.revision_id === r1, 'the public read is the captured revision, text for text');
  check(publication.body.tags.some((t) => t.label === FORM_TAG), `the public metadata carries the chosen tag (${FORM_TAG})`);
  const list = await (await fetch(`${base}/api/v1/works`)).json();
  const card = list.works.find((w) => w.work_id === work);
  check(card && card.title === TITLE_1 && card.tags.some((t) => t.label === FORM_TAG), 'Explore lists the card with the same title and tag');
  const publishedPage = await fetch(`${base}/tac-pham/${work}`);
  const html = await publishedPage.text();
  check(html.includes(TITLE_1) && html.includes(LINE_1A) && html.includes(FORM_TAG), 'the reader page renders that revision and its tag');
  check(await author.eval(`document.querySelector('#editor-review-status')?.textContent.includes('kiểm duyệt')`), 'the link to Desk review stays in the region');

  await reviewImages(author, base, check, staff, {
    openPage, Wire, otherRoute: new URL(publishedPage.url).pathname, otherRevision: r1,
  });
  await replacedPictures(author, mod, base, check, { post, stateOf, openCase, conclude });
  await literaryPopulated(author, { base, call, check, fixtures, published: work, pending, principal: principalA });
  await author.goto(`${base}/desk/${work}`);
  await author.waitFor(EDITOR_READY, 'the approved work reopens after the literary review');
  check(await author.body() === '# ' + TITLE_1 + '\n\n' + BODY_1, 'reopening restores the exact Vietnamese combining marks and blank line');
  check(await author.eval(`document.querySelector('#editor-heading')?.textContent === 'Chỉnh sửa bài viết'
    && document.title === 'Chỉnh sửa bài viết — Bàn viết — Vink'`),
    '#894 reopening a public work shows the functional editor heading');
  await waitPhase(author, 'ready');
  await openPanel(author);
  await rest({ author, mod, work, r1, base, ctx, check, openPage });
}

const countRevisions = async (page, work) => (await stateOf(page, work)).revisions.length;

/** The region's first read waits for the tab's session check. Before, a read made while the check
 * was out showed `ready`, then the first confirmation (a new scope) reset it to reading: a press in
 * that window found no primary action (flaky `publication` lane on develop 92b2eb3). */
async function readsAfterSession({ author, base, editorPath, check }) {
  console.log('  the region reads only once the session is known:');
  const wire = new Wire(author);
  wire.hold = { method: 'GET', suffix: '/api/v1/auth/session' };
  await wire.enable(['*/api/v1/auth/session*', '*/api/v1/works/*', '*/api/v1/drafts/*']);
  try {
    await author.send('Page.bringToFront');
    await author.goto(`${base}${editorPath}`);
    await wire.heldRequest();
    await author.waitFor(`${HYDRATED} && document.querySelector('${PUBLICATION}')`, 'the region while the session check is held');
    await sleep(600);
    check(await author.eval(`document.querySelector('${PUBLICATION}').dataset.phase === 'reading' && !${PRESSES('submit')}`) && wire.count('GET', '/publication/state') === 0, 'while the session check is out the region reads nothing and offers nothing to send');
    await wire.release();
    await waitPhase(author, 'ready', 'the region after the session is confirmed');
    await author.send('Page.bringToFront');
    await author.eval("dispatchEvent(new Event('focus')); dispatchEvent(new Event('online'))");
    await sleep(250);
    console.log('#1120 publication startup + wake', wire.count('GET', '/publication/state'));
    await sleep(300);
    check(await author.eval(`document.querySelector('${PUBLICATION}').dataset.phase === 'ready' && document.querySelector('#save [data-action]').dataset.action !== 'draft'`) && wire.count('GET', '/publication/state') === 1, 'once the session is known: one read, ready stays ready and the button follows it');
  } finally {
    await wire.close();
  }
}

// #1256: a confirmed draft and the revision readers see have separate lifetimes.
async function sendRevision({ author, work, base, r1, check, openPage }, reopen) {
  const position = () => author.eval(`(() => {
    const button = document.querySelector('#editor-toolbar #save');
    if (!button?.checkVisibility() || button.innerText !== 'Lưu và gửi duyệt') return null;
    const { x, y } = button.getBoundingClientRect();
    return [x + scrollX, y + scrollY];
  })()`);
  await author.viewport(360, 844);
  await reopen(author);
  await author.waitStatus('saved');
  await author.eval('document.fonts.ready');
  const before = await author.draft(work);
  const wire = new Wire(author);
  const suffix = `/drafts/${work}`;
  wire.holdResponse = { method: 'PUT', suffix };
  await wire.enable();
  try {
    await author.typeInBody(' [thử hoàn tác]');
    await author.key('z', author.mod);
    check(await author.body() === storedText(before), '#1256 undo restores the manuscript before the revision');
    await replaceHeading(author, TITLE_2);
    await author.typeInBody('\n\n' + LINE_2.slice(0, -1));
    await author.send('Input.imeSetComposition', { text: 'ư', selectionStart: 1, selectionEnd: 1 });
    await sleep(1800);
    const composing = await position();
    check(wire.count('PUT', suffix) === 0 && (await author.draft(work)).version === before.version,
      '#1256 composition holds the draft version');
    await author.send('Input.insertText', { text: '.' });
    await author.waitStatus('unsaved');
    const waiting = await position();
    check(await author.eval(`Boolean(${PRESSES('submit')})`), 'the button saves and sends during debounce');
    await wire.heldAnswer();
    const saving = await position();
    const saved = await author.draft(work);
    check(await author.status() === 'saving' && await author.eval("document.querySelector('#save')?.innerText === 'Lưu và gửi duyệt' && !document.querySelector('#save').ariaBusy") &&
      saved.version === before.version + 1 && storedText(saved) === '# ' + TITLE_2 + '\n\n' + BODY_1 + '\n\n' + LINE_2,
      `#1256 silent autosave committed v${before.version} → v${saved.version} before ACK`);
    const caret = () => author.eval("document.querySelector('.cm-content').cmTile.root.view.state.selection.main.head");
    const head = await caret();
    await wire.releaseAnswer();
    await author.waitStatus('saved');
    const confirmed = await position();
    check(head === saved.document.source.length && await caret() === head, '#1256 ACK leaves the caret at the end of the committed text');
    check(await author.eval("document.activeElement.matches('.cm-content') && !document.querySelector('#editor-panel-content[open]')") &&
      (await publicRead(base, work)).body.revision_id === r1, '#1256 ACK preserves typing focus, folded panel and public r1');
    // r2 is private. The public route must never project its outline, including on hydration.
    const route = `${base}/tac-pham/${work}`;
    const publicPage = await fetch(route);
    check(publicPage.ok && new URL(publicPage.url).pathname.startsWith(`/w/${work}/`),
      'legacy Reader path resolves to the canonical public work');
    const html = await publicPage.text();
    check(html.includes('vk-read-rail') && html.includes('Bến cũ') && html.includes('Mưa đêm') &&
      !html.includes(PRIVATE_SECTION) && !html.includes(TITLE_2), 'SSR contains only public chapters');
    const reader = await openPage();
    await reader.viewport(1440, 960);
    await reader.goto(route, publicPage.url);
    await reader.waitFor(`${HYDRATED} && document.querySelector('.vk-read-rail a')?.checkVisibility()`, 'public outline hydrated');
    check(await reader.eval(`[...document.querySelectorAll('.vk-read-rail a')].map(a => a.innerText).join('|') === 'Đầu bài|Bến cũ|Mưa đêm' &&
      !document.documentElement.innerHTML.includes(${JSON.stringify(PRIVATE_SECTION)}) &&
      !document.documentElement.innerHTML.includes(${JSON.stringify(TITLE_2)})`),
      'public document and TOC after hydration exclude private text');
    check(await reader.eval(`document.querySelector('#reader-paper').dataset.revision === '${r1}'`),
      'the visible reading buffer still has the approved revision id');
    check(await reader.eval(`document.querySelector('#reader-paper').getBoundingClientRect().width ===
      42 * parseFloat(getComputedStyle(document.documentElement).fontSize)`),
      'the public contents also leave the full 42rem for the text');
    await reader.capture('public-r1-private-r2-outline');
    await reader.click('.vk-read-rail a[href="#muc-3"]');
    await reader.waitFor("location.hash === '#muc-3' && document.activeElement.id === 'muc-3' && document.activeElement.innerText === 'Mưa đêm'",
      'the public chapter link focuses the correct approved heading');
    await author.send('Page.bringToFront');
    await author.eval('document.activeElement.blur(); scrollTo(0, 0)');
    for (const [width, theme, scale] of [[360, 'dark', 100], [390, 'light', 100], [360, 'light', 200], [1280, 'dark', 100], [1280, 'light', 200]]) {
      await author.viewport(width, width < 700 ? 844 : 960);
      await author.eval(`document.documentElement.dataset.theme = '${theme}'; document.documentElement.style.fontSize = '${scale}%'`);
      await author.waitFor(`document.querySelector('.vk-editor').dataset.viewport === '${width < 700 ? 'mobile' : 'desktop'}'`, 'responsive editor');
      if (await author.eval("document.querySelector('#editor-panel-content').open")) await author.click('#work-options-toggle');
      await author.eval('document.activeElement.blur(); scrollTo(0, 0)');
      await author.waitFor("!document.querySelector('#editor-toolbar').getAnimations({subtree:true}).some(a => a.playState === 'running')", 'toolbar theme settled');
      await author.capture(`revision-saved-${width}-${theme}-${scale}`);
      check(await author.eval('document.documentElement.scrollWidth <= innerWidth && document.querySelector("#editor-toolbar").scrollWidth <= innerWidth'),
        `#1256 toolbar fits ${width} ${theme} ${scale}%`);
    }
    check(confirmed && [composing, waiting, saving].every(p => p && p.every((x, i) => Math.abs(x - confirmed[i]) <= 1)),
      '#1256 the button stays in place through composition, debounce, PUT and ACK ' + JSON.stringify([composing, waiting, saving, confirmed]));
    await openPanel(author); // Restore the docked preference after the collapsed desktop captures.
    await author.viewport(390, 844);
    await reopen(author);
    await author.waitStatus('saved');
    await author.waitFor(PRESSES('submit'), 'the saved revision is still to be sent after a reload');
    check(await position() && await author.body() === storedText(saved), '#1256 exact revision and its action survive reload');
    const { ax } = await collectElementAccessibility(author, '#save');
    check(!ax.ignored && ax.role === 'button' && ax.name === 'Lưu và gửi duyệt', '#1256 the accessible name says what a press does');
    await choose(author, 'private');
    await author.waitFor(`${PRESSES('withdraw')} && document.querySelector('#save').innerText === 'Lưu và chuyển riêng tư' &&
      document.querySelector('#publication-note').innerText === 'Khi lưu, người khác sẽ không đọc được bài nữa.'`, 'private says what readers lose');
    check((await stateOf(author, work)).pointer?.revision_id === r1, '#1256 the local choice leaves the public pointer');
    await choose(author, 'public');
    await author.waitFor(`${PRESSES('submit')} && document.querySelector('#publication-note').innerText === 'Người đọc vẫn thấy bản đang đăng cho đến khi bản sửa được duyệt.'`, 'readers keep the approved revision');
    await openPanel(author, 'outline');
    await author.key('Escape');
    await author.waitFor("!document.querySelector('#editor-panel-content').open", 'outline folded');
    check(wire.count('POST', '/snapshots') === 0 && wire.count('POST', '/publication/request-public') === 0 && wire.count('POST', '/publication/set-private') === 0,
      '#1256 choosing, opening and closing never send');
    await author.eval('scrollTo(0, 0)');
    await author.capture('revision-confirm-mobile');
    const [x, y] = await position();
    // Two quick taps on the one button send once.
    await author.send('Emulation.setTouchEmulationEnabled', { enabled: true });
    for (let tap = 0; tap < 2; tap++) {
      await author.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: x + 20, y: y + 20 }] });
      await author.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
    }
    await author.send('Emulation.setTouchEmulationEnabled', { enabled: false });
    const result = await returnedToDesk(author, work, 'Gửi bản mới');
    check(wire.count('PUT', suffix) === 1 && wire.count('POST', '/snapshots') === 1 &&
      wire.count('POST', '/publication/request-public') === 1, '#1256 repeated taps send the acknowledged revision once');
    return result;
  } finally {
    await wire.close();
    await author.send('Emulation.clearDeviceMetricsOverride');
  }
}

async function rest(env) {
  const { author, mod, work, r1, base, check, openPage } = env;
  const editorPath = `/desk/${work}`;
  const reopen = async (page) => {
    // Leaving a page that still holds unsaved text raises the browser's own unload prompt;
    // this scenario leaves on purpose (the text it wrote is already checked), so accept only that.
    const accept = (message) => {
      if (message.sessionId === page.sessionId && message.method === 'Page.javascriptDialogOpening' && message.params.type === 'beforeunload') {
        page.send('Page.handleJavaScriptDialog', { accept: true }).catch(() => {});
      }
    };
    page.cdp.listeners.push(accept);
    await page.goto(`${base}${editorPath}`);
    page.cdp.listeners = page.cdp.listeners.filter((item) => item !== accept);
    await page.waitFor(`${EDITOR_READY} && ${HYDRATED} && document.querySelector('${PUBLICATION}')?.dataset.phase === 'ready'`, 'the editor and the region read again');
  };

  // ---- AC-03: r1 public, r2 pending then rejected ----------------------------------------------
  console.log('  r1 stays public while r2 waits and is rejected:');
  const sentNew = await sendRevision(env, reopen);
  check(!sentNew.review && !sentNew.editor && sentNew.published &&
    sentNew.note.startsWith('Bản sửa đang chờ duyệt'), '#1153 AC-01 Gửi bản mới returns to Bàn viết: public stays, the new version waits');
  await author.eval('history.back()');
  await author.waitFor(`location.pathname === '/desk/${work}' && ${EDITOR_READY} && document.querySelector('${PUBLICATION}')?.dataset.phase === 'ready'`, 'Back reopens the editor of r2');
  const two = await stateOf(author, work);
  const r2 = two.intent.revision_id;
  check(two.revisions.length === 2 && r2 !== r1 && two.pointer.revision_id === r1 && two.revisions.find((r) => r.revision_id === r2).moderation === 'pending', 'the server holds r1 as the public pointer and r2 as the pending intent');
  const said = await panelText(author);
  check(said.includes('Đang công khai · Bản mới: Đang chờ kiểm duyệt'), 'the region distinguishes the public pointer from the pending revision');
  check((await publicRead(base, work)).body.revision_id === r1 && (await publicRead(base, work)).body.title === TITLE_1, 'readers still get r1, text for text');
  await matrix(author, 'public-r1-pending-r2', check);
  const secondCase = await openCase(mod, work, r2);
  check(secondCase.document.source === '# ' + TITLE_2 + '\n\n' + BODY_1 + '\n\n' + LINE_2 &&
    Boolean(two.revisions.find(r => r.revision_id === r2).metadata_snapshot_id), '#1256 moderator receives the confirmed text and a tag snapshot');
  await conclude(mod, secondCase, 'rejected', 'Nội dung cần chỉnh theo chính sách (verify web)');
  await refreshOnReturn(author);
  await author.waitFor(`document.querySelector('#publication-status')?.innerText.includes('Đang công khai · Bản mới: Bị từ chối (Nội dung cần chỉnh theo chính sách')`, 'the rejection and its reason from the server');
  const rejected = await stateOf(author, work);
  check(rejected.revisions.find((revision) => revision.revision_id === r2)?.moderation === 'rejected' &&
    rejected.pointer?.revision_id === r1 && (await publicRead(base, work)).body.revision_id === r1,
    'r2 is rejected while r1 remains the public revision');
  const deskReview = `/desk?review=${work}`;
  check(await author.eval(`document.querySelector('#editor-review-status')?.getAttribute('href') === '${deskReview}'`), 'the Editor links to the selected work in Desk');
  await author.click('#editor-review-status');
  await author.waitFor(`location.pathname + location.search === '${deskReview}' && document.querySelector('#desk-review').open && document.querySelector('[id^="start-appeal-"]') && !document.querySelector('[id^="appeal-reason-"]')`, 'the Desk dialog offers the appeal without an open reason field');
  const reviewText = await author.eval(`document.querySelector('#desk-review-content').innerText`);
  check(reviewText.includes('Bản khác đang công khai') && reviewText.includes('Từ chối') && reviewText.includes('Nội dung cần chỉnh theo chính sách'), 'Desk distinguishes public r1 from rejected r2 and shows its reason');
  check(await author.eval("document.querySelector('#desk-review-history')?.checkVisibility() === false"), 'history starts collapsed');
  await author.click('#review-more-toggle');
  check(await author.eval(`document.querySelector('#review-more-toggle').getAttribute('aria-expanded') === 'true' && document.querySelector('#desk-review-history').checkVisibility() && document.querySelector('#desk-review-history a[href$="/revisions/${r1}"]')?.innerText.includes('Đã duyệt') && document.querySelector('#review-more #review-public-page')?.getAttribute('href') === '/w/${work}'`), 'Xem thêm links the approved r1 and its public page');
  check(await author.eval("!document.querySelector('#desk-review-retry,#desk-review-reload')"), 'healthy review has no permanent reload');
  await author.capture('desk-review-eligible');
  await author.viewport(390, 844);
  await author.capture('desk-review-eligible-mobile');
  await author.send('Emulation.clearDeviceMetricsOverride');
  const appealWire = new Wire(author);
  await appealWire.enable();
  try {
    // Lose the committed POST answer and fail the first reconciliation GET before it reaches App.
    appealWire.drop = { method: 'POST', suffix: '/appeals' };
    appealWire.failBefore = { method: 'GET', suffix: '/publication/review' };
    await author.click('[id^="start-appeal-"]');
    await author.waitFor(`document.querySelector('#review-appeal [id^="appeal-reason-"]') && !document.querySelector('#desk-review-history').checkVisibility() && !document.querySelector('#review-more-toggle').checkVisibility()`, 'Xem xét lại replaces the result and its history with the reason step');
    await author.click('[id^="file-appeal-"]');
    await author.waitFor("document.querySelector('#desk-review-retry')", 'a failed read offers contextual retry');
    await author.capture('desk-review-read-error');
    await author.click('#desk-review-retry');
    await author.waitFor("document.querySelector('#desk-review-content')?.textContent.includes('Đang xem xét lại')", 'a fresh read recovers the committed appeal');
    check(appealWire.dropped === 1 && appealWire.count('POST', '/appeals') === 1 && appealWire.count('GET', '/publication/review') === 2,
      'one explicit appeal POST followed by automatic and manual GET only');
  } finally {
    await appealWire.close();
  }
  await author.waitFor(`document.querySelector('#desk-review-content')?.textContent.includes('Đang xem xét lại') && !document.querySelector('[id^="file-appeal-"],[id^="start-appeal-"],[id^="appeal-reason-"]')`, 'the receipt shows the appeal and removes the duplicate action');
  await author.click('#desk-review-close');
  await author.waitFor(`location.pathname === '/desk' && ['', '?tab=drafts'].includes(location.search) && !document.querySelector('#desk-review').open`, 'closing the Editor entry leaves the Desk list');
  const wire = new Wire(author);
  try {
    const trigger = `#desk-review-note-${work}`;
    await author.goto(`${base}/desk`);
    await author.waitFor(`document.querySelector('${trigger}')`, 'the work has its own review trigger');
    const countDetails = () => wire.count('GET', '/publication/review') +
      wire.count('GET', '/publication/state') +
      wire.count('GET', '/appeals');
    check(countDetails() === 0, 'opening the list issues no per-card review reads');
    await author.click(trigger);
    await author.waitFor(`location.search === '?review=${work}' && document.querySelector('#desk-review').open && document.querySelector('#desk-review-content')?.textContent.includes('Đang xem xét lại')`, 'opening the card keeps Desk and reads its recorded appeal');
    check(countDetails() === 1 && wire.count('GET', `/works/${work}/publication/review`) === 1, 'the card reads one consistent detail snapshot for the selected work');
    await author.key('Escape');
    await author.waitFor(`location.search === '' && !document.querySelector('#desk-review').open && document.activeElement?.matches('${trigger}')`, 'Escape restores the work card trigger');
    await author.eval(`history.forward()`);
    await author.waitFor(`location.search === '?review=${work}' && document.querySelector('#desk-review').open`, 'Forward reopens the same detail');
    check(await author.eval(`(() => {
      const back = history.back;
      let traversals = 0;
      history.back = () => {
        traversals++;
        back.call(history);
      };
      const close = document.querySelector('#desk-review-close');
      try {
        close.click();
        close.click();
        return traversals === 1;
      } finally {
        history.back = back;
      }
    })()`), 'repeated dismissal requests one history step');
    await author.waitFor(`location.search === '' && !document.querySelector('#desk-review').open`, 'the one history step closes the detail in Desk');
  } finally {
    await wire.close();
  }
  await readsAfterSession({ author, base, editorPath, check });
  await reopen(author);
  await exactVersion({ ...env, reopen, editorPath });
  await retries({ ...env, reopen, editorPath });
  await twoTabs({ ...env, reopen, editorPath });
  await withdrawal({ ...env, reopen, editorPath });
  await sessions({ ...env, reopen, editorPath });
}

/** Where focus is, as the page names it. `<body>` means focus was lost with a removed control. */
const focusAt = (page) => page.eval(`document.activeElement ? (document.activeElement.id || document.activeElement.tagName) : 'none'`);
const focusKept = async (page) => {
  const at = await focusAt(page);
  return { at, kept: at !== 'BODY' && at !== 'none' && (await page.eval(`Boolean(document.activeElement?.closest('${PUBLICATION}'))`)) };
};
const intentOf = async (page, work) => (await stateOf(page, work)).intent?.revision_id;
const caseOf = async (mod, work, revision) =>
  (await call(mod, '/api/v1/moderation/works/queue')).body.find((c) => c.work_id === work && c.revision_id === revision);
/** How many review cases the moderator's queue holds for exactly this revision (an independent
 * oracle for "one ticket": the server opens one case per accepted request while paused). */
const casesFor = async (mod, work, revision) =>
  (await call(mod, '/api/v1/moderation/works/queue')).body.filter((c) => c.work_id === work && c.revision_id === revision).length;

async function exactVersion({ author, mod, work, base, check, openPage, reopen }) {
  console.log('  exact version: typing during the save, a conflict at capture, an immutable snapshot:');
  const before = await countRevisions(author, work);
  await author.typeInBody(' [x]');
  await author.waitStatus('unsaved');
  let wire = new Wire(author);
  wire.hold = { method: 'PUT', suffix: `/drafts/${work}` };
  await wire.enable();
  await wire.heldRequest(); // Wait for the real autosave before asking for a snapshot.
  await press(author);
  await waitPhase(author, 'saving');
  check(wire.count('PUT', `/drafts/${work}`) === 1 && wire.count('POST', '/snapshots') === 0,
    '#1256 a press waits for the existing save without starting another');
  check(await primary(author) === 'Đang gửi duyệt…' && await author.eval(`(() => {
    const live = document.querySelector('#publication-live');
    return live.textContent === 'Đang gửi duyệt…' && live.getBoundingClientRect().width <= 1 &&
      !document.querySelector('#publication-blocked') && document.querySelector('[data-testid=save-status]').textContent === '';
  })()`), 'the pressed button is the only visible progress');
  await author.typeInBody(' [y]');
  await wire.release();
  await waitPhase(author, 'failed', 'the submission stops');
  // The region stops as soon as [y] lands, before the released PUT is answered: read the server
  // only after the editor has applied that answer, or the read races the commit.
  await author.waitStatus('unsaved', 'the pressed save is acknowledged');
  const stored = storedText(await author.draft(work));
  check(wire.count('POST', '/snapshots') === 0 && (await countRevisions(author, work)) === before, 'text typed while the save was in flight: no snapshot was taken, nothing was sent');
  check(stored.endsWith('[x]') && !stored.includes('[y]') && (await author.body()).endsWith('[y]') && (await author.status()) === 'unsaved', 'the server holds only what was pressed on; the newer text stays in the editor, still unsaved');
  check((await panelText(author)).includes('Bạn đã gõ thêm khi đang lưu') && (await panelText(author)).includes('Chưa gửi bản nào'), 'the region says so and that nothing was sent');
  await author.click('#publication-dismiss');
  await author.waitFor(`document.activeElement?.id === 'audience-visibility-public'`, 'focus returns to the region');
  check(await author.eval(`Boolean(${PRESSES('submit')})`), 'dismissing the notice keeps the focus in the region and the work can be sent again');
  await wire.close();

  // IME (simulated composition through CDP; not a real OS input method): a press while the body
  // is composing waits for the commit. Nothing half-typed is saved or frozen.
  await saveDraft(author);
  await author.waitStatus('saved', 'saved text before the IME check');
  check(await countRevisions(author, work) === before && await author.eval(`Boolean(${PRESSES('submit')})`), '#1435 the keyboard save keeps the draft and sends nothing');
  await author.eval(`document.querySelector('.cm-content').focus()`);
  await author.key(author.mac ? 'ArrowDown' : 'End', author.mod);
  await author.send('Input.imeSetComposition', { text: 'hồ', selectionStart: 2, selectionEnd: 2 });
  wire = new Wire(author);
  wire.holdResponse = { method: 'GET', suffix: '/publication/state' };
  await wire.enable();
  await author.eval(`window.imeNode = document.activeElement;
    window.imeSelection = getSelection().getRangeAt(0).cloneRange();
    window.imeScroll = scrollY;
    dispatchEvent(new PageTransitionEvent('pageshow', {persisted:true}));
    dispatchEvent(new Event('online'))`);
  await wire.heldAnswer();
  await wire.releaseAnswer();
  await sleep(250);
  check(wire.count('GET', '/publication/state') === 1 && await author.eval(`
    document.activeElement === imeNode && imeNode === document.querySelector('.cm-content') &&
    scrollY === imeScroll && getSelection().anchorNode === imeSelection.startContainer &&
    getSelection().anchorOffset === imeSelection.startOffset`),
    'synthetic persisted restore checks once without interrupting CDP composition, selection or scroll');
  await author.eval(`document.querySelector('#save').click()`);
  await sleep(500);
  const ignored = wire.count('POST', '/snapshots') === 0 && wire.count('PUT', `/drafts/${work}`) === 0 && (await phase(author)) === 'ready';
  await author.send('Input.insertText', { text: 'hồi' });
  await author.eval(`document.querySelector('#save').click()`);
  await returnedToDesk(author, work, 'the press after the commit');
  const frozen = storedText(await author.draft(work));
  check(ignored && wire.count('POST', '/snapshots') === 1 && frozen.endsWith('hồi') && !frozen.endsWith('hồhồi'), 'a press during composition starts nothing; after the commit the same press saves and freezes the committed text (CDP-simulated IME)');
  await wire.close();
  await reopen(author);

  await author.waitFor("document.querySelector('#save[aria-disabled=true].vk-ui-button--tonal [data-action=waiting]')", 'the words that wait have nothing to send');
  await author.waitStatus('saved', 'saved text');
  await reviseAndPress(author, ' [ba]');
  await returnedToDesk(author, work, 'r3');
  await reopen(author);
  const r3 = await intentOf(author, work);
  const r3Before = (await stateOf(author, work)).revisions.find((r) => r.revision_id === r3);
  await author.typeInBody(' [z]');
  await saveDraft(author);
  await author.waitStatus('saved', 'later text saved');
  const r3After = (await stateOf(author, work)).revisions.find((r) => r.revision_id === r3);
  const asked = await caseOf(mod, work, r3);
  const detail = (await call(mod, `/api/v1/moderation/works/cases/${asked.id}`)).body;
  const reviewed = detail.document.source;
  check(r3After.content_hash === r3Before.content_hash && reviewed.includes('[x] [y]') && reviewed.endsWith('hồi [ba]') && !reviewed.includes('[z]'), 'the snapshot did not change while the draft kept changing: the reviewer reads what was saved at the press, not the later [z]');

  // A conflict at capture: another tab saves the text between the press and the snapshot.
  await reopen(author);
  const other = await openPage();
  await other.goto(`${base}/`);
  await other.waitFor(HYDRATED_EXPR, 'the second tab');
  wire = new Wire(author);
  wire.hold = { method: 'POST', suffix: '/snapshots' };
  await wire.enable();
  const rev0 = await countRevisions(author, work);
  await reviseAndPress(author, ' [đổi]');
  await wire.heldRequest();
  const d = await other.draft(work);
  const saved = await put(other, `/api/v1/drafts/${work}`, { expected_version: d.version, document: withHeading(d.document, `${d.title} (thẻ khác)`) });
  check(saved.status === 200, 'another tab saved the text meanwhile');
  await wire.release();
  await waitPhase(author, 'conflict', 'a draft conflict');
  check((await panelText(author)).includes(`Bản nháp trên máy chủ đã đổi ở nơi khác (phiên bản ${saved.body.version})`) && (await countRevisions(author, work)) === rev0 && wire.count('POST', '/publication/request-public') === 0, 'a stale draft version is a draft conflict: nothing captured, nothing requested, nothing overwritten');
  await wire.close();

  // And a conflict of the tags only.
  await reopen(author);
  wire = new Wire(author);
  wire.hold = { method: 'POST', suffix: '/snapshots' };
  await wire.enable();
  await reviseAndPress(author);
  await wire.heldRequest();
  const tags = (await call(other, `/api/v1/drafts/${work}/tags`)).body;
  const moved = await put(other, `/api/v1/drafts/${work}/tags`, { expected_version: tags.version, form: tags.form?.tag_id ?? null, themes: [] });
  check(moved.status === 200, 'another tab saved the tags meanwhile');
  await wire.release();
  await waitPhase(author, 'conflict', 'a tag conflict');
  check((await panelText(author)).includes(`Thông tin bài viết (thẻ) đã đổi ở nơi khác (phiên bản ${moved.body.version})`) && (await countRevisions(author, work)) === rev0 && wire.count('POST', '/publication/request-public') === 0, 'a stale tag version is told apart from the text: its own wording, nothing written');
  await wire.close();
  await reopen(author);
  return { other };
}

const HYDRATED_EXPR = `document.documentElement.dataset.hydrated === 'true'`;
const put = (page, path, body) => call(page, path, { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });

async function retries({ author, mod, work, base, check, reopen, editorPath }) {
  console.log('  double press and lost answers at every step:');
  // One press, pressed twice in the same task: one snapshot, one request.
  let wire = new Wire(author);
  await wire.enable();
  wire.holdResponse = { method: 'GET', suffix: '/publication/state' };
  await author.send('Page.bringToFront');
  await author.eval("dispatchEvent(new PageTransitionEvent('pageshow', {persisted:true}))");
  await wire.heldAnswer();
  await author.typeInBody(' [hai lần]');
  await author.waitFor(PRESSES('submit'), 'verified author can press while an old GET is held');
  wire.hold = { method: 'POST', suffix: '/publication/request-public' };
  await author.eval(`(() => { const b = document.querySelector('#save'); b.click(); b.click(); })()`);
  await wire.heldRequest();
  await wire.releaseAnswer();
  await author.eval("dispatchEvent(new Event('online')); dispatchEvent(new PageTransitionEvent('pageshow', {persisted:true}))");
  await sleep(200);
  check(wire.count('GET', '/publication/state') === 1 && await phase(author) === 'requesting_public',
    'old answer and synthetic restore do not replace or repeat the in-flight command');
  await wire.release();
  await returnedToDesk(author, work, 'a double press');
  check(wire.count('GET', '/publication/state') === 1, 'the held pre-command GET is the only read: returning to Bàn viết needs no confirming read');
  check(wire.count('POST', '/snapshots') === 1 && wire.count('POST', '/publication/request-public') === 1, 'a double click sends one snapshot and one request-public');
  await wire.close();

  // Lost answer of the snapshot: the server committed it; the check replays the same command.
  await reopen(author);
  const before = await countRevisions(author, work);
  wire = new Wire(author);
  wire.drop = { method: 'POST', suffix: '/snapshots' };
  await wire.enable();
  await reviseAndPress(author);
  await waitPhase(author, 'uncertain', 'a lost snapshot answer');
  check(wire.dropped === 1 && (await countRevisions(author, work)) === before + 1 && (await panelText(author)).includes('Chưa xác nhận bản đã lưu được chụp'), 'the snapshot committed and the answer was lost: the region says it is unconfirmed, never done');
  await author.click('#publication-retry');
  await waitPhase(author, 'reconciled', 'the check settles it', 30000);
  const mid = await stateOf(author, work);
  check(wire.count('POST', '/snapshots') === 2 && mid.revisions.length === before + 1 && wire.count('POST', '/publication/request-public') === 1 && mid.intent.revision_id === mid.revisions.at(-1).revision_id, 'checking replays the same snapshot command: the server returns the first revision, no duplicate, and that revision is the one requested');
  await wire.close();

  // Lost answer of request-public: it committed; the check reads first and replays nothing.
  await reopen(author);
  const gen0 = (await stateOf(author, work)).generation;
  wire = new Wire(author);
  wire.drop = { method: 'POST', suffix: '/publication/request-public' };
  await wire.enable();
  await reviseAndPress(author);
  await waitPhase(author, 'uncertain', 'a lost request-public answer');
  const committed = await stateOf(author, work);
  check(committed.generation === gen0 + 1 && committed.intent.revision_id === committed.revisions.at(-1).revision_id && (await panelText(author)).includes('Chưa xác nhận yêu cầu công khai'), 'the request committed and the answer was lost: unconfirmed in the region');
  await matrix(author, 'uncertain', check);
  await author.click('#publication-retry');
  await waitPhase(author, 'reconciled', 'settled from the state', 30000);
  await sleep(300);
  const checked = await focusKept(author);
  check(checked.kept, `the "Kiểm tra lại" that was pressed is gone once settled: focus stays in the region (focus: ${checked.at})`);
  check(wire.count('POST', '/publication/request-public') === 1 && (await stateOf(author, work)).generation === gen0 + 1 && (await casesFor(mod, work, committed.intent.revision_id)) === 1, 'checking settled it from the state: no second request, one review case for that revision, generation moved once');
  await wire.close();

  // A request that never reached the server: the check reads, sees the pinned generation stands,
  // and replays the original key and payload.
  await reopen(author);
  const gen1 = (await stateOf(author, work)).generation;
  wire = new Wire(author);
  wire.failBefore = { method: 'POST', suffix: '/publication/request-public' };
  await wire.enable();
  await reviseAndPress(author);
  await waitPhase(author, 'uncertain', 'a request that never arrived');
  check((await stateOf(author, work)).generation === gen1, 'nothing reached the server: the generation did not move');
  await author.click('#publication-retry');
  await waitPhase(author, 'reconciled', 'replayed once', 30000);
  const replayed = await stateOf(author, work);
  check(wire.count('POST', '/publication/request-public') === 2 && replayed.generation === gen1 + 1 && replayed.intent.revision_id === replayed.revisions.at(-1).revision_id && (await casesFor(mod, work, replayed.intent.revision_id)) === 1, 'the check replayed the original command once: one effect, one review case for that revision');
  check(await author.eval(`document.querySelector('#publication-live').innerText.includes('Đã ghi nhận yêu cầu công khai')`), 'only then does the region confirm, from the state it read');
  await wire.close();

  // The command is acknowledged but the read that confirms it fails (real network failure): the
  // page must not keep saying it is sending, must not claim a result, and must offer the read.
  // #1153 AC-02: text typed while the request was out keeps the author in the editor, so the
  // acknowledgement is settled here and the late answer never takes the new text away.
  await reopen(author);
  const gen2 = (await stateOf(author, work)).generation;
  wire = new Wire(author);
  await wire.enable();
  wire.hold = { method: 'POST', suffix: '/publication/request-public' };
  await reviseAndPress(author);
  await wire.heldRequest();
  await author.typeInBody(' [sau khi gửi]');
  wire.failBefore = { method: 'GET', suffix: '/publication/state' };
  await wire.release();
  await waitPhase(author, 'acknowledged', 'an acknowledged command whose confirming read failed', 30000);
  check(await author.eval(`location.pathname === ${JSON.stringify(editorPath)}`) && (await author.body()).endsWith(' [sau khi gửi]'), '#1153 AC-02 a late acknowledgement does not leave the editor or drop text typed after the press');
  const acknowledged = await stateOf(author, work);
  const text = await panelText(author);
  check(acknowledged.generation === gen2 + 1 && text.includes('Đã gửi yêu cầu, nhưng chưa đọc lại được kết quả') && !(await author.eval(`document.querySelector('#publication-live').innerText.includes('Đang gửi')`)), 'acknowledged, read failed: the region says the command went through and the result is unread, not "Đang gửi…" and not "đã công khai"');
  check(await author.eval(`document.querySelector('#save [data-action]').dataset.action === 'draft' && Boolean(document.querySelector('#publication-reload'))`), 'until a read the button only saves the draft, and the notice offers the read');
  await author.click('#publication-reload');
  await waitPhase(author, 'reconciled', 'the read settles it', 30000);
  check(wire.count('POST', '/publication/request-public') === 1 && wire.count('POST', '/snapshots') === 1, 'reading again settled it: no command was sent twice');
  await wire.close();
}

/** Tab A presses (its request is held before it reaches the server); tab B makes the work private;
 * A's request is then released and refused. Leaves A in a generation conflict. */
async function slowVersusWithdrawal({ author, other, work, check, label }) {
  await refreshOnReturn(other);
  await other.waitFor(`document.querySelector('#audience-visibility input[value=public]')?.checked`, 'the second tab reads the public state');
  const wire = new Wire(author);
  wire.hold = { method: 'POST', suffix: '/publication/request-public' };
  await wire.enable();
  const rev0 = await countRevisions(author, work);
  await reviseAndPress(author);
  await wire.heldRequest();
  const captured = (await stateOf(author, work)).revisions.at(-1).revision_id;
  check((await countRevisions(author, work)) === rev0 + 1, `${label}: the first tab froze its snapshot and its request is on the way`);
  await choose(other, 'private');
  await other.waitFor(`document.querySelector('#save')?.innerText === 'Lưu và chuyển riêng tư'`, 'the withdrawal action');
  await press(other);
  await waitPhase(other, 'reconciled', 'the withdrawal settles', 30000);
  const priv = await stateOf(author, work);
  check(priv.audience === 'private' && !priv.pointer, `${label}: the other tab made the work private`);
  await wire.release();
  await waitPhase(author, 'conflict', 'the slow request is refused');
  const after = await stateOf(author, work);
  check(after.audience === 'private' && !after.intent && after.generation === priv.generation, `${label}: the slow request did not win: still private, no intent, generation unchanged`);
  await wire.close();
  return { captured, rev0, wire };
}

async function twoTabs({ author, mod, work, base, check, openPage, reopen, editorPath }) {
  console.log('  two tabs: a slow submission does not win over the other tab’s withdrawal:');
  await reopen(author);
  const other = await openPage();
  await other.goto(`${base}${editorPath}`);
  await other.waitFor(`${EDITOR_READY} && ${HYDRATED_EXPR} && document.querySelector('${PUBLICATION}')?.dataset.phase === 'ready'`, 'the second tab');

  // First cycle: the author reads the conflict and dismisses it.
  await slowVersusWithdrawal({ author, other, work, check, label: 'cycle 1' });
  check((await panelText(author)).includes('Trạng thái công khai đã đổi ở nơi khác') && (await panelText(author)).includes('bản đã chụp vẫn giữ nguyên'), 'the first tab names a generation conflict and keeps its frozen revision');
  await author.waitFor(`document.querySelector('#publication-status')?.innerText.startsWith('Chỉ mình tôi')`, 'the first tab reads the new state');
  check(await author.eval(`document.querySelector('#audience-visibility-private').checked && document.querySelector('#save').innerText === 'Lưu'`), 'the page follows the withdrawal: sending again is an explicit choice');
  await matrix(author, 'conflict', check);
  // The notice held the focus. It must not fall to <body>.
  await author.click('#publication-dismiss');
  await author.waitFor(`!document.querySelector('#publication-recovery')`, 'the notice is gone');
  await sleep(300);
  const dismissed = await focusKept(author);
  check(dismissed.kept && dismissed.at === 'audience-visibility-public', `dismissing returns focus to the audience radio (focus: ${dismissed.at})`);

  // Back to a pending public submission, then a second slow request that is sent again on purpose.
  await choose(author, 'public');
  await author.waitFor(PRESSES('submit'), 'the submit action');
  await press(author);
  await returnedToDesk(author, work, 'a normal submission');
  await reopen(author);
  const { captured, rev0, wire } = await slowVersusWithdrawal({ author, other, work, check, label: 'cycle 2' });
  await choose(author, 'public');
  await author.waitFor(PRESSES('submit'), 'the explicit resend');
  await press(author);
  // #1153: an acknowledged resend is a submission too; it returns to Bàn viết.
  await returnedToDesk(author, work, 'sent again on purpose');
  const resumed = await stateOf(author, work);
  check(resumed.audience === 'public' && resumed.intent.revision_id === captured && resumed.revisions.length === rev0 + 1, 'it sent the same captured revision against the generation now shown; no new snapshot was taken');
  await reopen(author);
  await matrix(author, 'resumed', check);
  await other.send('Target.closeTarget', { targetId: undefined }).catch(() => {});
}

async function withdrawal({ author, mod, work, base, check, reopen, editorPath }) {
  console.log('  withdrawal with unsaved edits, a lost answer, and what readers get afterwards:');
  const intent = await intentOf(author, work);
  await conclude(mod, await openCase(mod, work, intent), 'approved', 'Phù hợp (verify web)');
  await reopen(author);
  const approved = await stateOf(author, work);
  check((await panelText(author)).includes('Đang công khai') && approved.pointer?.revision_id === intent &&
    approved.revisions.find((r) => r.revision_id === intent)?.moderation === 'approved', 'the approved revision is the one readers get');
  const before = await publicRead(base, work);
  check(before.status === 200 && before.etag, 'readers have an ETag for it');
  await author.typeInBody(' [chưa lưu]');
  await author.waitStatus('unsaved');
  await choose(author, 'private');
  await author.waitFor(`document.querySelector('#save')?.innerText === 'Lưu và chuyển riêng tư'`, 'the withdrawal action');
  const wire = new Wire(author);
  wire.drop = { method: 'POST', suffix: '/publication/set-private' };
  await wire.enable();
  const gen0 = (await stateOf(author, work)).generation;
  await press(author);
  await waitPhase(author, 'uncertain', 'a lost withdrawal answer');
  const priv = await stateOf(author, work);
  check(priv.audience === 'private' && priv.generation === gen0 + 1 && (await panelText(author)).includes('Chưa xác nhận việc chuyển riêng tư'), 'the withdrawal committed and the answer was lost: unconfirmed, not claimed');
  await author.click('#publication-retry');
  await waitPhase(author, 'reconciled', 'settled', 30000);
  await sleep(300);
  const withdrawn = await focusKept(author);
  check(withdrawn.kept, `after the withdrawal settled the pressed control is gone (nothing left to press): focus stays in the region, not on <body> (focus: ${withdrawn.at})`);
  check(wire.count('POST', '/publication/set-private') === 1 && (await stateOf(author, work)).generation === gen0 + 1, 'the check settled it from the state: no second withdrawal');
  await wire.close();
  await author.waitStatus('saved', 'the same press keeps the draft');
  check((await author.body()).endsWith('[chưa lưu]') && storedText(await author.draft(work)).endsWith('[chưa lưu]') && await oneButton(author) && await primary(author) === 'Lưu',
    '#1435 the press took the work back from readers and saved the text that was still on the page');
  const gone = await publicRead(base, work);
  check(gone.status === 404, 'GET …/publication is 404');
  const revalidated = await fetch(`${base}/api/v1/works/${work}/publication`, { headers: { 'If-None-Match': before.etag } });
  check(revalidated.status === 404, 'the old ETag is not answered 304: it is 404');
  const list = await (await fetch(`${base}/api/v1/works`)).json();
  check(!list.works.some((w) => w.work_id === work), 'Explore no longer lists the work');
  const reader = await (await fetch(`${base}/api/v1/works/${work}/reader`)).json();
  check(JSON.stringify(Object.keys(reader).sort()) === JSON.stringify(['status', 'work_id']) && reader.status === 'hidden', 'the reader read model is the hidden page: no title, body, tags or author');
  const html = await (await fetch(`${base}/tac-pham/${work}`)).text();
  check(html.includes('Nội dung đã được ẩn') && !html.includes(before.body.title) && !html.includes(LINE_1A), 'the server-rendered reader carries neither title nor body');
  await matrix(author, 'private', check);
}

// ---- invariants -----------------------------------------------------------------------------------

/** Region geometry in CSS px. Nothing here is a screenshot comparison. */
async function geometry(page) {
  return page.eval(`(() => {
    const de = document.documentElement;
    const root = document.querySelector('#publication');
    const probe = document.createElement('div');
    probe.style.cssText = 'position:absolute;visibility:hidden;width:0;height:var(--vk-size-hit-target)';
    document.body.append(probe);
    const hit = probe.getBoundingClientRect().height;
    probe.remove();
    const rr = root.getBoundingClientRect();
    const name = (el) => el.id || el.getAttribute('data-testid') || el.textContent.trim().slice(0, 28);
    const out = { hit, horizontal: de.scrollWidth - de.clientWidth, region: root.scrollWidth - root.clientWidth, outside: [], small: [], clipped: [], ellipsis: [], wrapped: [] };
    const lines = (el) => {
      const range = document.createRange();
      range.selectNodeContents(el);
      return new Set([...range.getClientRects()].filter((r) => r.width > 0).map((r) => Math.round(r.top))).size;
    };
    // An action label may wrap, but never to one word per line: at most max(2, ceil(words / 2)) lines.
    for (const el of root.querySelectorAll('.vk-ui-button__label')) {
      if (!el.getClientRects().length) continue;
      const words = el.textContent.trim().split(/\\s+/).length;
      const n = lines(el);
      if (n > Math.max(2, Math.ceil(words / 2))) out.wrapped.push(name(el) + ':' + n + '/' + words);
    }
    for (const el of root.querySelectorAll('button, a, label.vk-ui-choice__target, summary')) {
      if (!el.getClientRects().length) continue;
      const r = el.getBoundingClientRect();
      if (r.left < rr.left - 1 || r.right > rr.right + 1) out.outside.push(name(el));
      if (r.height < hit - 1) out.small.push(name(el) + ':' + Math.round(r.height));
    }
    for (const el of root.querySelectorAll('p, h2, legend, .vk-ui-button__label, .vk-ui-notice *')) {
      // This measurement concerns visible text. The polite live region is intentionally
      // clipped for screen readers while the on-screen summary names the current fields.
      if (!el.getClientRects().length || el.classList.contains('vk-ui-visually-hidden') || getComputedStyle(el).display === 'inline') continue;
      if (el.scrollHeight > el.clientHeight + 1 || el.scrollWidth > el.clientWidth + 1) out.clipped.push(name(el));
      if (getComputedStyle(el).textOverflow === 'ellipsis') out.ellipsis.push(name(el));
    }
    return out;
  })()`);
}

const SHOTS = [320, 390, 1024];

/** The documented matrix for one real state: 320/390/1024 CSS px × light/dark × text 100%/200%.
 * Each cell is measured (the invariants of the LayoutSpec) and captured; the PNGs are opened by a
 * person, they are not baselines. */
async function matrix(page, name, check) {
  // The two-tab conflict scenario leaves the other tab in front. Chrome may never deliver a
  // screenshot for that hidden surface after a viewport resize. Select the actual capture
  // target, without retrying or skipping any image or changing the expected product state.
  const expectedPhase = await phase(page);
  await page.send('Page.bringToFront');
  const failures = [];
  const smallest = new Set();
  for (const theme of ['light', 'dark']) {
    for (const scale of [100, 200]) {
      for (const width of SHOTS) {
        await page.viewport(width, scale === 200 ? (width < 700 ? 4200 : 2600) : 1300);
        await page.eval(`document.documentElement.dataset.theme = ${JSON.stringify(theme)}; document.documentElement.style.fontSize = '${scale}%';`);
        await openPanel(page);
        await page.eval(`(async () => {
          await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
          document.querySelector('#publication').scrollIntoView({ block: 'start' });
        })()`);
        await sleep(150);
        const geo = await geometry(page);
        const cell = `${width}px ${theme} ${scale}%`;
        if (geo.horizontal > 0 || geo.region > 0) failures.push(`${cell}: horizontal scroll (${geo.horizontal}/${geo.region})`);
        if (geo.outside.length) failures.push(`${cell}: outside ${geo.outside.join(',')}`);
        if (geo.clipped.length) failures.push(`${cell}: clipped ${geo.clipped.join(',')}`);
        if (geo.ellipsis.length) failures.push(`${cell}: truncated ${geo.ellipsis.join(',')}`);
        if (geo.wrapped.length) failures.push(`${cell}: an action label wraps to one word per line (${geo.wrapped.join(',')})`);
        for (const item of geo.small) smallest.add(item);
        await page.capture(`publication-${name}-${width}-${theme}-${scale}`, { source: 'publication-author', state: name, cell });
      }
    }
  }
  await page.send('Emulation.clearDeviceMetricsOverride');
  await page.eval(`document.documentElement.removeAttribute('data-theme'); document.documentElement.style.fontSize = ''; scrollTo(0, 0)`);
  check(failures.length === 0, `publication region [${name}] holds the layout invariants in 12 cells (320/390/1024 × light/dark × 100%/200%)${failures.length ? `: ${failures.slice(0, 6).join(' | ')}` : ''}`);
  if (smallest.size) console.log(`  ..  [${name}] targets under the hit-target size (measured, px): ${[...smallest].join(', ')}`);
  check(await phase(page) === expectedPhase, `publication region [${name}] keeps its command state while capturing the visible tab`);
}

/** A refresh of the state updates the region in place: no remounted editor, no scroll, no focus. */
async function refreshInvariant(page, check) {
  await page.eval(`document.querySelector('.cm-editor').__mark = 'kept'; document.querySelector('.cm-content').focus(); scrollTo(0, 120)`);
  const before = await page.eval(`({ y: scrollY, active: document.activeElement?.className, save: document.querySelector('#save') !== null })`);
  const wire = new Wire(page);
  await wire.enable();
  const reads = wire.count('GET', '/publication/state');
  await refreshOnReturn(page);
  await sleep(300);
  const after = await page.eval(`({ y: scrollY, active: document.activeElement?.className, mark: document.querySelector('.cm-editor')?.__mark, editors: document.querySelectorAll('.cm-editor').length })`);
  check(wire.count('GET', '/publication/state') > reads && after.mark === 'kept' && after.editors === 1 && after.y === before.y && after.active === before.active, 'returning to the window reads the state again without remounting the editor, moving the scroll or taking the focus');
  await wire.close();
  await page.eval(`scrollTo(0, 0)`);
}

// ---- AC-07: the session ---------------------------------------------------------------------------

async function sessions({ author, work, base, check, openPage, reopen, ctx }) {
  console.log('  the session: refusals, an answer that arrives after the session changed, another account:');
  await reopen(author);
  // Fabricated (contract-shaped; the request never reaches the App): a temporary outage and a
  // refusal of the state read. Every other answer in this scenario is real.
  const title = (await author.body()).split('\n')[0].slice(2);
  let done = await fabricate(author, 'GET', `/api/v1/works/${work}/publication/state`, 503, { error: { code: 'dependency_unavailable', message: 'test fixture' } });
  await refreshOnReturn(author);
  await done();
  await author.waitFor(`document.querySelector('[data-testid=publication-stale]')`, 'a temporary outage keeps the last facts');
  check((await panelText(author)).includes('đang giữ lần đọc gần nhất') && (await author.eval(`document.querySelector('#publication-status')?.innerText.length > 0`)), '503 on the read (fabricated): the last facts stay and the region says they are the last read');
  done = await fabricate(author, 'GET', `/api/v1/works/${work}/publication/state`, 403, { error: { code: 'forbidden', message: 'test fixture' } });
  await refreshOnReturn(author);
  await done();
  await author.waitFor(`document.querySelector('${PUBLICATION}')?.dataset.phase === 'unavailable'`, 'a refusal clears the facts');
  check((await panelText(author)).includes('Yêu cầu bị từ chối') && !(await panelText(author)).includes('Chưa công khai') && !(await panelText(author)).includes('Đang công khai'), '403 on the read (fabricated): the facts leave the page and the refusal is named');
  check(await author.eval("!document.querySelector('#publication-reload, #publication-dismiss')"),
    '403 leaves the authority notice without a retry or a no-op dismiss action');
  await refreshOnReturn(author);
  await waitPhase(author, 'ready', 'the existing return lifecycle restores facts after authority is confirmed');

  // A real answer that arrives after the session ended in another tab.
  const other = await openPage();
  await other.goto(`${base}/me`);
  await other.waitFor(`${HYDRATED_EXPR} && ${STANDING} === 'active'`, 'the same account in a second tab');
  const detailTab = await openPage();
  const detailWire = new Wire(detailTab);
  detailWire.holdResponse = { method: 'GET', suffix: '/publication/review' };
  await detailWire.enable();
  await detailTab.goto(`${base}/desk?review=${work}`);
  await detailWire.heldAnswer();
  // Keep this edit dirty while the publication refresh waits out its cooldown.
  await holdEditorDebounce(author);
  const wire = new Wire(author);
  try {
    await author.typeInBody(' [phiên]');
    await author.waitStatus('unsaved');
    wire.holdResponse = { method: 'GET', suffix: '/publication/state' };
    await wire.enable();
    await refreshOnReturn(author);
    await wire.heldAnswer();
    const out = await signOut(other, base);
    check(out.includes(204), 'the session ends for real (sign-out in the other tab, 204)');
    await author.waitFor(`document.querySelector('${PUBLICATION}')?.dataset.phase === 'unavailable'`, 'the first tab learns the session ended');
    await detailTab.waitFor("!document.querySelector('#desk-review-content')", 'private sheet is disposed at logout');
    await detailWire.releaseAnswer();
    await wire.releaseAnswer();
    await sleep(500);
    const late = await panelText(author);
    check(late.includes('Phiên đăng nhập đã hết') && !late.includes('Đang công khai') && !late.includes('Chưa công khai') && !late.includes(title), 'the late answer of the old session changes nothing: no facts, only the session notice');
    check((await author.body()).endsWith('[phiên]') && (await author.status()) === 'unsaved', 'the unsaved text stays on the page when the session ends');
  } finally {
    await detailWire.close();
    await wire.close();
    await author.eval('window.__restoreEditorClock?.()');
  }

  // Another account takes the browser: nothing of the author remains.
  const mail = `nguoi-khac-${Date.now().toString(36)}@vi-du.vn`;
  await openAccount(other, base, 'anonymous');
  await signIn(other, ctx, mail, { newNativeAccount: true });
  await other.waitFor(`${STANDING} === 'needs_principal' && ${q('#pen-name')}`, 'pen name of the other account');
  await fill(other, '#pen-name', 'Người khác [Mẫu]');
  await other.click('#pen-name-save');
  await other.waitFor(`${STANDING} === 'active'`, 'the other account is active');
  await author.waitFor(`!document.querySelector('#publication') || document.querySelector('#publication')?.dataset.phase !== 'unavailable'`, 'the first tab rebuilds for the new session');
  await sleep(800);
  const gone = await author.eval(`document.body.innerText`);
  check(!gone.includes(title) && !gone.includes('[phiên]') && !gone.includes('Đang công khai') && !gone.includes(LINE_1A), 'another account in the browser: none of the author’s text, title or publication facts remain on the page');
  await detailTab.waitFor("document.querySelector('#desk-review-content [role=alert]')?.textContent.includes('Không mở được tác phẩm')", 'new author cannot open the old work');
  check(await detailTab.eval(`!document.querySelector('#desk-review-content article, #desk-review-retry, [id^="file-appeal-"]') &&
    !document.body.innerText.includes(${JSON.stringify(title)})`) && detailWire.count('POST', '/appeals') === 0,
    'a delayed private GET cannot restore author A’s review or send an appeal under B');
  await detailTab.send('Page.close');
  const foreign = await call(other, `/api/v1/works/${work}/publication/state`);
  check(foreign.status === 404 && foreign.cache === 'no-store', 'the other account asking for the author’s state gets 404 no-store');
  const html = await (await fetch(`${base}/desk/${work}`)).text();
  check(!html.includes(title) && !html.includes('Đang công khai') && !html.includes('audience'), 'the server-rendered editor carries no publication state or private text');
}
