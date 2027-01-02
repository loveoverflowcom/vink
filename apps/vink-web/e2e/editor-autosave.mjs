import { chooseAudience, openPanel, pickTopic, SENDS } from './editor-panel.mjs';
import { Wire } from './page-wire.mjs';

const IDLE = 3000;

// Layout/keyboard matrices inspect transient dirty states for minutes. Hold the debounce
// clock in that document only. The lifecycle scenario below uses the real browser timer.
export async function holdEditorDebounce(page) {
  await page.eval(`(() => {
    if (window.__restoreEditorClock) return;
    const clock = window.setTimeout;
    window.setTimeout = (cb, delay, ...args) => clock.call(window, cb,
      delay === ${IDLE} ? 2147483647 : delay, ...args);
    window.__restoreEditorClock = () => {
      window.setTimeout = clock;
      delete window.__restoreEditorClock;
    };
  })()`);
}

/** #1435: a draft that is only for its author offers a plain save, and nothing to send. */
const ONLY_SAVES = "document.querySelector('#save:not([aria-disabled=true]) [data-action=draft]')";

export async function editorAutosave(page, { base, check, openPage, SaveGate, sleep }) {
  const ready = "document.querySelector('.cm-content[contenteditable=true]')";
  const label = "document.querySelector('[data-testid=save-status]').textContent";
  // #593 AC-12: success is silent; the token and the server version stay the oracle.
  // The quiet “Lưu” stays in place with nothing to send (owner, 25/12/2026).
  const idle = "document.querySelector('#save')?.textContent === 'Lưu' && document.querySelector('#save').classList.contains('vk-ui-button--tonal') && !document.querySelector('#save').ariaBusy";
  const silent = `${label} === '' && !document.querySelector('#save-slot .vk-save-slot__icon') && ${idle} && !document.querySelector('[data-testid=tag-status]')`;
  await page.goto(base + '/desk');
  await page.waitFor("document.querySelector('#create-draft')", 'desk for autosave');
  await page.click('#create-draft');
  await page.waitFor(ready, 'private autosave fixture');
  // #1192 opens a local editor. Only the first successful autosave gives it a server URL.
  check(await page.eval("location.pathname === '/desk/new'"), 'empty draft starts locally');
  // #1435 AC-02: the audience is chosen before the first save, and the choice survives it.
  check(await page.eval(`${SENDS} && document.querySelector('#save').textContent === 'Lưu và gửi duyệt'`), 'a draft never sent starts on Công khai');
  await chooseAudience(page, 'private');
  await page.waitFor(idle, 'only for me: the button saves the draft');
  const source = '# Thử lưu tự động\n\n';
  const writes = [];
  const monitor = ({sessionId, method, params}) => {
    if (sessionId !== page.sessionId || method !== 'Network.requestWillBeSent') return;
    const path = new URL(params.request.url).pathname;
    if (/^\/api\/v1\/drafts(?:\/[^/]+(?:\/tags)?)?$/.test(path) && /^(POST|PUT)$/.test(params.request.method))
      writes.push({part: path.endsWith('/tags') ? 'tags' : 'text', time: Math.round(params.wallTime * 1000)});
  };
  page.cdp.listeners.push(monitor);
  const start = Date.now();
  await page.typeInBody('# Thử lưu');
  await sleep(2000);
  const resumed = Date.now();
  await page.send('Input.insertText', {text:' tự động\n\n'});
  await page.waitStatus('saved');
  console.log('1436 typing', {gap:resumed-start, writes:writes.map(w => w.time-start), last:writes.at(-1)?.time-resumed});
  check(writes.length === 1 && writes[0].time-resumed >= IDLE && writes[0].time-resumed < IDLE + 1000, 'one save after three idle seconds, none during the two-second pause');
  await page.waitFor("location.pathname !== '/desk/new'", 'first title autosaves without a click');
  await page.waitStatus('saved');
  const path = await page.eval('location.pathname');
  const id = path.split('/').pop();
  const created = await page.draft(id);
  check(created.version === 1 && created.title === 'Thử lưu tự động' && created.document.source === source && await page.eval(silent),
    'first autosave persists the exact title and stays silent');
  await page.waitFor("document.querySelector('#publication')?.dataset.phase === 'ready'", 'the first state of the saved draft');
  check(await page.eval(`Boolean(${ONLY_SAVES}) && document.querySelector('#audience-visibility-private').checked`), 'the choice made before the first save stays');
  await page.click('#back-to-desk'); await page.waitFor("location.pathname === '/desk'", 'clean exit');
  await page.goto(base + path); await page.waitFor(ready, 'clean reopen');
  await page.waitFor(SENDS, 'a reopened draft that was never sent starts on Công khai again');
  await chooseAudience(page, 'private');
  await sleep(IDLE + 250);
  check((await page.draft(id)).version === 1 && await page.status() === 'saved' && await page.eval(silent), 'mount and reopen do not write and stay silent');

  await page.waitFor("document.querySelector('#publication')?.dataset.phase === 'ready'", 'private publication state');
  check(await page.eval(`Boolean(${ONLY_SAVES})`), '#1256 a private draft has nothing to send');
  const gate = new SaveGate(page);
  await gate.enable();
  await page.typeInBody('Mưa\n  qua hiên.');
  check(await page.eval(`${label} === '' && document.querySelector('#save')?.textContent === 'Lưu'`),
    'an edit waiting for autosave is silent and keeps manual Lưu');
  const first = await gate.next();
  const sending = Date.now();
  check(await page.status() === 'saving' && await page.eval(`${label} === '' && ${idle}`),
    'a quick autosave send keeps Lưu in place without progress');
  await page.waitFor(`${label} === 'Đang lưu'`, 'a slow autosave send shows progress', 5000);
  console.log('1436 saving indicator ms after interception', Date.now() - sending);
  check(Date.now() - sending >= 1100, 'pending progress waits for the slow-send threshold');
  await page.typeInBody('\n\nĐêm về.');
  await gate.release(first); await page.waitStatus('unsaved');
  check(await page.eval(label) === '', 'a late ACK cannot end the silent wait for a newer edit');
  check((await page.draft(id)).document.source === '# Thử lưu tự động\n\nMưa\n  qua hiên.', 'first ACK confirms only its own body');
  await gate.release(await gate.next()); await page.waitStatus('saved');
  const stored = await page.draft(id);
  check(stored.version === 3 && stored.document.source === '# Thử lưu tự động\n\nMưa\n  qua hiên.\n\nĐêm về.', 'newer edit autosaves with the acknowledged version and exact stanzas');
  check(await page.eval(silent), 'acknowledged autosave is silent');
  check(await page.eval(`Boolean(${ONLY_SAVES})`), '#1256 saving a private draft does not offer to send it');
  await page.click('#save');
  await page.waitFor("document.querySelector('#save').textContent === 'Đã lưu' && document.querySelector('#save [data-draft-icon=check]')", 'a press with nothing to send answers Đã lưu');
  check(await page.eval(`${label} === 'Đã lưu' && document.querySelector('[data-testid=save-status]').getBoundingClientRect().width <= 1 && document.activeElement.id === 'save'`),
    'the answer is announced once, not shown twice, and focus stays on Lưu');
  await page.waitFor(silent, 'the answer goes away by itself', 5000);
  check(!gate.held.length && (await page.draft(id)).version === 3, 'the clean press writes nothing');
  await gate.disable();

  await page.eval("{const v=document.querySelector('.cm-content').cmTile.root.view;v.focus();v.dispatch({selection:{anchor:v.state.doc.line(1).to}})}");
  const beforeIme = writes.length;
  await page.send('Input.imeSetComposition', {text:'ư', selectionStart:1, selectionEnd:1});
  await sleep(IDLE + 250);
  check(writes.length === beforeIme && (await page.draft(id)).version === 3, 'open title composition cannot autosave');
  const commitIme = Date.now();
  await page.send('Input.insertText', {text:'ưa'});
  await page.waitStatus('saved');
  check(writes.length === beforeIme + 1 && writes.at(-1).time - commitIme >= IDLE && (await page.draft(id)).title === await page.eval("document.querySelector('.cm-content').cmTile.root.view.state.doc.line(1).text.slice(2).trim().normalize('NFC')"), 'committed title autosaves without a second input');

  // A response-stage pause allows the PostgreSQL commit through first.
  const response = new SaveGate(page, 'Response');
  await response.enable();
  await page.typeInBody(' Đã ghi.');
  const committed = await response.next();
  const savedBeforeLoss = await page.draft(id);
  check(savedBeforeLoss.document.source.endsWith(' Đã ghi.'), 'server committed while autosave still awaits ACK');
  await response.fail(committed); await response.disable();
  await page.waitStatus('failed');
  check(await page.eval(label) === 'Chưa rõ đã lưu', 'missing ACK on an online browser remains uncertain');
  const countBeforeRead = writes.length;
  await page.waitStatus('saved', 'exact readback recovers the missing ACK automatically');
  check(writes.length === countBeforeRead && (await page.draft(id)).version === savedBeforeLoss.version,
    'readback after lost ACK avoids a second PUT');
  await metadataAndReconnect(page, {check, sleep, id, writes});
  await boundedRecovery(page, {sleep, check, id});

  await gate.enable();
  await page.viewport(390, 844);
  await page.typeInBody(' Hẹn mai.');
  const leaving = await gate.next();
  await page.click('#back-to-desk');
  check(!await page.dialogOpen('leave-editor') && await page.eval('location.pathname') === path &&
    await page.eval("!window.dispatchEvent(new Event('beforeunload', {cancelable:true}))"),
    'departure waits without a dialog and retains beforeunload until ACK');
  const beforeExit = await page.draft(id);
  await gate.release(leaving);
  await page.waitFor("location.pathname === '/desk'", 'existing save ACK completes departure');
  check((await page.draft(id)).version === beforeExit.version + 1 && !gate.held.length, 'confirmed exit issues no extra PUT');
  await gate.disable();
  await page.viewport(1440, 900);
  page.cdp.listeners = page.cdp.listeners.filter(item => item !== monitor);
  await page.waitFor("document.querySelector('#create-draft')", 'Desk for the first-save exit');
  await firstSaveExit(page, {check, sleep});
  await page.goto(base + path); await page.waitFor(ready, 'reopen after acknowledged exit');

  const other = await openPage();
  // Open a deep link before the tab has received its first private account scope. Since #492
  // the session answer carries the account, so holding it holds the first scope.
  let holdAccount;
  const accountPaused = new Promise(resolve => { holdAccount = resolve; });
  const interceptAccount = event => {
    if (event.sessionId === other.sessionId && event.method === 'Fetch.requestPaused') {
      holdAccount(event.params.requestId);
    }
  };
  other.cdp.listeners.push(interceptAccount);
  await other.send('Fetch.enable', {patterns: [{urlPattern: '*/api/v1/auth/session'}]});
  try {
    await other.goto(base + path);
    const accountRequest = await Promise.race([
      accountPaused, sleep(10000).then(() => { throw Error('first session read did not start'); }),
    ]);
    await other.waitFor(ready, 'draft may open before first account read completes');
    const version = (await other.draft(id)).version;
    await other.typeInBody(' Tab hai.');
    await sleep(IDLE + 250);
    check(await other.status() === 'unsaved' && (await other.draft(id)).version === version,
      'early edit stays buffered until the account is confirmed');
    await other.send('Fetch.continueRequest', { requestId: accountRequest });
  } finally {
    await other.send('Fetch.disable');
    other.cdp.listeners = other.cdp.listeners.filter(event => event !== interceptAccount);
  }
  await other.waitStatus('saved', 'early edit autosaves under the confirmed account');
  await page.send('Page.bringToFront');
  await page.typeInBody(' Tab một.'); await page.waitStatus('conflict');
  check(await page.eval(label) === 'Xung đột' && (await page.body()).endsWith(' Tab một.') &&
    (await page.draft(id)).document.source.endsWith(' Tab hai.'), 'stale autosave from a second live editor preserves both buffers');
  await page.click('#back-to-desk');
  await page.waitFor("document.querySelector('#leave-editor').open", 'conflict blocks departure');
}

async function metadataAndReconnect(page, {check, sleep, id, writes}) {
  const tags = "document.querySelector('#work-info')?.dataset.tagStatus";
  const form = "document.querySelector('#work-tags-form-select')";
  const ready = tags + " === 'saved' && " + form + "?.options.length > 2";
  const saved = "document.querySelector('#save-slot')?.dataset.status === 'saved'";
  const caret = () => page.eval(`(() => {
    const view = document.querySelector('.cm-content').cmTile.root.view;
    return view.hasFocus && view.state.selection.main.empty && view.state.selection.main.head === view.state.doc.length;
  })()`);
  const pick = index => page.eval(`(() => {
    const node = ${form};
    node.selectedIndex = ${index};
    node.dispatchEvent(new Event('change', {bubbles:true}));
    return node.value;
  })()`);
  await page.viewport(1440, 900);
  await openPanel(page);
  await page.waitFor(ready, 'catalog and draft metadata');
  const before = await page.draft(id);
  const first = writes.length;
  await pick(1);
  const choice = await pickTopic(page, 'Ký ức');
  await page.waitFor(tags + " === 'saved'", 'metadata-only autosave');
  const changes = writes.slice(first);
  console.log('1436 metadata', changes.map(w => [w.part, w.time - choice]));
  check(changes.length === 1 && changes[0].part === 'tags' && changes[0].time - choice >= IDLE &&
    changes[0].time - choice < IDLE + 1000 && (await page.draft(id)).version === before.version,
    'one metadata write three seconds after the last choice and no text write');
  const selected = await page.eval(form + '.value');
  await page.reload();
  await page.waitFor(ready + " && document.querySelector('.cm-content[contenteditable=true]')", 'reloaded selection');
  check(selected && await page.eval(form + '.value') === selected &&
    await page.eval("document.querySelector('#work-tags-themes .vk-tag-chip__label')?.textContent") === 'Ký ức',
    'both form and topic survive a real reload');

  const wire = new Wire(page);
  const suffix = '/drafts/' + id;
  const connection = offline => page.send('Network.emulateNetworkConditions', {
    offline, latency:0, downloadThroughput:-1, uploadThroughput:-1,
  });
  await wire.enable();
  try {
    wire.holdResponse = {method:'PUT', suffix:'/tags'};
    const offset = writes.length;
    await pick(2);
    await sleep(650);
    const last = Date.now();
    await page.typeInBody(' Cùng một nhịp.');
    await wire.heldAnswer();
    await page.waitFor(tags + " === 'saving'", 'metadata answer in flight');
    const burst = writes.slice(offset);
    console.log('1436 mixed', burst.map(w => [w.part, w.time-last]));
    check(burst.map(w => w.part).sort().join() === 'tags,text' &&
      burst.every(w => w.time-last >= IDLE && w.time-last < IDLE + 1000),
      'choosing then typing moves the shared deadline for both writes');
    await pick(1);
    await sleep(IDLE + 200);
    check(writes.length === offset + 2 && await page.status() === 'saving', 'one metadata write in flight');
    await wire.releaseAnswer();
    await page.waitFor(ready + ' && ' + saved, 'queued metadata drains after ACK');
    check(writes.length === offset + 3 && writes.at(-1).part === 'tags' && await page.eval(form + '.value') === selected,
      'only the newer selection drains, no duplicate text write');

    wire.drop = {method:'PUT', suffix:'/tags'};
    const read = wire.count('GET','/tags'), put = wire.count('PUT','/tags');
    await pick(2);
    await page.waitStatus('failed');
    await page.waitStatus('saved', 'lost metadata ACK confirmed by GET');
    check(wire.dropped === 1 && wire.count('GET','/tags') === read + 1 && wire.count('PUT','/tags') === put + 1,
      'an exact metadata readback avoids a blind second write');

    await connection(true);
    await page.waitFor('!navigator.onLine', 'CDP disconnected the browser');
    await pick(1);
    await page.typeInBody(' Đang mất mạng.');
    await page.waitFor(tags + " === 'failed' && document.querySelector('[data-testid=save-status]').textContent === 'Mất kết nối'",
      'offline text and metadata remain unconfirmed');
    await page.typeInBody(' Vẫn viết e\u0302\u0301.\n\n  Trên hiên.');
    const raw = await page.body();
    check(await caret() && !await page.eval("window.dispatchEvent(new Event('beforeunload',{cancelable:true}))"),
      'the editor retains the exact caret and the tab guard offline');
    await sleep(IDLE + 200);
    const resume = wire.requests.length;
    await connection(false);
    await page.waitStatus('saved', 'online resumes both draft parts without a press');
    const traffic = wire.requests.slice(resume);
    const roundTrip = path => traffic.filter(r => r.path.endsWith(path)).map(r => r.method).join();
    console.log('1436 reconnect', {text:roundTrip(suffix), tags:roundTrip('/tags')});
    check(roundTrip(suffix) === 'GET,PUT' && roundTrip('/tags') === 'GET,PUT' && await caret() &&
      await page.body() === raw && (await page.draft(id)).document.source === raw &&
      await page.eval(form + '.value') === selected,
      'each owner reads its version before one write, preserving text, selection and caret');
    await page.reload();
    await page.waitFor(ready + " && document.querySelector('.cm-content[contenteditable=true]')", 'reload after reconnect');
    check(await page.eval(form + '.value') === selected && await page.body() === raw, 'recovered fields persist');
  } finally {
    await connection(false);
    await wire.close();
  }
}

// A second transient outage does not buy an unlimited loop. Hold the editor
// open beyond the final retry and check the number and kind of actual requests.
async function boundedRecovery(page, {sleep, check, id}) {
  const path = '/api/v1/drafts/' + id;
  const trace = [];
  const deny = ({sessionId, method, params}) => {
    if (sessionId !== page.sessionId || method !== 'Fetch.requestPaused') return;
    trace.push([params.request.method, Date.now()]);
    page.send('Fetch.failRequest', {requestId:params.requestId, errorReason:'ConnectionClosed'}).catch(() => {});
  };
  page.cdp.listeners.push(deny);
  await page.send('Fetch.enable', {patterns:[{urlPattern:'*' + path}]});
  try {
    await page.typeInBody(' Mạng chập chờn.');
    await page.waitStatus('failed');
    await sleep(21000);
    const timeline = trace.map(([method, t]) => [method, t-trace[0][1]]);
    console.log('1436 outage', timeline);
    check(trace.map(([method]) => method).join() === 'PUT,GET,GET' &&
      timeline[1][1] >= 3950 && timeline[2][1] - timeline[1][1] >= 11950 &&
      await page.status() === 'failed', 'only two spaced reads and no blind replay during prolonged failure');
  } finally {
    await page.send('Fetch.disable');
    page.cdp.listeners = page.cdp.listeners.filter(item => item !== deny);
  }
  await page.click('#save');
  await page.waitStatus('saved', 'manual retry remains available after the budget');
  check((await page.draft(id)).document.source === await page.body(), 'explicit retry stores the full buffer');
}

async function firstSaveExit(page, {check, sleep}) {
  await page.click('#create-draft');
  await page.waitFor("document.querySelector('.cm-content[contenteditable=true]')", 'local draft for immediate exit');
  await openPanel(page);
  const wire = new Wire(page);
  await wire.enable(['*/api/v1/drafts*']);
  try {
    await pickTopic(page, 'Ký ức');
    await page.waitFor("document.querySelector('.vk-local-tags')", 'the topic stays on the page');
    await sleep(IDLE + 200);
    check(!wire.count('POST','/drafts') && !wire.count('PUT','/tags'), 'a topic alone never creates a draft');
    wire.holdResponse = {method:'PUT', suffix:'/tags'};
    await page.typeInBody('Một dòng rồi đi.');
    const start = Date.now();
    await page.click('#back-to-desk');
    await wire.heldAnswer();
    const ms = Date.now() - start;
    const id = await page.eval("location.pathname.split('/').pop()");
    check(ms < IDLE && id !== 'new' && !await page.dialogOpen('leave-editor') &&
      wire.count('POST','/drafts') === 1 && wire.count('PUT','/tags') === 1 &&
      !await page.eval("window.dispatchEvent(new Event('beforeunload',{cancelable:true}))"),
      'Bàn viết flushes text then waits for the dependent metadata response before leaving');
    console.log('1436 exit through first POST + held tags PUT in ms', ms);
    await wire.releaseAnswer();
    await page.waitFor("location.pathname === '/desk'", 'leave after the first metadata ACK');
    const tags = await page.eval(`fetch('/api/v1/drafts/${id}/tags').then(r=>r.json())`);
    check(tags.themes[0]?.label === 'Ký ức' && (await page.draft(id)).document.source === 'Một dòng rồi đi.',
      'the first saved text and the earlier local topic are both durable');
  } finally {
    await wire.close();
  }
}

// Pending timers and live listeners of this document, counted by replacing the browser's own
// functions before the app starts. Shorter timers belong to widgets, not to saving.
const LEDGER = `(() => {
  const timers = new Map(), live = new Map();
  const { setTimeout: start, clearTimeout: stop } = window;
  window.setTimeout = (run, ms = 0, ...args) => {
    const id = start.call(window, (...given) => { timers.delete(id); return run(...given); }, ms, ...args);
    timers.set(id, ms);
    return id;
  };
  window.clearTimeout = id => { timers.delete(id); stop.call(window, id); };
  for (const [name, target, types] of [
    ['window', window, ['beforeunload', 'online', 'resize']],
    ['viewport', window.visualViewport, ['resize', 'scroll']],
  ]) {
    const { addEventListener: add, removeEventListener: remove } = target;
    for (const type of types) live.set(name + ':' + type, new Set());
    target.addEventListener = function (type, run, options) {
      live.get(name + ':' + type)?.add(run);
      return add.call(this, type, run, options);
    };
    target.removeEventListener = function (type, run, options) {
      live.get(name + ':' + type)?.delete(run);
      return remove.call(this, type, run, options);
    };
  }
  window.__ledger = () => ({
    timers: [...timers.values()].filter(ms => ms >= 1000).sort((a, b) => a - b),
    listeners: Object.fromEntries([...live].map(([key, runs]) => [key, runs.size])),
  });
})()`;

/** #1491: opening the same draft again never adds a timer, a listener or a write, and an editor
 * that was left takes all of its own with it, also with a save on its way. */
export async function editorLifetime(page, { base, check, sleep, SaveGate }) {
  const ready = "document.querySelector('.cm-content[contenteditable=true]') && document.querySelector('#work-info')?.dataset.tagStatus === 'saved' && document.querySelector('#publication')?.dataset.phase === 'ready'";
  const { identifier } = await page.send('Page.addScriptToEvaluateOnNewDocument', { source: LEDGER });
  const writes = [];
  const monitor = ({ sessionId, method, params }) => {
    if (sessionId === page.sessionId && method === 'Network.requestWillBeSent' && /^(POST|PUT)$/.test(params.request.method)
      && new URL(params.request.url).pathname.startsWith('/api/v1/drafts')) writes.push(params.request.method);
  };
  page.cdp.listeners.push(monitor);
  const gate = new SaveGate(page);
  const ledger = () => page.eval('window.__ledger()');
  // The clean editor and the list may keep timers of their own; these delays are only the editor's.
  const waits = async () => (await ledger()).timers.filter(ms => [1200, 2000, 3000, 4000, 5000, 12000].includes(ms));
  const listeners = async () => JSON.stringify((await ledger()).listeners);
  const list = "location.pathname === '/desk' && document.querySelector('[data-testid=draft-content]')?.getAttribute('aria-busy') === 'false'";
  const discard = async what => {
    await page.eval('history.back()');
    await page.waitFor("document.querySelector('#leave-editor').open", `${what}: the leave dialog`);
    await page.click('#leave-discard');
    await page.waitFor(list, `${what}: back in the list`);
  };
  try {
    await page.viewport(1440, 900);
    await page.goto(base + '/desk?tab=drafts');
    await page.waitFor(`${list} && document.querySelector('#create-draft')`, 'drafts before the first editor');
    const before = await listeners();
    await page.click('#create-draft');
    await page.waitFor("document.querySelector('.cm-content[contenteditable=true]')", 'a new local editor');
    await page.typeInBody('# Mở lại nhiều lần\n\nMưa.');
    await page.waitStatus('saved');
    const path = await page.eval('location.pathname');
    const id = path.split('/').pop();
    await page.click('#back-to-desk');
    await page.waitFor(list, 'the saved editor leaves without asking');
    check(await listeners() === before, 'the first editor takes its listeners with it');
    let open;
    for (const round of [1, 2, 3]) {
      await page.waitFor(`document.querySelector('a[href="${path}"]')`, 'the draft in the list');
      await page.click(`a[href="${path}"]`);
      await page.waitFor(`location.pathname === '${path}' && ${ready}`, `opening ${round}`);
      open ??= await listeners();
      check(await listeners() === open && open !== before && !(await waits()).length,
        `opening ${round} holds one set of listeners and waits for nothing`);
      const sent = writes.length;
      await page.typeInBody(' Bỏ.');
      const waiting = await waits();
      check(waiting.join() === '3000,5000', `one edit starts one autosave and one quiet wait (${waiting})`);
      await discard(`round ${round}`);
      check(!(await waits()).length && await listeners() === before, `leaving ${round} ends every timer and listener of the editor`);
      if (round === 3) await sleep(3500);
      check(writes.length === sent, `leaving ${round} sends nothing`);
    }
    await page.click(`a[href="${path}"]`);
    await page.waitFor(`location.pathname === '${path}' && ${ready}`, 'opening with a held save');
    check((await page.draft(id)).version === 1, 'the discarded edits never reached the server');
    await gate.enable();
    await page.typeInBody(' Đang gửi.');
    await page.key('s', page.mod);
    const held = await gate.next();
    await discard('a save on its way');
    await gate.release(held);
    await sleep(500);
    check(!(await waits()).length && await listeners() === before && !gate.held.length && await page.eval(list),
      'the late answer of an editor that is gone starts no timer and no write');
  } finally {
    await gate.disable();
    page.cdp.listeners = page.cdp.listeners.filter(item => item !== monitor);
    await page.send('Page.removeScriptToEvaluateOnNewDocument', { identifier });
  }
}
