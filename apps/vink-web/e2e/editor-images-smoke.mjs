// #1219: pictures in the document Editor against a real App, PostgreSQL and file store. Input is
// synthetic (CDP): compositions stand for a Vietnamese IME, dropped and chosen files are real files.
import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { requestBody, SCHEMAS } from './protobuf-request.mjs';
import { chooseAudience, pickTopic, sendToReview } from './editor-panel.mjs';

export const CM = `document.querySelector('.cm-content')?.cmTile?.root?.view`;
export const READY = `document.querySelector('.cm-content[contenteditable=true]')`;
const REFERENCE = /!\[(?:\\.|[^\]\\])*\]\(vink-media:([0-9a-f-]{36})\)/g;
export const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const imagePath = (path) => /^\/api\/v1\/drafts\/[^/]+\/images/.test(path);

/** Pictures of distinct colours, made in the page. Their names must never reach the App. */
export const PICTURES = `
  window.__picture = async (n, { width = 640, height = 360, type = 'image/png' } = {}) => {
    const canvas = new OffscreenCanvas(width, height), at = canvas.getContext('2d');
    at.fillStyle = 'hsl(' + (n * 67) + ' 45% 62%)'; at.fillRect(0, 0, width, height);
    at.fillStyle = 'white'; at.font = '120px sans-serif'; at.fillText(String(n), width / 2 - 34, height / 2 + 40);
    return new File([await canvas.convertToBlob({ type })], 'ten-rieng-' + n + '.png', { type });
  };
  window.__paste = async ({ pictures = [], text, html }) => {
    const data = new DataTransfer();
    for (const picture of pictures) data.items.add(await __picture(picture));
    if (text !== undefined) data.setData('text/plain', text);
    if (html !== undefined) data.setData('text/html', html);
    const event = new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true });
    document.querySelector('.cm-content').dispatchEvent(event);
  };
  window.__cards = () => [...document.querySelectorAll('.vk-image-slot[data-slot]')].map((card) => ({
    slot: Number(card.dataset.slot), state: card.dataset.state, words: card.querySelector('.vk-image-slot__state')?.textContent,
    actions: [...card.querySelectorAll('button')].filter((b) => !b.hidden).map((b) => b.getAttribute('aria-label') ?? b.textContent),
    drawn: Boolean(card.querySelector('img')?.naturalWidth),
  }));`;

/** Every request of the page, and answers of the image calls held or replaced on demand. */
export class Traffic {
  constructor(page) {
    this.page = page;
    this.requests = [];
    this.held = [];
    /** Command key to the id the App gave it. Two uploads run at once, so answers have no order. */
    this.assets = new Map();
    this.rule = () => null;
    this.listener = ({ sessionId, method, params }) => {
      if (sessionId !== page.sessionId) return;
      if (method === 'Network.requestWillBeSent') {
        const url = new URL(params.request.url);
        this.requests.push({ id: params.requestId, method: params.request.method, origin: url.origin, path: url.pathname, request: params.request });
      } else if (method === 'Network.loadingFailed') {
        const request = this.requests.find(({ id }) => id === params.requestId);
        if (request) request.cancelled = params.canceled;
      } else if (method === 'Network.responseReceived') {
        const request = this.requests.find(({ id }) => id === params.requestId);
        if (request) request.status = params.response.status;
      } else if (method === 'Fetch.requestPaused') {
        this.paused(params).catch((error) => { this.error ??= error; });
      }
    };
    page.cdp.listeners.push(this.listener);
  }

  /** `rule(call)` sees each answer before the page does: 'hold', a replacement, or nothing. */
  async watch(rule, patterns = ['*/api/v1/drafts/*/images*']) {
    this.rule = rule;
    await this.page.send('Fetch.enable', { patterns: patterns.map((urlPattern) => ({ urlPattern, requestStage: 'Response' })) });
  }

  async paused(params) {
    const { requestId, request, responseStatusCode } = params;
    const path = new URL(request.url).pathname;
    const call = { requestId, method: request.method, path, status: responseStatusCode, asset: path.match(/images\/([^/]+)\//)?.[1] };
    if (call.method === 'POST' && imagePath(path) && call.status < 300) {
      const { body, base64Encoded } = await this.page.send('Fetch.getResponseBody', { requestId });
      const [asset] = Buffer.from(body, base64Encoded ? 'base64' : 'utf8').toString('latin1').match(/[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}/) ?? [];
      call.key = requestBody(request, SCHEMAS.reserveImage).command_key;
      this.assets.set(call.key, asset);
    }
    const verdict = this.rule(call);
    if (verdict === 'hold') this.held.push(call);
    else await this.answer(call, verdict);
  }

  answer({ requestId }, replacement) {
    if (replacement === 'lost') return this.page.send('Fetch.failRequest', { requestId, errorReason: 'ConnectionClosed' });
    if (!replacement) return this.page.send('Fetch.continueRequest', { requestId });
    return this.page.send('Fetch.fulfillRequest', {
      requestId, responseCode: replacement.status,
      responseHeaders: Object.entries({ 'content-type': 'application/json', ...replacement.headers }).map(([name, value]) => ({ name, value })),
      body: Buffer.from(JSON.stringify(replacement.body)).toString('base64'),
    });
  }

  async release(call, replacement) {
    this.held.splice(this.held.indexOf(call), 1);
    // A cancelled request is gone already; the page must not care.
    await this.answer(call, replacement).catch(() => {});
  }

  async waitHeld(count, what) {
    await until(() => this.held.length >= count, `${what} (held ${this.held.length}/${count})`);
  }

  images(method) {
    return this.requests.filter((r) => imagePath(r.path) && (!method || r.method === method));
  }

  /** The held upload of the picture sent as command number `n`. */
  async upload(n) {
    let call;
    await until(() => (call = this.held.find(({ method, asset }) => method === 'PUT' && asset === this.assets.get(this.keys()[n]))), `upload ${n}`);
    return call;
  }

  keys() {
    return this.images('POST').map(({ request }) => requestBody(request, SCHEMAS.reserveImage).command_key);
  }

  async close() {
    await this.page.send('Fetch.disable');
    this.page.cdp.listeners = this.page.cdp.listeners.filter((listener) => listener !== this.listener);
    if (this.error) throw this.error;
  }
}

export async function until(ready, what, timeout = 20000) {
  for (const end = Date.now() + timeout; Date.now() < end; await sleep(50)) if (await ready()) return;
  throw new Error(`timed out waiting for ${what}`);
}

export const refusal = (status, code, headers = {}) => ({ status, headers, body: { error: { code, message: code } } });
export const cards = (page) => page.eval('__cards()');
const card = (n) => `document.querySelector('.vk-image-slot[data-slot="${n}"]')`;
export const press = (page, n, name) => page.eval(`[...${card(n)}.querySelectorAll('button')].find((b) => (b.getAttribute('aria-label') ?? b.textContent) === ${JSON.stringify(name)}).click()`);
const waitCards = (page, expected, what) => page.waitFor(
  `JSON.stringify(__cards().map(({slot, state}) => [slot, state])) === ${JSON.stringify(JSON.stringify(expected))}`, what);
export const place = (page, text, offset = 0) => page.eval(`(() => { const view = ${CM}; view.focus();
  view.dispatch({ selection: { anchor: view.state.doc.toString().indexOf(${JSON.stringify(text)}) + ${offset} }, scrollIntoView: true }); })()`);
export const insert = (page, text) => page.send('Input.insertText', { text });
export const ids = (source) => [...source.matchAll(REFERENCE)].map(([, id]) => id);
/** Pictures in the text. The page draws only those near the screen, so it is not counted there. */
export const landed = (page, count, what) => until(async () => ids(await page.body()).length === count, what);
/** The author's words, with the pictures and the blank line after each taken out. */
const words = (source) => source.replace(/!\[(?:\\.|[^\]\\])*\]\(vink-media:[0-9a-f-]{36}\)\n\n/g, '');

/** Answers the file dialog that `open` brings up. */
export async function chooseFiles(page, open, files) {
  const opened = [];
  const listener = ({ sessionId, method, params }) => { if (sessionId === page.sessionId && method === 'Page.fileChooserOpened') opened.push(params); };
  page.cdp.listeners.push(listener);
  await page.send('Page.setInterceptFileChooserDialog', { enabled: true });
  try {
    await open();
    await until(() => opened.length === 1, 'the file dialog');
    await page.send('DOM.setFileInputFiles', { files, backendNodeId: opened[0].backendNodeId });
  } finally {
    await page.send('Page.setInterceptFileChooserDialog', { enabled: false });
    page.cdp.listeners = page.cdp.listeners.filter((item) => item !== listener);
  }
}

export async function openDesk(page, args) {
  await page.goto(`${args.base}/desk`);
  await page.waitFor(`document.querySelector('#create-draft') && document.documentElement.dataset.hydrated === 'true'`, 'desk');
}

export async function newDraft(page, args, source) {
  await openDesk(page, args);
  await page.click('#create-draft');
  await page.waitFor(READY, 'picture draft');
  await page.eval(PICTURES);
  await page.typeInBody(source);
  await page.key('s', page.mod);
  await page.waitFor(`location.pathname !== '/desk/new'`, 'version 1');
  await page.waitStatus('saved');
  return page.eval(`location.pathname.split('/').pop()`);
}

/** Without the trial flag, which is the App of production: nothing offers or takes a picture. */
export async function imagesClosed(page, { args, check }) {
  console.log('editor pictures, trial off (#1219):');
  const traffic = new Traffic(page);
  const id = await newDraft(page, args, '# Chưa mở ảnh\n\nMột dòng.');
  check(await page.eval(`!document.querySelector('meta[name="vink-work-images"], #image-entry, [data-vink-editor] input[type=file]')`), 'the page offers no way to add a picture');
  await page.eval(`__paste({ pictures: [1], text: ' Chữ kèm ảnh.' })`);
  await page.eval(`__paste({ pictures: [2] })`);
  check(await page.body() === '# Chưa mở ảnh\n\nMột dòng. Chữ kèm ảnh.' && (await cards(page)).length === 0,
    'a paste keeps its words once and shows no picture');
  const status = await page.eval(`fetch('/api/v1/drafts/${id}/images', { method: 'POST', headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ command_key: 'thu-khi-tat-0001', mime: 'image/png', bytes: 10, sha256: 'a'.repeat(64) }) }).then((r) => r.status)`);
  check(status === 404 && traffic.images().length === 1 && !traffic.requests.some(({ path }) => path.endsWith('/vink-image-worker.js')),
    'the endpoint answers 404 and the page asked neither it nor the worker');
  await page.waitStatus('saved');
  await traffic.close();
}

const POEM = '# Mưa qua ngõ\n\nMưa vừa tạnh bên thềm\n  lá còn run khe khẽ\n\nTôi đi qua con ngõ cũ\n  tay chạm bờ tường rêu\n\nCuối bài.';

/** #1490: only the response loses image_ids. Uploads, versioned writes and reads hit the real App. */
async function manualPictureSaves(page, args, check) {
  const traffic = new Traffic(page);
  const id = await newDraft(page, args, POEM);
  const path = `/api/v1/drafts/${id}`, work = `/api/v1/works/${id}`;
  const writes = (to) => traffic.requests.filter(r => r.path === to && ['POST', 'PUT'].includes(r.method));
  const get = (url) => page.eval(`fetch('${url}').then(r => r.json())`);
  const ready = `${READY} && document.querySelector('#publication')?.dataset.phase === 'ready'`;
  const reopen = async (name, version, source) => {
    await page.goto(`${args.base}/desk/${id}`);
    await page.waitFor(ready, name + ' reopens the editor');
    await page.waitStatus('saved');
    const stored = await page.draft(id), tags = await get(path + '/tags');
    const linked = stored.images.map(image => image.asset_id);
    check(stored.version === version && stored.document.source === source && await page.body() === source &&
      linked.length === ids(source).length && ids(source).every(asset => linked.includes(asset)) &&
      tags.version === 2 && tags.themes[0]?.label === 'Ký ức' &&
      await page.eval("document.querySelector('#work-tags-themes .vk-tag-chip__label')?.textContent === 'Ký ức'"),
      `#1490 ${name}: ${writes(path).length} PUT, v${version}, tags v2, exact Markdown and ${linked.length} linked images reopened`);
  };
  const entries = [
    ['Ctrl+S', () => page.key('s', 2)],
    ['Cmd+S', () => page.key('s', 4)],
    ['form submit', () => page.eval("document.querySelector('form.vk-editor').requestSubmit()")],
    ['Lưu', () => page.click('#save')],
    ['Enter on Lưu', async () => {
      await page.eval("document.querySelector('#save').focus()");
      await page.key('Enter');
    }],
  ];
  // POST created v1. Every committed PUT advances the version exactly once.
  let version = 1;
  for (const [i, [name, save]] of entries.entries()) {
    await page.waitFor(ready, 'publication ready');
    await chooseAudience(page, i < 3 ? 'public' : 'private');
    await page.eval(PICTURES);
    await place(page, 'Cuối bài.');
    const linkedBefore = ids(await page.body());
    if (name === 'Lưu') await traffic.watch(call => call.method === 'PUT' && 'hold');
    await page.eval(`__paste({ pictures: [${50 + i}] })`);
    if (name === 'Lưu') {
      await traffic.waitHeld(1, 'an upload before the reference exists');
      await page.click('#save');
      const confirmed = await page.eval(`['#save', '[data-testid=save-status]'].some(s =>
        document.querySelector(s).textContent.includes('Đã lưu'))`);
      check(!confirmed && writes(path).length === version - 1, 'a waiting upload alone cannot be confirmed or sent as text');
      await traffic.release(traffic.held[0]);
    }
    await traffic.watch(call => call.method === 'PUT' && call.path === path && 'hold', [`*${path}`]);
    await landed(page, i + 1, 'new picture in the text');
    const source = await page.body();
    await page.key('s', page.mod);
    await traffic.waitHeld(1, 'the save reached the App');
    const stored = await page.draft(id);
    version++;
    check(stored.version === version && stored.document.source === source && stored.images.length === i + 1,
      name + ' starts with a real committed picture');
    await traffic.release(traffic.held[0], {status: 200, body: {
      work_id: id, version, updated_at: stored.updated_at, image_ids: linkedBefore,
    }});
    await page.waitFor("document.querySelector('[data-testid=save-status]').textContent.includes('Ảnh chưa được lưu')",
      'a text ACK without the image ID must not confirm the picture');
    if (i === 0) await pickTopic(page, 'Ký ức');
    check(writes(path).length === version - 1, name + ' has not triggered a retry yet');
    await save();
    await traffic.waitHeld(1, name + ' retries the missing image link');
    await page.key('s', page.mod);
    const retry = requestBody(writes(path).at(-1).request, SCHEMAS.saveDraft);
    check(writes(path).length === version && retry.expected_version === version && retry.document.source === source,
      name + ' retries once from the acknowledged version, never twice while pending');
    const loseReply = name === 'Cmd+S';
    const reads = () => traffic.requests.filter(r => r.path === path && r.method === 'GET').length;
    const before = reads();
    await traffic.release(traffic.held[0], loseReply ? 'lost' : undefined);
    if (loseReply) {
      await page.waitStatus('failed');
      await save();
    }
    await page.waitStatus('saved');
    if (loseReply) check(reads() === before + 1, 'lost ACK reconciled by one GET before reopening');
    await save();
    check(writes(path).length === version && writes(path + '/tags').length === 1, name + ' clean activation writes nothing');
    await reopen(name, ++version, source);
  }
  await traffic.watch(() => null);
  for (const name of ['autosave', 'leave']) {
    await chooseAudience(page, 'public');
    await page.typeInBody(name === 'leave' ? ' Trở lại.' : ' Mưa rơi.');
    const source = await page.body();
    if (name === 'leave') {
      await page.click('#back-to-desk');
      await page.waitFor("location.pathname === '/desk'", 'leave after ACK');
    } else await page.waitStatus('saved');
    const request = requestBody(writes(path).at(-1).request, SCHEMAS.saveDraft);
    check(writes(path).length === version && request.expected_version === version && request.document.source === source,
      name + ' writes the latest source once');
    await reopen(name, ++version, source);
  }
  const snapshots = () => writes(work + '/snapshots');
  const requests = () => writes(work + '/publication/request-public');
  const state = await get(work + '/publication/state');
  check(!snapshots().length && !requests().length && state.audience === 'private' && !state.intent && !state.revisions.length,
    '#1490 every draft entry stayed private');
  await chooseAudience(page, 'public');
  await sendToReview(page);
  await page.waitFor("location.pathname === '/desk'", 'explicit review');
  const sent = await get(work + '/publication/state');
  const snapshot = requestBody(snapshots()[0].request, {
    2: ['expected_draft_version', 'int'], 3: ['expected_metadata_version', 'int'],
  });
  check(snapshots().length === 1 && requests().length === 1 && writes(path).length === version - 1 &&
    snapshot.expected_draft_version === version && snapshot.expected_metadata_version === 2 &&
    sent.revisions.length === 1 && sent.revisions[0].moderation === 'pending' && sent.intent?.revision_id === sent.revisions[0].revision_id,
    `#1490 one explicit press submits v${version} and tags v2 without another draft write`);
  await traffic.close();
}

export async function editorImages(page, { args, check, setEditorScene }) {
  console.log('editor pictures (#1219):');
  const files = resolve(dirname(args.state), 'files');
  mkdirSync(files, { recursive: true });
  await page.viewport(1440);
  await manualPictureSaves(page, args, check);
  const traffic = new Traffic(page);
  const draft = await newDraft(page, args, POEM);
  await page.eval(`window.__view = ${CM}; void 0`);
  const same = () => page.eval(`__view === ${CM} && document.querySelectorAll('.cm-editor').length === 1`);
  const worker = () => traffic.requests.filter(({ path }) => path.endsWith('/vink-image-worker.js'));
  check(await page.eval(`document.querySelector('meta[name="vink-work-images"]')?.content === 'enabled'`) && worker().length === 0,
    'the trial is on and an Editor without a picture loads no worker');

  await wordsStayWords(page, check, traffic);
  await reverseAnswers(page, check, traffic, draft, same);
  await undoRedoCancel(page, check, traffic);
  await lostAndBusyAnswers(page, check, traffic);
  await describing(page, check, traffic, draft);
  await dropAndChoose(page, check, traffic, files, setEditorScene);
  await sessionEnds(page, check, traffic);
  await otherSurface(page, check, traffic);
  check(await same(), 'one EditorView from the first word to the last picture');
  check(worker().length === 1, 'the worker of the published package starts once for all of them');
  await layouts(page, check, traffic, setEditorScene);
  await anotherFile(page, check, traffic, files);
  await undoWhileSaving(page, check, traffic, draft);
  await submitAndSave(page, check, traffic, draft);
  await refusedSave(page, check, traffic, draft);
  await savedElsewhere(page, check, traffic, draft);
  await reopening(page, args, check, traffic, draft, setEditorScene);
  await leaving(page, args, check, traffic, draft);
  check(traffic.requests.every(({ origin }) => origin === args.base || origin === 'null'), 'no request left for an address in pasted content');
  await traffic.close();
}

/** AC-01: a paste of words behaves as before, and mixed content enters once. */
async function wordsStayWords(page, check, traffic) {
  const before = await page.body();
  await place(page, 'Cuối bài.', 'Cuối bài.'.length);
  await page.eval(`__paste({ text: ' Dán chữ.' })`);
  await page.eval(`__paste({ text: ' Từ Docs.', html: '<b id="docs-internal-guid-1"><span>Từ Docs.</span></b>' })`);
  await page.eval(`__paste({ pictures: [1], text: ' Từ Word.', html: '<p class=MsoNormal>Từ Word.</p>' })`);
  check(await page.body() === `${before} Dán chữ. Từ Docs. Từ Word.` && (await cards(page)).length === 0 && traffic.images().length === 0,
    'plain, Docs and Office pastes stay text, also when Office adds a picture of the words');
  await page.eval(`__paste({ pictures: [1], text: ' Trộn ảnh.', html: '<p>Trộn ảnh.</p><img src="https://anh.example.invalid/a.png">' })`);
  await landed(page, 1, 'the picture of a mixed paste');
  const mixed = await page.body();
  check(mixed.split('Trộn ảnh.').length === 2 && ids(mixed).length === 1 && mixed.indexOf('Trộn ảnh.') < mixed.indexOf('vink-media:'),
    'a mixed paste keeps its words once, followed by its picture ' + JSON.stringify(mixed.slice(before.length)));
  await until(async () => (await page.status()) === 'saved', 'mixed paste autosaves');
  // Back to the poem alone.
  await page.eval(`${CM}.dispatch({ changes: { from: 0, to: ${CM}.state.doc.length, insert: ${JSON.stringify(before)} } })`);
  await page.waitStatus('saved');
}

/** AC-02, AC-03: answers in the order 3, 2, 1 while the author composes, breaks lines and edits above. */
async function reverseAnswers(page, check, traffic, draft, same) {
  const before = await page.body();
  const posts = traffic.images('POST').length;
  await traffic.watch(({ method }) => method === 'PUT' && 'hold');
  await place(page, 'Tôi đi qua');
  await page.eval(`__paste({ pictures: [1, 2, 3] })`);
  check(await page.body() === before, 'three pasted pictures add nothing to the text');
  await page.waitFor(`__cards().length === 3 && __cards().every(({ drawn }) => drawn)`, 'three previews in place');
  const shown = await cards(page);
  const slots = shown.map(({ slot }) => slot), [first, second, third] = slots;
  const top = `${card(first)}.getBoundingClientRect().top`;
  check(await page.eval(`${top} < ${card(second)}.getBoundingClientRect().top && ${card(second)}.getBoundingClientRect().top < ${card(third)}.getBoundingClientRect().top`) &&
    shown.every(({ words: state }, i) => state === `Đang tải ảnh ${i + 1}/3…`), 'they stand in paste order with their own progress ' + JSON.stringify(shown));
  await page.capture('editor-images-uploading', { requiredTargets: ['.vk-image-slot'], boundary: 'answers held by CDP' });

  await traffic.waitHeld(2, 'two uploads at a time');
  await sleep(300);
  check(traffic.held.length === 2 && traffic.images('POST').length === posts + 2, 'the third picture waits for a free lane');

  // The first picture meets a refusal the author can retry, which frees its lane for the third.
  const [one, two] = [await traffic.upload(posts), await traffic.upload(posts + 1)];
  await traffic.release(one, refusal(409, 'image_quota_exceeded'));
  await waitCards(page, [[first, 'quota'], [second, 'uploading'], [third, 'uploading']], 'a refused first picture');
  const three = await traffic.upload(posts + 2);

  // Typing goes on: Telex below, a new line, a word above. The caret starts behind the pictures.
  await insert(page, 'Bỗng ');
  for (const text of ['d', 'đ', 'đư', 'đươ', 'đườ', 'đườn', 'đường']) await page.send('Input.imeSetComposition', { text, selectionStart: text.length, selectionEnd: text.length });
  const composing = await page.eval(`(() => { const view = ${CM}; return { composing: view.composing, text: view.state.doc.toString(),
    node: view.contentDOM.ownerDocument.getSelection().anchorNode?.data, top: view.coordsAtPos(view.state.selection.main.head).top }; })()`);
  await traffic.release(three);
  await sleep(500);
  const during = await page.eval(`(() => { const view = ${CM}; return { composing: view.composing, text: view.state.doc.toString(),
    node: view.contentDOM.ownerDocument.getSelection().anchorNode?.data, top: view.coordsAtPos(view.state.selection.main.head).top }; })()`);
  check(composing.composing && JSON.stringify(during) === JSON.stringify(composing), 'an id that arrives during a composition touches neither the text nor the line ' + JSON.stringify({ composing, during }));
  await insert(page, 'đường ');
  await landed(page, 1, 'the third picture lands after the commit');
  check(await page.eval(`(() => { const view = ${CM}, { main } = view.state.selection;
    return view.hasFocus && main.empty && view.state.sliceDoc(main.head - 11, main.head) === 'Bỗng đường '; })()`),
    'the caret stays behind the word being written');
  await page.key('Enter');
  await insert(page, 'mưa rơi');
  await place(page, 'Mưa vừa tạnh', 'Mưa vừa'.length);
  await insert(page, ' mới');
  const caret = `${CM}.coordsAtPos(${CM}.state.selection.main.head).top`;
  const line = await page.eval(caret);
  await traffic.release(two);
  await waitCards(page, [[first, 'quota']], 'the second picture lands');
  check(Math.abs(await page.eval(caret) - line) < 2, 'a landing below does not move the line being written');

  // Nothing of the waiting picture is in the saved text.
  await until(async () => ids((await page.draft(draft)).document.source).length === 2, 'autosave with two pictures');
  const partly = (await page.draft(draft)).document.source;
  check(!/blob:|data:|base64|ten-rieng|slot|quota/.test(partly), 'the saved source holds no token, blob URL, base64 or file name');

  // The App had stored it before the replaced answer, so its command alone brings the id.
  const puts = traffic.images('PUT').length;
  traffic.rule = ({ method }) => method === 'POST' && 'hold';
  await page.eval(`${card(first)}.querySelector('button[aria-label^="Thử lại"]').focus()`);
  await page.key('Enter');
  await traffic.waitHeld(1, 'the retried first picture');
  await place(page, 'mưa rơi', 'mưa rơi'.length);
  await page.eval('new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))');
  const below = await page.eval(caret);
  await traffic.release(traffic.held[0]);
  await page.waitFor(`__cards().length === 0`, 'the first picture lands last');
  await page.eval('new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))');
  const after = await page.eval(caret);
  check(Math.abs(after - below) < 2 && traffic.images('PUT').length === puts,
    'a landing above keeps the written line where it was on screen, and the retry sends no bytes twice ' + JSON.stringify({ below, after }));

  const source = await page.body();
  const order = [one, two, three].map(({ asset }) => asset);
  check(JSON.stringify(ids(source)) === JSON.stringify(order), 'answers 3, 2, 1 leave the pictures in order 1, 2, 3');
  check(words(source) === before.replace('Mưa vừa tạnh', 'Mưa vừa mới tạnh').replace('Tôi đi qua', 'Bỗng đường \nmưa rơiTôi đi qua'),
    'every word, stanza and indent around them is as written ' + JSON.stringify(source));
  await until(async () => (await page.draft(draft)).document.source === source, 'autosave of all three');
  const saved = await page.draft(draft);
  check(JSON.stringify(saved.images.map(({ asset_id }) => asset_id).sort()) === JSON.stringify([...order].sort()) &&
    saved.images.every(({ state }) => state === 'ready') && saved.title === 'Mưa qua ngõ' && await same(),
    'the App linked exactly these ready images, and the H1 is still the title');
  await page.capture('editor-images-landed', { requiredTargets: ['.vk-image-slot[data-asset]'] });
  await traffic.watch(() => null);
}

/** AC-03: a removed picture stays removed, and redo never stores a second one. */
async function undoRedoCancel(page, check, traffic) {
  const before = await page.body();
  const puts = () => traffic.images('PUT').length;
  await traffic.watch(({ method }) => method === 'PUT' && 'hold');
  await place(page, 'Cuối bài.', 'Cuối bài.'.length);

  let sent = puts();
  await page.eval(`__paste({ pictures: [4] })`);
  await traffic.waitHeld(1, 'an upload to cancel');
  const [slot] = (await cards(page)).map((c) => c.slot);
  await press(page, slot, 'Hủy ảnh');
  check((await cards(page)).length === 0 && await page.eval(`${CM}.hasFocus`), 'Hủy removes the card and returns to the text');
  const [cancelled] = traffic.held;
  await until(() => traffic.requests.some((r) => r.method === 'PUT' && r.path === cancelled.path && r.cancelled), 'the request is aborted');
  await traffic.release(cancelled);
  await sleep(400);
  check(await page.body() === before && (await cards(page)).length === 0, 'the late answer of a cancelled picture changes nothing');

  // Undo of the cancel brings the picture back under its old command. The App stored it already.
  const known = traffic.keys().at(-1);
  await page.key('z', page.mod);
  await landed(page, 4, 'the restored picture');
  check(traffic.keys().at(-1) === known && puts() === sent + 1 && ids(await page.body()).at(-1) === cancelled.asset,
    'undoing the cancel finds the stored image by its command and sends no bytes again');
  await page.eval(`[...document.querySelectorAll('[data-asset="${cancelled.asset}"] button')].find((b) => b.textContent === 'Bỏ ảnh').click()`);
  check((await page.body()).trimEnd() === before && await page.eval(`${CM}.hasFocus`), 'Bỏ ảnh takes the landed picture out and returns to the text');
  await page.eval(`${CM}.dispatch({ changes: { from: ${before.length}, to: ${CM}.state.doc.length } })`);

  // Undo while the bytes travel, then a late answer, then redo.
  sent = puts();
  const reserved = traffic.keys().length;
  await place(page, 'Cuối bài.', 'Cuối bài.'.length);
  await page.eval(`__paste({ pictures: [5] })`);
  await traffic.waitHeld(1, 'an upload to undo');
  await page.key('z', page.mod);
  check((await cards(page)).length === 0, 'undo withdraws a waiting picture');
  const [undone] = traffic.held;
  await traffic.release(undone);
  await sleep(400);
  check(await page.body() === before, 'its late answer does not revive it');
  await page.key('Z', page.mod | 8);
  await landed(page, 4, 'redo');
  const keys = traffic.keys().slice(reserved);
  check(new Set(keys).size === 1 && puts() === sent + 1, 'redo reuses the command and uploads nothing twice ' + JSON.stringify(keys));

  // The keyboard removes a landed picture as one thing, and undo restores the same reference.
  const whole = await page.body();
  await page.eval(`(() => { const view = ${CM}, text = view.state.doc.toString(); view.focus();
    view.dispatch({ selection: { anchor: text.indexOf(')', text.lastIndexOf('](vink-media:')) + 1 } }); })()`);
  await page.key('Backspace');
  check(!(await page.body()).includes(undone.asset), 'Backspace behind a picture removes the whole reference');
  await page.key('z', page.mod);
  check(await page.body() === whole && traffic.keys().length === reserved + 2, 'undo restores it without a request');
  await page.key('Backspace');
  await page.waitStatus('saved');
  await traffic.watch(() => null);
}

/** A lost answer and a full App end in one stored image under one command. */
async function lostAndBusyAnswers(page, check, traffic) {
  const reserved = traffic.keys().length, sent = traffic.images('PUT').length;
  const script = [
    ({ method }) => method === 'POST' && 'lost',
    ({ method }) => method === 'POST' && refusal(503, 'image_upload_busy', { 'retry-after': '1' }),
    ({ method }) => method === 'PUT' && 'lost',
  ];
  await traffic.watch((call) => {
    const verdict = script[0]?.(call);
    if (verdict) script.shift();
    return verdict;
  });
  await place(page, 'Cuối bài.', 'Cuối bài.'.length);
  const pictures = ids(await page.body()).length;
  await page.eval(`__paste({ pictures: [6] })`);
  await landed(page, pictures + 1, 'a picture after lost and busy answers');
  const keys = traffic.keys().slice(reserved);
  check(script.length === 0 && keys.length === 4 && new Set(keys).size === 1 && traffic.images('PUT').length === sent + 1,
    'every retry repeats one command, and the last finds the image the App had stored without sending it again ' + JSON.stringify(keys));

  await traffic.watch(({ method }) => method === 'POST' && 'lost');
  await page.eval(`(() => {
    const live = document.querySelector('[data-vink-editor=document] [role=status].vk-ui-visually-hidden');
    window.__problems = [];
    window.__listen = new MutationObserver(() => __problems.push(live.textContent));
    __listen.observe(live, { childList: true, subtree: true });
  })()`);
  await page.eval(`__paste({ pictures: [7] })`);
  await page.waitFor(`__cards()[0]?.state === 'network'`, 'a broken network ends in a choice');
  const [failed] = await cards(page);
  check(failed.words === 'Chưa tải được ảnh này.' && ['Thử lại ảnh', 'Bỏ ảnh', 'Thêm mô tả ảnh'].every((a) => failed.actions.includes(a)),
    'the card names the problem and offers a retry ' + JSON.stringify(failed));
  await page.capture('editor-images-network', { requiredTargets: ['.vk-image-slot[data-slot]'] });
  check(await page.eval(`__listen.disconnect(); __problems.length === 1 && __problems[0] === 'Chưa tải được ảnh này.'`),
    'one announcement after the automatic attempts');
  await press(page, failed.slot, 'Bỏ ảnh');
  check((await cards(page)).length === 0, 'Bỏ ảnh leaves the words alone');
  await traffic.watch(() => null);
}

/** AC-03: the description is plain words, whatever Markdown it looks like. */
async function describing(page, check, traffic, draft) {
  await traffic.watch(({ method }) => method === 'PUT' && 'hold');
  await place(page, 'Cuối bài.', 'Cuối bài.'.length);
  await page.eval(`__paste({ pictures: [8] })`);
  await traffic.waitHeld(1, 'a picture to describe');
  const [{ slot }] = await cards(page);
  await press(page, slot, 'Thêm mô tả ảnh');
  const field = `${card(slot)}.querySelector('input')`;
  check(await page.eval(`document.activeElement === ${field} && ${field}.labels[0].textContent === 'Mô tả ảnh'`), 'the description field has its label and the focus');
  await page.send('Input.imeSetComposition', { text: 'Bến', selectionStart: 3, selectionEnd: 3 });
  const [upload] = traffic.held;
  await traffic.release(upload);
  await sleep(400);
  check(await page.eval(`document.activeElement === ${field}`) && !(await page.body()).includes(upload.asset), 'the picture does not land under an open description');
  await insert(page, 'Bến [sông] *chiều* & <mây>');
  await page.key('Enter');
  await page.waitFor(`(${CM}.state.doc.toString()).includes('${upload.asset}')`, 'the described picture lands');
  const source = await page.body();
  check(source.includes(`![Bến \\[sông\\] \\*chiều\\* \\& \\<mây\\>](vink-media:${upload.asset})`), 'Markdown in the description is escaped ' + JSON.stringify(source.slice(-180)));
  const picture = `document.querySelector('.vk-image-slot[data-asset="${upload.asset}"]')`;
  check(await page.eval(`${picture}.querySelector('img').alt === 'Bến [sông] *chiều* & <mây>' && ${picture}.contains(document.activeElement)`),
    'the picture is named in plain words and keeps the focus on its description');
  await page.eval(`document.activeElement.click()`);
  await page.eval(`${picture}.querySelector('input').select()`);
  await insert(page, 'Bến chiều');
  await page.key('Escape');
  check((await page.body()) === source, 'Escape keeps the earlier description');
  await page.eval(`document.activeElement.click()`);
  await page.eval(`${picture}.querySelector('input').select()`);
  await insert(page, 'Bến chiều');
  await page.key('Enter');
  check((await page.body()).includes(`![Bến chiều](vink-media:${upload.asset})`), 'Enter rewrites only the description');
  await until(async () => (await page.draft(draft)).document.source.includes(`![Bến chiều](vink-media:${upload.asset})`), 'the description is saved');
  await traffic.watch(() => null);
}

/** AC-01: a file lands where it is dropped, and the button works on a narrow screen by keyboard. */
async function dropAndChoose(page, check, traffic, files, setEditorScene) {
  const paths = [];
  for (const n of [21, 22, 23]) {
    const data = await page.eval(`__picture(${n}).then((f) => f.arrayBuffer()).then((b) => btoa(String.fromCharCode(...new Uint8Array(b))))`);
    paths.push(join(files, `ten-rieng-${n}.png`));
    writeFileSync(paths.at(-1), Buffer.from(data, 'base64'));
  }
  const before = await page.body();
  // Selected words elsewhere stay: a drop is not a replacement.
  await page.eval(`(() => { const view = ${CM}, at = view.state.doc.toString().indexOf('lá còn'); view.focus();
    view.dispatch({ selection: { anchor: at, head: at + 6 } }); view.dispatch({ effects: view.constructor.scrollIntoView(view.state.doc.toString().indexOf('tay chạm'), { y: 'center' }) }); })()`);
  await page.eval('new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))');
  const point = await page.eval(`(() => { const view = ${CM}, at = view.coordsAtPos(view.state.doc.toString().indexOf('tay chạm') + 'tay chạm bờ tường rêu'.length);
    return { x: at.left - 1, y: (at.top + at.bottom) / 2 }; })()`);
  const data = { items: [], files: [paths[0]], dragOperationsMask: 1 };
  for (const type of ['dragEnter', 'dragOver', 'drop']) await page.send('Input.dispatchDragEvent', { type, ...point, data });
  await until(async () => ids(await page.body()).length === ids(before).length + 1, 'the dropped picture');
  const dropped = await page.body();
  const added = ids(dropped).find((id) => !ids(before).includes(id));
  check(dropped.indexOf('tay chạm bờ tường rêu') < dropped.indexOf(added) && dropped.indexOf(added) < dropped.indexOf('Cuối bài.') &&
    dropped.includes('lá còn run khe khẽ'), 'a dropped file stands at the drop point and no selected word is lost ' + JSON.stringify(dropped));

  await setEditorScene(page, { width: 320, height: 900, scale: 200, theme: 'light' });
  await page.eval(`document.querySelector('#image-entry').scrollIntoView({ block: 'center' })`);
  const entry = await page.eval(`(() => { const r = document.querySelector('#image-entry').getBoundingClientRect();
    return { width: r.width, height: r.height, left: r.left, right: r.right, page: document.documentElement.scrollWidth, name: document.querySelector('#image-entry').getAttribute('aria-label') }; })()`);
  check(entry.width >= 44 && entry.height >= 44 && entry.left >= 0 && entry.right <= 320 && entry.page <= 321 && entry.name === 'Chèn ảnh',
    'Chèn ảnh is reachable at 320px with 200% text ' + JSON.stringify(entry));
  await page.capture('editor-images-entry-320-200', { requiredTargets: ['#image-entry'] });

  await place(page, 'Mưa vừa mới');
  let opened = [];
  const listener = ({ sessionId, method, params }) => { if (sessionId === page.sessionId && method === 'Page.fileChooserOpened') opened.push(params); };
  page.cdp.listeners.push(listener);
  await page.send('Page.setInterceptFileChooserDialog', { enabled: true });
  try {
    const before = await page.body();
    await page.eval(`document.querySelector('#image-entry').focus()`);
    await page.key('Enter');
    await until(() => opened.length === 1, 'the file dialog by keyboard');
    check(opened[0].mode === 'selectMultiple' && await page.eval(`document.querySelector('[data-vink-editor=document] input[type=file]').accept === 'image/jpeg,image/png,image/webp'`), 'the dialog takes several still pictures');
    // Interception never cancels, so the event a real dialog sends is dispatched here.
    await page.eval(`document.activeElement.blur(); document.querySelector('[data-vink-editor=document] input[type=file]').dispatchEvent(new Event('cancel', { bubbles: true }))`);
    check(await page.eval(`document.activeElement?.id === 'image-entry'`) && await page.body() === before && (await cards(page)).length === 0,
      'cancelling returns to the button and changes nothing');
    await page.key('Enter');
    await until(() => opened.length === 2, 'the file dialog again');
    await page.send('DOM.setFileInputFiles', { files: paths.slice(1), backendNodeId: opened[1].backendNodeId });
    await until(async () => ids(await page.body()).length === ids(before).length + 2, 'two chosen pictures');
    const chosen = await page.body();
    const places = ids(chosen).filter((id) => !ids(before).includes(id)).map((id) => chosen.indexOf(id));
    check(chosen.indexOf('# Mưa qua ngõ') === 0 && places.every((at) => at < chosen.indexOf('Mưa vừa mới')) && await page.eval(`${CM}.hasFocus`),
      'chosen files stand at the caret kept before the dialog, and writing goes on');
  } finally {
    await page.send('Page.setInterceptFileChooserDialog', { enabled: false });
    page.cdp.listeners = page.cdp.listeners.filter((item) => item !== listener);
    await setEditorScene(page, { width: 1440, height: 900, scale: 100, theme: 'light' });
  }
  await page.waitStatus('saved');
}

/** AC-04: an upload never outlives its session. The same author carries on with the same command. */
async function sessionEnds(page, check, traffic) {
  const signedOut = { status: 200, headers: { 'cache-control': 'no-store' }, body: { state: 'anonymous' } };
  let away = true;
  const patterns = ['*/api/v1/drafts/*/images*', '*/api/v1/auth/session'];
  await traffic.watch(({ method, path }) => {
    if (path === '/api/v1/auth/session') return away ? signedOut : null;
    return method === 'PUT' && 'hold';
  }, patterns);
  const recheck = () => page.eval(`(() => { const tab = new BroadcastChannel('vink-session'); tab.postMessage('changed'); tab.close(); })()`);
  const before = await page.body(), keys = traffic.keys().length;
  await place(page, 'Cuối bài.', 'Cuối bài.'.length);
  await page.eval(`__paste({ pictures: [9] })`);
  await traffic.waitHeld(1, 'an upload when the session ends');
  await recheck();
  await page.waitFor(`__cards()[0]?.state === 'session'`, 'the card asks to sign in again');
  const [late] = traffic.held;
  await traffic.release(late);
  await sleep(400);
  check(await page.body() === before && traffic.requests.some((r) => r.method === 'PUT' && r.path === late.path && r.cancelled),
    'the upload stops with the session and its answer is ignored');
  away = false;
  await recheck();
  await page.waitFor(`(${CM}.state.doc.toString()).includes('${late.asset}')`, 'the same author returns');
  check(new Set(traffic.keys().slice(keys)).size === 1, 'the picture continues under its command');
  await page.waitStatus('saved');
  await traffic.watch(() => null);
}

/** AC-01: the comment surface has the same runtime and no pictures. */
async function otherSurface(page, check, traffic) {
  const sent = traffic.images().length;
  const seen = await page.eval(`(async () => {
    const entry = performance.getEntriesByType('resource').find(({ name }) => name.endsWith('/vink-editor.js')).name;
    const editor = await import(entry);
    const host = document.createElement('div');
    document.body.append(host);
    const events = [];
    const handle = editor.createEditor(host, { text: 'Nhận xét', preset: 'comment', format: 'markdown', onImage: (...event) => events.push(event) });
    const data = new DataTransfer();
    data.items.add(await __picture(1));
    data.setData('text/plain', ' kèm ảnh');
    handle.view.focus();
    handle.view.dispatch({ selection: { anchor: 8 } });
    handle.view.contentDOM.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }));
    const chosen = editor.chooseImages(handle) || Boolean(host.querySelector('input[type=file]'));
    const result = { text: editor.getText(handle), events, chosen, cards: host.querySelectorAll('.vk-image-slot').length };
    editor.destroyEditor(handle);
    host.remove();
    return result;
  })()`);
  check(seen.text === 'Nhận xét kèm ảnh' && !seen.chosen && seen.events.length === 0 && seen.cards === 0 && traffic.images().length === sent,
    'a comment keeps the words of the same paste and takes no picture ' + JSON.stringify(seen));
}

async function layouts(page, check, traffic, setEditorScene) {
  await traffic.watch(({ method }) => method === 'PUT' && 'hold');
  await place(page, 'Cuối bài.', 'Cuối bài.'.length);
  await page.eval(`__paste({ pictures: [31, 32] })`);
  await traffic.waitHeld(2, 'two waiting pictures');
  const first = (await cards(page))[0].slot;
  for (const width of [320, 390, 1440]) for (const scale of [100, 200]) for (const theme of ['light', 'dark']) {
    await setEditorScene(page, { width, height: 900, scale, theme });
    await page.eval(`${card(first)}.scrollIntoView({ block: 'center' }); new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))`);
    await page.waitFor(`[...document.querySelectorAll('.vk-image-slot')].every((card) => card.querySelector('img')?.naturalWidth)`, 'drawn pictures');
    const seen = await page.eval(`(() => { const column = document.querySelector('.cm-content').getBoundingClientRect();
      const cards = [...document.querySelectorAll('.vk-image-slot')].map((card) => {
        const box = card.getBoundingClientRect(), img = card.querySelector('img').getBoundingClientRect();
        return { inside: box.left >= column.left - 1 && box.right <= column.right + 1 && img.right <= box.right + 1,
          ratio: Math.abs(img.width / img.height - 16 / 9) < 0.02,
          targets: [...card.querySelectorAll('button')].every((b) => b.offsetHeight >= 44 && b.offsetWidth >= 44 && b.scrollWidth <= b.clientWidth + 1) };
      });
      const tools = [...document.querySelectorAll('.vk-md-toolbar button')].filter((b) => b.checkVisibility()).map((b) => b.getBoundingClientRect().top);
      return { page: document.documentElement.scrollWidth <= innerWidth + 1, rows: new Set(tools).size, count: cards.length, cards: cards.filter((c) => !(c.inside && c.ratio && c.targets)) }; })()`);
    check(seen.page && (scale === 200 || seen.rows === 1) && seen.count > 1 && seen.cards.length === 0, `${scale === 100 ? 'the tools share one row and ' : ''}pictures fit the column at ${width}px, text ${scale}%, ${theme} ` + JSON.stringify(seen));
    if (width !== 390) await page.capture(`editor-images-${width}-${scale}-${theme}`, { requiredTargets: ['.vk-image-slot'] });
  }
  await setEditorScene(page, { width: 1440, height: 900, scale: 100, theme: 'light' });
  for (const call of [...traffic.held]) await traffic.release(call);
  await page.waitFor(`__cards().length === 0`, 'the last two pictures');
  await page.waitStatus('saved');
}

const UNKNOWN = '019b8000-0000-7000-8000-00000000dead';
const leaveDialog = `document.querySelector('[data-testid="leave-editor"]')`;
const said = (page) => page.eval(`(() => { const dialog = ${leaveDialog};
  return { title: dialog.querySelector('h1, h2, h3')?.textContent, text: dialog.textContent,
    buttons: [...dialog.querySelectorAll('button')].filter((b) => b.checkVisibility()).map((b) => b.id) }; })()`);

/** #1220 AC-01, AC-04: a file that can never pass is exchanged for another, in the same place. */
async function anotherFile(page, check, traffic, files) {
  await traffic.watch(() => null);
  const before = await page.body(), stored = ids(before).length, posts = traffic.images('POST').length;
  await place(page, 'Cuối bài.', 'Cuối bài.'.length);
  await page.eval(`(() => { const data = new DataTransfer();
    data.items.add(new File([new Uint8Array(12 * 1024 * 1024 + 1)], 'lon.png', { type: 'image/png' }));
    document.querySelector('.cm-content').dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true })); })()`);
  await page.waitFor(`__cards()[0]?.state === 'file_too_large'`, 'a file over the trial limit');
  const [large] = await cards(page);
  check(large.actions.includes('Chọn ảnh khác') && !large.actions.some((a) => a.startsWith('Thử lại')) && traffic.images('POST').length === posts,
    'an oversize file offers a replacement without sending anything');
  await press(page, large.slot, 'Bỏ ảnh');
  await page.eval(`(() => { const data = new DataTransfer();
    data.items.add(new File(['khong phai anh'], 'hong.png', { type: 'image/png' }));
    document.querySelector('.cm-content').dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true })); })()`);
  await page.waitFor(`__cards()[0]?.actions.includes('Chọn ảnh khác')`, 'a broken file offers another one');
  const [broken] = await cards(page);
  check(!broken.actions.some((name) => name.startsWith('Thử lại')) && broken.actions.includes('Bỏ ảnh') && traffic.images('POST').length === posts,
    'what would fail again is not offered, and nothing was sent ' + JSON.stringify(broken));

  let opened = [];
  const listener = ({ sessionId, method, params }) => { if (sessionId === page.sessionId && method === 'Page.fileChooserOpened') opened.push(params); };
  page.cdp.listeners.push(listener);
  await page.send('Page.setInterceptFileChooserDialog', { enabled: true });
  try {
    await page.eval(`[...${card(broken.slot)}.querySelectorAll('button')].find((b) => b.textContent === 'Chọn ảnh khác').focus()`);
    await page.key('Enter');
    await until(() => opened.length === 1, 'the dialog for another file, by keyboard');
    check(opened[0].mode === 'selectSingle', 'one file replaces one picture');
    await page.send('DOM.setFileInputFiles', { files: [join(files, 'ten-rieng-21.png')], backendNodeId: opened[0].backendNodeId });
    await until(async () => ids(await page.body()).length === stored + 1, 'the other file lands');
  } finally {
    await page.send('Page.setInterceptFileChooserDialog', { enabled: false });
    page.cdp.listeners = page.cdp.listeners.filter((item) => item !== listener);
  }
  const after = await page.body();
  check(words(after).trimEnd() === words(before).trimEnd() && (await cards(page)).length === 0, 'the words are as they were, with one picture more');
  await page.waitStatus('saved');
}

/** No write is needed after Undo to the saved text. Redo must still wait for a real ACK. */
async function undoWhileSaving(page, check, traffic, draft) {
  const before = await page.body(), count = ids(before).length;
  const savePath = `/api/v1/drafts/${draft}`;
  const guarded = () => page.eval(`!dispatchEvent(new Event('beforeunload', { cancelable: true }))`);
  await traffic.watch(({ method, path }) => method === 'PUT' && path === savePath && 'hold', [`*${savePath}`]);
  await place(page, 'Cuối bài.', 'Cuối bài.'.length);
  await page.eval(`__paste({ pictures: [37] })`);
  await landed(page, count + 1, 'one more reference before autosave');
  await page.key('z', page.mod);
  check(await page.body() === before && !await guarded() && !traffic.held.length, 'Undo to the confirmed draft leaves no picture to lose');
  await page.waitStatus('saved');
  await page.key('Z', page.mod | 8);
  await landed(page, count + 1, 'Redo restored the reference');
  await page.key('s', page.mod);
  await traffic.waitHeld(1, 'the ACK after Redo');
  check(await guarded(), 'the request is still pending');
  await place(page, 'Mưa vừa mới');
  await insert(page, 'Đêm. ');
  await page.eval(`__paste({ pictures: [38] })`);
  await landed(page, count + 2, 'a picture that did not travel with that save');
  await traffic.release(traffic.held[0]);
  await traffic.watch(() => null);
  check(await guarded(), 'the earlier ACK cannot release newer words and a picture');
  await page.waitStatus('saved');
  const saved = await page.draft(draft);
  check(saved.document.source === await page.body() && saved.images.length === count + 2 && !await guarded(),
    'the next save confirms both images and the newer words');
}

/** #1220 AC-01, AC-02: a failed picture blocks neither words nor other pictures, only submission. */
async function submitAndSave(page, check, traffic, draft) {
  const posts = traffic.images('POST').length, stored = ids(await page.body()).length;
  await traffic.watch(({ method }) => method === 'POST' && traffic.images('POST').length === posts + 1 && refusal(409, 'image_quota_exceeded'));
  await place(page, 'Cuối bài.', 'Cuối bài.'.length);
  await page.eval(`__paste({ pictures: [41] })`);
  await page.waitFor(`__cards()[0]?.state === 'quota'`, 'a picture that failed');
  await page.eval(`window.__failed = __cards()[0].slot`);
  await place(page, 'Mưa vừa mới');
  await insert(page, 'Chiều. ');
  await page.eval(`__paste({ pictures: [42] })`);
  await landed(page, stored + 1, 'the next picture');
  await until(async () => (await page.draft(draft)).document.source === await page.body(), 'words and the other picture are saved');
  await page.waitStatus('saved');
  // Only cards near the screen are drawn.
  await place(page, 'Cuối bài.', 'Cuối bài.'.length);
  await waitCards(page, [[(await page.eval(`window.__failed`)), 'quota']], 'the failed card stays in its place');
  check((await page.draft(draft)).images.length === stored + 1, 'the failed picture holds back neither words nor the other picture');

  await page.eval(`document.querySelector('#editor-rail-options')?.checkVisibility() && document.querySelector('#editor-rail-options').click()`);
  const audience = `[...document.querySelectorAll('#audience-choice label')].find((label) => label.textContent.trim() === 'Công khai')`;
  await page.waitFor(`${audience} && document.querySelector('#publication').dataset.phase === 'ready'`, 'the visibility choice');
  await page.eval(`${audience}.click()`);
  await page.waitFor(`document.querySelector('#publication-pictures')?.checkVisibility()`, 'the way to the picture');
  check(await page.eval(`document.querySelector('#publication').textContent.includes('Còn ảnh chưa lưu.') && document.querySelector('#publication-pictures').textContent === 'Đến ảnh cần xử lý'
    && !document.querySelector('.vk-image-slot[data-slot]').contains(document.activeElement)`), 'submission names the reason and moves nowhere by itself');
  await page.click('#publication-pictures');
  await page.waitFor(`document.querySelector('.vk-image-slot[data-slot]').contains(document.activeElement)`, 'the author asked to see it');
  check(!traffic.requests.some(({ method, path }) => method === 'POST' && /submi|publication/.test(path)), 'nothing was submitted');
  const [failed] = await cards(page);
  await traffic.watch(() => null);
  const beforeRetry = traffic.images('PUT').length;
  await page.send('Emulation.setTouchEmulationEnabled', { enabled: true });
  try {
    const point = await page.eval(`(async () => {
      const retry = ${card(failed.slot)}.querySelector('button[aria-label^="Thử lại"]');
      retry.scrollIntoView({ block: 'center' });
      await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
      const box = retry.getBoundingClientRect();
      return { x: box.left + box.width / 2, y: box.top + box.height / 2 };
    })()`);
    await page.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [point] });
    await page.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
    await landed(page, stored + 2, 'touching Retry keeps the other picture');
    check(traffic.images('PUT').length === beforeRetry + 1, 'one touch retries one picture');
  } finally {
    await page.send('Emulation.setTouchEmulationEnabled', { enabled: false });
  }
  await page.waitStatus('saved');
}

/** #1220 AC-01: a save the App refuses for one reference keeps every word and marks that reference. */
async function refusedSave(page, check, traffic, draft) {
  const saved = (await page.draft(draft)).document.source;
  const path = `/api/v1/drafts/${draft}`;
  await traffic.watch((call) => call.method === 'PUT' && call.path === path && 'hold', [`*${path}`]);
  await place(page, 'Cuối bài.', 'Cuối bài.'.length);
  await insert(page, `\n\n![Ảnh lạ](vink-media:${UNKNOWN})\n\nThêm chữ.`);
  await page.key('s', page.mod);
  await traffic.waitHeld(1, 'the App refused the reference');
  const [late] = traffic.held;
  check(late.status === 422, 'the App rejected the change');
  await page.key('z', page.mod);
  await traffic.release(late);
  await traffic.watch(() => null);
  await page.waitStatus('saved');
  check(await page.body() === saved && !await page.eval(`document.body.textContent.includes('Ảnh cần bỏ')`),
    'a delayed 422 does not mark a reference that already left');
  await page.key('Z', page.mod | 8);
  await page.waitFor(`document.querySelector('.vk-image-slot[data-state="unusable"]')`, 'the refused reference is marked');
  const marked = await page.eval(`(() => { const card = document.querySelector('.vk-image-slot[data-state="unusable"]');
    return { asset: card.dataset.asset, words: card.querySelector('.vk-image-slot__state').textContent }; })()`);
  check(marked.asset === UNKNOWN && marked.words.includes('“Ảnh lạ” không dùng được') && (await page.draft(draft)).document.source === saved
    && (await page.body()).includes('Thêm chữ.') && await page.eval(`document.body.textContent.includes('Ảnh cần bỏ')`),
    'nothing was written, nothing typed is lost, and the card says which one ' + JSON.stringify(marked));
  await page.waitFor(`document.querySelector('#publication-pictures')?.checkVisibility()
    && document.querySelector('#publication').textContent.includes('Còn ảnh chưa lưu.')`,
    'a rejected reference points to the picture instead of asking to retry the save');
  await page.capture('editor-images-refused', { requiredTargets: ['.vk-image-slot[data-state="unusable"]', '#publication-pictures'] });
  const writes = () => traffic.requests.filter(({ method, path }) => method === 'PUT' && path === `/api/v1/drafts/${draft}`).length;
  const sent = writes();
  await page.key('s', page.mod);
  await page.click('#back-to-desk');
  await page.waitFor(`${leaveDialog}?.open`, 'leaving with a refused reference');
  const question = await said(page);
  check(question.buttons.includes('leave-stay') && !question.buttons.includes('leave-save'), 'a refused draft cannot be saved unchanged');
  await page.click('#leave-stay');
  await page.waitFor(`!${leaveDialog}?.open`, 'back to fix the reference');
  await place(page, 'Thêm chữ.', 'Thêm chữ.'.length);
  await insert(page, ' Gõ tiếp.');
  await sleep(3250);
  check(writes() === sent, 'typing on does not send the refused reference again');
  await page.click('#publication-pictures');
  await page.waitFor(`document.activeElement.closest('.vk-image-slot[data-state="unusable"]') && document.activeElement.textContent === 'Bỏ ảnh'`,
    'the submission panel reveals and focuses the refused picture, even off screen');
  await page.key('Enter');
  await until(async () => (await page.draft(draft)).document.source.includes('Thêm chữ.'), 'the words are saved once the reference is gone');
  await page.waitStatus('saved');
  await place(page, 'Gõ tiếp.', 'Gõ tiếp.'.length);
  await insert(page, `\n\n![Sai](vink-media:sai)\n\nGiữ chữ.`);
  await page.key('s', page.mod);
  await page.waitFor(`document.querySelector('.vk-image-slot[data-state="unusable"]')`, 'a malformed destination without an ID');
  const rejected = writes();
  await page.key('s', page.mod);
  await sleep(2200);
  check(writes() === rejected, 'no manual or automatic resubmission of a malformed reference');
  await page.click('#save-recovery-jump');
  await page.waitFor(`document.activeElement.closest('.vk-image-slot[data-state="unusable"]') && document.activeElement.textContent === 'Bỏ ảnh'`,
    'the save action reveals and focuses the refused picture, even off screen');
  await page.key('Enter');
  await page.waitStatus('saved');
  check((await page.draft(draft)).document.source.includes('Giữ chữ.'), 'the text around the malformed reference survives');
}

/** #1220 AC-02: a draft saved elsewhere is not overwritten by a picture that lands afterwards. */
async function savedElsewhere(page, check, traffic, draft) {
  const current = await page.draft(draft), elsewhere = current.document.source + '\n\nViết ở thẻ khác.';
  const status = await page.eval(`fetch('/api/v1/drafts/${draft}', { method: 'PUT', headers: { 'content-type': 'application/json' },
    body: ${JSON.stringify(JSON.stringify({ expected_version: current.version, document: { format: 'markdown', source: elsewhere } }))} }).then((r) => r.status)`);
  check(status === 200, 'the other tab saves first ' + status);
  const stored = ids(await page.body()).length;
  await place(page, 'Cuối bài.', 'Cuối bài.'.length);
  await page.eval(`__paste({ pictures: [51] })`);
  await landed(page, stored + 1, 'a picture in the older tab');
  await page.waitStatus('conflict');
  check((await page.draft(draft)).document.source === elsewhere, 'the newer version stands');
  check(await page.eval(`!dispatchEvent(new Event('beforeunload', { cancelable: true }))`), 'and leaving would still be asked about');
  await page.click('#save-recovery-jump');
  await page.click('#keep-mine');
  await page.waitStatus('saved');
  const kept = await page.draft(draft);
  check(kept.document.source === await page.body() && kept.images.length === stored + 1, 'the author\'s choice saves the words and the picture together');
}

/** #1220 AC-03: the database brings pictures back, in the Editor and in the private view. */
async function reopening(page, args, check, traffic, draft, setEditorScene) {
  // References that must request nothing: code, an outside address and an image of no draft.
  const extra = `\n\n\`![Trong mã](vink-media:${ids(await page.body())[0]})\`\n\n![Ngoài](https://anh.example.invalid/b.png)`;
  await page.eval(`${CM}.dispatch({ changes: { from: ${CM}.state.doc.length, insert: ${JSON.stringify(extra)} } })`);
  await page.waitStatus('saved');
  const held = await page.draft(draft);
  const linked = held.images.map(({ asset_id }) => asset_id);
  const content = (from) => traffic.requests.slice(from).filter(({ method, path }) => method === 'GET' && /\/images\/[^/]+\/content$/.test(path));
  const onlyLinked = (from) => content(from).every(({ path }) => path.startsWith(`/api/v1/drafts/${draft}/images/`) && linked.includes(path.split('/').at(-2)))
    && !traffic.requests.slice(from).some(({ origin }) => origin !== args.base && origin !== 'null');

  let from = traffic.requests.length;
  await page.goto(`${args.base}/desk/${draft}`);
  await page.waitFor(READY, 'the draft again');
  await page.eval(PICTURES);
  await page.eval(`${CM}.dispatch({ selection: { anchor: 0 } }); document.querySelector('.cm-content').blur()`);
  await page.waitFor(`(() => { const drawn = [...document.querySelectorAll('.vk-image-slot[data-asset] img')]; return drawn.length > 0 && drawn.every((img) => img.naturalWidth > 0); })()`, 'stored pictures in the Editor');
  const inEditor = await page.eval(`[...document.querySelectorAll('.vk-image-slot[data-asset]')].map((card) => ({ asset: card.dataset.asset, alt: card.querySelector('img').alt,
    width: Number(card.querySelector('img').getAttribute('width')), height: Number(card.querySelector('img').getAttribute('height')) }))`);
  check(inEditor.every(({ asset, width, height }) => linked.includes(asset) && width === 640 && height === 360) && content(from).length > 0 && onlyLinked(from)
    && await page.body() === held.document.source, 'the Editor draws linked images at their stored size and asks for nothing else ' + JSON.stringify(inEditor));
  await page.capture('editor-images-reopened', { requiredTargets: ['.vk-image-slot[data-asset] img'] });

  from = traffic.requests.length;
  await page.goto(`${args.base}/desk/${draft}/read`);
  await page.waitFor(`document.querySelector('#draft-read-content img')?.naturalWidth > 0`, 'pictures in the private view');
  await page.eval(`(async () => { for (const img of document.querySelectorAll('#draft-read-content img')) { img.scrollIntoView(); await img.decode(); } })()`);
  const inView = await page.eval(`[...document.querySelectorAll('#draft-read-content img')].map((img) => ({ alt: img.alt, path: new URL(img.src).pathname,
    width: Number(img.getAttribute('width')), height: Number(img.getAttribute('height')), shown: img.getBoundingClientRect().width <= img.closest('p, li, blockquote').getBoundingClientRect().width + 1 }))`);
  const order = ids(held.document.source.split('`![Trong mã]')[0]);
  check(JSON.stringify(inView.map(({ path }) => path.split('/').at(-2))) === JSON.stringify(order) && inView.every((i) => i.width === 640 && i.height === 360 && i.shown)
    && inView.every((i) => i.alt) && inView.some((i) => i.alt === 'Bến chiều' || i.alt === 'Ảnh') && onlyLinked(from),
    'the view shows the same pictures, sizes and descriptions in source order ' + JSON.stringify(inView));
  check(await page.eval(`(() => { const body = document.querySelector('#draft-read-content'); return body.textContent.includes('![Trong mã]') && body.textContent.includes('Ngoài'); })()`),
    'code stays code and an outside picture stays its description');
  await setEditorScene(page, { width: 320, height: 900, scale: 200, theme: 'dark' });
  check(await page.eval(`document.documentElement.scrollWidth <= innerWidth + 1`), 'pictures fit 320px with 200% text in the view');
  await page.capture('editor-images-read-320-200-dark', { requiredTargets: ['#draft-read-content img'] });
  await setEditorScene(page, { width: 1440, height: 900, scale: 100, theme: 'light' });

  // Bytes that do not arrive leave the description and a way to ask again.
  await traffic.watch(({ method, path }) => method === 'GET' && path.endsWith('/content') && 'lost', ['*/api/v1/drafts/*/images/*/content']);
  await page.send('Network.setCacheDisabled', { cacheDisabled: true });
  await page.goto(`${args.base}/desk/${draft}/read`);
  // Pin one lazy frame before measuring: other failures can arrive out of order.
  await page.waitFor(`document.querySelector('#draft-read-content .vk-markdown__picture')`, 'the private read is mounted');
  await page.eval(`window.__retried = document.querySelector('#draft-read-content .vk-markdown__picture');
    __retried.scrollIntoView({ block: 'center' })`);
  await page.waitFor(`__retried.querySelector('button')?.checkVisibility()`, 'the visible retry of that picture');
  const problem = await page.eval(`(async () => {
    await document.fonts.ready;
    __retried.scrollIntoView({ block: 'center' });
    await new Promise((done) => requestAnimationFrame(done));
    const retry = __retried.querySelector('button');
    return { alt: __retried.querySelector('.vk-markdown__image').textContent, words: __retried.textContent,
      name: retry.getAttribute('aria-label'), height: retry.offsetHeight, width: retry.offsetWidth };
  })()`);
  check(problem.alt === inView[0].alt && problem.alt.length > 0 && problem.words.includes('Chưa tải được ảnh này.')
    && problem.name === 'Thử tải lại ảnh 1' && problem.height >= 44 && problem.width >= 44,
    'the description stays beside the retry ' + JSON.stringify(problem));
  await traffic.watch(() => null, ['*/api/v1/drafts/*/images/*/content']);
  await page.eval(`__retried.querySelector('button').focus()`);
  await page.key('Enter');
  await page.waitFor(`__retried.querySelector('img')?.naturalWidth > 0`, 'the picture after a retry');
  await page.send('Network.setCacheDisabled', { cacheDisabled: false });

  from = traffic.requests.length;
  await page.goto(`${args.base}/desk/${UNKNOWN}/read`);
  await page.waitFor(`document.querySelector('#draft-read-not-found')`, 'a draft that is not this author\'s');
  check(content(from).length === 0, 'and no picture is asked for');
  await page.goto(`${args.base}/desk/${draft}`);
  await page.waitFor(READY, 'back to writing');
  await page.eval(PICTURES);
}

/** #1220 AC-02: leaving names what would be lost. Nothing of it is in the draft that opens next. */
async function leaving(page, args, check, traffic, draft) {
  const saved = (await page.draft(draft)).document.source;
  await traffic.watch(({ method }) => method === 'PUT' && 'hold');
  await place(page, 'Cuối bài.', 'Cuối bài.'.length);
  await page.eval(`__paste({ pictures: [10] })`);
  await traffic.waitHeld(1, 'an upload when the author leaves');
  const [late] = traffic.held;
  check(await page.eval(`!dispatchEvent(new Event('beforeunload', { cancelable: true }))`), 'reload is guarded');
  await page.click('#back-to-desk');
  await page.waitFor(`${leaveDialog}?.open`, 'the leave question');
  const question = await said(page);
  check(question.text.includes('Còn ảnh chưa lưu') && question.text.includes('Rời đi sẽ mất 1 ảnh chưa lưu.')
    && question.buttons.includes('leave-discard') && question.buttons.includes('leave-stay') && !question.buttons.includes('leave-save'),
    'it names the loss and offers no save that cannot help ' + JSON.stringify(question));
  await page.capture('editor-images-leave', { requiredTargets: ['#leave-discard', '#leave-stay'] });
  await page.click('#leave-stay');
  await page.waitFor(`!${leaveDialog}?.open`, 'writing again');
  check(await page.eval(`location.pathname === '/desk/${draft}'`) && (await cards(page)).length === 1, 'staying keeps the picture');
  await page.click('#back-to-desk');
  await page.waitFor(`${leaveDialog}?.open`, 'the question again');
  await page.click('#leave-discard');
  await page.waitFor(`location.pathname === '/desk' && !document.querySelector('.cm-editor')`, 'back at the desk');
  await until(() => traffic.requests.some((r) => r.method === 'PUT' && r.path === late.path && r.cancelled), 'the upload is aborted');
  await traffic.release(late);
  await sleep(300);
  check((await page.draft(draft)).document.source === saved && page.errors.length === 0, 'the late answer has no page to change ' + page.errors.join(' | '));
  await page.goto(`${args.base}/desk/${draft}`);
  await page.waitFor(READY, 'the draft again');
  check(await page.body() === saved, 'the draft opens with its words and references, unchanged');
}

/** AC-04: pictures pasted before the first word wait for version 1 of their author. */
export async function firstDraftImages(page, { args, check }) {
  console.log('pictures in an empty first draft (#1219):');
  await page.viewport(390, 844);
  const traffic = new Traffic(page);
  await openDesk(page, args);
  await page.click('#create-draft');
  await page.waitFor(READY, 'empty editor');
  await page.eval(PICTURES);
  await page.eval(`window.__view = ${CM}; __paste({ pictures: [1, 2] })`);
  await page.waitFor(`__cards().length === 2 && __cards().every(({ state, drawn }) => state === 'needs_text' && drawn)`, 'pictures without words');
  const shown = await cards(page);
  check(shown.every(({ words: state }) => state === 'Thêm tiêu đề hoặc vài chữ để lưu ảnh.') && await page.eval(`document.querySelector('.vk-editor-placeholder').hidden`),
    'the card asks for a title or a few words ' + JSON.stringify(shown));
  await page.capture('editor-images-needs-text-390', { requiredTargets: ['.vk-image-slot'] });
  await sleep(3250);
  await page.key('s', page.mod);
  await sleep(300);
  const writes = () => traffic.requests.filter(({ method, path }) => ['POST', 'PUT'].includes(method) && path.startsWith('/api/v1/drafts'));
  check(writes().length === 0 && await page.eval(`location.pathname === '/desk/new'`), 'autosave and Ctrl+S create no empty draft and send no picture');

  // Version 1 is confirmed only when its answer arrives.
  await traffic.watch(({ method, path }) => method === 'POST' && path === '/api/v1/drafts' && 'hold', ['*/api/v1/drafts', '*/api/v1/drafts/*/images*']);
  await page.eval(`${CM}.focus()`);
  await insert(page, '# Mưa đầu mùa');
  await waitCards(page, [[1, 'needs_draft'], [2, 'needs_draft']], 'pictures wait for the draft');
  await traffic.waitHeld(1, 'the first save');
  await sleep(300);
  check(traffic.images().length === 0, 'no picture is sent before version 1 is confirmed');
  await traffic.release(traffic.held[0]);
  await page.waitFor(`location.pathname !== '/desk/new' && __cards().length === 0`, 'both pictures after version 1');
  const id = await page.eval(`location.pathname.split('/').pop()`);
  check(await page.eval(`__view === ${CM} && document.querySelectorAll('.cm-editor').length === 1`) &&
    traffic.images().every(({ path }) => path.startsWith(`/api/v1/drafts/${id}/images`)), 'the address changes under the same EditorView');
  const source = await page.body();
  check(ids(source).length === 2 && source.startsWith('# Mưa đầu mùa\n\n![') && await page.eval(`(() => { const { main } = ${CM}.state.selection;
    return main.empty && main.head === '# Mưa đầu mùa'.length; })()`), 'the title still opens the work, with the pictures under it and the caret behind it ' + JSON.stringify(source));
  await until(async () => (await page.draft(id)).document.source === source, 'version 2 holds the references');
  const draft = await page.draft(id);
  check(draft.title === 'Mưa đầu mùa' && draft.images.length === 2, 'the App has the title and both images');
  await traffic.close();
}
