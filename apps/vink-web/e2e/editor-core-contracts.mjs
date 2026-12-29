import { checkHover } from '../../../packages/ui-system/leptos/e2e/pointer-feedback.mjs';
import { holdAnswer } from './auth-browser-network.mjs';
import { saveDraft } from './editor-panel.mjs';

async function checkPresets() {
  const core = await import('/pkg/vink-editor.js');
  const host = document.createElement('div');
  document.body.append(host);
  const results = [];
  try {
    for (const preset of ['document', 'comment']) {
      for (const format of preset === 'document' ? ['markdown'] : ['plain', 'markdown']) {
        const composition = [];
        let changes = 0;
        let outlines = 0;
        const handle = core.createEditor(host, {
          preset, format, text: '# Mưa\n\n**Phố**', labelledBy: 'label', describedBy: 'hint',
          onChange: () => changes++, onComposition: active => composition.push(active),
          onOutline: () => outlines++,
        });
        try {
          const { view } = handle;
          const heading = Boolean(host.querySelector('.cm-writing-h1'));
          const bold = Boolean(host.querySelector('.cm-writing-bold'));
          view.contentDOM.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true }));
          view.contentDOM.dispatchEvent(new CompositionEvent('compositionend', { bubbles: true }));
          await new Promise(r => setTimeout(r, 55));
          const noEdit = changes === 0;
          view.dispatch({ selection: { anchor: 2, head: 5 } });
          const formatted = core.applyInlineFormat(handle, 'italic');
          const changed = changes;
          const headingAllowed = core.applyHeading(handle, 2);
          results.push({ preset, format, heading, bold, noEdit, composition,
            formatted, changed, headingAllowed, outlines,
            sameEditor: view === handle.view && view.dom.isConnected });
        } finally {
          core.destroyEditor(handle);
        }
      }
    }
    const options = { preset: 'comment', format: 'markdown', text: 'Trăng',
      readOnly: true, labelledBy: 'label', describedBy: 'hint', onChange() {} };
    const readOnlyDraft = core.createEditor(host, {...options, preset: 'document'});
    const searchOnly = core.openDocumentSearch(readOnlyDraft) &&
      host.querySelectorAll('.vk-find input').length === 1 && !host.querySelector('.vk-find-toggle');
    core.destroyEditor(readOnlyDraft);
    const locked = core.createEditor(host, options);
    locked.view.contentDOM.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    locked.view.dispatch({ changes: { from: 0, insert: 'x' }, userEvent: 'input.type' });
    const readonly = searchOnly && !core.openDocumentSearch(readOnlyDraft) &&
      !core.openDocumentSearch(locked) && !locked.view.contentDOM.isContentEditable && locked.view.state.readOnly &&
      !core.applyInlineFormat(locked, 'bold') && core.getText(locked) === options.text;
    let duplicateRefused = false;
    try { core.createEditor(host, options); } catch { duplicateRefused = true; }
    core.destroyEditor(locked);
    core.destroyEditor(locked);
    let failedCleanly = false;
    try {
      core.createEditor(host, { ...options, preset: 'document', onOutline() { throw Error('fixture callback'); } });
    } catch {
      failedCleanly = !host.firstChild && !host.hasAttribute('data-vink-editor');
    }
    return { results, readonly, duplicateRefused, failedCleanly };
  } finally {
    host.remove();
  }
}

export async function editorCoreContracts(page, { args, check, sampleWork }) {
  const witness = await page.eval('(' + checkPresets + ')()');
  for (const row of witness.results) {
    const markdown = row.format === 'markdown';
    const documentMarkdown = row.preset === 'document' && markdown;
    check(row.heading === documentMarkdown && row.bold === markdown &&
      row.headingAllowed === documentMarkdown && row.formatted === markdown &&
      row.changed === Number(markdown) && row.noEdit && row.sameEditor &&
      JSON.stringify(row.composition) === '[true,false]' && (row.outlines > 0) === (row.preset === 'document'),
    'shared editor ' + row.preset + '/' + row.format + ': decorations, composition-only notification and command fences');
  }
  check(witness.readonly && witness.duplicateRefused && witness.failedCleanly,
    'read-only and mount fences preserve one live owner and release a failed initial callback');

  // A cached module may never enter Fetch's response stage. Each failure/late-load
  // witness needs a fresh document and an actual network response to control.
  await page.send('Network.setCacheDisabled', { cacheDisabled: true });
  try {
    await checkPendingImports(page, args, check, sampleWork);
  } finally {
    await page.send('Network.setCacheDisabled', { cacheDisabled: false });
  }
}

async function checkPendingImports(page, args, check, sampleWork) {
  const path = '/pkg/vink-editor.js';
  for (const leave of [false, true]) {
    await page.goto('about:blank');
    const gate = await holdAnswer(page, 'GET', path);
    await page.goto(args.base + '/desk/' + sampleWork);
    await gate.held();
    await page.waitFor("document.querySelector('[data-testid=editor-body][data-state=loading]')", 'loading editor host');
    if (!leave) await checkHover(page, check, ['#md-heading-tool', '#md-bold', '#md-italic', '#md-link', '#md-find'], { disabled:true });
    if (leave) {
      await page.eval(`(() => {
        const host = document.querySelector('[data-testid=editor-body]');
        window.pendingProbe = { host, mounted: false, initialChildren: [...host.childNodes].map(n => n.nodeName) };
        const observer = new MutationObserver(records => {
          for (const record of records) {
            if (record.type === 'attributes' || [...record.addedNodes].some(n =>
              n.matches?.('.cm-editor') || n.querySelector?.('.cm-editor'))) pendingProbe.mounted = true;
          }
        });
        observer.observe(host, { childList: true, attributes: true, attributeFilter: ['data-vink-editor'] });
        pendingProbe.observer = observer;
        document.querySelector('#back-to-desk').click();
      })()`);
      await page.waitFor("location.pathname === '/desk' && window.pendingProbe && !pendingProbe.host.isConnected", 'client navigation disposed the original editor host');
    }
    await gate.finish(!leave, true);
    if (leave) {
      const result = await page.eval(`(() => {
        const {host, mounted, initialChildren, observer} = pendingProbe;
        observer.disconnect();
        delete window.pendingProbe;
        return {mounted, initialChildren, finalChildren: [...host.childNodes].map(n => n.nodeName),
          detachedViews: host.querySelectorAll('.cm-editor').length,
          connectedViews: document.querySelectorAll('.cm-editor').length, marked: host.hasAttribute('data-vink-editor')};
      })()`);
      check(!result.mounted && !result.marked && !result.detachedViews && !result.connectedViews,
        'late import after navigation creates no transient, detached or connected view: ' + JSON.stringify(result));
    } else {
      await page.waitFor("document.querySelector('[data-testid=editor-body][data-state=failed]')", 'module failure reaches the Product body state');
      check(await page.eval("!document.querySelector('.cm-editor')"), 'failed module never exposes an editable partial body');
    }
  }
}

// Product route, real toolbar and keyboard. The match starts outside the mounted CM lines.
export async function checkLongDraft(page, {base, check, ready}) {
  await page.viewport(1440, 900);
  await page.goto(base + '/desk');
  await page.waitFor("document.querySelector('#create-draft') && document.documentElement.dataset.hydrated === 'true'", 'long draft fixture');
  await page.click('#create-draft');
  await page.waitFor(ready, 'long draft ready');
  const source = '# Bản thảo\n\nĐầu bài\n\n' + 'Mưa rơi trên mái ngói.\n'.repeat(400) + 'Cuối bài';
  const view = "document.querySelector('.cm-content').cmTile.root.view";
  await page.typeInBody(source);
  await page.waitFor(`!document.querySelector('.cm-content').textContent.includes('Đầu bài') &&
    document.querySelector('#editor-paper').scrollTop > 0`, 'paper scrolls beyond the first paragraph');
  await saveDraft(page);
  await page.waitStatus('saved');
  for (const width of [1440, 390, 320]) {
    await page.viewport(width, 800);
    await page.eval(`(() => {
      const v = ${view};
      v.focus();
      v.dispatch({selection: {anchor: v.state.doc.length}, scrollIntoView: true});
    })()`);
    await page.waitFor(`(() => {
      const tools = document.querySelector('#editor-markdown-toolbar');
      const r = tools.getBoundingClientRect(), v = ${view};
      const cursor = v.coordsAtPos(v.state.doc.length);
      const buttons = [...tools.querySelectorAll('button')];
      return cursor && cursor.top > r.bottom && cursor.bottom <= innerHeight &&
        r.top >= 0 && r.right <= innerWidth && buttons.length === 5 && buttons.every(button => {
          const b = button.getBoundingClientRect();
          return b.width >= 44 && b.height >= 44 && button.contains(document.elementFromPoint(b.x + b.width / 2, b.y + b.height / 2));
        });
    })()`, 'long draft keeps all five controls reachable and the caret visible at ' + width);
  }
  // Simulate visible-area shrink only. Real mobile keyboards still need device coverage.
  try {
    await page.eval(`Object.defineProperty(visualViewport, 'height', {configurable: true, value: 360});
      visualViewport.dispatchEvent(new Event('resize'))`);
    await page.waitFor(`(() => {
      const v = ${view}, caret = v.coordsAtPos(v.state.doc.length);
      return v.hasFocus && caret && caret.bottom <= 360 &&
        caret.top >= document.querySelector('#editor-markdown-toolbar').getBoundingClientRect().bottom;
    })()`, 'last line clears a keyboard taller than the normal end padding');
  } finally {
    await page.eval("delete visualViewport.height; visualViewport.dispatchEvent(new Event('resize'))");
  }
  await page.click('#md-find');
  await page.waitFor("document.activeElement.matches('.vk-find [main-field]')", 'find button focuses the local search field');
  const toolbarVisible = "document.querySelector('#editor-markdown-toolbar').offsetHeight > 0";
  check(!await page.eval(toolbarVisible), 'search takes the place of the formatting toolbar');
  await page.send('Input.insertText', {text: 'Đầu bài'});
  await page.key('Enter');
  const matched = `(() => {
    const v = ${view}, {from, to} = v.state.selection.main;
    return v.state.sliceDoc(from, to) === 'Đầu bài';
  })()`;
  await page.waitFor(matched, 'find reaches an unmounted paragraph');
  await page.key('Escape');
  check(await page.eval(toolbarVisible), 'closing search restores the formatting toolbar');
  check(await page.eval(`${matched} && ${view}.hasFocus && !document.querySelector('.vk-find')`) &&
    await page.status() === 'saved', 'close restores the match without editing or submitting');
  await page.key('f', page.mod);
  await page.waitFor("document.activeElement.matches('.vk-find [main-field]')", 'Mod-f stays in the draft');
  await page.key('h', page.mod);
  await page.waitFor("document.querySelector('.vk-find-toggle[aria-expanded=true]')", 'Mod-h expands replace');
  try {
    check(await page.eval(`(() => {
      document.documentElement.dataset.text = '200';
      const panel = document.querySelector('.cm-panels-top');
      return panel.scrollWidth <= panel.clientWidth + 1 && document.documentElement.scrollWidth <= innerWidth + 1 &&
        getComputedStyle(document.documentElement).fontSize === '32px';
    })()`), 'find and replace wraps without horizontal overflow at 320 px and 200% text');
  } finally {
    await page.eval('delete document.documentElement.dataset.text');
  }
  await page.send('Input.insertText', {text: 'bài'});
  await page.typeAtEnd('.vk-find input[aria-label="Thay bằng"]', 'trang');
  await page.click('.vk-find button[aria-label="Thay tất cả"]');
  check(await page.eval(`${view}.state.doc.toString() === ${JSON.stringify(source.replaceAll('bài', 'trang'))}`),
    'replace all reaches both ends of the same draft');
  await page.key('Escape');
  await page.key('z', page.mod);
  check(await page.eval(`${view}.state.doc.toString() === ${JSON.stringify(source)}`), 'one undo restores all matches');
  await page.eval(`(() => {
    const v = ${view};
    v.dispatch({selection: {anchor: v.state.doc.line(3).from + 1}, scrollIntoView: true});
  })()`);
  await page.key('b', page.mod);
  check(await page.eval(`${view}.state.doc.line(3).text === '**Đầu** bài' &&
    document.querySelector('#md-bold[aria-pressed=true]') !== null`), 'shortcut wraps the Vietnamese word under the caret');
  await page.click('#md-bold');
  check(await page.eval(`${view}.state.doc.toString() === ${JSON.stringify(source)} &&
    document.querySelector('#md-bold[aria-pressed=true]') === null`), 'pressed toolbar button removes the same emphasis without inserting stars');
  await page.viewport(1440, 900);
}
