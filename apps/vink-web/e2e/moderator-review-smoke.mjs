import { botLabels } from './bot-label-smoke.mjs';
import { confirmTwice, checkPending } from './confirm-dialog.mjs';
// #1298: an appointed Moderator reviews works on Product Web, against the real App, Identity and
// PostgreSQL. LayoutSpec: docs/domains/moderation/product-moderation-layout.md.
//
// The author submits through the public API; every review action goes through the page. Faults drop
// or block real traffic: an answer lost after the server committed, one picture that cannot load.
import { execFileSync } from 'node:child_process';
import { HYDRATED, fill, openAccount, signOut } from './auth-smoke.mjs';
import { savePictures } from './review-images-smoke.mjs';
import { APPEARANCE_SETTLED, collectElementAccessibility } from './visual-evidence.mjs';
import { Wire, call, enter, post } from './publication-author-smoke.mjs';

const NOT_FOUND = '[data-panel="error:not-found"]';
const API = '/api/v1/moderation/works';
const TITLES = {
  approve: 'Đêm mưa bên bến cũ',
  race: 'Thư gửi người trồng cam ở triền đồi phía bắc',
  escalate: 'Chiều cuối năm ở ga nhỏ',
  lost: 'Mùa hoa gạo',
  withdrawn: 'Sương trên đồng muối',
  revoked: 'Tiếng chổi trước sân',
  csr: 'Bến đò không tên',
};
const FILLERS = 52; // one more page than the queue's 50
const REASON = 'Ảnh thứ hai cần ghi rõ nguồn trước khi đăng.';

/** Runs in the author's page: one saved, tagged and submitted work through the public API. */
async function submitWork({ title, body, work }) {
  const send = async (path, method = 'GET', data) => {
    const response = await fetch('/api/v1' + path, {
      method, headers: { 'Content-Type': 'application/json' }, body: data && JSON.stringify(data),
    });
    const json = await response.json();
    if (!response.ok) throw new Error(`${method} ${path} ${response.status} ${json.error?.code}`);
    return json;
  };
  if (!work) {
    const document = { format: 'markdown', source: `# ${title}\n\n${body}` };
    const draft = await send('/drafts', 'POST', { work_id: crypto.randomUUID(), document });
    work = { id: draft.work_id, version: draft.version };
  }
  window.__form ??= (await send('/tags')).tags.find((tag) => tag.label === 'Tản văn').tag_id;
  const tags = await send(`/drafts/${work.id}/tags`);
  const saved = await send(`/drafts/${work.id}/tags`, 'PUT', { expected_version: tags.version, form: window.__form, themes: [] });
  const state = await send(`/works/${work.id}/publication/state`);
  const revision = await send(`/works/${work.id}/snapshots`, 'POST', {
    command_key: crypto.randomUUID(), expected_draft_version: work.version, expected_metadata_version: saved.version,
  });
  const sent = await send(`/works/${work.id}/publication/request-public`, 'POST', {
    command_key: crypto.randomUUID(), expected_generation: state.generation, revision_id: revision.revision_id,
  });
  return { work: work.id, revision: revision.revision_id, generation: sent.generation };
}
const submit = (page, input) => page.eval(`(${submitWork.toString()})(${JSON.stringify(input)})`);

const text = (page, selector) => page.eval(`document.querySelector(${JSON.stringify(selector)})?.innerText ?? ''`);
const focused = (page, id) => page.waitFor(`document.activeElement?.id === '${id}'`, `focus on #${id}`);
const heading = (page, words) =>
  page.waitFor(`document.querySelector('#mod-decision-title')?.innerText === ${JSON.stringify(words)}`, `decision panel “${words}”`);
const choose = (page, value) => page.click(`#mod-verdict label:has([value=${value}])`);
const enabled = (selector) => `(() => { const b = document.querySelector('${selector}');
  return Boolean(b) && !b.disabled && b.getAttribute('aria-disabled') !== 'true'; })()`;
const moderationCalls = (wire) => wire.requests.filter((r) => r.path.includes('/moderation/'));

async function settledQueue(page) {
  await page.waitFor(`${HYDRATED} && document.querySelector('#mod-queue-list') && !document.querySelector('.vk-pending-read')`, 'the review queue');
}

async function openCase(page, base, id) {
  await page.goto(`${base}/moderation/cases/${id}`);
  await page.waitFor(`${HYDRATED} && document.querySelector('#mod-decision-title')`, 'the review page');
}

/** Nothing of the page is wider than the window, and no control is under the touch size. */
const layout = (page) => page.eval(`(() => {
  const root = document.querySelector('dialog[open]') ?? document.querySelector('main');
  const clipped = (el) => { for (let at = el.parentElement; at && at !== document.body; at = at.parentElement)
    if (getComputedStyle(at).overflowX !== 'visible') return true; return false; };
  const wide = [...root.querySelectorAll('*')].filter((el) => {
    const r = el.getBoundingClientRect();
    return r.width > 1 && r.height > 1 && (r.right > innerWidth + 1 || r.left < -1) && !clipped(el);
  }).map((el) => el.id || el.className || el.tagName);
  const small = [...root.querySelectorAll('button, summary, a.vk-ui-button, .vk-ui-segmented label')].filter((el) => {
    const r = el.getBoundingClientRect();
    return el.checkVisibility() && r.width > 0 && (r.height < 43.5 || r.width < 43.5);
  }).map((el) => (el.id || el.innerText || el.className) + ' ' + Math.round(el.getBoundingClientRect().height));
  return { wide: wide.slice(0, 5), small: small.slice(0, 5), page: document.documentElement.scrollWidth <= innerWidth + 1 };
})()`);

async function matrix(page, name, check, sizes = [320, 390, 768, 1280]) {
  const problems = [];
  for (const width of sizes) {
    await page.viewport(width, 900);
    for (const theme of ['light', 'dark']) {
      for (const scale of [100, 200]) {
        await page.eval(`(async () => {
          document.documentElement.dataset.theme = '${theme}';
          document.documentElement.style.fontSize = '${scale}%';
          await document.fonts.ready;
          await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
        })()`);
        await page.waitFor(APPEARANCE_SETTLED, `${name} ${theme} colours settled`);
        const seen = await layout(page);
        if (seen.wide.length || seen.small.length || !seen.page) problems.push({ width, theme, scale, ...seen });
        if (scale === 100 || width === 320) await page.capture(`mod-${name}-${width}-${theme}-${scale}`);
      }
    }
  }
  await page.eval(`(() => { delete document.documentElement.dataset.theme; document.documentElement.style.removeProperty('font-size'); })()`);
  await page.viewport(1280, 900);
  check(problems.length === 0, `${name}: no overflow and full touch targets at ${sizes.join('/')}, light/dark, 100/200% ${problems.length ? JSON.stringify(problems) : ''}`);
}

export async function moderatorReview(author, { args, check, openPage, textContrast }) {
  const { base } = args;
  const csr = process.env.VINK_PRODUCT_CSR;
  const ctx = { args, base, seen: new Set() };
  const isolated = async () => (await author.cdp.send('Target.createBrowserContext', { disposeOnDetach: false })).browserContextId;
  const operator = (...command) => execFileSync(process.env.VINK_E2E_APP_BIN, ['moderator', ...command], { env: process.env, stdio: 'pipe' });
  const context = await isolated();
  const mod = await openPage(context);
  const otherContext = await isolated();
  const other = await openPage(otherContext);
  const stamp = Date.now().toString(36);
  console.log('Moderator review (#1298): one author, two Moderators:');

  // ---- no right: an ordinary not-found and not one moderation request --------------------------
  const id = '33333333-3333-4333-8333-333333333333';
  const noRight = async (page, role) => {
    const wire = new Wire(page);
    for (const path of ['/moderation', `/moderation/cases/${id}`]) {
      await page.goto(base + path);
      await page.waitFor(`${HYDRATED} && document.querySelector('${NOT_FOUND}')`, `${role} sees not found at ${path}`);
    }
    check(moderationCalls(wire).length === 0, `${role}: not found on both addresses with 0 moderation requests`);
    check(!(await page.eval(`Boolean(document.querySelector('a[href="/moderation"]'))`)), `${role}: no entry to the queue`);
    await wire.close();
  };
  await noRight(author, 'guest');
  const principalA = await enter(author, ctx, `tac-gia-${stamp}@vi-du.vn`, 'Hà Vy');
  await noRight(author, 'author');
  const principalM = await enter(mod, ctx, `nguoi-duyet-${stamp}@vi-du.vn`, 'Minh An');
  const principalO = await enter(other, ctx, `nguoi-duyet-hai-${stamp}@vi-du.vn`, 'Trần Bách');
  check(new Set([principalA, principalM, principalO]).size === 3, 'three real principals with separate sessions');
  for (const principal of [principalM, principalO]) operator('appoint', principal, 'never', 'verify web #1298');

  await author.goto(base + '/desk');
  await author.waitFor(HYDRATED, 'the desk');
  const sent = {};
  for (const [key, title] of Object.entries(TITLES)) {
    sent[key] = await submit(author, { title, body: 'Mưa rơi trên mái đò xưa\nNgọn đèn ai thắp cho vừa nhớ thương' });
  }
  // One public work by a person, to stand beside the bot's in the private lists.
  await other.goto(base + '/desk');
  await other.waitFor(HYDRATED, 'the desk of another member');
  const person = await submit(other, { title: 'Nắng bên hiên cũ', body: 'Một chiều nắng ghé hiên nhà.' });
  const reviews = '/api/v1/moderation/works';
  const pending = (await call(mod, reviews + '/queue/page')).body.items.find((c) => c.work_id === person.work);
  const claimed = await post(mod, `${reviews}/cases/${pending.id}/claim`, { expected_version: pending.version });
  const approved = await post(mod, `${reviews}/cases/${pending.id}/conclude`, { expected_version: claimed.body.version, verdict: 'approved' });
  check(approved.status === 200, 'a member work is public');
  await botLabels({ mod, author, other, base, check, source: sent.approve.revision, member: principalA, memberWork: person.work });
  await author.goto(base + '/desk');
  await author.waitFor(HYDRATED, 'the desk after reading');
  const pictures = await author.eval(`(${savePictures.toString()})()`);
  sent.pictures = await submit(author, { work: { id: pictures.work, version: pictures.version } });
  for (let at = 0; at < FILLERS; at += 1) await submit(author, { title: `Bài thứ ${at + 1}`, body: 'Một dòng ngắn.' });
  // A Moderator's own submission waits for somebody else.
  await mod.goto(base + '/desk');
  const own = await submit(mod, { title: 'Bài của người duyệt', body: 'Tự mình không duyệt được.' });
  const readQueue = async (page) => {
    const items = [];
    for (let next = null; next !== undefined;) {
      const { body } = await call(page, `${API}/queue/page${next ? `?cursor=${next}` : ''}`);
      items.push(...body.items);
      next = body.next_cursor ?? undefined;
    }
    return items;
  };
  const queue = await readQueue(mod);
  const ownCase = (await readQueue(other)).find((item) => item.revision_id === own.revision)?.id;
  check(ownCase && !queue.some((item) => item.id === ownCase), 'the queue leaves out the Moderator’s own work, which others can review');
  const caseId = (key) => queue.find((item) => item.revision_id === sent[key].revision)?.id;
  check(Object.keys(sent).every(caseId), 'every submission waits for a person');

  // What the author is told at Bàn viết.
  const authorSees = async (work) => {
    await author.goto(`${base}/desk?review=${work}`);
    await author.waitFor(`document.querySelector('#desk-review-content .vk-review-message')`, 'the author opens the review result');
    return text(author, '#desk-review-content');
  };

  // ---- entry and queue -------------------------------------------------------------------------
  await mod.viewport(1280, 900);
  await mod.goto(base + '/');
  await mod.waitFor(`${HYDRATED} && document.querySelector('nav a[href="/moderation"]')`, 'the entry in the rail');
  const entry = await mod.eval(`(() => {
    const seen = (selector) => [...document.querySelectorAll(selector)].find((el) => el.checkVisibility());
    const review = seen('nav a[href="/moderation"]'), bell = seen('#notification-bell');
    return { above: review.getBoundingClientRect().bottom <= bell.getBoundingClientRect().top + 1, name: review.innerText.trim() || review.getAttribute('aria-label') };
  })()`);
  check(entry.above && entry.name === 'Kiểm duyệt', `the rail has “Kiểm duyệt” above the notifications ${JSON.stringify(entry)}`);
  const wire = new Wire(mod);
  await mod.click('nav a[href="/moderation"]');
  await settledQueue(mod);
  check(!wire.requests.some((r) => r.path.includes('/auth/session')), 'opening the queue adds no session call');
  check(await mod.eval(`document.querySelector('nav a[href="/moderation"][aria-current=page]') !== null`), 'the entry is current');
  const first = `#mod-case-${caseId('approve')}`;
  const card = await text(mod, first);
  check([TITLES.approve, 'Hà Vy', 'Mưa rơi trên mái đò xưa'].every((part) => card.includes(part)), `a card shows title, author and opening lines: ${JSON.stringify(card)}`);
  check(await mod.eval(`!document.querySelector('${first} .vk-ui-bot-badge')`), 'W17 member with robot avatar has no Bot badge');
  check(!card.includes(caseId('approve')) && !/\bca\b|phiên bản/i.test(card), 'a card shows no internal words');
  const count = () => mod.eval(`document.querySelectorAll('#mod-queue-list > li').length`);
  const total = queue.length;
  check(await count() === 50 && total > 50, `the first page holds 50 of ${total}`);
  await matrix(mod, 'queue', check);
  await mod.eval(`scrollTo(0, document.body.scrollHeight)`);
  await mod.waitFor(`document.querySelector('#mod-queue-end')`, 'the rest loads near the end');
  check(wire.count('GET', '/queue/page') === 2, 'the next page loads by itself, once');
  const shown = await mod.eval(`[...document.querySelectorAll('#mod-queue-list > li')].map((li) => li.id.replace('mod-case-', ''))`);
  check(JSON.stringify(shown) === JSON.stringify(queue.map((item) => item.id)), 'both pages show every work once, oldest first');

  const last = queue.at(-1).id;
  await mod.click(`#mod-case-${last} a`);
  await mod.waitFor(`document.querySelector('#mod-decision-title')`, 'the last work opens');
  await mod.eval('history.back()');
  await mod.waitFor(`document.activeElement?.closest('li')?.id === 'mod-case-${last}'`, 'Back returns to the same card');
  check(await count() === total, 'Back keeps the pages already read');

  // ---- the shell never carries private data ------------------------------------------------------
  const shell = await mod.eval(`Promise.all(['/moderation', '/moderation/cases/${caseId('approve')}'].map(async (path) => {
    const r = await fetch(path, { headers: { accept: 'text/html' } });
    return { status: r.status, cache: r.headers.get('cache-control'), robots: r.headers.get('x-robots-tag'), html: await r.text() };
  }))`);
  check(shell.every((r) => r.status === 200 && r.cache.includes('no-store') && r.robots?.includes('noindex') && !Object.values(TITLES).some((t) => r.html.includes(t))),
    'the served HTML is private, not indexed and holds no submitted work');

  // ---- claim, note, release with confirmation, approve with a lost answer ------------------------
  const draft = (await call(author, `/api/v1/drafts/${sent.approve.work}`)).body;
  const changed = await author.eval(`fetch('/api/v1/drafts/${sent.approve.work}', { method: 'PUT', headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ expected_version: ${draft.version}, document: { format: 'markdown', source: '# Nháp mới\\n\\nChữ sửa sau khi gửi.' } }) }).then((r) => r.status)`);
  check(changed === 200, 'the author keeps editing after submitting');
  await openCase(mod, base, caseId('approve'));
  check(!(await text(mod, '#mod-case-manuscript')).includes('Chữ sửa sau khi gửi'), 'the newer draft does not reach the Moderator');
  check((await text(mod, '#mod-case-manuscript')).includes('Ngọn đèn ai thắp'), 'the exact submitted text is readable before claiming');
  await heading(mod, 'Chưa ai duyệt');
  await mod.click('#mod-claim');
  await heading(mod, 'Bạn đang duyệt');
  await focused(mod, 'mod-decision-title');
  check(await mod.eval(`!document.querySelector('#mod-verdict input:checked') && !document.querySelector('#mod-decide')`), 'no verdict is chosen for the Moderator');
  await mod.click('#mod-note-panel summary');
  await fill(mod, '#mod-note', 'Đã xem nguồn ảnh.');
  await mod.click('#mod-note-save');
  await mod.waitFor(`document.querySelector('#mod-note-panel li')?.innerText.includes('Đã xem nguồn ảnh.') && document.querySelector('#mod-note').value === ''`, 'the note is saved');
  await focused(mod, 'mod-note');
  check(await mod.eval(`document.querySelector('#mod-note-panel').open`), 'saving a note keeps the page and its open panel as they were');

  await mod.click('#mod-release');
  await mod.waitFor(`document.querySelector('#mod-confirm')?.open`, 'release asks first');
  await focused(mod, 'mod-confirm-cancel');
  await mod.key('Escape');
  await mod.waitFor(`!document.querySelector('#mod-confirm').open`, 'the question closes');
  await focused(mod, 'mod-release');
  check(wire.count('POST', '/release') === 0, 'closing the question releases nothing');
  await mod.click('#mod-release');
  await mod.waitFor(`document.querySelector('#mod-confirm')?.open`, 'release asks again');
  await wire.enable(['*/api/v1/moderation/*']);
  wire.holdResponse = { method: 'POST', suffix: '/release' };
  await confirmTwice(mod, 'mod-confirm', check);
  await wire.heldAnswer();
  await checkPending(mod, 'mod-confirm', check);
  await wire.releaseAnswer();
  await heading(mod, 'Chưa ai duyệt');
  check(wire.count('POST', '/release') === 1, 'the confirmed release is sent once');

  await mod.click('#mod-claim');
  await heading(mod, 'Bạn đang duyệt');
  await choose(mod, 'approve');
  await fill(mod, '#mod-message', 'Cảm ơn bạn đã gửi bài.');
  await matrix(mod, 'case', check);
  const columns = await mod.eval(`['#mod-case-manuscript', '#mod-case-side'].map((s) => document.querySelector(s).getBoundingClientRect()).map((r) => [r.left, r.right, r.top])`);
  check(columns[1][0] >= columns[0][1], `the decision sits beside the work at 1280px ${JSON.stringify(columns)}`);
  if (textContrast) {
    for (const theme of ['light', 'dark']) {
      await mod.eval(`document.documentElement.dataset.theme = '${theme}'`);
      await mod.waitFor(APPEARANCE_SETTLED, `${theme} colours settled`);
      await textContrast(mod, theme, 'mod-case', ['#mod-decision-title', '#mod-release', '#mod-message-need', '#mod-message-count', '#mod-decide', '#mod-note-panel summary', '.vk-mod-manuscript__head .vk-ui-byline__name']);
    }
    await mod.eval(`delete document.documentElement.dataset.theme`);
  }
  wire.drop = { method: 'POST', suffix: '/conclude' };
  await mod.click('#mod-decide');
  await heading(mod, 'Đã duyệt và công khai');
  check(wire.dropped === 1 && wire.count('POST', '/conclude') === 1, 'a lost answer is settled by reading, not by sending again');
  check((await call(author, `/api/v1/works/${sent.approve.work}/publication`)).status === 200, 'the approved work is public');
  const memberHtml = await (await fetch(base + '/w/' + sent.approve.work)).text();
  const schema = await author.eval(`(() => {
    const doc = new DOMParser().parseFromString(${JSON.stringify(memberHtml)}, 'text/html');
    return JSON.parse(doc.querySelector('script[type="application/ld+json"]').textContent);
  })()`);
  check(schema.author?.['@type'] === 'Person' && schema.author.name === 'Hà Vy' && !memberHtml.includes('vk-ui-bot-badge'),
    '#1289 the same robot avatar leaves the member’s Reader and Person metadata unchanged');
  const told = await authorSees(sent.approve.work);
  check(told.includes('Cảm ơn bạn đã gửi bài.') && !told.includes('Đã xem nguồn ảnh'), 'the author reads the message and never the internal note');
  // #1372 AC-01/02: the author sees the Moderator's public name and picture, and nothing that identifies the account.
  const answered = (await call(author, `/api/v1/works/${sent.approve.work}/publication/review`)).body.decisions.find((item) => item.is_current);
  check(answered.decided_by === 'moderator' && answered.reviewer?.pen_name === 'Minh An' && Object.keys(answered.reviewer).every((key) => ['pen_name', 'avatar'].includes(key)),
    `#1372 the author's review names the Moderator by pen name and picture only ${JSON.stringify(answered.reviewer)}`);
  const signature = await author.eval(`(() => {
    const box = document.querySelector('#desk-review-content .vk-review-responder');
    return { source: box?.dataset.source, text: box?.querySelector('#review-responder')?.innerText.replace(/\\s+/g, ' ').trim(), links: box?.querySelectorAll('a, button').length,
      id: document.documentElement.innerHTML.includes('${principalM}') };
  })()`);
  check(signature.source === 'moderator' && signature.text === 'Minh An Moderator' && signature.links === 0 && !signature.id,
    `#1372 Bàn viết shows Minh An, the role and no link or account ID ${JSON.stringify(signature)}`);

  // ---- pictures gate approval; rejecting shows the result in a dialog ----------------------------
  await wire.close();
  const review = new Wire(mod);
  const blocked = `*/images/${pictures.assets[1]}/content`;
  await mod.send('Network.setBlockedURLs', { urls: [blocked] });
  await openCase(mod, base, caseId('pictures'));
  await mod.click('#mod-claim');
  await heading(mod, 'Bạn đang duyệt');
  await choose(mod, 'approve');
  await mod.waitFor(`document.querySelector('#mod-to-image')`, 'approval explains the missing picture');
  check(!(await mod.eval(enabled('#mod-decide'))) && (await text(mod, '#mod-decision-panel')).includes('Ảnh 2 chưa tải được'), 'a picture that did not load blocks approval and says which');
  await mod.click('#mod-to-image');
  await focused(mod, 'mod-image-1');
  await choose(mod, 'reject');
  check(!(await text(mod, '#mod-decision-panel')).includes('Ảnh 2') && await mod.eval(enabled('#mod-decide')), 'rejecting is not held back by a picture');
  await mod.send('Network.setBlockedURLs', { urls: [] });
  await mod.click('#mod-image-1 button');
  await choose(mod, 'approve');
  await mod.waitFor(enabled('#mod-decide'), 'approval opens once every picture is on screen');
  await mod.click('#mod-image-0 button');
  await mod.waitFor(`document.querySelector('#mod-image-viewer')?.open && document.querySelector('#mod-image-viewer img')?.naturalWidth`, 'the viewer opens');
  await mod.key('ArrowRight');
  await mod.waitFor(`document.querySelector('#mod-image-viewer img')?.src.includes('${pictures.assets[1]}')`, 'the arrow shows the next picture');
  await mod.key('Escape');
  await mod.waitFor(`!document.querySelector('#mod-image-viewer').open`, 'the viewer closes');

  await choose(mod, 'reject');
  await mod.click('#mod-decide');
  await focused(mod, 'mod-message');
  check(review.count('POST', '/conclude') === 0 && (await text(mod, '#mod-decision-panel')).includes('Hãy viết lời nhắn cho tác giả.'), 'a rejection without a message is not sent');
  await fill(mod, '#mod-message', REASON);
  await mod.click('#mod-decide');
  await mod.waitFor(`location.pathname === '/moderation' && document.querySelector('#mod-outcome')?.open`, 'the result opens as a dialog over the queue');
  const outcome = await text(mod, '#mod-outcome');
  check(outcome.includes('Đã từ chối') && outcome.includes(REASON), 'the dialog repeats the message the author receives');
  const close = await mod.eval(`(() => { const b = document.querySelector('#mod-outcome-close'); return { surface: b.dataset.surface, label: b.getAttribute('aria-label') }; })()`);
  check(close.surface === 'tonal' && close.label === 'Đóng', `the dialog closes with the tonal X ${JSON.stringify(close)}`);
  const head = await mod.eval(`(() => {
    const at = (s) => document.querySelector('#mod-outcome ' + s).getBoundingClientRect();
    const [icon, title, x] = [at('.vk-ui-dialog__icon'), at('.vk-ui-dialog__title'), at('#mod-outcome-close')];
    const middle = (r) => r.top + r.height / 2;
    return { row: Math.max(...[icon, title, x].map(middle)) - Math.min(...[icon, title, x].map(middle)) <= 1,
      order: icon.right <= title.left && title.right <= x.left, tone: document.querySelector('#mod-outcome .vk-ui-dialog__icon').dataset.tone,
      filled: getComputedStyle(document.querySelector('#mod-outcome-close')).backgroundColor !== getComputedStyle(document.querySelector('#mod-outcome')).backgroundColor };
  })()`);
  check(head.row && head.order && head.tone === 'danger' && head.filled, `the rejection icon, title and close share one row ${JSON.stringify(head)}`);
  await mod.viewport(320, 844);
  const lines = await mod.eval(`(async () => {
    document.documentElement.style.fontSize = '200%';
    await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
    // The fallback face is narrower than the title's own.
    await document.fonts.ready;
    const node = document.createTreeWalker(document.querySelector('#mod-outcome .vk-ui-dialog__title'), NodeFilter.SHOW_TEXT).nextNode();
    const words = [...node.data.matchAll(/\\S+/g)].map((m) => { const r = document.createRange(); r.setStart(node, m.index); r.setEnd(node, m.index + m[0].length); return r.getClientRects().length; });
    const dialog = document.querySelector('#mod-outcome'), x = document.querySelector('#mod-outcome-close').getBoundingClientRect();
    const fits = dialog.scrollWidth <= dialog.clientWidth && x.right <= dialog.getBoundingClientRect().right;
    document.documentElement.style.fontSize = '';
    return { words, fits };
  })()`);
  check(lines.words.length === 3 && lines.words.every((n) => n === 1) && lines.fits, `no word of the title breaks at 320px and 200%, and the close fits ${JSON.stringify(lines)}`);
  await matrix(mod, 'outcome', check);
  await mod.click('#mod-outcome-close');
  await focused(mod, 'mod-queue-title');
  await mod.waitFor(`document.querySelector('#mod-queue-list') && !document.querySelector('#mod-case-${caseId('pictures')}')`, 'the rejected work left the queue');
  check(review.count('POST', '/conclude') === 1, 'the rejection is sent once');
  const rejected = (await call(author, `/api/v1/works/${sent.pictures.work}/publication/state`)).body;
  check(rejected.revisions[0].moderation === 'rejected' && !rejected.pointer && (await authorSees(sent.pictures.work)).includes(REASON), 'the author reads the rejection and its message; nothing became public');
  await mod.eval('history.back()');
  await mod.waitFor(`location.pathname !== '/moderation'`, 'Back leaves the queue');
  check(!(await mod.eval(`location.pathname.includes('${caseId('pictures')}') || Boolean(document.querySelector('#mod-outcome[open]'))`)), 'Back neither reopens the rejected work nor repeats the dialog');

  // ---- someone else was faster -------------------------------------------------------------------
  await openCase(mod, base, caseId('race'));
  const opened = (await call(other, `${API}/cases/${caseId('race')}`)).body;
  check((await post(other, `${API}/cases/${caseId('race')}/claim`, { expected_version: opened.version })).status === 200, 'another Moderator claims first');
  const claims = review.count('POST', '/claim');
  await mod.click('#mod-claim');
  await heading(mod, 'Người khác đang duyệt');
  check(review.count('POST', '/claim') === claims + 1 && !(await mod.eval(`Boolean(document.querySelector('#mod-verdict, #mod-escalate, #mod-note'))`)), 'the refused claim is explained, not repeated, and gives no controls');
  check(!(await mod.eval(`document.documentElement.innerText.includes('Trần Bách') || document.documentElement.innerHTML.includes('${principalO}')`)), 'who holds the work stays private');

  // ---- escalate ------------------------------------------------------------------------------------
  // The whole path by keyboard.
  await openCase(mod, base, caseId('escalate'));
  const press = async (id, key = 'Enter') => {
    await mod.eval(`document.getElementById('${id}').focus()`);
    await mod.key(key);
  };
  await press('mod-claim');
  await heading(mod, 'Bạn đang duyệt');
  await mod.eval(`document.querySelector('#mod-verdict input[value=approve]').focus()`);
  await mod.key('ArrowRight');
  await mod.waitFor(`document.querySelector('#mod-verdict input[value=reject]').checked`, 'arrows choose the verdict');
  const names = {};
  for (const selector of ['#mod-verdict', '#mod-message', '#mod-decide', '#mod-release']) {
    const seen = await collectElementAccessibility(mod, selector);
    names[selector] = `${seen?.role ?? seen?.ax?.role}|${seen?.name ?? seen?.ax?.name}`;
  }
  check(names['#mod-verdict'].endsWith('|Quyết định') && names['#mod-message'].endsWith('|Lời nhắn gửi tác giả') && names['#mod-decide'].endsWith('|Từ chối') && names['#mod-release'].endsWith('|Thôi duyệt'),
    `assistive technology reads each control by name ${JSON.stringify(names)}`);
  await press('mod-escalate');
  await mod.waitFor(`document.querySelector('#mod-confirm')?.open`, 'escalation asks first');
  await mod.capture('mod-escalate-dialog');
  await focused(mod, 'mod-confirm-cancel');
  await mod.key('Tab');
  await focused(mod, 'mod-confirm-go');
  await mod.key('Enter');
  await heading(mod, 'Đã chuyển lên Admin');
  check(review.count('POST', '/escalate') === 1, 'the escalation is sent once');

  // ---- a rejection whose answer is lost: the case answers 404 and nobody guesses --------------------
  await openCase(mod, base, caseId('lost'));
  await mod.click('#mod-claim');
  await heading(mod, 'Bạn đang duyệt');
  await choose(mod, 'reject');
  await fill(mod, '#mod-message', REASON);
  const concluded = review.count('POST', '/conclude');
  await review.enable(['*/api/v1/moderation/*']);
  review.drop = { method: 'POST', suffix: '/conclude' };
  await mod.click('#mod-decide');
  await mod.waitFor(`location.pathname === '/moderation' && document.querySelector('#mod-outcome')?.open`, 'the lost rejection is reported');
  check((await text(mod, '#mod-outcome')).includes('Có thể lời từ chối đã được ghi') && review.count('POST', '/conclude') === concluded + 1, 'it says what is known and sends nothing again');
  await mod.key('Escape');
  await focused(mod, 'mod-queue-title');

  // ---- a request that never reached the server keeps the typed message ------------------------------
  await openCase(mod, base, caseId('withdrawn'));
  await mod.click('#mod-claim');
  await heading(mod, 'Bạn đang duyệt');
  await choose(mod, 'reject');
  await fill(mod, '#mod-message', REASON);
  review.failBefore = { method: 'POST', suffix: '/conclude' };
  await mod.click('#mod-decide');
  await mod.waitFor(`document.querySelector('#mod-decision-panel').innerText.includes('Chưa gửi được')`, 'an unsent verdict is recognised');
  check(await mod.eval(`document.querySelector('#mod-message').value`) === REASON, 'the message is still there');
  await review.close();

  // ---- the author withdraws while it is being reviewed ------------------------------------------------
  const last404 = new Wire(mod);
  const withdrawn = await author.eval(`fetch('/api/v1/works/${sent.withdrawn.work}/publication/set-private', { method: 'POST',
    headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ command_key: crypto.randomUUID(), expected_generation: ${sent.withdrawn.generation} }) }).then((r) => r.status)`);
  check(withdrawn === 200, 'the author withdraws the submission');
  await mod.click('#mod-decide');
  await mod.waitFor(`location.pathname === '/moderation' && document.querySelector('#mod-outcome')?.open`, 'the withdrawal is reported');
  check((await text(mod, '#mod-outcome')).includes('Bản này không còn chờ duyệt'), 'the dialog says the revision no longer waits');
  await mod.click('#mod-outcome-close');

  // ---- nothing private stays in the browser -----------------------------------------------------------
  const stored = await mod.eval(`JSON.stringify([{ ...localStorage }, { ...sessionStorage }])`);
  check(![...Object.values(TITLES), REASON, 'Đã xem nguồn ảnh'].some((secret) => stored.includes(secret)), 'browser storage holds no reviewed text, message or note');
  await last404.close();

  // ---- the standalone bundle loads this group on demand ------------------------------------------------
  const spa = await openPage(context);
  await spa.goto(csr + '/');
  await spa.waitFor(`document.querySelector('nav a[href="/moderation"]')`, 'the entry in the standalone bundle');
  const wasm = () => spa.eval(`performance.getEntriesByType('resource').map((r) => new URL(r.name).pathname).filter((p) => p.endsWith('.wasm'))`);
  const before = await wasm();
  await spa.click('nav a[href="/moderation"]');
  await spa.waitFor(`document.querySelector('#mod-queue-list')`, 'the queue in the standalone bundle');
  const added = (await wasm()).filter((path) => !before.includes(path));
  // Only the release bundle is split; the development one is a single file.
  const split = await spa.eval(`performance.getEntriesByType('resource').some((r) => new URL(r.name).pathname.endsWith('/__wasm_split.js'))`);
  check(split ? added.length >= 1 && added.length <= 3 : added.length === 0,
    `the ${split ? 'split bundle fetches the review pages only when they open' : 'single development bundle needs no second file'} ${JSON.stringify(added)}`);
  await spa.click(`#mod-case-${caseId('csr')} a`);
  await heading(spa, 'Chưa ai duyệt');
  // This bundle runs on another origin than the public one, so the App refuses its writes.
  const refused = await post(spa, `${API}/cases/${caseId('csr')}/claim`, { expected_version: 1 });
  check(refused.status === 403, `a write from another origin is refused (${refused.status} ${refused.body?.error?.code})`);
  await spa.click('#mod-claim');
  await spa.waitFor(`document.querySelector('#mod-decision-panel').innerText.includes('Chưa ghi được')`, 'the refusal is explained');
  check(await spa.eval(`${enabled('#mod-claim')} && !document.querySelector('${NOT_FOUND}')`), 'a refused claim leaves the work readable and the button ready');

  // ---- mobile entry --------------------------------------------------------------------------------------
  await mod.viewport(390, 844);
  await mod.goto(base + '/me');
  await mod.waitFor(`${HYDRATED} && document.querySelector('#me-moderation-link')?.checkVisibility()`, 'the entry in Tài khoản on a phone');
  await mod.capture('mod-entry-mobile');
  await mod.click('#me-moderation-link');
  await settledQueue(mod);
  check(await mod.eval(`document.querySelector('#mod-queue-back a, a#mod-queue-back')?.checkVisibility()`), 'the phone queue leads back to Tài khoản');
  await mod.viewport(1280, 900);
  await mod.goto(base + '/me');
  await mod.waitFor(HYDRATED, 'account on desktop');
  check(!(await mod.eval(`document.querySelector('#me-moderation-link')?.checkVisibility() ?? false`)), 'the wide account page keeps the entry in the rail only');

  // ---- the right ends during a review ----------------------------------------------------------------------
  await openCase(mod, base, caseId('revoked'));
  operator('revoke', principalM);
  await mod.click('#mod-claim');
  await mod.waitFor(`document.querySelector('${NOT_FOUND}')`, 'a revoked Moderator loses the page');
  check(!(await mod.eval(`document.documentElement.innerText.includes(${JSON.stringify(TITLES.revoked)})`)), 'the submitted text is gone from the page');
  await mod.waitFor(`!document.querySelector('nav a[href="/moderation"]')`, 'the entry goes away with the right');
  await noRight(mod, 'revoked Moderator');

  // ---- an Admin seat alone opens nothing here -----------------------------------------------------------------
  execFileSync(process.env.VINK_E2E_APP_BIN, ['admin', 'add', principalA, 'verify web #1298'], { env: process.env, stdio: 'pipe' });
  await noRight(author, 'Admin seat only');

  // ---- signing out in another tab ends the review ---------------------------------------------------------------
  await openCase(other, base, ownCase);
  const tab = await openPage(otherContext);
  await openAccount(tab, base, 'active');
  await signOut(tab, base);
  await other.eval(`document.querySelector('#mod-claim')?.click()`);
  await other.waitFor(`!document.querySelector('#mod-case-manuscript')`, 'the work leaves the page after a sign-out elsewhere');
  check(!(await other.eval(`document.documentElement.innerText.includes('Tự mình không duyệt được')`)), 'nothing of the work stays after signing out');
}
