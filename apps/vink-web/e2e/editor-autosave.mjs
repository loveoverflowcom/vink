// Layout/keyboard matrices inspect transient dirty states for minutes. Hold the debounce
// clock in that document only. The lifecycle scenario below uses the real browser timer.
export async function holdEditorDebounce(page) {
  await page.eval(`(() => {
    if (window.__restoreEditorClock) return;
    const clock = window.setTimeout;
    window.setTimeout = (cb, delay, ...args) => clock.call(window, cb,
      delay === 1500 ? 2147483647 : delay, ...args);
    window.__restoreEditorClock = () => {
      window.setTimeout = clock;
      delete window.__restoreEditorClock;
    };
  })()`);
}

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
  const source = '# Thử lưu tự động\n\n';
  await page.typeInBody(source);
  await page.waitFor("location.pathname !== '/desk/new'", 'first title autosaves without a click');
  await page.waitStatus('saved');
  const path = await page.eval('location.pathname');
  const id = path.split('/').pop();
  const created = await page.draft(id);
  check(created.version === 1 && created.title === 'Thử lưu tự động' && created.document.source === source && await page.eval(silent),
    'first autosave persists the exact title and stays silent');
  await page.click('#back-to-desk'); await page.waitFor("location.pathname === '/desk'", 'clean exit');
  await page.goto(base + path); await page.waitFor(ready, 'clean reopen');
  await sleep(1800);
  check((await page.draft(id)).version === 1 && await page.status() === 'saved' && await page.eval(silent), 'mount and reopen do not write and stay silent');

  await page.waitFor("document.querySelector('#publication')?.dataset.phase === 'ready'", 'private publication state');
  check(await page.eval("!document.querySelector('#editor-submit-revision')"), '#1256 a private draft has no revision shortcut');
  const gate = new SaveGate(page);
  await gate.enable();
  await page.typeInBody('Mưa\n  qua hiên.');
  check(await page.eval(`${label} === '' && document.querySelector('#save')?.textContent === 'Lưu'`),
    'an edit waiting for autosave is silent and keeps manual Lưu');
  const first = await gate.next();
  check(await page.status() === 'saving' && await page.eval(`${label} === '' && ${idle}`),
    'a quick autosave send keeps Lưu in place without progress');
  await page.waitFor(`${label} === 'Đang lưu'`, 'a slow autosave send shows progress', 5000);
  await page.typeInBody('\n\nĐêm về.');
  await gate.release(first); await page.waitStatus('unsaved');
  check((await page.draft(id)).document.source === '# Thử lưu tự động\n\nMưa\n  qua hiên.', 'first ACK confirms only its own body');
  await gate.release(await gate.next()); await page.waitStatus('saved');
  const stored = await page.draft(id);
  check(stored.version === 3 && stored.document.source === '# Thử lưu tự động\n\nMưa\n  qua hiên.\n\nĐêm về.', 'newer edit autosaves with the acknowledged version and exact stanzas');
  check(await page.eval(silent), 'acknowledged autosave is silent');
  check(await page.eval("!document.querySelector('#editor-submit-revision')"), '#1256 saving a private draft does not offer a public revision');
  await page.click('#save');
  await page.waitFor("document.querySelector('#save').textContent === 'Đã lưu' && document.querySelector('#save [data-draft-icon=check]')", 'a press with nothing to send answers Đã lưu');
  check(await page.eval(`${label} === 'Đã lưu' && document.querySelector('[data-testid=save-status]').getBoundingClientRect().width <= 1 && document.activeElement.id === 'save'`),
    'the answer is announced once, not shown twice, and focus stays on Lưu');
  await page.waitFor(silent, 'the answer goes away by itself', 5000);
  check(!gate.held.length && (await page.draft(id)).version === 3, 'the clean press writes nothing');
  await gate.disable();

  await page.eval("{const v=document.querySelector('.cm-content').cmTile.root.view;v.focus();v.dispatch({selection:{anchor:v.state.doc.line(1).to}})}");
  await page.send('Input.imeSetComposition', {text:'ư', selectionStart:1, selectionEnd:1});
  await sleep(1800);
  check((await page.draft(id)).version === 3, 'open title composition cannot autosave');
  await page.send('Input.insertText', {text:'ưa'});
  await page.waitStatus('saved');
  check((await page.draft(id)).title === await page.eval("document.querySelector('.cm-content').cmTile.root.view.state.doc.line(1).text.slice(2).trim().normalize('NFC')"), 'committed title autosaves without a second input');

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
  await page.click('#save'); await page.waitStatus('conflict');
  check((await page.draft(id)).version === savedBeforeLoss.version, 'readback after lost ACK avoids a second PUT');
  await page.click('#save-recovery-jump'); await page.click('#keep-mine');
  await page.waitStatus('saved');

  await gate.enable();
  await page.typeInBody(' Hẹn mai.');
  const leaving = await gate.next();
  await page.click('#back-to-desk');
  await page.waitFor("document.querySelector('#leave-editor').open", 'autosave pending on exit');
  await gate.release(leaving); await page.waitStatus('saved');
  const beforeExit = await page.draft(id);
  await page.click('#leave-save');
  await page.waitFor("location.pathname === '/desk'", 'ACK before leave choice permits exit');
  check((await page.draft(id)).version === beforeExit.version && !gate.held.length, 'confirmed exit issues no extra PUT');
  await gate.disable();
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
    await sleep(1800);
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
