// Real-stack Chromium verification for Issue #880 (Vink Admin Kiểm duyệt & AI: queues,
// case decisions, post-review unpublish/hide/OP-03 A restore, proactive corrections, appeals
// & revision/comment history) against live `vink-app`, `vink-identity`, loopback `admin-host`,
// and dedicated scratch PostgreSQL (`vink_admin_moderation_scratch_web`).
import { narrowIdentity } from './admin-identity.mjs';
import { checkTabs, collectElementAccessibility } from './visual-evidence.mjs';
import { chooseAudience, sendToReview } from './editor-panel.mjs';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mailedCode, fill, q } from './auth-smoke.mjs';
import { ageStaffSessions, shortenStaffSessions } from './staff-session.mjs';
import { dialogFits, dialogSays, escapeReturnsFocus } from './admin-dialog.mjs';
import { randomUUID } from 'node:crypto';
import { createBot, overtakenAuthority } from './admin-members-smoke.mjs';
import { Wire, call, post, enter, enterAdmin, newDraft, pickFormTag, returnedToDesk } from './publication-author-smoke.mjs';

export async function setInput(page, selector, value) {
  await page.eval(`(() => {
    const el = document.querySelector(${JSON.stringify(selector)});
    if (!el) throw new Error('missing input ' + ${JSON.stringify(selector)});
    el.focus();
    const proto = el.tagName === 'TEXTAREA' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
    const setter = Object.getOwnPropertyDescriptor(proto, 'value')?.set;
    setter ? setter.call(el, ${JSON.stringify(value)}) : (el.value = ${JSON.stringify(value)});
    el.dispatchEvent(new Event('input', { bubbles: true }));
  })()`);
}

export async function staffSignInFull(page, staffAccount, ctx, label = 'staff') {
  await page.waitFor(q('#staff-sign-in-email'), `${label} sign-in password step`);
  await page.eval('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');
  await fill(page, '#staff-sign-in-email', staffAccount.email);
  await fill(page, '#staff-sign-in-password', staffAccount.password);
  const ok = await page.eval(
    `document.querySelector('#staff-sign-in-email')?.value === ${JSON.stringify(staffAccount.email)} && ` +
    `document.querySelector('#staff-sign-in-password')?.value === ${JSON.stringify(staffAccount.password)}`
  );
  if (!ok) {
    await fill(page, '#staff-sign-in-email', staffAccount.email);
    await fill(page, '#staff-sign-in-password', staffAccount.password);
  }
  await page.click('#staff-sign-in-submit');
  await page.waitFor(q('#staff-sign-in-code'), `${label} sign-in OTP step`);
  await fill(page, '#staff-sign-in-code', await mailedCode(ctx.args.outbox, staffAccount.email, ctx.seen));
  await page.click('#staff-sign-in-code-submit');
  await page.waitFor("document.querySelector('#admin-session')?.dataset.state === 'active'", `${label} session active`);
}

export async function adminReauthDialog(page, staffAccount, ctx) {
  await page.waitFor("Boolean(document.querySelector('#reauth-dialog')?.open) && " + q('#reauth-password'), 'reauth dialog password step');
  await page.eval('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');
  await fill(page, '#reauth-password', staffAccount.password);
  await page.click('#reauth-submit');
  await page.waitFor(q('#reauth-code'), 'reauth dialog OTP step');
  await fill(page, '#reauth-code', await mailedCode(ctx.args.outbox, staffAccount.email, ctx.seen));
  await page.click('#reauth-code-submit');
  await page.waitFor("!document.querySelector('#reauth-dialog')?.open", 'reauth dialog closes after MFA');
}

const says = (page, expected, check) => dialogSays(page, 'mod-action-dialog', expected, check);

async function submitReasonDialog(page, reasonText, expected, check) {
  await says(page, expected, check);
  await setInput(page, '#mod-action-reason', reasonText);
  await page.click('#mod-action-confirm');
}

async function checkNoOverflow(page, label, check) {
  for (const width of [320, 390, 834, 1280, 1440]) {
    await page.viewport(width, 844);
    await page.eval('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');
    const fits = await page.eval(`innerWidth === ${width} && document.documentElement.scrollWidth <= innerWidth`);
    check(fits, `#880 ${label} fits without horizontal overflow at ${width}px`);
  }
  await page.viewport(1440, 900);
}

/**
 * Opens one queue tab of the hub. The automation panel sits above the tabs and grows when its
 * read returns, so a click aimed before that lands where the tab used to be.
 */
async function openQueueTab(page, origin, tab, label) {
  await page.goto(origin + '/moderation');
  await page.waitFor(
    `Boolean(document.querySelector('#automation-mode')) && Boolean(document.querySelector('#mod-tab-${tab}'))`,
    label,
  );
  await page.click(`#mod-tab-${tab}`);
  await page.waitFor(
    `document.querySelector('#mod-tab-${tab}')?.getAttribute('aria-selected') === 'true'`,
    `${tab} tab selected`,
  );
}

// R2 #914 comparison shots (04 hub, 06/13 case): only written with --capture full.
async function captureR2(page, scene, sizes) {
  try {
    for (const [width, height] of sizes) {
      await page.viewport(width, height);
      await page.eval('window.scrollTo(0, 0)');
      for (const theme of ['light', 'dark']) {
        await page.send('Emulation.setEmulatedMedia', {
          features: [{ name: 'prefers-color-scheme', value: theme }],
        });
        await page.eval('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');
        await page.eval('Promise.all(document.getAnimations().map(a => a.finished.catch(() => null)))');
        await page.capture(`admin-927-${scene}-${width}x${height}-${theme}`, {
          scenario: '#927-admin-moderation',
          state: scene,
          requestedScene: { width, height, scale: 100, theme: 'system' },
          emulatedColorScheme: theme,
          target: '#admin-page-title',
          boundary: 'Admin CSR · App + Identity + PostgreSQL scratch',
        });
      }
    }
  } finally {
    await page.send('Emulation.setEmulatedMedia', { features: [] });
    await page.viewport(1440, 900);
  }
}

export async function submitPublicWork(authorPage, base, title, body) {
  const work = await newDraft(authorPage, base, title, body);
  await pickFormTag(authorPage);
  await chooseAudience(authorPage, 'public');
  await sendToReview(authorPage, 'public submission button enabled');
  await returnedToDesk(authorPage, work, `work ${title}`);
  const st = (await call(authorPage, `/api/v1/works/${work}/publication/state`)).body;
  const revId = st.intent?.revision_id ?? st.revisions.at(-1)?.revision_id;
  assert.ok(revId, `expected revision id for ${work}`);
  return { workId: work, revisionId: revId };
}

/**
 * The router keeps a detail page mounted while its id changes. Opens `other`, then `subject`, in
 * one document, sends a write for `subject`, goes back to `other` through the history menu and
 * only then lets the answer arrive.
 */
async function answerAfterLeaving(page, { kind, tab, subject, other, ready, send, path, checkOther, workId }) {
  const route = (id) => `/moderation/${kind === 'case' ? 'cases' : tab}/${id}`;
  const open = async (id) => {
    if (kind === 'work') {
      await page.waitFor(q('#mod-lookup-id'), 'direct work lookup');
      await setInput(page, '#mod-lookup-id', id);
      await page.click('#mod-lookup-submit');
    } else {
      await page.waitFor(q(`#mod-item-${kind}-${id}`), `${kind} ${id} listed`);
      await page.click(`#mod-item-${kind}-${id}`);
    }
    await page.waitFor(`location.pathname === '${route(id)}' && ${ready}`, `${kind} ${id} opens`);
  };
  await openQueueTab(page, process.env.VINK_STAFF_ORIGIN, tab, `hub ready for a late ${kind} answer`);
  await page.eval('window.lateAnswerDocument = true');
  await open(other);
  await page.eval(`[...document.querySelectorAll('a[href="/moderation"]')].find(a => a.closest('nav') && a.checkVisibility()).click()`);
  await page.waitFor("location.pathname === '/moderation'", 'the rail opens the hub in the same document');
  await open(subject);
  const wire = new Wire(page);
  try {
    await send(wire);
    await wire.heldAnswer();
    await page.eval('history.go(-2)');
    await page.waitFor(`location.pathname === '${route(other)}' && ${ready}`, `back on ${kind} ${other}`);
    const reads = () => wire.requests.filter(r => r.method === 'GET'
      && (r.path.includes(subject) || (workId && r.path.includes(workId)))).length;
    const before = reads();
    await wire.releaseAnswer();
    // A later round trip, then time for whatever the answer would start.
    await call(page, '/api/v1/staff/auth/session');
    await page.eval('new Promise(r => setTimeout(r, 500))');
    assert.equal(await page.eval('window.lateAnswerDocument'), true, 'the page was never reloaded');
    assert.equal(reads(), before,
      `${kind} ${subject} is not read again under ${other}`);
    assert.ok(await page.eval(checkOther), `${kind} ${other} keeps its own content and actions`);
    assert.equal(wire.count('POST', path), 1);
    assert.ok(wire.responses.some(r => r.path === path && r.status >= 200 && r.status < 300),
      `${kind} write was accepted`);
    if (kind === 'work') return;
    await page.eval(`[...document.querySelectorAll('a[href="/moderation"]')].find(a => a.closest('nav') && a.checkVisibility()).click()`);
    await page.waitFor(`location.pathname === '/moderation' && Boolean(document.getElementById('mod-item-${kind}-${other}')) &&
      !document.getElementById('mod-item-${kind}-${subject}')`, `the answered ${kind} leaves the loaded queue`);
  } finally {
    await wire.close();
  }
}

// With only one Admin, revisit the same password step by jumping between two last-seat
// URLs in the history menu. This keeps the route mounted but opens a new flow.
async function lateSeatRefusal(staff, origin, admin, other, check) {
  const credentials = async () => {
    await staff.waitFor(q('#last-seat-step1-next'), 'sole seat acknowledgement');
    await setInput(staff, '#last-seat-reason', 'Kiểm tra lượt xác thực ghế cuối.');
    await staff.click('#last-seat-confirm');
    await staff.click('#last-seat-step1-next');
    await staff.waitFor(q('#last-seat-password'), 'sole seat credentials');
  };
  await staff.goto(`${origin}/members/${other}/last-seat`);
  await staff.waitFor(q('#last-seat-stale-back'), 'other member cannot revoke this seat');
  await staff.eval(`[...document.querySelectorAll('a[href="/members"]')].find(a => a.closest('nav') && a.checkVisibility()).click()`);
  await staff.waitFor(q('#member-link-' + admin), 'current Admin listed');
  await staff.click('#member-link-' + admin);
  await staff.waitFor(q('#action-last-seat'), 'only Admin can start revocation');
  await staff.click('#action-last-seat');
  await credentials();
  const path = `/api/v1/staff/admin-seats/${admin}/reauth`;
  const wire = new Wire(staff);
  try {
    wire.holdResponse = { method: 'POST', suffix: path };
    await wire.enable(['*' + path]);
    await staff.eval('window.lateSeatDocument = true');
    await setInput(staff, '#last-seat-password', 'wrong-first-attempt');
    await staff.click('#last-seat-password-submit');
    await wire.heldAnswer();
    await staff.eval('history.go(-3)');
    await staff.waitFor(q('#last-seat-stale-back'), 'first flow closed');
    await staff.eval('history.go(3)');
    await credentials();
    await setInput(staff, '#last-seat-password', 'new-attempt');
    await wire.releaseAnswer();
    await call(staff, '/api/v1/staff/auth/session');
    await staff.eval('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');
    assert.equal(await staff.eval('window.lateSeatDocument'), true, 'history stayed in this document');
    assert.ok(wire.responses.some(r => r.path === path && r.status === 401), 'real invalid credentials');
    assert.equal(wire.count('POST', path), 1);
    check(await staff.eval(`document.querySelector('#last-seat-password')?.value === 'new-attempt'
      && !document.querySelector('#last-seat-password-error, #last-seat-code')`),
      'late refusal cannot erase the password or show an error in the next last-seat flow');
  } finally {
    await wire.close();
  }
}

export async function adminModerationPhase(page, { args, check, openPage }) {
  if (!args.outbox) throw new Error('phase admin-moderation needs --outbox');
  if (!process.env.VINK_E2E_APP_BIN) throw new Error('phase admin-moderation needs VINK_E2E_APP_BIN');
  const base = args.base;
  const origin = process.env.VINK_STAFF_ORIGIN;
  const ctx = { args, base, seen: new Set() };
  const stamp = Date.now().toString(36);
  const author = page;
  console.log('Vink Admin Kiểm duyệt & AI (#880, real API + PostgreSQL):');

  const admin1CtxId = (await page.cdp.send('Target.createBrowserContext', { disposeOnDetach: false })).browserContextId;
  const admin2CtxId = (await page.cdp.send('Target.createBrowserContext', { disposeOnDetach: false })).browserContextId;
  const modCtxId = (await page.cdp.send('Target.createBrowserContext', { disposeOnDetach: false })).browserContextId;
  const admin1Product = await openPage(admin1CtxId);
  const staff = await openPage(admin1CtxId);
  const admin2Product = await openPage(admin2CtxId);
  const staff2 = await openPage(admin2CtxId);
  const mod = await openPage(modCtxId);

  const principalAuthor = await enter(author, ctx, `tac-gia-880-${stamp}@vi-du.vn`, 'Tác giả 880 [Mẫu]');
  const { principal: principalAdmin1, staff: admin1Account } = await enterAdmin(
    admin1Product,
    ctx,
    `quan-tri-mot-880-${stamp}@vi-du.vn`,
    'Quản trị Một 880 [Mẫu]',
  );
  const { principal: principalAdmin2, staff: admin2Account } = await enterAdmin(
    admin2Product,
    ctx,
    `quan-tri-hai-880-${stamp}@vi-du.vn`,
    'Quản trị Hai 880 [Mẫu]',
  );
  const principalMod = await enter(mod, ctx, `nguoi-duyet-880-${stamp}@vi-du.vn`, 'Người duyệt 880 [Mẫu]');
  assert.equal(new Set([principalAuthor, principalAdmin1, principalAdmin2, principalMod]).size, 4, 'four isolated principals');

  execFileSync(process.env.VINK_E2E_APP_BIN, ['admin', 'add', principalAdmin1, 'verify web #880 admin 1'], { env: process.env, stdio: 'pipe' });
  execFileSync(process.env.VINK_E2E_APP_BIN, ['moderator', 'appoint', principalMod, 'never', 'verify web #880 non-admin moderator'], { env: process.env, stdio: 'pipe' });

  await staff.viewport(1440, 900);
  await staff.goto(origin + '/moderation');
  await staffSignInFull(staff, admin1Account, ctx, 'staff1');

  await lateSeatRefusal(staff, origin, principalAdmin1, principalAuthor, check);
  execFileSync(process.env.VINK_E2E_APP_BIN, ['admin', 'add', principalAdmin2, 'verify web #880 admin 2'], { env: process.env, stdio: 'pipe' });
  await staff.goto(origin + '/moderation');
  await staff.waitFor(q('#automation-mode'), 'moderation after last-seat check');
  await staff2.viewport(1440, 900);
  await staff2.goto(origin + '/moderation');
  await staffSignInFull(staff2, admin2Account, ctx, 'staff2');

  // Ensure automation is paused so submitted works enter human review queues deterministically.
  const auto = await call(staff, '/api/v1/staff/moderation/automation');
  assert.equal(auto.status, 200);
  if (auto.body.mode !== 'paused') {
    const paused = await post(staff, '/api/v1/staff/moderation/automation/mode', {
      expected_version: auto.body.version,
      mode: 'paused',
      reason: 'verify #880 pause automation for queue flow',
    });
    assert.equal(paused.status, 200);
  }

  // ---- AC-01: Hub tabs, honest filter scope, lookup, Back & 404 deep links -----------------
  const titleA = `[Mẫu] Kiểm duyệt #880 — Ca A ${stamp}`;
  const bodyA = 'Khổ thơ kiểm duyệt một.\n\nKhổ thơ kiểm duyệt hai có dấu ỹ ỷ ữ.';
  const { workId: workA, revisionId: revA } = await submitPublicWork(author, base, titleA, bodyA);
  const workQueuePage = await call(staff, '/api/v1/staff/moderation/works/queue/page?limit=50');
  assert.equal(workQueuePage.status, 200);
  const caseA = workQueuePage.body.items.find((c) => c.work_id === workA && c.revision_id === revA);
  assert.ok(caseA, 'submitted workA has an open work case in Staff queue');

  // Conclude an extra case, then reuse its public work for the late unpublish below.
  const late = await submitPublicWork(author, base, `[Mẫu] Trả lời muộn ${stamp}`, 'Bài kiểm tra kết quả muộn.');
  const queued = await call(staff, '/api/v1/staff/moderation/works/queue/page?limit=50');
  const lateCase = queued.body.items.find(c => c.work_id === late.workId);
  assert.ok(lateCase, 'second work is queued');
  const conclude = `/api/v1/staff/moderation/works/cases/${lateCase.id}/conclude`;
  await answerAfterLeaving(staff, {
    kind: 'case', tab: 'works', subject: lateCase.id, other: caseA.id, path: conclude, workId: late.workId,
    ready: q('#work-case-claim'),
    send: async (wire) => {
      await staff.click('#work-case-claim');
      await staff.waitFor(q('#work-case-conclude'), 'second case claimed');
      wire.holdResponse = { method: 'POST', suffix: conclude };
      await wire.enable(['*' + conclude]);
      await staff.click('label:has(#work-case-decision-approve)');
      await staff.click('#work-case-conclude');
    },
    checkOther: `document.querySelector('#work-snapshot-body')?.textContent.includes('Khổ thơ kiểm duyệt hai')
      && document.querySelector('#work-case-version')?.textContent.trim() === 'v1'
      && document.querySelector('#work-case-claim')?.getAttribute('aria-disabled') === null
      && !document.querySelector('#work-action-notice')?.textContent.includes('Đã duyệt bài.')`,
  });
  check(true, 'a late case conclusion leaves the next case and its claim action intact');

  const staffWire = new Wire(staff);
  await staff.viewport(1440, 900);
  await staff.goto(origin + '/moderation');
  await staff.waitFor(
    "Boolean(document.querySelector('#automation-mode')) && Boolean(document.querySelector('#mod-tab-works')) && Boolean(document.querySelector('#mod-tab-comments')) && Boolean(document.querySelector('#mod-tab-appeals'))",
    'hub mounts with MOD-14 panel and three source tabs',
  );
  await checkTabs(staff, check, '#mod-tabs', [
    ['mod-tab-works', 'mod-panel'], ['mod-tab-comments', 'mod-panel'], ['mod-tab-appeals', 'mod-panel'],
  ]);
  await checkNoOverflow(staff, '/moderation', check);
  await captureR2(staff, 'hang-cho', [[1440, 920], [390, 1400]]);

  const search = await collectElementAccessibility(staff, '#mod-q');
  check(search.ax.name.includes('đã tải') && await staff.eval("Boolean(document.querySelector('#mod-lookup-form'))"),
    '#880 AC-01: the search names its scope of loaded items and direct UUID lookup is present');
  const reload = await collectElementAccessibility(staff, '#mod-reload');
  check(reload.ax.role === 'button' && reload.ax.name === 'Đọc lại', 'the icon-only refresh button keeps its name');

  await staff.click('#mod-reload');
  await staff.waitFor(`Boolean(document.getElementById('mod-item-case-${caseA.id}'))`, 'caseA rendered in Works tab');

  // Test in-page filter on loaded items, then clear.
  await setInput(staff, '#mod-q', titleA);
  await staff.waitFor(
    `Boolean(document.getElementById('mod-item-case-${caseA.id}')) && document.querySelectorAll('#mod-list > li').length === 1`,
    'in-page filter narrows loaded Works tab items to caseA',
  );
  await setInput(staff, '#mod-q', '');
  await staff.waitFor(`document.querySelectorAll('#mod-list > li').length >= 1`, 'clearing filter restores loaded items');

  // Open caseA, verify snapshot & Back restoration to hub.
  await staff.click(`#mod-item-case-${caseA.id}`);
  await staff.waitFor(
    `location.pathname === '/moderation/cases/${caseA.id}' && document.querySelector('#work-snapshot-body')?.textContent.includes('Khổ thơ kiểm duyệt hai')`,
    'work case detail loads snapshot text and title',
  );
  check(
    staffWire.responses.some((r) => r.path === `/api/v1/staff/moderation/works/cases/${caseA.id}` && r.contentType === 'application/protobuf' && r.cache === 'no-store'),
    '#880 AC-01: Staff moderation case detail negotiates application/protobuf with no-store',
  );
  await staffWire.close();
  await checkCaseReferences(staff, caseA, 'work-case', check);
  assert.ok(await staff.eval("document.querySelector('.vk-admin-case-meta').innerText.includes('…" + caseA.id.slice(-8) + "')"));

  await staff.eval('history.back()');
  await staff.waitFor(
    `location.pathname === '/moderation' && document.querySelector('#mod-tab-works')?.getAttribute('aria-selected') === 'true' && document.activeElement?.id === 'mod-item-case-${caseA.id}'`,
    'Back from work case restores hub tab and row focus',
  );
  check(true, '#880 AC-01: Back restores queue tab and focused item');

  // Unreachable 404 deep links show clean Vietnamese error state without crashing.
  const missingId = '00000000-0000-4000-8000-000000000099';
  for (const [subpath, errId] of [
    [`/moderation/cases/${missingId}`, '#work-case-load-error'],
    [`/moderation/appeals/${missingId}`, '#appeal-load-error'],
    [`/moderation/comments/${missingId}`, '#comment-load-error'],
  ]) {
    await staff.goto(origin + subpath);
    await staff.waitFor(`Boolean(document.querySelector(${JSON.stringify(errId)}))`, `404 deep link ${subpath} renders LoadErrorView`);
  }
  check(true, '#880 AC-01: unreachable case/appeal/comment deep links handle 404 cleanly');

  // ---- AC-02: Real 409 lock contention, reload, takeover, note, release & conclude -----------
  await staff.goto(origin + `/moderation/cases/${caseA.id}`);
  await staff2.goto(origin + `/moderation/cases/${caseA.id}`);
  await staff.waitFor(`Boolean(document.querySelector('#work-case-claim'))`, 'staff sees queued caseA at v1');
  await staff2.waitFor(`Boolean(document.querySelector('#work-case-claim'))`, 'staff2 sees queued caseA at v1');

  // staff claims v1 -> v2
  await staff.click('#work-case-claim');
  await staff.waitFor(
    `document.querySelector('#work-case-version')?.textContent.trim() === 'v2' && Boolean(document.querySelector('#work-case-conclude'))`,
    'staff claimed caseA (v2)',
  );

  // staff2 (still holding stale v1) tries to claim -> real 409 locks actions
  await staff2.click('#work-case-claim');
  await staff2.waitFor(
    `Boolean(document.querySelector('#work-stale-notice button')) && document.querySelector('#work-case-claim')?.getAttribute('aria-disabled') === 'true'`,
    'staff2 stale claim hits 409 and locks actions with StaleBanner',
  );
  check(await staff2.eval(`document.querySelectorAll('#work-case-page .vk-ui-notice').length === 1 &&
    document.querySelector('#work-case-claim').getAttribute('aria-describedby').includes('work-case-stale-note') &&
    document.querySelector('#work-case-stale-note').getBoundingClientRect().height > 0`),
    'a conflict is told once, and the locked button points at the visible reason in its card');
  await staff2.click('#work-stale-notice button');
  await staff2.waitFor(
    `!document.querySelector('#work-stale-notice button') && document.querySelector('#work-case-version')?.textContent.trim() === 'v2' && Boolean(document.querySelector('#work-case-takeover'))`,
    'staff2 reload unlocks at v2 and offers takeover',
  );

  // staff2 takes over (v2 -> v3), adds internal note (v3 -> v4), releases (v4 -> v5)
  await staff2.click('#work-case-takeover');
  await submitReasonDialog(staff2, 'Tiếp quản để rà lại đoạn kết bản gửi duyệt.', {
    title: 'Tiếp quản bài này?', consequence: 'Quản trị Một 880 [Mẫu] sẽ mất lượt duyệt.', label: 'Lý do nội bộ', max: 240,
  }, check);
  await staff2.waitFor(
    `document.querySelector('#work-case-version')?.textContent.trim() === 'v3' && Boolean(document.querySelector('#work-case-release'))`,
    'staff2 took over caseA (v3)',
  );
  await setInput(staff2, '#work-note-input', 'Ghi chú nội bộ #880: đã đối chiếu thể loại.');
  await staff2.click('#work-note-submit');
  await staff2.waitFor(
    `document.querySelector('#work-case-version')?.textContent.trim() === 'v4' && document.querySelector('#work-case-notes')?.textContent.includes('đối chiếu thể loại')`,
    'staff2 saved internal note (v4)',
  );
  assert.ok(await staff2.eval(`document.querySelector('#work-case-claimed-by').textContent === 'Bạn' &&
    document.querySelector('#work-reference').textContent.includes('${principalAdmin2}') &&
    !document.body.innerText.includes('${principalAdmin2}')`));
  await staff2.click('#work-case-release');
  await staff2.waitFor(
    `document.querySelector('#work-case-version')?.textContent.trim() === 'v5' && Boolean(document.querySelector('#work-case-claim'))`,
    'staff2 released caseA back to queued (v5)',
  );

  // staff reloads caseA, tests double-click gate & approves -> revision history records human decision
  await staff.click('#work-case-reload');
  await staff.waitFor(
    `document.querySelector('#work-case-version')?.textContent.trim() === 'v5' && Boolean(document.querySelector('#work-case-claim'))`,
    'staff sees released v5',
  );
  await staff.click('#work-case-claim');
  await staff.waitFor(`Boolean(document.querySelector('#work-case-conclude'))`, 'staff reclaimed caseA (v6)');
  await captureR2(staff, 'ca-tac-pham', [[1440, 1240], [390, 2400]]);
  await checkNoOverflow(staff, '/moderation/cases (claimed decision card)', check);

  const concludeWire = new Wire(staff);
  const concludePath = `/api/v1/staff/moderation/works/cases/${caseA.id}/conclude`;
  concludeWire.hold = { method: 'POST', suffix: concludePath };
  await concludeWire.enable(['*' + concludePath]);
  try {
    // R2 06: an outcome must be picked before "Ghi quyết định" sends anything.
    await staff.click('#work-case-conclude');
    await staff.waitFor(
      "document.querySelector('#work-case-decision')?.getAttribute('aria-invalid') === 'true'",
      'conclude without a choice shows an error and sends nothing',
    );
    check(concludeWire.count('POST', concludePath) === 0, '#927 AC-02: no conclude request before an outcome is picked');
    await staff.click('label:has(#work-case-decision-reject)');
    await staff.waitFor(q('#work-case-reason'), 'reject reveals the policy reason field');
    check(await staff.eval("!document.querySelector('#work-level, .vk-admin-bot-label, #work-reason-kind')"),
      '#1292 AC-06: member case keeps the policy form without bot-specific options');
    await staff.click('#work-case-conclude');
    await staff.waitFor(
      "document.querySelector('#work-case-reason')?.getAttribute('aria-invalid') === 'true'",
      'reject without a reason is blocked client-side',
    );
    check(concludeWire.count('POST', concludePath) === 0, '#927 AC-02: rejection needs a policy reason before sending');
    await staff.click('label:has(#work-case-decision-approve)');
    await staff.waitFor("!document.querySelector('#work-case-reason')", 'approve hides the reason field');
    await staff.click('#work-case-conclude');
    await concludeWire.heldRequest();
    await staff.eval("document.querySelector('#work-case-conclude')?.click()");
    check(concludeWire.count('POST', concludePath) === 1, '#880 AC-02: double-click conclude sends only one request');
    await concludeWire.release();
  } finally {
    await concludeWire.close();
  }
  await staff.waitFor(
    `document.querySelector('#work-case-state')?.textContent.includes('Đã kết luận') && document.querySelector('#work-history-list')?.textContent.includes('approved')`,
    'caseA concluded approved and revision history reflects decision',
  );
  const pubA = await (await fetch(`${base}/api/v1/works/${workA}/publication`)).json().catch(() => null);
  check(pubA && pubA.revision_id === revA, '#880 AC-02: approved workA is now live publicly at exact revision');

  const unpublish = `/api/v1/staff/moderation/works/${late.workId}/unpublish`;
  await answerAfterLeaving(staff, {
    kind: 'work', tab: 'works', subject: late.workId, other: workA, path: unpublish,
    ready: q('#work-unpublish-btn'),
    send: async (wire) => {
      wire.holdResponse = { method: 'POST', suffix: unpublish };
      await wire.enable(['*' + unpublish]);
      await staff.click('#work-unpublish-btn');
      await staff.waitFor(q('#mod-action-reason'), 'unpublish reason');
      await setInput(staff, '#mod-action-reason', 'Thu hồi bài kiểm tra kết quả muộn.');
      await staff.click('#mod-action-confirm');
    },
    checkOther: `document.querySelector('#work-facts')?.textContent.includes('${workA}')
      && document.getElementById('work-correct-reject-${revA}')?.getAttribute('aria-disabled') === null
      && document.querySelector('#work-unpublish-btn')?.getAttribute('aria-disabled') === null
      && !document.querySelector('#work-action-notice')?.textContent.includes('Đã thu hồi bản công khai.')`,
  });
  check(true, 'a late unpublish leaves the next work, correction and unpublish actions intact');

  await botQueue(staff, staff2, origin, revA, principalAuthor, check);
  await botCases(staff, staff2, origin, revA, check);

  // ---- AC-03: Appeal 5m step-up conclusion + Proactive work correction 5m step-up -----------
  const titleB = `[Mẫu] Kiểm duyệt #880 — Phản đối B ${stamp}`;
  const bodyB = 'Khổ thơ chờ từ chối và phản đối #880.';
  // Moderator (non-admin per MOD-10) rejects the work so the author can appeal.
  const appealedWork = async (title, body) => {
    const { workId, revisionId } = await submitPublicWork(author, base, title, body);
    const modQueue = await call(mod, '/api/v1/moderation/works/queue');
    const queued = modQueue.body.find((c) => c.work_id === workId && c.revision_id === revisionId);
    assert.ok(queued, `${title} queued for non-admin moderator`);
    const claimed = await post(mod, `/api/v1/moderation/works/cases/${queued.id}/claim`, {
      expected_version: queued.version,
    });
    assert.equal(claimed.status, 200);
    const concluded = await post(mod, `/api/v1/moderation/works/cases/${queued.id}/conclude`, {
      expected_version: claimed.body.version,
      verdict: 'rejected',
      reason: 'Từ chối mẫu để kiểm thử phản đối #880.',
    });
    assert.equal(concluded.status, 200);
    const state = (await call(author, `/api/v1/works/${workId}/publication/state`)).body;
    const filed = await post(author, `/api/v1/works/${workId}/revisions/${revisionId}/appeals`, {
      expected_decision_version: state.revisions.find((r) => r.revision_id === revisionId).decision_version,
      author_reason: 'Tác giả gửi phản đối: ngữ cảnh văn học hợp lệ.',
    });
    assert.ok(filed.status === 200 || filed.status === 201, `filed appeal status=${filed.status}`);
    return { workId, revisionId, appeal: filed.body.appeal };
  };
  const { workId: workB, revisionId: revB, appeal: appealB } = await appealedWork(titleB, bodyB);
  const { appeal: lateAppeal, workId: lateAppealWork } = await appealedWork(
    `[Mẫu] Kiểm duyệt — Phản đối trả lời muộn ${stamp}`, 'Khổ thơ của phản đối được kết luận muộn.');

  // The conclusion sent again after the step-up answers once the Admin is already on appealB.
  check(ageStaffSessions(10) >= 1, 'aged Staff session past 5m before the late appeal conclusion');
  const lateConclude = `/api/v1/staff/moderation/appeals/${lateAppeal.id}/conclude`;
  await answerAfterLeaving(staff, {
    kind: 'appeal', tab: 'appeals', subject: lateAppeal.id, other: appealB.id, path: lateConclude,
    workId: lateAppealWork,
    ready: "Boolean(document.querySelector('#appeal-reverse'))",
    send: async (wire) => {
      await setInput(staff, '#appeal-message', 'Giữ nguyên quyết định của bài trả lời muộn.');
      await staff.click('#appeal-uphold');
      await staff.waitFor("document.querySelector('#mod-action-dialog')?.open", 'uphold asks first');
      await staff.click('#mod-action-confirm');
      await staff.waitFor("document.querySelector('#reauth-dialog')?.open", 'the aged session asks for a step-up');
      wire.requests.length = 0;
      wire.holdResponse = { method: 'POST', suffix: lateConclude };
      await wire.enable(['*' + lateConclude]);
      await adminReauthDialog(staff, admin1Account, ctx);
    },
    checkOther: `document.querySelector('#appeal-snapshot-body')?.textContent.includes('Khổ thơ chờ từ chối') &&
      Boolean(document.querySelector('#appeal-reverse')) && document.querySelector('#appeal-message')?.value === '' &&
      !document.querySelector('#appeal-status').textContent.includes('Đã giữ nguyên') &&
      !document.querySelector('#appeal-page').textContent.includes('Đã giữ nguyên quyết định.')`,
  });
  check(true, 'a late appeal conclusion stays off the next appeal and leaves the queue');

  // Age staff session > 5m, open appeal from Appeals tab, reverse with 2FA step-up.
  check(ageStaffSessions(10) >= 1, '#880 AC-03: aged Staff session past 5m before appeal conclude');
  await openQueueTab(staff, origin, 'appeals', 'hub ready for appeals tab');
  await staff.waitFor(`Boolean(document.getElementById('mod-item-appeal-${appealB.id}'))`, 'appealB listed in Appeals tab');
  await staff.click(`#mod-item-appeal-${appealB.id}`);
  await staff.waitFor(
    `location.pathname === '/moderation/appeals/${appealB.id}' && Boolean(document.querySelector('#appeal-reverse')) && document.querySelector('#appeal-snapshot-body')?.textContent.includes('Khổ thơ chờ từ chối')`,
    'appeal detail opens with snapshot and Reverse button',
  );
  await checkNoOverflow(staff, '/moderation/appeals/:appeal_id', check);

  // The message to the author is written on the page; a verdict without it opens no dialog.
  await staff.click('#appeal-reverse');
  await staff.waitFor("document.querySelector('#appeal-message')?.getAttribute('aria-invalid') === 'true'", 'a verdict needs the message first');
  check(!(await staff.eval("Boolean(document.querySelector('#mod-action-dialog')?.open)")), '#1353 AC-05: no confirmation before the message to the author');
  await setInput(staff, '#appeal-message', 'Admin đảo quyết định: cho phép công khai bản gửi.');
  await staff.click('#appeal-uphold');
  await says(staff, { title: 'Giữ nguyên quyết định?', consequence: 'Tác giả không phản đối tiếp được.' }, check);
  await dialogFits(staff, 'mod-action-dialog', check);
  await escapeReturnsFocus(staff, 'mod-action-dialog', 'appeal-uphold', check);
  await staff.click('#appeal-reverse');
  await says(staff, { title: 'Đảo quyết định?', consequence: 'Bài công khai ngay nếu tác giả vẫn muốn đăng.' }, check);
  await staff.click('#mod-action-confirm');
  await adminReauthDialog(staff, admin1Account, ctx);
  await staff.waitFor(
    `document.querySelector('#appeal-status')?.textContent.includes('Đã đảo quyết định') && !document.querySelector('#appeal-reverse') && document.querySelector('#appeal-history')?.textContent.includes('appeal_reversed')`,
    'appeal reversed cleanly after step-up with retained concluded view & work history',
  );
  const pubBResp = await fetch(`${base}/api/v1/works/${workB}/publication`);
  check(pubBResp.status === 200, '#880 AC-03: reversed appeal publishes workB publicly');

  // Age session > 5m again, then perform proactive correction on /moderation/works/:workB.
  check(ageStaffSessions(10) >= 1, '#880 AC-03: aged Staff session past 5m before proactive correction');
  await staff.click('#appeal-goto-work');
  await staff.waitFor(
    `location.pathname === '/moderation/works/${workB}' && Boolean(document.getElementById('work-correct-reject-${revB}'))`,
    'workB detail shows proactive correction action on settled revision',
  );
  await checkNoOverflow(staff, '/moderation/works/:work_id', check);
  await staff.click(`#work-correct-reject-${revB}`);
  await submitReasonDialog(staff, 'Sửa sai chủ động #880: rút lại quyết định duyệt ở revision này.', {
    title: 'Đổi quyết định thành từ chối?', consequence: 'Bản đang công khai sẽ bị rút.', label: 'Lời nhắn gửi tác giả', max: 240,
  }, check);
  await adminReauthDialog(staff, admin1Account, ctx);
  await staff.waitFor(
    `document.querySelector('#work-history-list')?.textContent.includes('correct') && document.querySelector('#work-action-notice')?.textContent.includes('Đã đổi quyết định thành từ chối.')`,
    'proactive correction completes after step-up and updates revision history',
  );
  check(
    (await fetch(`${base}/api/v1/works/${workB}/publication`)).status === 404,
    '#880 AC-03: proactive rejection withdraws workB from public view',
  );

  // ---- AC-04: Work post-review unpublish (preserving author work) + Comment queue, A-12 deep
  //      link hide/OP-03 A restore, author-removed refusal, and MOD-12 self-recusal --------
  // Post-review unpublish on public workA:
  await staff.goto(origin + `/moderation/cases/${caseA.id}`);
  await staff.waitFor("Boolean(document.querySelector('#work-case-to-work'))", 'link from the closed case to workA');
  assert.equal(await staff.eval("document.querySelector('#work-reference').open"), false);
  await staff.click('#work-case-to-work');
  await staff.waitFor(`location.pathname === '/moderation/works/${workA}' && Boolean(document.querySelector('#work-unpublish-btn'))`,
    'workA offers post-review unpublish');
  check(await staff.eval(`(() => {
    const code = document.querySelector('#work-public-revision');
    const button = document.querySelector('#work-unpublish-btn');
    const card = button.closest('.vk-admin-divider').getBoundingClientRect();
    const box = button.getBoundingClientRect();
    return code.getClientRects().length === 1 && Math.abs(box.width - card.width) < 1 &&
      document.querySelectorAll('#work-page .vk-ui-button--danger').length === 0;
  })()`), 'the public revision stays on one line and the withdrawal fills its card without a solid red');
  check(true, '#1445 open the work from its closed case without expanding references');
  await staff.click('#work-unpublish-btn');
  await submitReasonDialog(staff, 'Hậu kiểm rút hiển thị công khai #880.', {
    title: 'Thu hồi bản đang công khai?', consequence: 'Tác giả vẫn giữ bài và bản nháp.', label: 'Lời nhắn gửi tác giả', max: 240,
  }, check);
  await staff.waitFor(
    `document.querySelector('#work-action-notice')?.textContent.includes('Đã thu hồi bản công khai') && document.querySelector('#work-history-list')?.textContent.includes('Đã rút khỏi hiển thị công khai')`,
    'workA post-review unpublish recorded in work history',
  );
  check(
    (await fetch(`${base}/api/v1/works/${workA}/publication`)).status === 404,
    '#880 AC-04: workA removed from public endpoint after post-review unpublish',
  );
  const authorWorkAState = await call(author, `/api/v1/works/${workA}/publication/state`);
  const authorWorkADraft = await call(author, `/api/v1/drafts/${workA}`);
  check(
    authorWorkAState.status === 200 && authorWorkADraft.status === 200 && authorWorkADraft.body.document.source.includes('Khổ thơ kiểm duyệt hai'),
    '#880 AC-04: post-review unpublish preserves author work and draft intact',
  );

  // Create & approve public workC for comment lifecycle tests.
  const titleC = `[Mẫu] Kiểm duyệt #880 — Nhận xét C ${stamp}`;
  const { workId: workC, revisionId: revC } = await submitPublicWork(author, base, titleC, 'Nội dung mở bình luận cho #880.');
  const qC = await call(mod, '/api/v1/moderation/works/queue');
  const caseC = qC.body.find((c) => c.work_id === workC && c.revision_id === revC);
  const clC = await post(mod, `/api/v1/moderation/works/cases/${caseC.id}/claim`, { expected_version: caseC.version });
  await post(mod, `/api/v1/moderation/works/cases/${caseC.id}/conclude`, {
    expected_version: clC.body.version,
    verdict: 'approved',
    reason: 'Duyệt tác phẩm để kiểm thử bình luận #880.',
  });

  // Submit 4 comments:
  //  c1 (by author): approved from Admin UI -> deep-link reload (A-12) -> hide -> OP-03 A restore
  //  c2 (by author): author removes self-comment -> Admin sees refusal, NO restore CTA
  //  c3 (by admin2Product): Admin2 opens in Staff -> MOD-12 self-recusal
  const c1Resp = await post(author, `/api/v1/works/${workC}/discussion/comments`, {
    target_id: null,
    body_format: 'plain',
    body: 'Nhận xét c1 từ tác giả cho OP-03 A.',
    command_key: `c1-${stamp}`,
  });
  assert.equal(c1Resp.status, 201);
  const c1Id = c1Resp.body.comment_id;

  const c2Resp = await post(author, `/api/v1/works/${workC}/discussion/comments`, {
    target_id: null,
    body_format: 'plain',
    body: 'Nhận xét c2 để tác giả tự gỡ.',
    command_key: `c2-${stamp}`,
  });
  assert.equal(c2Resp.status, 201);
  const c2Id = c2Resp.body.comment_id;

  const c3Resp = await post(admin2Product, `/api/v1/works/${workC}/discussion/comments`, {
    target_id: null,
    body_format: 'plain',
    body: 'Nhận xét c3 của chính Admin Hai để kiểm tự né MOD-12.',
    command_key: `c3-${stamp}`,
  });
  assert.equal(c3Resp.status, 201);
  const c3Id = c3Resp.body.comment_id;

  //  c4 (by author): approved from Admin UI, answered after the Admin moved on to c3
  const c4Resp = await post(author, `/api/v1/works/${workC}/discussion/comments`, {
    target_id: null,
    body_format: 'plain',
    body: 'Nhận xét c4 được trả lời muộn.',
    command_key: `c4-${stamp}`,
  });
  assert.equal(c4Resp.status, 201);
  const lateDecision = `/api/v1/staff/moderation/comments/${c4Resp.body.comment_id}/decisions`;
  await answerAfterLeaving(staff, {
    kind: 'comment', tab: 'comments', subject: c4Resp.body.comment_id, other: c3Id, path: lateDecision,
    ready: "Boolean(document.querySelector('#comment-approve'))",
    send: async (wire) => {
      wire.holdResponse = { method: 'POST', suffix: lateDecision };
      await wire.enable(['*' + lateDecision]);
      await staff.click('#comment-approve');
    },
    checkOther: `document.querySelector('#comment-reference-list')?.textContent.includes('${c3Id}') &&
      document.querySelector('#comment-approve')?.getAttribute('aria-disabled') === null &&
      !document.querySelector('#comment-mod-page').textContent.includes('Đã duyệt nhận xét.')`,
  });
  check(true, 'a late comment decision stays off the next comment and leaves the queue');

  // Staff opens Comments tab -> clicks c1 -> approves.
  await openQueueTab(staff, origin, 'comments', 'hub ready for comments tab');
  await staff.waitFor(`Boolean(document.getElementById('mod-item-comment-${c1Id}'))`, 'c1 visible in Comments tab');
  await staff.click(`#mod-item-comment-${c1Id}`);
  await staff.waitFor(
    `location.pathname === '/moderation/comments/${c1Id}' && Boolean(document.querySelector('#comment-approve')) && document.querySelector('#comment-body-text')?.textContent.includes('Nhận xét c1')`,
    'c1 opens from comment queue with body and approve CTA',
  );
  check(await staff.eval(`(() => {
    const [approve, reject, remove, facts] = ['#comment-approve', '#comment-reject', '#comment-remove', '#comment-facts']
      .map((id) => document.querySelector(id).getBoundingClientRect());
    return Math.abs(approve.width - reject.width) < 1 && Math.abs(approve.top - reject.top) < 1 &&
      remove.top > approve.bottom && remove.width > approve.width * 2 && facts.top > remove.bottom &&
      facts.left > document.querySelector('#comment-history').getBoundingClientRect().right &&
      document.querySelectorAll('#comment-mod-page .vk-ui-button--danger').length === 0;
  })()`), 'Duyệt and Từ chối share a row, Gỡ bỏ stands below them, and the facts follow in the same column');
  await staff.click('#comment-approve');
  await staff.waitFor(
    `document.querySelector('#comment-status')?.textContent.includes('Đã duyệt') && Boolean(document.querySelector('#comment-hide'))`,
    'c1 approved',
  );

  // A-12 deep-link test: full page reload with empty queue cache still loads history + post-review -> hide -> OP-03 A restore!
  await staff.goto(origin + `/moderation/comments/${c1Id}`);
  await staff.waitFor(
    `document.querySelector('#comment-status')?.textContent.includes('Đã duyệt') && Boolean(document.querySelector('#comment-hide'))`,
    'A-12 deep-link reload resolves approved comment post-review',
  );
  await checkNoOverflow(staff, '/moderation/comments/:comment_id', check);
  // #1353 AC-08: the session ends while the message is being written. The same account finds the
  // text again after signing in, and nothing was sent in between.
  const hideCopy = { title: 'Ẩn nhận xét này?', consequence: 'Có thể khôi phục sau.', label: 'Lời nhắn gửi người viết', max: 500 };
  const unsent = 'Lời nhắn đang viết dở khi phiên hết hạn.';
  await staff.click('#comment-hide');
  await says(staff, hideCopy, check);
  await escapeReturnsFocus(staff, 'mod-action-dialog', 'comment-hide', check);
  const expiryWire = new Wire(staff);
  try {
    check(shortenStaffSessions(admin1Account.email) >= 1, 'scratch Identity set a near-term Staff deadline');
    const readsBefore = await staff.eval("Number(document.querySelector('#admin-session').dataset.reads)");
    await staff.eval("dispatchEvent(new Event('online'))");
    await staff.waitFor(`Number(document.querySelector('#admin-session').dataset.reads) > ${readsBefore}`, 'the shortened deadline is read');
    await staff.click('#comment-hide');
    await says(staff, hideCopy, check);
    await setInput(staff, '#mod-action-reason', unsent);
    await staff.waitFor("document.querySelector('#admin-session')?.dataset.state === 'expired' && document.querySelector('#staff-expired-unsent')?.textContent.trim() === 'Chữ đang viết chưa được gửi.'",
      'the ended session says that the text was not sent');
    check(await staff.eval("document.querySelector('#staff-expired-title')?.textContent.trim() === 'Phiên quản trị đã hết' && !document.querySelector('#comment-body-text')"),
      '#1353 AC-07: an ended session names itself and shows no comment');
    await staff.click('#staff-sign-in-again');
    await staffSignInFull(staff, admin1Account, ctx, 'same account after expiry');
    await staff.waitFor(`location.pathname === '/moderation/comments/${c1Id}' && Boolean(document.querySelector('#comment-hide'))`, 'the same comment after signing in again');
    await staff.click('#comment-hide');
    await staff.waitFor(`document.querySelector('#mod-action-reason')?.value === ${JSON.stringify(unsent)}`, 'the unsent text is back');
    check(expiryWire.count('POST', '/hide') === 0 && !expiryWire.requests.some((r) => r.method === 'POST' && r.path.includes('/comments/')),
      '#1353 AC-08: the unsent text survives the sign-in and is not sent by itself');
  } finally {
    await expiryWire.close();
  }
  await submitReasonDialog(staff, 'Ẩn hậu kiểm thử OP-03 A.', hideCopy, check);
  await staff.waitFor(
    `document.querySelector('#comment-status')?.textContent.includes('Đã ẩn') && Boolean(document.querySelector('#comment-restore'))`,
    'c1 hidden at post-review; OP-03 A restore offered',
  );
  await staff.click('#comment-restore');
  await submitReasonDialog(staff, 'Khôi phục lại nhận xét theo VDR-MODERATION-COMMENT-RESTORE@r1.', {
    title: 'Khôi phục nhận xét này?', label: 'Lý do nội bộ', max: 500,
  }, check);
  await staff.waitFor(
    `document.querySelector('#comment-status')?.textContent.includes('Đã duyệt') && document.querySelector('#comment-history-list')?.textContent.includes('hide') && document.querySelector('#comment-history-list')?.textContent.includes('restore')`,
    'OP-03 A restore restores c1 and preserves append-only hide + restore history',
  );
  check(true, '#880 AC-04: A-12 deep link, post-review hide & OP-03 A restore verified');

  // c2: author self-removes after approve -> Admin sees #comment-op03-removed-notice and NO #comment-restore.
  const c2Queue = await call(staff, '/api/v1/staff/moderation/comments?limit=50');
  assert.equal(c2Queue.status, 200, 'comments queue status');
  const c2Entry = c2Queue.body.items.find((c) => c.comment_id === c2Id);
  assert.ok(c2Entry, 'c2 found in comment queue');
  await post(staff, `/api/v1/staff/moderation/comments/${c2Id}/decisions`, {
    expected_version: c2Entry.version,
    action: 'approve',
    reason: null,
  });
  const delC2 = await call(author, `/api/v1/works/${workC}/discussion/comments/${c2Id}`, { method: 'DELETE' });
  assert.equal(delC2.status, 200);
  await staff.goto(origin + `/moderation/comments/${c2Id}`);
  await staff.waitFor(
    `Boolean(document.querySelector('#comment-op03-removed-notice')) && !document.querySelector('#comment-restore')`,
    'author-removed comment refuses restore under OP-03 A',
  );
  check(true, '#880 AC-04: author-removed comment refuses OP-03 A restore cleanly');

  // c3 (by Admin Hai): the App filters a reviewer's own comments out of their queue (MOD-12),
  // so staff2 never sees c3 while it is pending. Staff (Admin Một) approves it; staff2's deep
  // link then gets 403 moderator_recused from post-review and the UI blocks every action.
  const c3QueueStaff2 = await call(staff2, '/api/v1/staff/moderation/comments?limit=50');
  assert.equal(c3QueueStaff2.status, 200, 'staff2 comments queue status');
  check(
    !c3QueueStaff2.body.items.some((c) => c.comment_id === c3Id),
    '#880 AC-04: own pending comment is absent from staff2 comment queue (MOD-12)',
  );
  await openQueueTab(staff2, origin, 'comments', 'staff2 hub ready for comments tab');
  await staff2.waitFor(
    "document.querySelector('#mod-tab-comments')?.getAttribute('aria-selected') === 'true' && " +
      "document.querySelector('#mod-results .vk-ui-panel, #mod-list') && !document.querySelector('#mod-summary')?.dataset.waiting",
    'staff2 comments tab finished loading',
  );
  check(
    !(await staff2.eval(`Boolean(document.getElementById('mod-item-comment-${c3Id}'))`)),
    '#880 AC-04: staff2 Comments tab does not list own comment (MOD-12)',
  );
  await openQueueTab(staff, origin, 'comments', 'hub ready for c3 approval');
  await staff.waitFor(`Boolean(document.getElementById('mod-item-comment-${c3Id}'))`, 'c3 visible in staff Comments tab');
  await staff.click(`#mod-item-comment-${c3Id}`);
  await staff.waitFor(`Boolean(document.querySelector('#comment-approve'))`, 'c3 approve CTA for staff');
  await staff.click('#comment-approve');
  await staff.waitFor(`document.querySelector('#comment-status')?.textContent.includes('Đã duyệt')`, 'c3 approved by staff');
  await staff2.goto(origin + `/moderation/comments/${c3Id}`);
  await staff2.waitFor(
    `Boolean(document.querySelector('#comment-recused-notice')) && !document.querySelector('#comment-approve')`,
    'staff2 self-recusal notice shown and actions blocked on own comment (MOD-12)',
  );
  check(true, '#880 AC-04: MOD-12 self-recusal enforced in comment UI');

  await overtakenAuthority(staff, {
    Wire, origin, account: admin1Account, adminName: 'Quản trị Một 880 [Mẫu]',
    principal: principalAuthor, name: 'Tác giả 880 [Mẫu]', ctx, check,
  });

  // Last in this isolated phase. Revoke the scratch seat while its draft is visible.
  const revoked = botFixture(revA, 'moderator');
  await staff.goto(origin + '/moderation/cases/' + revoked.id);
  await staff.waitFor(q('#work-case-claim'), 'last bot case');
  await staff.click('#work-case-claim');
  await staff.waitFor(q('#work-verdict-reject'), 'claim before seat loss');
  await staff.click('label:has(#work-verdict-reject)');
  await staff.click('label:has(#work-reason-kind-editorial)');
  await setInput(staff, '#work-author-message', 'Lời nhắn trước khi mất ghế.');
  execFileSync(process.env.VINK_E2E_APP_BIN, ['admin', 'remove', principalAdmin1, 'verify #1292 seat loss'], { stdio: 'pipe' });
  const refusal = new Wire(staff);
  try {
    await staff.click('#work-case-conclude');
    await staff.waitFor("document.querySelector('#admin-session')?.dataset.state === 'ineligible' && !document.querySelector('#work-case-page, #work-author-message')", 'lost seat removes the entire case');
    check(refusal.count('POST', revoked.path + '/conclude') === 1 &&
      refusal.responses.some(r => r.path === revoked.path + '/conclude' && r.status === 403),
      '#1292 AC-05: Staff seat revoked while composing, one refusal clears the case and draft from view');
  } finally { await refusal.close(); }
}

// D5 needs only a submitted, immutable revision. Copy the synthetic submission's content and
// digest into a new work in this phase's dedicated database. No bot credential is issued.
function botFixture(source, level) {
  const db = new URL(process.env.DATABASE_URL);
  assert.equal(db.pathname, '/vink_admin_moderation_scratch_web');
  assert.ok(['127.0.0.1', 'localhost', '[::1]'].includes(db.hostname));
  assert.match(source, /^[0-9a-f-]{36}$/);
  const sql = input => execFileSync('psql', ['-XAtq', '-v', 'ON_ERROR_STOP=1'], {
    env: {
      ...process.env, PGDATABASE: db.pathname.slice(1), PGHOST: db.hostname.replace(/^\[(.*)\]$/, '$1'),
      PGPORT: db.port, PGUSER: decodeURIComponent(db.username), PGPASSWORD: decodeURIComponent(db.password),
    }, encoding: 'utf8', input, stdio: ['pipe', 'pipe', 'pipe'],
  }).trim();
  const bot = createBot('Bản tin Sách mới');
  const work = randomUUID(), rev = randomUUID(), id = randomUUID();
  assert.ok(['admin', 'moderator'].includes(level));
  sql(`
    BEGIN;
    INSERT INTO works(id,owner_id) VALUES ('${work}','${bot}');
    INSERT INTO revisions(id,work_id,title,document,content_hash,created_by)
      SELECT '${rev}','${work}',title,document,content_hash,'${bot}' FROM revisions WHERE id='${source}';
    INSERT INTO work_publications(work_id,audience,lifecycle,generation,intent_revision_id,intent_generation,
        ever_public,public_epoch,policy_version,min_review_level)
      VALUES ('${work}','public','active',2,'${rev}',2,'{}',0,1,'${level}');
    INSERT INTO work_revision_moderation(work_id,revision_id,moderation,decision_version,policy_version,review_level)
      VALUES ('${work}','${rev}','pending',1,1,'moderator');
    INSERT INTO moderation_cases(id,subject_kind,work_id,revision_id,content_digest,decision_version,
        target_content_owner,target_work_owner,origin,version,state)
      SELECT '${id}','work_revision',work_id,id,content_hash,1,'${bot}','${bot}','human_policy',1,'queued'
      FROM revisions WHERE id='${rev}';
    COMMIT;`);
  return {
    id, work, rev, path: `/api/v1/staff/moderation/works/cases/${id}`,
    suspend: () => execFileSync(process.env.VINK_E2E_APP_BIN, ['principal', 'suspend', bot, 'verify #1292'], { stdio: 'pipe' }),
    raise: () => sql(`UPDATE work_publications SET min_review_level='admin' WHERE work_id='${work}'`),
  };
}

async function checkCaseReferences(page, item, scene, check) {
  const nav = await page.eval(`(() => {
    const link = document.getElementById('work-case-to-work');
    return [link.pathname, link.getBoundingClientRect().width > 0, document.querySelector('#work-reference').open];
  })()`);
  assert.deepEqual(nav, ['/moderation/works/' + (item.work_id ?? item.work), true, false]);
  await page.click('#work-reference summary');
  assert.equal(await page.eval("document.querySelector('#work-case-id').textContent"), item.id);
  await narrowIdentity(page, scene, '#work-reference', check);
  await page.click('#work-reference summary');
}

async function caseLayout(page, state, target, check) {
  const failures = [];
  try {
    for (const width of [390, 768, 1280]) for (const scale of [100, 200]) for (const theme of ['light', 'dark']) {
      await page.viewport(width, 900);
      await page.send('Emulation.setEmulatedMedia', { features: [
        { name: 'prefers-color-scheme', value: theme }, { name: 'prefers-reduced-motion', value: 'reduce' },
      ] });
      await page.eval(`document.documentElement.style.fontSize = '${scale}%'`);
      await page.eval('document.fonts.ready.then(() => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r))))');
      const fits = await page.eval(`(() => {
        const root = document.documentElement;
        const owner = document.querySelector('#work-snapshot').getBoundingClientRect();
        const side = document.querySelector('#work-decision').getBoundingClientRect();
        const wide = [...document.querySelectorAll('.vk-admin-bot-case *')].filter(el => {
          const box = el.getBoundingClientRect();
          return box.width > 1 && (box.left < -1 || box.right > root.clientWidth + 1);
        });
        return root.scrollWidth <= innerWidth && !wide.length &&
          (innerWidth === 1280 && '${scale}' === '100' ? side.left >= owner.right : side.top >= owner.bottom);
      })()`);
      if (!fits) failures.push(`${width}/${scale}/${theme}`);
      await page.eval(`document.querySelector('${target}').scrollIntoView({ block: 'center', behavior: 'instant' })`);
      await page.capture(`admin-1292-${state}-${width}x900-${scale}-${theme}`, {
        scenario: '#1292-admin-bot-case', state, target,
        requestedScene: { width, height: 900, scale, theme: 'system' }, emulatedColorScheme: theme,
        boundary: 'Admin CSR · App + Identity + PostgreSQL scratch',
      });
    }
  } finally {
    await page.eval("document.documentElement.style.removeProperty('font-size')");
    await page.send('Emulation.setEmulatedMedia', { features: [] });
    await page.viewport(1440, 900);
  }
  check(!failures.length, `#1292 AC-07: ${state} fits light/dark at 390/768/1280 and 100/200% root text ${failures.join(', ')}`);
}

async function botCases(staff, staff2, origin, source, check) {
  const focus = (page, id) => page.waitFor(`document.activeElement?.id === '${id}'`, 'focus on ' + id);
  const pick = (page, id) => page.click('label:has(#' + id + ')');
  const message = 'Cần dẫn nguồn cho đoạn cuối.';
  const kept = `document.querySelector('#work-author-message')?.value === ${JSON.stringify(message)}`;
  const blocked = `document.querySelector('#work-case-conclude')?.getAttribute('aria-disabled') === 'true' &&
    document.querySelector('#work-case-conclude').getAttribute('aria-describedby')?.includes('work-case-conclude-note') &&
    document.querySelector('#work-case-conclude-note')?.textContent.includes('bot đang bị đình chỉ')`;
  const claim = async (page, item) => {
    await page.goto(origin + '/moderation');
    await page.waitFor(q('#mod-item-case-' + item.id), 'pending bot work in Staff queue');
    await page.click('#mod-item-case-' + item.id);
    await page.waitFor(q('#work-case-claim'), 'bot claim');
    await page.click('#work-case-claim');
    await page.waitFor(q('#work-verdict'), 'bot claimed');
    await focus(page, 'work-actions-title');
  };
  const result = async (page, title) => {
    await page.waitFor(`document.querySelector('#work-actions-title')?.textContent === '${title}'`, title);
    await focus(page, 'work-actions-title');
  };
  const first = botFixture(source, 'admin');
  first.suspend();
  await claim(staff, first);
  check(await staff.eval(`document.querySelector('#work-level').innerText.includes('Cần Admin duyệt') &&
    document.querySelector('#work-decision').innerText.includes('Chỉ Admin có phiên Staff') &&
    document.querySelector('#work-snapshot .vk-admin-bot-label')?.innerText.trim() === 'Bot' &&
    !document.querySelector('#work-case-conclude, #work-reason-kind') &&
    !document.querySelector('#work-snapshot-body').innerText.includes(document.querySelector('#admin-page-title').innerText)`),
    '#1292 AC-02: Staff shows the work floor above a moderator submission, with no preselected verdict');
  await staff.key('Tab');
  await focus(staff, 'work-case-release');
  await staff.key('Tab');
  await focus(staff, 'work-verdict-approve');
  await staff.key('Space');
  await staff.waitFor(blocked, 'suspended approval has linked copy');
  const { nodes } = await staff.send('Accessibility.getFullAXTree');
  check(nodes.some(n => n.role?.value === 'button' && n.name?.value === 'Duyệt và công khai' &&
    n.description?.value.includes('bot đang bị đình chỉ') && n.properties.some(p => p.name === 'disabled' && p.value.value)),
    '#1292 AC-03: the disabled approval and its reason reach Chrome accessibility');
  await checkCaseReferences(staff, first, 'bot-case', check);
  await caseLayout(staff, 'suspended', '#work-approval-block', check);
  await staff.eval("document.querySelector('#work-verdict-approve').focus()");
  await staff.key('ArrowRight');
  await focus(staff, 'work-verdict-reject');
  await staff.waitFor(q('#work-author-message'), 'bot message field after Reject');
  await staff.click('#work-case-conclude');
  await focus(staff, 'work-reason-kind-policy');
  await staff.key('ArrowRight');
  await focus(staff, 'work-reason-kind-editorial');
  await staff.click('#work-case-conclude');
  await focus(staff, 'work-author-message');
  await staff.key('Enter');
  await setInput(staff, '#work-author-message', message);
  await pick(staff, 'work-reason-kind-policy');
  await pick(staff, 'work-reason-kind-editorial');
  await pick(staff, 'work-verdict-approve');
  await staff.waitFor(blocked, 'still suspended');
  await pick(staff, 'work-verdict-reject');
  await staff.waitFor(kept, 'message survives both kinds and both verdicts');
  await staff.click('#work-case-notes summary');
  await setInput(staff, '#work-note-input', 'Ghi chú riêng.');
  await staff.click('#work-note-submit');
  await staff.waitFor(`document.querySelector('#work-case-version')?.textContent === 'v3' && ${kept}`, 'note reload retains the message');
  await caseLayout(staff, 'editorial', '#work-author-message', check);
  await staff.eval("document.querySelector('#work-author-message').focus()");
  await staff.key('Tab');
  await focus(staff, 'work-case-conclude');
  await staff.key('Enter');
  await result(staff, 'Đã từ chối');
  const history = async item => (await call(staff, '/api/v1/staff/moderation/history/works/' + item.work))
    .body.events.filter(e => e.case_id === item.id && e.revision_id === item.rev);
  const decisions = await history(first);
  check(decisions.length === 1 && decisions[0].reason_kind === 'editorial' && decisions[0].reason === message,
    '#1292 AC-03/04: suspended bot rejected once, history contains editorial and only the author message');

  const second = botFixture(source, 'moderator');
  // A routing change must hide, then restore, the same stored review level.
  const held = await post(staff2, second.path + '/claim', { expected_version: 1 });
  assert.equal(held.status, 200);
  const routed = await post(staff2, second.path + '/escalate', { expected_version: held.body.version });
  assert.equal(routed.status, 200);
  await staff.goto(origin + '/moderation/cases/' + second.id);
  await staff.waitFor(q('#work-case-takeover'), 'escalated bot case');
  check(await staff.eval("!document.querySelector('#work-level') && document.querySelector('#work-actions-title').innerText === 'Đã chuyển lên Admin'"),
    '#1292 AC-02: escalated case hides the level');
  await staff.click('#work-case-takeover');
  await staff.waitFor(q('#mod-action-reason'), 'take over escalated case');
  await setInput(staff, '#mod-action-reason', 'Đối chiếu bản gửi.');
  await staff.click('#mod-action-confirm');
  await staff.waitFor(q('#work-case-release'), 'Admin has the escalated case');
  await staff.click('#work-case-release');
  await staff.waitFor(q('#work-case-claim'), 'release without a message');
  check(await staff.eval("document.querySelector('#work-level').innerText.includes('Moderator duyệt được')"),
    '#1292 AC-02: takeover and release preserve the stored level');
  await claim(staff, second);
  await staff.waitFor("document.querySelector('#work-level')?.innerText.includes('Moderator duyệt được')", 'moderator level');
  await pick(staff, 'work-verdict-approve');
  await staff.waitFor("document.querySelector('#work-case-conclude')?.getAttribute('aria-disabled') !== 'true'", 'approval initially enabled');
  second.suspend();
  const late = new Wire(staff);
  try {
    await staff.click('#work-case-conclude');
    await staff.waitFor(blocked, 'standing refreshed after 409');
    await focus(staff, 'work-approval-block');
    check(late.responses.some(r => r.path === second.path + '/conclude' && r.status === 409) &&
      late.count('GET', second.path) === 1 && late.count('POST', second.path + '/conclude') === 1,
    '#1292 AC-03: suspension during review explains the refusal and re-reads without retry');
  } finally { await late.close(); }
  await pick(staff, 'work-verdict-reject');
  await pick(staff, 'work-reason-kind-policy');
  await setInput(staff, '#work-author-message', message);
  const lost = new Wire(staff);
  lost.drop = { method: 'POST', suffix: second.path + '/conclude' };
  await lost.enable(['*' + lost.drop.suffix]);
  try {
    await staff.click('#work-case-conclude');
    await focus(staff, 'work-action-notice');
    await staff.waitFor(`document.querySelector('#work-reconcile')?.innerText.includes('Kiểm tra lại') && ${kept}`, 'lost ACK retains the message');
    await staff.eval("document.querySelector('#work-case-conclude').click()");
    await staff.click('#work-reconcile');
    await result(staff, 'Đã từ chối');
    const events = await history(second);
    check(lost.dropped === 1 && lost.count('POST', second.path + '/conclude') === 1 &&
      events.length === 1 && events[0].reason_kind === 'policy' && await staff.eval(kept),
    '#1292 AC-03/05: rejection committed despite lost response, no replay, message retained');
  } finally { await lost.close(); }

  const race = botFixture(source, 'moderator');
  await claim(staff, race);
  await pick(staff, 'work-verdict-reject');
  await pick(staff, 'work-reason-kind-editorial');
  await setInput(staff, '#work-author-message', message);
  race.raise();
  await staff.click('#work-case-reload');
  await staff.waitFor(`document.querySelector('#work-level')?.innerText.includes('Cần Admin duyệt') &&
    document.querySelector('#work-reason-kind-editorial')?.checked && ${kept}`, 'raised work floor preserves the Admin claim and draft');
  await focus(staff, 'work-actions-title');
  await staff2.goto(origin + '/moderation/cases/' + race.id);
  await staff2.waitFor(q('#work-case-takeover'), 'other Admin sees the same case');
  await staff2.click('#work-case-takeover');
  await submitReasonDialog(staff2, 'Đối chiếu bản gửi trước khi duyệt.', {
    title: 'Tiếp quản bài này?', consequence: 'Quản trị Một 880 [Mẫu] sẽ mất lượt duyệt.', label: 'Lý do nội bộ', max: 240,
  }, check);
  await staff2.waitFor(q('#work-verdict'), 'second Admin owns this case');
  const fence = new Wire(staff);
  try {
    await staff.click('#work-case-conclude');
    await focus(staff, 'work-action-notice');
    await staff.waitFor(`document.querySelector('#work-case-conclude')?.getAttribute('aria-disabled') === 'true' && ${kept}`, 'stale decision locked');
    await staff.eval("document.querySelector('#work-case-conclude').click()");
    await staff.click('#work-reconcile');
    await staff.waitFor(`Boolean(document.querySelector('#work-case-takeover')) && ${kept}`, 'read-only copy after takeover');
    await focus(staff, 'work-actions-title');
    await pick(staff2, 'work-verdict-approve');
    await staff2.click('#work-case-conclude');
    await result(staff2, 'Đã duyệt và công khai');
    await staff.click('#work-case-reload');
    await result(staff, 'Đã duyệt và công khai');
    const events = await history(race);
    check(fence.count('POST', race.path + '/conclude') === 1 && events.length === 1 && events[0].action === 'approve' &&
      await staff.eval(kept + " && !document.querySelector('#work-case-conclude')"),
    '#1292 AC-05/07: second Admin took over and approved once, stale Admin sees the result and keeps unsent text');
    await staff.click('#work-return');
    await staff.waitFor("location.pathname === '/moderation' && document.activeElement?.id === 'mod-heading'", 'Back focuses queue heading after removal');
  } finally { await fence.close(); }

  const opened = await post(staff, '/api/v1/staff/moderation/works/' + race.work + '/revisions/' + race.rev + '/cases', {});
  assert.equal(opened.status, 201);
  await claim(staff, { id: opened.body.case_id });
  await pick(staff, 'work-verdict-reject');
  await staff.waitFor(q('#work-author-message'), 'policy message on public intervention');
  check(await staff.eval("!document.querySelector('#work-reason-kind') && document.querySelector('#work-decision').innerText.includes('vi phạm quy tắc')"),
    '#1292 AC-04: an intervention on the public revision never offers editorial rejection');
}

function scratchSql(input) {
  const db = new URL(process.env.DATABASE_URL);
  assert.equal(db.pathname, '/vink_admin_moderation_scratch_web');
  assert.ok(['127.0.0.1', 'localhost', '[::1]'].includes(db.hostname));
  return execFileSync('psql', ['-XAtq', '-v', 'ON_ERROR_STOP=1'], {
    env: {
      ...process.env, PGDATABASE: db.pathname.slice(1), PGHOST: db.hostname.replace(/^\[(.*)\]$/, '$1'),
      PGPORT: db.port, PGUSER: decodeURIComponent(db.username), PGPASSWORD: decodeURIComponent(db.password),
    }, encoding: 'utf8', input, stdio: ['pipe', 'pipe', 'pipe'],
  }).trim();
}

async function queueLayout(page, state, target, check) {
  const failures = [];
  try {
    for (const width of [390, 768, 1280]) for (const scale of [100, 200]) for (const theme of ['light', 'dark']) {
      await page.viewport(width, 900);
      await page.send('Emulation.setEmulatedMedia', { features: [
        { name: 'prefers-color-scheme', value: theme }, { name: 'prefers-reduced-motion', value: 'reduce' },
      ] });
      await page.eval(`document.documentElement.style.fontSize = '${scale}%'`);
      await page.eval('document.fonts.ready.then(() => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r))))');
      // Resetting the previous scene can start a theme transition that survives
      // reduced-motion emulation. Measure the final colors, even on a slow frame.
      await page.waitFor(
        `!document.querySelector('#mod-work-filters').getAnimations({ subtree: true })
          .some(a => a instanceof CSSTransition && ['color', 'background-color'].includes(a.transitionProperty))`,
        'queue filter colors settle',
      );
      await page.eval(`document.querySelector('${target}').scrollIntoView({ block: '${state === 'mixed' ? 'start' : 'center'}', behavior: 'instant' })`);
      const fits = await page.eval(`(() => {
        const root = document.documentElement;
        const wide = [...document.querySelectorAll('#mod-work-filters *, #mod-list *')].filter(el => {
          const box = el.getBoundingClientRect();
          return box.width > 1 && (box.left < -1 || box.right > root.clientWidth + 1);
        });
        const pill = document.querySelector('.vk-admin-work-card__level[data-kind=warn]');
        const shield = pill.querySelector('svg');
        const size = parseFloat(getComputedStyle(root).fontSize);
        const iconSize = shield.getBoundingClientRect().width;
        const luminance = rgb => {
          const [r, g, b] = rgb.match(/[0-9]+/g).map(channel => {
            const c = Number(channel) / 255;
            return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
          });
          return 0.2126 * r + 0.7152 * g + 0.0722 * b;
        };
        // Quiet facts have no fill of their own: compare with what is painted behind them.
        const behind = el => {
          for (let at = el; at; at = at.parentElement) {
            const color = getComputedStyle(at).backgroundColor;
            if (color !== 'rgba(0, 0, 0, 0)' && color !== 'transparent') return color;
          }
          return 'rgb(255, 255, 255)';
        };
        const legible = [...document.querySelectorAll('#mod-work-filters button, #mod-list .vk-admin-pill, #mod-list .vk-admin-bot-label, #mod-list .vk-admin-work-card__origin, #mod-summary')].every(el => {
          const style = getComputedStyle(el);
          const a = luminance(behind(el)), b = luminance(style.color);
          return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05) >= 4.5;
        });
        return legible && root.scrollWidth <= innerWidth && !wide.length &&
          size === 16 * ${scale} / 100 && matchMedia('(prefers-color-scheme: ${theme})').matches &&
          Boolean(document.querySelector('.vk-admin-bot-label [data-icon=smart-toy]')) &&
          iconSize >= size * 0.85 && iconSize <= size * 1.2 &&
          getComputedStyle(shield.querySelector('path')).fill === getComputedStyle(pill).color;
      })()`);
      if (!fits) failures.push(`${width}/${scale}/${theme}`);
      await page.capture(`admin-1292-queue-${state}-${width}x900-${scale}-${theme}`, {
        scenario: '#1292-admin-bot-queue', state, target,
        requestedScene: { width, height: 900, scale, theme: 'system' }, emulatedColorScheme: theme,
        boundary: 'Admin CSR · App + Identity + PostgreSQL scratch',
      });
    }
  } finally {
    await page.eval("document.documentElement.style.removeProperty('font-size')");
    await page.send('Emulation.setEmulatedMedia', { features: [] });
    await page.viewport(1440, 900);
  }
  check(!failures.length, `#1292 AC-07: queue ${state} fits and chip contrast is at least 4.5:1 in light/dark at 390/768/1280 and 100/200% root text ${failures.join(', ')}`);
}

// D4 / AC-01 (#1292): Bot label, review-level badge, escalated hiding, member origin retention,
// Staff API filtering across multiple pages, empty states, keyboard focus, Back restoration and layout.
async function botQueue(staff, staff2, origin, source, memberAuthor, check) {
  assert.match(source, /^[0-9a-f-]{36}$/);
  assert.match(memberAuthor, /^[0-9a-f-]{36}$/);
  const waitLoaded = (label) => staff.waitFor(
    "document.querySelector('#mod-results .vk-ui-panel, #mod-list') && " +
    "!document.querySelector('#mod-summary')?.dataset.waiting",
    label,
  );
  const pressed = (id) => staff.eval(`document.getElementById('${id}')?.getAttribute('aria-pressed') === 'true'`);
  const listIds = () => staff.eval(`[...document.querySelectorAll('#mod-list > li')].map(li => li.dataset.modItem.replace('case:', ''))`);

  await staff.goto(origin + '/moderation');
  await staff.waitFor(q('#mod-work-filters'), 'D4 work filter chips rendered');
  await waitLoaded('empty unfiltered works queue');
  check(
    await staff.eval("document.querySelector('#mod-results')?.innerText.includes('Không có bài chờ duyệt')"),
    '#1292 AC-01: unfiltered empty queue says Không có bài chờ duyệt',
  );

  // Empty states for bot-only, combined, admin, and moderator filters.
  await staff.click('#mod-filter-bot');
  await waitLoaded('empty bot filter');
  check(
    await staff.eval("document.querySelector('#mod-results')?.innerText.includes('Không có bài của bot đang chờ')"),
    '#1292 AC-01: empty bot filter shows exact copy',
  );
  await staff.click('#mod-filter-level-admin');
  await waitLoaded('empty combined filter');
  check(
    await staff.eval("document.querySelector('#mod-results')?.innerText.includes('Không có bài khớp bộ lọc')"),
    '#1292 AC-01: empty combined filter shows exact copy',
  );
  await staff.click('#mod-results button');
  await staff.waitFor(
    "document.activeElement?.id === 'mod-filter-level-admin' && " +
    "document.getElementById('mod-filter-bot')?.getAttribute('aria-pressed') === 'false' && " +
    "document.getElementById('mod-filter-level-admin')?.getAttribute('aria-pressed') === 'false'",
    'Bỏ lọc clears all chips and focuses Cần Admin duyệt',
  );
  await staff.click('#mod-filter-level-admin');
  await waitLoaded('empty admin filter');
  check(
    await staff.eval("document.querySelector('#mod-results')?.innerText.includes('Không có bài cần Admin duyệt')"),
    '#1292 AC-01: empty admin filter shows exact copy',
  );
  await staff.click('#mod-filter-level-moderator');
  await waitLoaded('empty moderator filter');
  check(
    !(await pressed('mod-filter-level-admin')) && (await pressed('mod-filter-level-moderator')) &&
    await staff.eval("document.querySelector('#mod-results')?.innerText.includes('Không có bài Moderator duyệt được')"),
    '#1292 AC-01: switching level chip clears the other level and shows empty moderator copy',
  );
  await staff.click('#mod-results button');
  await staff.waitFor("document.activeElement?.id === 'mod-filter-level-admin'", 'clear returns focus to admin chip');

  // Seed 36 open cases across 2+ pages (Admin requests limit=25): 30 bot + 6 member.
  const bot = createBot('Bản tin Sách mới');
  const seeded = [];
  const seed = (idx, owner, minLevel, revLevel, state, originKind, title) => {
    const work = randomUUID(), rev = randomUUID(), id = randomUUID();
    const ts = new Date(Date.UTC(2026, 10, 16, 0, 0, idx)).toISOString();
    const safeTitle = title.replace(/'/g, "''");
    seeded.push({ id, work, rev, isBot: owner === bot, isAdminBucket: state === 'escalated' || minLevel === 'admin' || revLevel === 'admin' });
    scratchSql(`
      BEGIN;
      INSERT INTO works(id,owner_id) VALUES ('${work}','${owner}');
      INSERT INTO revisions(id,work_id,title,document,content_hash,created_by)
        SELECT '${rev}','${work}','${safeTitle}',document,content_hash,'${owner}' FROM revisions WHERE id='${source}';
      INSERT INTO work_publications(work_id,audience,lifecycle,generation,intent_revision_id,intent_generation,
          ever_public,public_epoch,policy_version,min_review_level)
        VALUES ('${work}','public','active',2,'${rev}',2,'{}',0,1,'${minLevel}');
      INSERT INTO work_revision_moderation(work_id,revision_id,moderation,decision_version,policy_version,review_level)
        VALUES ('${work}','${rev}','pending',1,1,'${revLevel}');
      INSERT INTO moderation_cases(id,subject_kind,work_id,revision_id,content_digest,decision_version,
          target_content_owner,target_work_owner,origin,version,state,created_at)
        SELECT '${id}','work_revision',work_id,id,content_hash,1,'${owner}','${owner}','${originKind}',1,'${state}','${ts}'
        FROM revisions WHERE id='${rev}';
      COMMIT;`);
    return id;
  };

  try {
    const memberAutoFirst = seed(1, memberAuthor, 'automatic', 'automatic', 'queued', 'evaluator_uncertain', '[Mẫu] Thành viên chờ duyệt 1');
    const memberEsc = seed(2, memberAuthor, 'automatic', 'automatic', 'escalated', 'evaluator_uncertain', '[Mẫu] Thành viên đã chuyển Admin');
    const botAdminRev = seed(3, bot, 'moderator', 'admin', 'queued', 'human_policy', '[Mẫu] Bot cần Admin theo bản gửi');
    const botAdminFloor = seed(4, bot, 'admin', 'moderator', 'queued', 'human_policy', '[Mẫu] Bot cần Admin theo tác phẩm');
    const botEsc = seed(5, bot, 'moderator', 'moderator', 'escalated', 'human_policy', '[Mẫu] Bot đã chuyển Admin');
    const botModIds = [];
    for (let i = 1; i <= 27; i++) {
      botModIds.push(seed(10 + i, bot, 'moderator', 'moderator', 'queued', 'human_policy', `[Mẫu] Bot Moderator ${String(i).padStart(2, '0')}`));
    }
    for (let i = 1; i <= 4; i++) {
      seed(40 + i, memberAuthor, 'automatic', 'automatic', 'queued', 'evaluator_uncertain', `[Mẫu] Thành viên chờ duyệt ${i + 1}`);
    }

    assert.equal(seeded.length, 36);
    for (const [viewer, id] of [[staff, botModIds[0]], [staff2, botModIds[1]]]) {
      const claim = await post(viewer, `/api/v1/staff/moderation/works/cases/${id}/claim`, { expected_version: 1 });
      assert.equal(claim.status, 200);
    }
    await waitLoaded('unfiltered queue before refresh');
    await staff.click('#mod-reload');
    await staff.waitFor(q(`#mod-item-case-${memberAutoFirst}`), 'seeded queue page 1 loaded');

    const cardFacts = (id) => staff.eval(`(() => {
      const el = document.getElementById('mod-item-case-${id}');
      if (!el) return null;
      return {
        bot: el.querySelector('.vk-admin-bot-label')?.textContent.trim() ?? null,
        level: el.querySelector('.vk-admin-work-card__level')?.textContent.trim() ?? null,
        levelKind: el.querySelector('.vk-admin-work-card__level')?.dataset.kind ?? null,
        levelIcon: Boolean(el.querySelector('.vk-admin-work-card__level svg')),
        hold: el.querySelector('.vk-admin-work-card__hold')?.textContent.trim() ?? null,
        origin: el.querySelector('[data-case-origin]')?.textContent.trim() ?? null,
      };
    })()`);

    assert.deepEqual(await cardFacts(memberAutoFirst), {
      bot: null, level: null, levelKind: null, levelIcon: false, hold: null, origin: 'AI chưa chắc chắn',
    });
    assert.deepEqual(await cardFacts(memberEsc), {
      bot: null, level: null, levelKind: null, levelIcon: false, hold: 'Đã chuyển Admin', origin: 'AI chưa chắc chắn',
    });
    assert.deepEqual(await cardFacts(botAdminRev), {
      bot: 'Bot', level: 'Cần Admin duyệt', levelKind: 'warn', levelIcon: true, hold: null, origin: null,
    });
    assert.deepEqual(await cardFacts(botAdminFloor), {
      bot: 'Bot', level: 'Cần Admin duyệt', levelKind: 'warn', levelIcon: true, hold: null, origin: null,
    });
    assert.deepEqual(await cardFacts(botEsc), {
      bot: 'Bot', level: null, levelKind: null, levelIcon: false, hold: 'Đã chuyển Admin', origin: null,
    });
    assert.deepEqual(await cardFacts(botModIds[0]), {
      bot: 'Bot', level: 'Moderator duyệt được', levelKind: 'neutral', levelIcon: false, hold: 'Bạn đang duyệt', origin: null,
    });
    assert.equal((await cardFacts(botModIds[1])).hold, 'Người khác đang duyệt');
    const group = await collectElementAccessibility(staff, '#mod-work-filters');
    assert.equal(group.ax.role, 'group');
    assert.equal(group.ax.name, 'Lọc hàng chờ');
    const link = await collectElementAccessibility(staff, `#mod-item-case-${botAdminRev}`);
    check(link.ax.role === 'link' && link.ax.name.includes('Bản tin Sách mới Bot'),
      '#1292 AC-01: Chrome reads the pen name immediately before Bot in the queue link');
    check(true, '#1292 AC-01/06: queue cards show Bot chip, effective level, hide level on escalated, and keep member origin');

    check(await staff.eval("document.querySelector('#mod-summary').textContent.trim() === '25+ tác phẩm'"),
      'the queue says how many works it shows and that more remain');
    await queueLayout(staff, 'mixed', '#mod-queue-section', check);
    await queueLayout(staff, 'card', '.vk-admin-work-card__level[data-kind=warn]', check);

    // Filter Bot across 2 pages (25 + 5 = 30).
    const expectedBot = seeded.filter(c => c.isBot).map(c => c.id);
    const expectedAdmin = seeded.filter(c => c.isAdminBucket).map(c => c.id);
    const expectedAdminBot = seeded.filter(c => c.isAdminBucket && c.isBot).map(c => c.id);
    const expectedMod = seeded.filter(c => !c.isAdminBucket).map(c => c.id);

    await staff.click('#mod-filter-bot');
    await waitLoaded('bot page 1');
    await staff.waitFor("Boolean(document.querySelector('#mod-more-btn')) && document.querySelectorAll('#mod-list > li').length === 25", 'bot filter page 1 has 25 rows + Load more');
    await setInput(staff, '#mod-q', 'Moderator 27');
    await staff.waitFor("document.querySelector('#mod-results .vk-ui-panel')?.innerText.includes('Không có mục đã tải') && Boolean(document.querySelector('#mod-more-btn'))",
      'a local miss on page one keeps pagination available');
    await staff.click('#mod-more-btn');
    await staff.waitFor(`!document.querySelector('#mod-more-btn') && Boolean(document.getElementById('mod-item-case-${botModIds[26]}'))`, 'bot filter page 2 includes the requested row');
    assert.deepEqual(await listIds(), [botModIds[26]]);
    await setInput(staff, '#mod-q', 'không khớp mục nào');
    await staff.waitFor(q('#mod-results .vk-ui-panel button'), 'local clear action on last page');
    await staff.click('#mod-results .vk-ui-panel button');
    await staff.waitFor("document.activeElement?.id === 'mod-q' && !document.getElementById('mod-q').value && document.querySelectorAll('#mod-list > li').length === 30", 'clear only local query and focus search');
    assert.equal(await pressed('mod-filter-bot'), true);
    assert.deepEqual(await listIds(), expectedBot);
    check(true, '#1292 AC-01: bot filter returns exact 30 cases across 2 pages with no gaps or duplicates');

    // Combine with Cần Admin duyệt (3 bot cases).
    await staff.click('#mod-filter-level-admin');
    await staff.waitFor("document.querySelectorAll('#mod-list > li').length === 3", 'combined admin+bot filter returns 3 rows');
    assert.deepEqual(await listIds(), expectedAdminBot);

    // Turn off Bài của bot -> Cần Admin duyệt returns 4 cases (includes member escalated).
    await staff.click('#mod-filter-bot');
    await staff.waitFor("document.querySelectorAll('#mod-list > li').length === 4", 'admin-only filter returns 4 rows incl. escalated member');
    assert.deepEqual(await listIds(), expectedAdmin);

    // Switch to Moderator duyệt được across 2 pages (25 + 7 = 32).
    await staff.click('#mod-filter-level-moderator');
    await staff.waitFor("Boolean(document.querySelector('#mod-more-btn')) && document.querySelectorAll('#mod-list > li').length === 25", 'moderator filter page 1 has 25 rows');
    assert.equal(await pressed('mod-filter-level-admin'), false);
    await staff.click('#mod-more-btn');
    await staff.waitFor("!document.querySelector('#mod-more-btn') && document.querySelectorAll('#mod-list > li').length === 32", 'moderator filter page 2 loads all 32 rows');
    assert.deepEqual(await listIds(), expectedMod);
    check(await staff.eval("document.querySelector('#mod-summary').textContent.trim() === '32 tác phẩm'"),
      'the last page drops the plus sign');
    check(true, '#1292 AC-01: admin and moderator filters partition the queue across multiple pages');

    // Dispatch several changes in one turn while the previous pages are in flight.
    await staff.eval(`['admin', 'moderator', 'admin'].forEach(level => document.getElementById('mod-filter-level-' + level).click())`);
    await staff.waitFor("document.querySelectorAll('#mod-list > li').length === 4", 'most recent filter wins');
    assert.deepEqual(await listIds(), expectedAdmin);
    await staff.click('#mod-filter-level-moderator');
    await staff.waitFor("document.querySelectorAll('#mod-list > li').length === 25", 'switching back restarts from page one');
    assert.deepEqual(await listIds(), expectedMod.slice(0, 25));

    // Keyboard toggle keeps focus on chip.
    await staff.eval("document.getElementById('mod-filter-level-moderator').focus()");
    await staff.key('Space');
    await staff.waitFor("document.getElementById('mod-filter-level-moderator')?.getAttribute('aria-pressed') === 'false' && document.activeElement?.id === 'mod-filter-level-moderator'", 'Space clears moderator chip keeping focus');
    await staff.key('Tab');
    await staff.waitFor("document.activeElement?.id === 'mod-filter-bot'", 'Tab moves to bot chip');
    await staff.key('Space');
    await staff.waitFor("document.getElementById('mod-filter-bot')?.getAttribute('aria-pressed') === 'true' && document.activeElement?.id === 'mod-filter-bot' && document.querySelectorAll('#mod-list > li').length === 25", 'Space turns on bot chip keeping focus');

    // The status strip grows asynchronously above the queue. Exercise both the
    // normal return and a real response arriving after the row already has focus.
    const rowId = `mod-item-case-${botAdminRev}`;
    const restored = `location.pathname === '/moderation' &&
      document.getElementById('mod-filter-bot')?.getAttribute('aria-pressed') === 'true' &&
      document.activeElement?.id === '${rowId}'`;
    for (const delayed of [false, true]) {
      const before = await staff.eval(`(() => {
        const row = document.getElementById('${rowId}');
        row.scrollIntoView({ block: 'center', behavior: 'instant' });
        row.focus();
        return { y: window.scrollY, top: row.getBoundingClientRect().top };
      })()`);
      assert.ok(before.y > 0);
      await staff.key('Enter');
      await staff.waitFor(`location.pathname === '/moderation/cases/${botAdminRev}' && document.querySelector('#work-level')`,
        'opened bot case from filtered queue');
      const strip = delayed ? new Wire(staff) : null;
      try {
        if (strip) {
          strip.holdResponse = { method: 'GET', suffix: '/api/v1/staff/moderation/automation' };
          await strip.enable(['*' + strip.holdResponse.suffix]);
        }
        await staff.eval('history.back()');
        if (strip) await strip.heldAnswer();
        await staff.waitFor(restored, 'Back preserves active bot filter and row focus');
        if (strip) await strip.releaseAnswer();
        await staff.waitFor("document.querySelector('#automation-status')?.dataset.reading === 'false'", 'queue status after Back');
        await staff.eval('document.fonts.ready.then(() => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r))))');
        const after = await staff.eval(`({ y: window.scrollY, top: document.getElementById('${rowId}').getBoundingClientRect().top })`);
        check(await staff.eval(restored) && Math.abs(after.y - before.y) < 2 && Math.abs(after.top - before.top) < 2,
          `#1292 AC-01/07: Back keeps filter, focus, scroll and row position (delayed=${delayed}, before=${JSON.stringify(before)}, after=${JSON.stringify(after)})`);
      } finally {
        if (strip) await strip.close();
      }
    }

    // Clear bot filter before leaving for subsequent phases.
    await staff.click('#mod-filter-bot');
    await waitLoaded('cleared bot filter');
  } finally {
    if (seeded.length) {
      const ids = seeded.map(c => `'${c.id}'`).join(',');
      const open = scratchSql(`
        UPDATE moderation_cases SET state='closed', close_reason='superseded',
          claimed_by=NULL, claimed_basis_kind=NULL, claimed_basis_grant_id=NULL WHERE id IN (${ids});
        SELECT count(*) FROM moderation_cases WHERE id IN (${ids}) AND state <> 'closed';`);
      assert.equal(open, '0');
    }
  }
}
