// Product Web and v1 Collections across separate native sessions; local outbox and test verdicts.
import { execFileSync } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { holdAnswer } from './auth-browser-network.mjs';
import { EDITOR_READY, fill, HYDRATED } from './auth-smoke.mjs';
import { defaultDocument } from './document.mjs';
import { openStaffSession } from './staff-session.mjs';
import { enter, enterAdmin } from './publication-author-smoke.mjs';

const OWN = '/api/v1/me/collections';
const QUEUE = '/api/v1/staff/moderation/collection-metadata';
const DESK = '/ban-viet/bo-suu-tap';
const HIDDEN = 'Bản nháp không xuất hiện công khai';
const FIRST = 'Ánh đèn đầu ngõ';
const LAST = 'Buổi sớm ngoài hiên';
const NAME = 'Những ngã rẽ có mưa';
const CANDIDATE = 'Chữ mới đang đợi xét — ỹ ỷ ữ ợ';
const UI_CONTEXT = '[data-testid="collection-reader-context"]';
const MEMBER = '.vk-collections__member-title';
const contextHref = (work, id) => `/tac-pham/${work}?bo-suu-tap=${id}`;
const detailHref = (id) => `/bo-suu-tap/${id}`;

async function request(page, path, { method = 'GET', body, principal, key } = {}) {
  const init = { method, cache: 'no-store', headers: {} };
  if (body !== undefined) {
    init.headers['content-type'] = 'application/json';
    init.body = JSON.stringify(body);
  }
  if (principal) init.headers['x-vink-expected-principal'] = principal;
  if (key) init.headers['idempotency-key'] = key;
  if (page.fetch) {
    const response = await page.fetch(path, init);
    return { status: response.status, cache: response.headers.get('cache-control'), etag: response.headers.get('etag'), body: await response.json().catch(() => null) };
  }
  return page.eval(`fetch(${JSON.stringify(path)}, ${JSON.stringify(init)}).then(async r => ({
    status:r.status, cache:r.headers.get('cache-control'), etag:r.headers.get('etag'),
    body:await r.json().catch(() => null)
  }))`);
}

async function accepted(page, path, init, expected = 200) {
  const result = await request(page, path, init);
  if (result.status !== expected) throw new Error(`${init?.method ?? 'GET'} ${path}: expected ${expected}, received ${result.status} ${result.body?.error?.code ?? ''}`);
  return result.body;
}

async function draft(page, title) {
  const created = await accepted(page, '/api/v1/drafts', { method: 'POST' }, 201);
  const saved = await accepted(page, '/api/v1/drafts/' + created.work_id, {
    method: 'PUT', body: { expected_version: created.version, title, document:defaultDocument('Đây là nội dung mẫu đi qua quyền đọc thật.') },
  });
  return { id: created.work_id, version: saved.version };
}

async function publish(author, admin, work, form) {
  const tagsPath = `/api/v1/drafts/${work.id}/tags`;
  const tags = await accepted(author, tagsPath);
  const saved = await accepted(author, tagsPath, { method: 'PUT', body: { expected_version:tags.version, form, themes:[] } });
  const path = `/api/v1/works/${work.id}`;
  const state = await accepted(author, path + '/publication/state');
  const revision = await accepted(author, path + '/snapshots', {
    method: 'POST', body: {
      command_key:randomUUID(), expected_draft_version:work.version, expected_metadata_version:saved.version,
    },
  }, 201);
  await accepted(author, path + '/publication/request-public', { method:'POST', body:{
    command_key:randomUUID(), expected_generation:state.generation, revision_id:revision.revision_id,
  } });
  const queue = await accepted(admin, '/api/v1/staff/moderation/works/queue');
  const item = queue.find(item => item.revision_id === revision.revision_id);
  if (!item) throw new Error('Test publication revision is missing from the real human queue');
  const review = `/api/v1/staff/moderation/works/cases/${item.id}`;
  const claim = await accepted(admin, review + '/claim', { method:'POST', body:{ expected_version:item.version } });
  await accepted(admin, review + '/conclude', { method:'POST', body:{
    expected_version:claim.version, verdict:'approved', reason:'Verdict thử nghiệm #696 dành cho tác phẩm fixture',
  } });
}

function buttonExpression(label) {
  return `[...document.querySelectorAll('main button')].find(b => (b.getAttribute('aria-label') ?? b.innerText).trim() === ${JSON.stringify(label)} && b.checkVisibility() && !b.disabled && b.getAttribute('aria-disabled') !== 'true')`;
}

async function targetButton(page, label) {
  const button = buttonExpression(label);
  await page.waitFor(button, label);
  await page.eval(`(() => {
    document.querySelector('[data-collection-e2e]')?.removeAttribute('data-collection-e2e');
    (${button}).dataset.collectionE2e = 'action';
  })()`);
  return '[data-collection-e2e="action"]';
}

async function choose(page, label) {
  await page.click(await targetButton(page, label));
}

async function assertReader(page, path, expected, excluded) {
  await page.goto(path);
  await page.waitFor(expected, 'authorized Reader projection');
  if (excluded) await page.waitFor(`!document.body.innerText.includes(${JSON.stringify(excluded)})`, 'excluded content');
}

async function documentAt(base, path) {
  const reply = await fetch(base + path, { cache:'no-store' });
  return { status:reply.status, cache:reply.headers.get('cache-control'), html:await reply.text() };
}

function wasmTiming(page) {
  return page.eval(`performance.getEntriesByType('resource')
    .filter(entry => new URL(entry.name).pathname.endsWith('.wasm'))
    .map(entry => ({ bytes:entry.encodedBodySize, transferBytes:entry.transferSize, durationMs:Math.round(entry.duration) }))`);
}

async function checkOwnerTitleBatch(author, { base, owner, work, check }) {
  const name = 'Bộ kiểm tra tựa đề theo lô';
  const receipt = await accepted(author, OWN, { method:'POST', principal:owner, key:randomUUID(),
    body:{ name, description:null } }, 201);
  const path = OWN + '/' + receipt.collection_id;
  const add = id => accepted(author, path + '/commands', { method:'POST', principal:owner, key:randomUUID(),
    body:{ command:'add', work_id:id } });
  await add(work.id);

  const reads = [];
  const record = (event) => {
    if (event.sessionId !== author.sessionId || event.method !== 'Network.requestWillBeSent') return;
    const { request } = event.params;
    const pathname = new URL(request.url).pathname;
    if (request.method === 'GET' && (pathname === path || pathname.startsWith('/api/v1/drafts/'))) {
      reads.push(pathname);
    }
  };
  const open = async (expected) => {
    await author.goto(base + DESK);
    reads.length = 0;
    await choose(author, name);
    await author.waitFor(`[...document.querySelectorAll('${MEMBER}')].map(row => row.innerText).join() ===
      ${JSON.stringify(expected.join())}`, 'the authorized detail renders all visible titles');
    check(reads.length === 1 && reads[0] === path,
      `owner detail at ${expected.length} visible rows makes one GET and zero per-work draft GETs`);
  };

  author.cdp.listeners.push(record);
  try {
    await open([HIDDEN]);

    // Save through the actual editor, then verify the owner detail projects the
    // new title when reopened. This also exercises draft save/return navigation.
    const title = 'Tựa đề riêng lưu từ Editor';
    await author.goto(base + '/ban-viet/' + work.id);
    await author.waitFor(EDITOR_READY, 'real editor opens the collection member draft');
    const before = await accepted(author, '/api/v1/drafts/' + work.id);
    await fill(author, '#draft-title', title);
    const paragraph = '\n\nKhổ thử được giữ nguyên.';
    await author.typeInBody(paragraph);
    await author.click('#save');
    await author.waitStatus('saved');
    const saved = await accepted(author, '/api/v1/drafts/' + work.id);
    check(saved.version > before.version && saved.title === title &&
      saved.document.source === before.document.source + paragraph,
      'Editor saves the new Vietnamese title and exact paragraph to the real App');
    await author.click('#back-to-desk');
    await author.waitFor("location.pathname === '/ban-viet'", 'saved Editor returns to Bàn viết');

    const more = [];
    for (let index = 0; index < 12; index++) {
      const member = `Mục trong lô số ${index + 1}`;
      more.push(member);
      await add((await draft(author, member)).id);
    }
    await open([title, ...more.slice(0, 11)]);
    await choose(author, 'Trang tác phẩm sau');
    await author.waitFor(`[...document.querySelectorAll('${MEMBER}')].map(row => row.innerText).join() ===
      ${JSON.stringify(more[11])}`, 'thirteenth member renders from the same owner response');
    check(reads.length === 1, 'moving to the second owner page issues no title or detail GET');
  } finally {
    author.cdp.listeners = author.cdp.listeners.filter(listener => listener !== record);
  }
}

async function seatAdmin(principal, account, ctx) {
  execFileSync(process.env.VINK_E2E_APP_BIN, ['admin', 'add', principal, 'verify web #696 test-only admin'], { env:process.env, stdio:'pipe' });
  const staff = await openStaffSession(account, ctx);
  const automation = await accepted(staff, '/api/v1/staff/moderation/automation');
  if (automation.mode !== 'paused') {
    await accepted(staff, '/api/v1/staff/moderation/automation/mode', { method:'POST', body:{
      expected_version:automation.version, mode:'paused', reason:'verify web #696 test verdicts only',
    } });
  }
  return staff;
}

async function decide(admin, principal, id, verdict, check) {
  const review = (await accepted(admin, QUEUE)).find(row => row.binding.collection_id === id);
  check(Boolean(review), 'the real admin queue contains the exact pending metadata binding');
  await accepted(admin, QUEUE + '/decisions', { method:'POST', principal, body:{ binding:review.binding, verdict } }, 204);
  return review.binding;
}

export async function collections(author, { args, check, openPage }) {
  const base = args.base;
  const csr = process.env.VINK_COLLECTIONS_CSR;
  const ctx = { args, base, seen:new Set() };
  const isolated = async () => openPage((await author.cdp.send('Target.createBrowserContext', { disposeOnDetach:false })).browserContextId);
  const adminProduct = await isolated();
  const guest = await isolated();
  const standalone = await isolated();
  await author.send('Network.setCacheDisabled', { cacheDisabled:true });
  await standalone.send('Network.setCacheDisabled', { cacheDisabled:true });
  const owner = await enter(author, ctx, 'collections-owner@example.test', 'Tác giả bộ sưu tập');
  const firstHydrateWasm = await wasmTiming(author);
  await author.send('Network.setCacheDisabled', { cacheDisabled:false });
  const { principal: reviewer, staff: adminAccount } =
    await enterAdmin(adminProduct, ctx, 'collections-moderator@example.test', 'Người duyệt thử nghiệm');
  const admin = await seatAdmin(reviewer, adminAccount, ctx);
  const ownHandle = await accepted(author, '/api/v1/me/handle');
  const handle = ownHandle.setup_complete ? ownHandle.handle : (await accepted(author, '/api/v1/me/handle', {
    method:'POST', body:{ principal_id:owner, command_id:randomUUID(), expected_version:ownHandle.version, intent:'setup', handle:'tap-viet-thu' },
  })).handle;
  const form = (await accepted(author, '/api/v1/tags')).tags.find(tag => tag.label === 'Tản văn').tag_id;
  const first = await draft(author, FIRST);
  const hidden = await draft(author, HIDDEN);
  const last = await draft(author, LAST);
  await publish(author, admin, first, form);
  await publish(author, admin, last, form);

  await author.goto(base + '/ban-viet');
  await author.waitFor(`${HYDRATED} && document.querySelector('a[href="${DESK}"]')`, 'real Bàn viết collection entry');
  await author.click(`a[href="${DESK}"]`);
  await choose(author, 'Tạo bộ sưu tập');
  await fill(author, '#new-collection-name', NAME);
  await fill(author, '#new-collection-description', 'Một nhóm tản văn về những buổi mưa ở phố.');
  const lost = await holdAnswer(author, 'POST', OWN);
  await choose(author, 'Tạo bộ');
  check(await lost.held() === 201, 'the actual App commits the create before the simulated lost response');
  await lost.finish(true);
  await choose(author, 'Thử lại thao tác');
  await author.waitFor("document.querySelector('[data-testid=collection-audience]')?.innerText === 'Chỉ mình tôi'", 'private default after idempotent retry');
  const saved = await accepted(author, OWN);
  check(saved.items.length === 1 && saved.items[0].name === NAME, 'the real receipt retry leaves one private collection');
  const id = saved.items[0].collection_id;
  const publicApi = '/api/v1/collections/' + id;
  check((await documentAt(base, detailHref(id))).status === 404, 'private SSR detail is missing');
  check((await request(adminProduct, OWN + '/' + id)).status === 404, 'a second authenticated principal cannot read the owner detail');
  check((await request(adminProduct, '/api/v1/author/works', { principal:owner })).status === 403, 'the picker refuses a crossed confirmed principal');
  const ownerHtml = await author.eval(`fetch('${DESK}', {cache:'no-store'}).then(async reply => ({
    cache:reply.headers.get('cache-control'), html:await reply.text()
  }))`);
  check(ownerHtml.cache === 'no-store' && !ownerHtml.html.includes(NAME) && !ownerHtml.html.includes(id), 'private workbench HTML carries no owner data');

  await choose(author, 'Chọn tác phẩm của tôi');
  for (const title of [FIRST, HIDDEN, LAST]) {
    await choose(author, 'Thêm · ' + title);
    await author.waitFor(`[...document.querySelectorAll('${MEMBER}')].some(row => row.innerText === ${JSON.stringify(title)})`, 'member confirmed from the owner APIs');
  }
  const order = async () => (await accepted(author, OWN + '/' + id)).members.map(member => member.work_id);
  check((await order()).join() === [first.id, hidden.id, last.id].join(), 'new private and public works append in the same order');
  const ax = await author.send('Accessibility.getFullAXTree');
  check(ax.nodes.some(node => node.role?.value === 'button' && node.name?.value === 'Lên · ' + LAST),
    'the rendered accessibility tree names the reorder button and its work');
  await author.eval(`(() => {
    const rows = document.querySelectorAll('.vk-collections__member:has(.vk-collections__grip)');
    const payload = new DataTransfer();
    rows[2].querySelector('.vk-collections__grip').dispatchEvent(new DragEvent('dragstart',{bubbles:true,dataTransfer:payload}));
    rows[1].dispatchEvent(new DragEvent('drop',{bubbles:true,cancelable:true,dataTransfer:payload}));
  })()`);
  await author.waitFor(`[...document.querySelectorAll('${MEMBER}')][1]?.innerText === ${JSON.stringify(LAST)}`, 'browser drag events reorder through the real App');
  await choose(author, 'Xuống · ' + LAST);
  await author.waitFor(`[...document.querySelectorAll('${MEMBER}')][2]?.innerText === ${JSON.stringify(LAST)}`, 'restore order for keyboard test');
  const up = await targetButton(author, 'Lên · ' + LAST);
  await author.eval(`document.querySelector('${up}').focus()`);
  await author.key('Enter');
  await author.waitFor(`[...document.querySelectorAll('${MEMBER}')][1]?.innerText === ${JSON.stringify(LAST)}`, 'keyboard move is rendered after confirmed reorder');
  await author.waitFor("document.activeElement?.getAttribute('aria-label')?.startsWith('Lên')", 'keyboard reorder preserves focus on the member action');
  const touch = await targetButton(author, 'Xuống · ' + LAST);
  await author.viewport(390, 900);
  await author.send('Emulation.setTouchEmulationEnabled', { enabled:true, maxTouchPoints:1 });
  const point = await author.eval(`(() => { const el = document.querySelector('${touch}'); el.scrollIntoView({block:'center'}); const r=el.getBoundingClientRect(); return {x:r.x+r.width/2,y:r.y+r.height/2}; })()`);
  await author.send('Input.dispatchTouchEvent', { type:'touchStart', touchPoints:[point] });
  await author.send('Input.dispatchTouchEvent', { type:'touchEnd', touchPoints:[] });
  await author.waitFor(`[...document.querySelectorAll('${MEMBER}')][2]?.innerText === ${JSON.stringify(LAST)}`, 'touch move is persisted');
  await author.send('Emulation.setTouchEmulationEnabled', { enabled:false });
  // A historical receipt acknowledges the original reorder; a second tab is free to write
  // a newer order before retry. Fail only the first real response, after App committed it.
  const sibling = await openPage();
  await sibling.goto(base + '/health/live');
  await author.send('Page.bringToFront');
  const commands = OWN + '/' + id + '/commands';
  const intents = [];
  const recordIntent = (event) => {
    if (event.sessionId !== author.sessionId || event.method !== 'Network.requestWillBeSent') return;
    const { request } = event.params;
    if (new URL(request.url).pathname !== commands || request.method !== 'POST') return;
    const key = Object.entries(request.headers).find(([name]) => name.toLowerCase() === 'idempotency-key')?.[1];
    intents.push({ key, payload:request.postData });
  };
  author.cdp.listeners.push(recordIntent);
  try {
    const answer = await holdAnswer(author, 'POST', commands);
    await choose(author, 'Lên · ' + LAST);
    check(await answer.held() === 200, 'the App commits a reorder before CDP drops its answer');
    const committed = await accepted(sibling, OWN + '/' + id);
    check(committed.members.map(member => member.work_id).join() === [first.id,last.id,hidden.id].join(),
      'another tab reads the committed first order while the first reply is held');
    await accepted(sibling, commands, { method:'POST', principal:owner, key:randomUUID(), body:{
      command:'reorder', expected_order_version:committed.order_version, work_ids:[hidden.id,first.id,last.id],
    } });
    await answer.finish(true);
    await choose(author, 'Thử lại thao tác');
    await author.waitFor(`[...document.querySelectorAll('${MEMBER}')].map(row => row.innerText).join() ===
      ${JSON.stringify([HIDDEN,FIRST,LAST].join())}`, 'receipt retry reads and renders the newer order from another tab');
    const current = await accepted(sibling, OWN + '/' + id);
    check(intents.length === 2 && Boolean(intents[0].key && intents[0].payload) &&
      intents[0].key === intents[1].key && intents[0].payload === intents[1].payload &&
      current.order_version === committed.order_version + 1,
      'retry repeats the exact key and payload, with one newer committed order and no restoration');
  } finally {
    author.cdp.listeners = author.cdp.listeners.filter(listener => listener !== recordIntent);
  }
  await sibling.send('Page.close');

  await author.send('Emulation.setEmulatedMedia', { features:[{name:'prefers-color-scheme',value:'light'}] });
  await author.eval("document.querySelector('#collection-members-title').scrollIntoView({block:'start'})");
  check(await author.eval(`(() => {
    const list = document.querySelector('#collection-members-title ~ ol');
    const heights = Array.from(list.querySelectorAll('.vk-collections__actions button'), button => button.getBoundingClientRect().height);
    return parseFloat(getComputedStyle(list).paddingInlineStart) >= 20 && heights.length === 9 && heights.every(height => height >= 44);
  })()`), 'the mobile ordered list has room for markers and 44px move/remove targets');
  await author.capture('collections-owner-mobile-light', { scenario:'collections-owner', boundary:'Product Web, App, Identity, PostgreSQL; CDP touch' });

  await author.goto(base + '/toi');
  await author.waitFor("document.querySelector('#page-text')", 'actual Appearance controls');
  await author.click('#page-theme label:has([value="dark"])');
  await author.click('#page-text label:has([value="150"])');
  await author.waitFor("document.documentElement.dataset.theme === 'dark' && document.documentElement.dataset.text === '150'", 'dark theme and large text set through Tài khoản');
  await author.viewport(320, 850);
  await author.goto(base + DESK);
  await choose(author, NAME);
  await author.waitFor("document.querySelector('#edit-collection-name') && document.documentElement.dataset.text === '150'", 'large text persists on the owner route');
  check(await author.eval('document.documentElement.scrollWidth <= innerWidth + 1'), 'owner form and controls reflow at the real 150% setting');
  await author.eval("document.querySelector('#edit-collection-heading').scrollIntoView()");
  await author.capture('collections-owner-mobile-dark-150', {
    scenario:'collections-owner', boundary:'Product Web, App, Identity, PostgreSQL; real appearance controls',
    textScaleLane:'app-appearance-control', textScale:150,
  });
  await author.eval("document.documentElement.style.fontSize = '200%'");
  await author.waitFor("getComputedStyle(document.documentElement).fontSize === '32px'", '200% geometry stress');
  check(await author.eval(`document.documentElement.scrollWidth <= innerWidth + 1 &&
    [...document.querySelectorAll('.vk-collections__form input, .vk-collections__form textarea')].every(el => {
      const rect = el.getBoundingClientRect();
      return rect.left >= 0 && rect.right <= innerWidth + 1;
    })`), 'owner edit reflows at 320 CSS px and 200% text');
  await author.capture('collections-owner-mobile-dark-200', {
    scenario:'collections-owner-stress', boundary:'Product Web browser DOM geometry override',
    textScaleLane:'dom-override-geometry-only', textScale:200,
  });
  await author.eval("document.documentElement.style.removeProperty('font-size')");
  await author.viewport(1280, 1000);

  await choose(author, 'Gửi duyệt để công khai');
  await author.waitFor("document.querySelector('[data-testid=collection-audience]')?.innerText.startsWith('Chờ kiểm duyệt')", 'pending owner message');
  check((await request(author, QUEUE)).status === 401, 'the author’s Product cookie cannot read the Staff collection queue');
  check((await request(adminProduct, QUEUE)).status === 401, 'the same seated account needs its Staff cookie for the queue');
  check((await request(adminProduct, '/api/v1/moderation/collection-metadata')).status === 404, 'the old queue path is retired');
  check((await request(author, publicApi)).status === 404, 'pending is absent even when the caller owns the collection');
  const originalBinding = await decide(admin, reviewer, id, 'approve', check);
  await guest.goto(base + detailHref(id));
  await guest.waitFor(`${HYDRATED} && document.querySelector('#collection-title')?.innerText === ${JSON.stringify(NAME)}`, 'approved public collection');
  await guest.viewport(1280, 900);
  await guest.send('Emulation.setEmulatedMedia', { features:[{name:'prefers-color-scheme',value:'light'}] });
  check(await guest.eval('document.documentElement.scrollWidth <= innerWidth + 1'), 'public collection fits the desktop viewport');
  await guest.capture('collections-detail-desktop-light', { scenario:'collections-detail', boundary:'Product Web SSR/hydration, App and PostgreSQL' });
  const html = await documentAt(base, detailHref(id));
  check(html.status === 200 && html.cache === 'no-store' && html.html.includes(FIRST) && !html.html.includes(HIDDEN) && !html.html.includes(hidden.id), 'SSR body and hydration payload contain only readable work facts');
  const wire = await request(guest, publicApi);
  check(wire.cache === 'no-store' && wire.etag === null && wire.body.readable_count === 2 && wire.body.members.items.map(item => item.work_id).join() === [first.id,last.id].join(), 'the shared public wire projection is bounded and filtered');
  const profile = await documentAt(base, '/@' + handle);
  check(profile.status === 200 && profile.html.includes(NAME), 'the authorized collection is rendered on its author profile');
  const selectedHtml = await documentAt(base, contextHref(first.id, id));
  check(selectedHtml.status === 200 && selectedHtml.cache === 'no-store' &&
    selectedHtml.html.includes('Bài 1 / 2') && selectedHtml.html.includes(contextHref(last.id,id)) &&
    !selectedHtml.html.includes(hidden.id), 'no-JS SSR Reader matches the authorized filtered context');
  const unknownContext = randomUUID();
  const invalidHtml = await documentAt(base, contextHref(first.id, unknownContext));
  check(invalidHtml.status === 200 && !invalidHtml.html.includes(unknownContext) &&
    !invalidHtml.html.includes('data-testid="collection-reader-context"'), 'invalid SSR context publishes no requested ID or navigation');
  await guest.click(`a[href="${contextHref(first.id, id)}"]`);
  await guest.waitFor(`location.search.includes(${JSON.stringify(id)}) && document.querySelector('${UI_CONTEXT}')?.innerText.includes('Bài 1 / 2')`, 'hydrated Reader selected context');
  await guest.click(`${UI_CONTEXT} a[rel=next]`);
  await guest.waitFor(`location.pathname.endsWith(${JSON.stringify(last.id)}) && document.querySelector('${UI_CONTEXT}')?.innerText.includes('Bài 2 / 2')`, 'next skips the private draft');
  check(await guest.eval(`document.querySelector('${UI_CONTEXT} a[rel=prev]')?.getAttribute('href') === ${JSON.stringify(contextHref(first.id,id))}`), 'previous remains in that same context');
  await assertReader(guest, base + '/tac-pham/' + first.id, `document.querySelector('#collections-title')?.innerText === 'Bộ sưu tập liên quan'`);
  check(await guest.eval(`!document.querySelector('${UI_CONTEXT}')`), 'standalone Reader does not choose a collection');

  await standalone.send('Emulation.setEmulatedMedia', { features:[{ name:'prefers-color-scheme', value:'dark' }, { name:'prefers-reduced-motion', value:'reduce' }] });
  await standalone.viewport(320, 850);
  await assertReader(standalone, csr + contextHref(first.id,id), `document.documentElement.dataset.renderMode === 'csr' && document.querySelector('${UI_CONTEXT}')?.innerText.includes('Bài 1 / 2')`, HIDDEN);
  await standalone.eval("document.documentElement.style.fontSize = '150%'; document.querySelector('[data-testid=collection-reader-context]').scrollIntoView({block:'center'})");
  check(await standalone.eval('document.documentElement.scrollWidth <= innerWidth + 1'), 'dark narrow Reader reflows at 150% root font override');
  await standalone.capture('collections-reader-csr-mobile-dark', { scenario:'collections-reader', boundary:'standalone CSR, real App, PostgreSQL; CDP media and root-font override' });

  // Revoke a public work without touching collection membership. The visible index/count must
  // change both in a fresh server document and on a mounted Reader when its tab wakes.
  const lastStatePath = `/api/v1/works/${last.id}/publication`;
  const lastState = await accepted(author, lastStatePath + '/state');
  await accepted(author, lastStatePath + '/set-private', {
    method:'POST', body:{ command_key:randomUUID(), expected_generation:lastState.generation },
  });
  const filtered = await accepted(guest, publicApi);
  check(filtered.readable_count === 1 && filtered.members.items[0]?.work_id === first.id, 'withdrawing a work removes it and updates counts immediately');
  await standalone.send('Page.bringToFront');
  await standalone.eval("window.dispatchEvent(new Event('focus'))");
  await standalone.waitFor(`document.querySelector('${UI_CONTEXT}')?.innerText.includes('Bài 1 / 1') &&
    !document.querySelector('${UI_CONTEXT} a[rel=next]')`, 'mounted standalone Reader removes the revoked next link after revalidation');

  await author.waitFor("document.querySelector('#edit-collection-name')", 'owner edit field');
  await fill(author, '#edit-collection-name', CANDIDATE);
  await choose(author, 'Lưu tên và mô tả');
  await author.waitFor("document.querySelector('[data-testid=collection-audience]')?.innerText.startsWith('Đang ẩn')", 'owner sees the withdrawn baseline after metadata edit');
  const withdrawn = await documentAt(base, detailHref(id));
  check(withdrawn.status === 404 && !withdrawn.html.includes(NAME) && !withdrawn.html.includes(CANDIDATE), 'edited metadata withdraws the whole public projection');
  check((await request(admin, QUEUE + '/decisions', { method:'POST', principal:reviewer, body:{ binding:originalBinding, verdict:'approve' } })).status === 409, 'stale approval cannot restore the collection');
  await assertReader(guest, base + contextHref(first.id,id), "document.querySelector('#reader-paper')", NAME);
  check(await guest.eval(`!document.querySelector('${UI_CONTEXT}')`), 'closed context falls back to independent Reader');

  await choose(author, 'Gửi duyệt để công khai');
  await author.waitFor("document.querySelector('[data-testid=collection-audience]')?.innerText.startsWith('Chờ kiểm duyệt')", 'edited metadata is pending before the reviewer concludes');
  await decide(admin, reviewer, id, 'reject', check);
  await choose(author, 'Tải lại trạng thái');
  await author.waitFor("document.querySelector('[data-testid=collection-audience]')?.innerText === 'Tên hoặc mô tả chưa được duyệt'", 'author sees real rejection');
  await choose(author, 'Chuyển về Chỉ mình tôi');
  await author.waitFor("document.querySelector('[data-testid=collection-audience]')?.innerText === 'Chỉ mình tôi'", 'author withdrawal confirmed');
  await choose(author, 'Bỏ khỏi bộ · ' + HIDDEN);
  await author.waitFor(`![...document.querySelectorAll('${MEMBER}')].some(row => row.innerText === ${JSON.stringify(HIDDEN)})`, 'member removal');
  await choose(author, 'Xóa bộ sưu tập');
  await choose(author, 'Xác nhận xóa bộ');
  await author.waitFor("document.querySelector('main').innerText.includes('Bạn chưa có bộ sưu tập.')", 'owner list reload after delete');
  check((await request(author, OWN + '/' + id)).status === 404 && (await request(author, '/api/v1/drafts/' + hidden.id)).status === 200
    && (await request(guest, '/api/v1/works/' + first.id + '/publication')).status === 200, 'deleting a collection preserves its WorkIds and publication independently');
  await checkOwnerTitleBatch(author, { base, owner, work:hidden, check });
  // Approved empty is a valid 200. More than one API page exercises cursor, sort and the
  // bounded browser load against a real database. The backend query plan is measured separately.
  const corpus = [];
  for (let index = 0; index < 21; index++) {
    const receipt = await accepted(author, OWN, { method:'POST', principal:owner, key:randomUUID(),
      body:{ name:`Tập thử nghiệm ${String(index + 1).padStart(2, '0')}`, description:null } }, 201);
    const item = await accepted(author, OWN + '/' + receipt.collection_id);
    await accepted(author, OWN + '/' + receipt.collection_id + '/commands', { method:'POST',
      principal:owner, key:randomUUID(), body:{ command:'request_public', expected_metadata_version:item.metadata_version } });
    await decide(admin, reviewer, receipt.collection_id, 'approve', check);
    corpus.push(receipt.collection_id);
  }
  const empty = await documentAt(base, detailHref(corpus[0]));
  check(empty.status === 200 && empty.html.includes('0 tác phẩm'), 'approved empty collection is a true 200 with count zero');
  const profilePath = '/api/v1/authors/' + handle + '/collections';
  const head = await accepted(guest, profilePath);
  const tail = await accepted(guest, profilePath + '?cursor=' + encodeURIComponent(head.next_cursor));
  check(head.items.length === 20 && tail.items.length === 1 &&
    new Set([...head.items,...tail.items].map(item => item.collection_id)).size === 21, 'profile cursor is bounded to 20 and has no duplicate results');
  await guest.goto(base + '/@' + handle);
  await guest.waitFor(`${HYDRATED} && document.querySelectorAll('#collections-title + ul > li').length === 20`, 'profile first page SSR and hydration');
  const nextPage = '#collections-title ~ nav a[href*="trang-bo-suu-tap="]';
  const nextHref = await guest.eval(`document.querySelector('${nextPage}')?.getAttribute('href')`);
  check((await documentAt(base, nextHref)).status === 200, 'the continuation works as a server document without JavaScript');
  await guest.click(nextPage);
  await guest.waitFor("document.querySelectorAll('#collections-title + ul > li').length === 1", 'browser receives and renders the second authorized page');
  await guest.click(`#collections-title ~ nav a[href="/@${handle}"]`);
  await guest.waitFor("document.querySelectorAll('#collections-title + ul > li').length === 20", 'browser returns to the first page');
  const samples = [];
  for (let index = 0; index < 5; index++) {
    const start = performance.now();
    const response = await fetch(base + profilePath, { cache:'no-store' });
    await response.arrayBuffer();
    check(response.ok, 'warm profile list measurement reached the real App');
    samples.push(performance.now() - start);
  }
  const standaloneWasm = await wasmTiming(standalone);
  const reopenedHydrateWasm = await wasmTiming(author);
  check([firstHydrateWasm, standaloneWasm, reopenedHydrateWasm].every(records => records.length === 1) &&
    [firstHydrateWasm, standaloneWasm].every(records => records[0].bytes > 0),
    'Resource Timing records both WASM hosts with transferred payload in the cache-disabled cases');
  console.log('Collections measurements (loopback, 21 empty approved collections, five warm list GETs, browser Resource Timing): ' +
    JSON.stringify({ profileFirstPageMs:samples.map(ms => Math.round(ms * 10) / 10),
      firstHydrateWasm, reopenedHydrateWasm, standaloneWasm }));
  console.log('Collections: real HTTP, App/Identity/PostgreSQL, Product Web SSR/hydration/CSR; admin conclusions were test verdicts.');
}
