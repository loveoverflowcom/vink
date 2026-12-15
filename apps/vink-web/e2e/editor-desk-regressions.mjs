import { openPanel } from './editor-panel.mjs';
import { deepStrictEqual } from 'node:assert';
import { checkSelectGeometry, selectCharacter } from '../../../packages/ui-system/leptos/e2e/select-geometry.mjs';

const CM = "document.querySelector('.cm-content')?.cmTile?.root?.view";
const SAVE = '#save';

export async function firstDraftFormat(page, { args, check }) {
  const format = args['first-format'];
  const picker = '#create-draft-format';
  await page.viewport(320, 900);
  await page.goto(args.base + '/ban-viet');
  await page.waitFor(`document.querySelector('[data-testid=draft-empty] ${picker}:enabled')`, 'real zero-draft account');
  check(await page.eval(`document.querySelectorAll('${picker}').length === 1 &&
    document.querySelectorAll('#create-draft').length === 1 && document.querySelector('${picker}').value === 'default'`),
  '#262 first-use owns one format picker and one CTA, initially Mặc định');
  await page.eval(`document.documentElement.dataset.text = '200'; document.documentElement.dataset.theme = '${format === 'markdown' ? 'dark' : 'light'}'`);
  await page.eval("document.querySelector('#desk-title').focus()");
  await page.key('Tab');
  check(await page.eval(`document.activeElement === document.querySelector('#heading a[href="/ban-viet/bo-suu-tap"]')`),
    '#262 Tab reaches the Collections link in the desk header before first-draft controls');
  await page.key('Tab');
  await page.waitFor(`document.activeElement === document.querySelector('${picker}')`, 'first-use Select focused by Tab');
  const focus = await page.eval(`(() => {
    const style = getComputedStyle(document.activeElement);
    return { width: parseFloat(style.outlineWidth), style: style.outlineStyle, color: style.outlineColor };
  })()`);
  check(focus.width > 0 && focus.style !== 'none' && focus.color !== 'rgba(0, 0, 0, 0)',
    `#262 first-use Select shows its keyboard focus ring (${JSON.stringify(focus)})`);
  if (format === 'markdown') {
    await selectCharacter(page, 'm');
    await page.waitFor(`document.querySelector('${picker}').value === 'markdown'`, 'native Markdown option selected by keyboard');
  }
  check(await page.eval(`(() => {
    const button = document.querySelector('#create-draft');
    if (button.textContent !== 'Viết' || !button.querySelector('[data-icon=edit]') || button.querySelector('[data-icon=add]')) return false;
    return ['#create-draft-format', '#create-draft'].every(id => {
      const target = document.querySelector(id);
      const style = getComputedStyle(target);
      const radius = style.getPropertyValue('--vk-radius-full').trim();
      return ['borderTopLeftRadius','borderTopRightRadius','borderBottomLeftRadius','borderBottomRightRadius']
        .every(corner => style[corner] === radius) && target.getBoundingClientRect().height >= 48 && style.borderTopWidth === '0px';
    });
  })()`), '#614 first-use native format Select and Viết share a borderless pill shape with a 48px minimum');
  await checkSelectGeometry(page, picker, check, '#262 first draft at 320px / text200', { icon: 16, inset: 16, reserve: 40, gap: 8 });
  await page.key('Tab');
  check(await page.eval(`(() => {
    const cta = document.querySelector('#create-draft'), r = cta.getBoundingClientRect();
    const bar = document.querySelector('.vk-ui-bottom-nav');
    const bottom = bar?.getClientRects().length ? bar.getBoundingClientRect().top : innerHeight;
    return document.activeElement === cta && r.width >= 44 && r.height >= 44 && r.left >= 0 &&
      r.right <= innerWidth + 1 && r.top >= 0 && r.bottom <= bottom + 1;
  })()`), '#262 keyboard reaches the complete first-use CTA above navigation at 320px / text200');
  await page.capture(`first-draft-${format}-320-200`, {
    scenario: 'first-draft-format', requiredTargets: [picker, '#create-draft'], boundary: 'Chrome CDP, fresh PostgreSQL fixture principal',
  });
  await page.key('Enter');
  await page.waitFor(CM, 'first draft opens through the hydrated CTA');
  const id = await page.eval("location.pathname.split('/').pop()");
  const created = await page.draft(id);
  check(created.version === 1 && created.title === '' && created.document.format === format && created.document.source === '',
    `#262 actual POST created one empty ${format} draft`);
  await page.reload();
  await page.waitFor(CM, 'first draft reloads from PostgreSQL');
  check(await page.eval(`document.querySelector('.vk-editor').dataset.format === '${format}' &&
    (document.querySelector('#draft-title') !== null) === ${format === 'default'} &&
    (document.querySelector('#editor-markdown-toolbar') !== null) === ${format === 'markdown'} &&
    document.querySelectorAll('.cm-editor').length === 1`), `#262 reload opens the stored ${format} editor and controls`);
  if (format === 'markdown') await markdownPlaceholder(page, { check, id });
  else check(await page.eval(`document.querySelector('.vk-editor-placeholder[aria-hidden=true]')?.checkVisibility() &&
    document.querySelector('#draft-title').getAttribute('placeholder') === 'Chưa đặt tên'`),
  '#1008 AC-04 Mặc định keeps “Chưa đặt tên” on the title and has a decorative body hint');
  const row = '#draft-row-' + id;
  const link = row + ' .vk-draft-row__link';
  const status = row + ' .vk-author-work__label';
  const title = 'Bài viết đầu tiên';
  const body = 'Bài viết của tôi — tiếng Việt.';
  const expectPrivate = async (label, version, stage) => {
    await page.waitFor(`document.querySelector('${row} .vk-draft-row__title')?.textContent === ${JSON.stringify(label)}`,
      'real private work renders on Desk ' + stage);
    const wire = await page.eval(`fetch('/api/v1/author/works').then(async response => ({
      cache: response.headers.get('cache-control'),
      work: (await response.json()).works.find(work => work.work_id === '${id}'),
    }))`);
    check(wire.cache === 'no-store' && wire.work?.draft_version === version &&
      wire.work.publication?.audience === 'private' && wire.work.publication.lifecycle === 'active' &&
      !wire.work.publication.current_public, '#842 real provider reports an active private draft ' + stage);
    const { nodes } = await page.send('Accessibility.getFullAXTree');
    check(nodes.some(node => node.role?.value === 'link' &&
      node.name?.value?.includes(label) && node.name.value.includes('Chỉ mình tôi')),
      '#842 the Vietnamese visibility status reaches the Editor link accessible name ' + stage);
    check(await page.eval(`(() => {
      const status = document.querySelector('${status}');
      return status.querySelector('svg[data-icon=lock][aria-hidden=true]') &&
        status.querySelector('[aria-hidden=true]:not(svg)')?.textContent === 'Chỉ mình tôi' &&
        document.querySelector('${link}')?.getAttribute('href') === '/ban-viet/${id}' &&
        !document.querySelector('${row} button, ${row} [tabindex]');
    })()`), '#842 Desk shows a passive lock, keeps the Editor target and offers no review for a never-submitted draft ' + stage);
    const stamp = await page.eval(`(() => {
      const time = document.querySelector('${row} time');
      return { visible: document.visibilityState, label: time.textContent, instant: time.dateTime,
        title: time.title, accessible: time.getAttribute('aria-description') === time.title };
    })()`);
    check(stamp.visible === 'visible' && stamp.label === 'Vừa xong' && stamp.title.includes('GMT') && stamp.accessible,
      `#1015 ${format} ${stage}: fresh work has a short label and exact local description ${JSON.stringify(stamp)}`);
    await page.capture(`private-draft-${format}-${stage}`, {
      scenario: 'first-draft-private', requiredTargets: [link],
      boundary: 'Chrome CDP, real owner row via scratch PostgreSQL',
    });
    return stamp;
  };

  await page.click('.vk-editor-heading__back');
  await expectPrivate('Bản nháp mới', 1, 'created');
  await page.click(link);
  await page.waitFor(CM, 'opens the private work from its Desk row');
  if (format === 'markdown') await markdownPlaceholderComposition(page, { check });
  if (format === 'default') await page.typeAtEnd('#draft-title', title);
  const typed = format === 'markdown' ? `# ${title}\n\n${body}` : body;
  await page.typeInBody(typed);
  await page.click(SAVE);
  await page.waitStatus('saved');
  const firstSave = await page.draft(id);
  check(firstSave.title === title, '#842 first explicit save persists the title');
  check(firstSave.document.source === typed && !PLACEHOLDER_WORDS.some(word => firstSave.document.source.includes(word)),
    `#1008 AC-01 the saved ${format} source is exactly the typed text, never the hint`);
  await page.eval('history.back()');
  const saved = await expectPrivate(title, 2, 'saved-back');
  await page.reload();
  deepStrictEqual(await expectPrivate(title, 2, 'reloaded'), saved, '#1015 reload preserves the same update instant and label');
  check(await page.eval(`(async () => {
    const reader = await fetch('/api/v1/works/${id}/reader');
    const deskHtml = await fetch('/ban-viet').then(response => response.text());
    return reader.status === 404 && !deskHtml.includes('${id}') &&
      !deskHtml.includes(${JSON.stringify(body)});
  })()`), '#842 public Reader refuses the private work and Desk SSR does not embed private rows or text');
}

const PLACEHOLDER = '[data-vink-editor=document] > .vk-editor-placeholder';
const HINT_SHOWN = `Boolean(document.querySelector('${PLACEHOLDER}')?.checkVisibility())`;
const PLACEHOLDER_WORDS = ['Tiêu đề bài viết', 'Bắt đầu viết nội dung bài viết'];

// #1008: an empty Markdown body shows how the first H1 names the work. The hint is CodeMirror's
// aria-hidden placeholder: never source, never saved, never a title, and gone while composing.
async function markdownPlaceholder(page, { check, id }) {
  const fixture = await page.eval(`(() => {
    const hint = document.querySelector('${PLACEHOLDER}');
    const probe = document.createElement('span');
    probe.style.color = 'var(--vk-on-surface-variant)';
    document.querySelector('.vk-editor-paper').append(probe);
    const role = getComputedStyle(probe).color;
    probe.remove();
    const style = hint && getComputedStyle(hint);
    return {
      text: hint?.textContent, hidden: hint?.getAttribute('aria-hidden'), shown: ${HINT_SHOWN}, color: style?.color, role,
      font: style?.fontFamily, reading: getComputedStyle(document.querySelector('.cm-scroller')).fontFamily,
      outsideEditable: !${CM}.contentDOM.contains(hint), empty: ${CM}.state.doc.length === 0,
    };
  })()`);
  check(fixture.text?.startsWith('# Tiêu đề bài viết') && fixture.hidden === 'true' && fixture.shown && fixture.color === fixture.role &&
    fixture.font === fixture.reading && fixture.outsideEditable && fixture.empty,
  `#1008 AC-01 an empty Markdown body shows the H1 hint in on-surface-variant reading type outside the source ${JSON.stringify(fixture)}`);
  const stored = await page.draft(id);
  const snapshot = await write(page, `/api/v1/works/${id}/snapshots`, 'POST', {
    command_key: 'placeholder-missing-h1', expected_draft_version: stored.version,
    expected_metadata_version: (await page.eval(`fetch('/api/v1/drafts/${id}/tags').then(r => r.json())`)).version,
  });
  check(stored.document.source === '' && stored.title === '' && snapshot.status === 422 &&
    snapshot.body.error?.issues?.some(issue => issue.field === 'title' && issue.code === 'missing_title'),
  '#1008 AC-01 the visible hint is not stored and MISSING_H1 still refuses the submission');
  const { nodes } = await page.send('Accessibility.getFullAXTree');
  const box = nodes.find(node => node.role?.value === 'textbox' && node.name?.value === 'Nội dung bài viết');
  const reads = nodes.filter(node => !node.ignored && PLACEHOLDER_WORDS.some(word =>
    node.name?.value?.includes(word) || node.value?.value?.includes(word)));
  const ax = node => node && { role: node.role?.value, name: node.name?.value, value: node.value?.value,
    description: node.description?.value, properties: node.properties?.map(p => [p.name, p.value?.value]) };
  // An empty CodeMirror line is exposed as "\n"; anything beyond whitespace would be the hint.
  check(Boolean(box) && !box.value?.value?.trim() && reads.length === 0,
  `#1008 AC-03 the body keeps the accessible name “Nội dung bài viết” and the AX tree never reads the hint as text ${JSON.stringify({ box: ax(box), reads: reads.map(ax) })}`);
  const restore = await page.eval(`({ text: document.documentElement.dataset.text, theme: document.documentElement.dataset.theme, width: innerWidth })`);
  try {
    for (const width of [320, 390, 1440]) for (const scale of [100, 200]) for (const theme of ['light', 'dark']) {
      await page.viewport(width, 900);
      await page.eval(`(() => {
        const root = document.documentElement;
        if (${scale} === 100) delete root.dataset.text; else root.dataset.text = '${scale}';
        root.dataset.theme = '${theme}';
        ${CM}.focus();
        scrollTo(0, 0);
        return document.fonts.ready.then(() => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r))));
      })()`);
      const stem = `markdown-placeholder-${width}-${scale}-${theme}`;
      const geometry = await page.eval(`(() => {
        const view = ${CM};
        const hint = document.querySelector('${PLACEHOLDER}').getBoundingClientRect();
        const line = document.querySelector('.cm-content .cm-line').getBoundingClientRect();
        const content = view.contentDOM.getBoundingClientRect();
        const at = view.coordsAtPos(0, -1) ?? view.coordsAtPos(0);
        const caret = at && { left: at.left, top: at.top, bottom: at.bottom };
        const style = getComputedStyle(document.querySelector('${PLACEHOLDER}'));
        return {
          hint: hint.toJSON(), line: line.toJSON(), content: content.toJSON(), caret,
          lineHeight: parseFloat(style.lineHeight), fontSize: parseFloat(style.fontSize),
          lines: Math.round(hint.height / parseFloat(style.lineHeight)),
          overflow: document.documentElement.scrollWidth > document.documentElement.clientWidth + 1,
          focused: view.hasFocus, empty: view.state.doc.length === 0, head: view.state.selection.main.head,
        };
      })()`);
      check(!geometry.overflow && geometry.hint.left >= geometry.content.left - 1 && geometry.hint.right <= geometry.content.right + 1 &&
        Math.abs(geometry.hint.left - geometry.line.left) <= 1 && Math.abs(geometry.hint.top - geometry.line.top) <= 1 &&
        geometry.lineHeight >= geometry.fontSize * 1.2 && geometry.lines >= 3 &&
        geometry.focused && geometry.empty && geometry.head === 0 && geometry.caret && Math.abs(geometry.caret.left - geometry.line.left) <= 1 &&
        geometry.caret.top >= geometry.line.top - 1 && geometry.caret.bottom <= geometry.line.bottom + 1,
      `${stem}: #1008 AC-05 the hint wraps inside the paper with room for diacritics and the caret stays at the margin ${JSON.stringify(geometry)}`);
      await page.eval(`document.querySelector('${PLACEHOLDER}').scrollIntoView({ block: 'center' })`);
      await page.capture(stem, {
        scenario: 'markdown-placeholder', requiredTargets: ['.cm-content', PLACEHOLDER], textScaleLane: 'dom-override-geometry-only',
        boundary: 'Chrome CDP, fresh PostgreSQL fixture principal',
      });
    }
  } finally {
    await page.viewport(restore.width, 900);
    await page.eval(`(() => {
      const root = document.documentElement;
      if (${JSON.stringify(restore.text ?? null)} === null) delete root.dataset.text; else root.dataset.text = ${JSON.stringify(restore.text ?? '')};
      root.dataset.theme = ${JSON.stringify(restore.theme ?? 'light')};
      document.activeElement?.blur();
    })()`);
  }
}

async function markdownPlaceholderComposition(page, { check }) {
  await page.eval(`${CM}.focus()`);
  await page.waitFor(`${CM}.hasFocus && ${HINT_SHOWN}`, 'empty Markdown body focused with its hint');
  await page.send('Input.imeSetComposition', { text: 'e', selectionStart: 1, selectionEnd: 1 });
  await page.waitFor(`${CM}.composing`, 'CDP composition active on the empty Markdown body');
  check(await page.eval(`!${HINT_SHOWN} && ${CM}.state.doc.toString() === 'e'`),
    '#1008 AC-02 the first composed character hides the hint');
  await page.send('Input.imeSetComposition', { text: 'ê', selectionStart: 1, selectionEnd: 1 });
  await page.send('Input.imeSetComposition', { text: 'ế', selectionStart: 1, selectionEnd: 1 });
  check(await page.eval(`${CM}.composing && !${HINT_SHOWN} && ${CM}.state.doc.toString() === 'ế'`),
    '#1008 AC-02 the composition continues uninterrupted after the hint leaves');
  await page.send('Input.insertText', { text: 'ế' });
  await page.waitFor(`!${CM}.composing && ${CM}.state.doc.toString() === 'ế'`, 'CDP commit of the Vietnamese syllable');
  check(await page.eval(`${CM}.state.selection.main.head === 1 && ${CM}.hasFocus && !${HINT_SHOWN}`),
    '#1008 AC-02 the committed syllable keeps the caret after it');
  await page.key('Backspace');
  await page.waitFor(`${CM}.state.doc.length === 0 && ${HINT_SHOWN}`, '#1008 AC-02 deleting every character brings the hint back');
  check(await page.eval(`${CM}.state.selection.main.head === 0 && ${CM}.hasFocus`), '#1008 AC-02 the returning hint leaves the caret at the start');
}

async function write(page, path, method, body) {
  return page.eval(`fetch(${JSON.stringify(path)}, {
    method: ${JSON.stringify(method)}, headers: {'Content-Type': 'application/json'},
    body: ${JSON.stringify(JSON.stringify(body))}
  }).then(async r => ({status: r.status, body: await r.json()}))`);
}

async function openDraft(page, base, check, document, title) {
  const created = await write(page, '/api/v1/drafts', 'POST', { format: document.format });
  check(created.status === 201, `scratch ${document.format} fixture created through the API`);
  const id = created.body.work_id;
  const saved = await write(page, '/api/v1/drafts/' + id, 'PUT', { expected_version: 1, document, title });
  check(saved.status === 200 && saved.body.version === 2, 'scratch source persisted before opening the editor');
  await page.goto(`${base}/ban-viet/${id}`);
  await page.waitFor(CM, 'saved source opens on the writing desk');
  await page.eval(`window.regressionEditor = ${CM}; true`);
  return id;
}

const SAME_VIEW = `${CM} === window.regressionEditor && document.querySelectorAll('.cm-editor').length === 1`;
const SOURCE = `${CM}.state.doc.toString()`;
const twoFrames = page => page.eval('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');

async function replaceSource(page, source, anchor = 0) {
  await page.eval(`(() => {
    const view = ${CM};
    view.dispatch({changes: {from: 0, to: view.state.doc.length, insert: ${JSON.stringify(source)}}, selection: {anchor: ${anchor}}});
  })()`);
}

async function selectSource(page, anchor, head = anchor) {
  await page.eval(`(() => {
    const view = ${CM};
    view.focus();
    view.dispatch({selection: {anchor: ${anchor}, head: ${head}}, scrollIntoView: true});
  })()`);
}

async function save(page) {
  await page.click(SAVE);
  await page.waitStatus('saved');
}

async function markdownLinks(page, { args, check }) {
  const multiline = '[Thơ](\n/tho\n)';
  const source = '# Tên\n\n' + multiline + '\n\n[Vink](/)\n\nMột đoạn văn.\n';
  const id = await openDraft(page, args.base, check, { format: 'markdown', source });
  const shownLabels = "Array.from(document.querySelectorAll('.cm-writing-link'), el => el.textContent).join('|')";
  const lineContent = "[...document.querySelectorAll('.cm-line')].map(el => el.textContent).join('\\n')";
  await page.waitFor(`${shownLabels} === 'Thơ|Vink' && !${lineContent}.includes('/tho')`, 'links have formatted labels with caret outside');
  const link = source.indexOf(multiline);
  await selectSource(page, link + 4, link + 1);
  await page.waitFor(`${lineContent}.includes('/tho')`, 'selection inside the link reveals its URL');
  check(await page.eval(`${CM}.state.selection.main.anchor === ${link + 4} &&
    ${CM}.state.selection.main.head === ${link + 1} && ${SOURCE} === ${JSON.stringify(source)}`),
  '#256 rearward selection survives revealing multiline syntax without changing the source');
  const normal = source.indexOf('[Vink]');
  await selectSource(page, normal + 3);
  await page.waitFor(`${lineContent}.includes('[Vink](/)') && !${lineContent}.includes('/tho')`, 'standard link reveals independently');
  await selectSource(page, source.length);
  const addition = '\n' + multiline;
  const pasted = source + addition;
  await page.eval(`(() => {
    const data = new DataTransfer();
    data.setData('text/plain', ${JSON.stringify(addition)});
    ${CM}.contentDOM.dispatchEvent(new ClipboardEvent('paste', {bubbles: true, cancelable: true, clipboardData: data}));
  })()`);
  await page.waitFor(`${SOURCE} === ${JSON.stringify(pasted)}`, 'CodeMirror paste handler preserves literal line breaks');
  await selectSource(page, 0);
  await page.waitFor(`${shownLabels} === 'Thơ|Vink|Thơ' && !${lineContent}.includes('/tho')`, 'pasted link formats after leaving its range');
  await page.eval('new Promise(r => setTimeout(r, 550))');
  await selectSource(page, pasted.lastIndexOf('Thơ') + 3);
  await page.send('Input.imeSetComposition', { text: 'd', selectionStart: 1, selectionEnd: 1 });
  await page.send('Input.imeSetComposition', { text: 'đ', selectionStart: 1, selectionEnd: 1 });
  await page.waitFor(`${CM}.composing`, 'CDP composition active inside multiline link');
  await page.key('s', page.mod);
  check((await page.draft(id)).version === 2, '#256 save waits for the active composition inside a link');
  await page.send('Input.insertText', { text: ' dấu' });
  await page.waitFor(`!${CM}.composing && ${SOURCE}.includes('[Thơ dấu](')`, 'CDP commit keeps Vietnamese text in the link');
  await twoFrames(page);
  await page.key('z', page.mod);
  await page.waitFor(`${SOURCE} === ${JSON.stringify(pasted)}`, 'Undo restores the pre-composition link byte for byte');
  await page.key('z', page.mod);
  await page.waitFor(`${SOURCE} === ${JSON.stringify(source)}`, 'Undo restores the pre-paste draft byte for byte');
  check(await page.eval(SAME_VIEW), '#256 reopen, reveal, paste and undo kept a single live EditorView for this activation');
  await save(page);
  check((await page.draft(id)).document.source === source, '#256 persisted bytes still contain the multiline URL and both line breaks');
}

async function expectMissingSnapshotTitle(page, check, id, version) {
  const tags = await page.eval(`fetch('/api/v1/drafts/${id}/tags').then(r => r.json())`);
  const { status, body } = await write(page, `/api/v1/works/${id}/snapshots`, 'POST', {
    command_key: 'title-refusal-' + version, expected_draft_version: version, expected_metadata_version: tags.version,
  });
  const error = body.error;
  check(status === 422 && error?.code === 'submission_validation_failed' &&
    error.issues?.length === 1 && error.issues[0].field === 'title' && error.issues[0].code === 'missing_title',
    '#263/#543 snapshot rejects the saved empty authoritative title with a title-only validation issue');
}

async function titleValidation(page, { args, check }) {
  const notes = 'Một đoạn văn có thân bài.';
  const source = '\n\n# Tên hợp lệ\n\n' + notes;
  const id = await openDraft(page, args.base, check, { format: 'markdown', source });
  const bad = source.replace('Tên hợp lệ', 'ế'.repeat(201));
  await replaceSource(page, bad);
  // #1007 AC-02: Sửa tiêu đề replacing Lưu keeps the paper where the author was writing.
  const paperWidths = [320, 390, 1280, 1440];
  const restoreWidth = await page.eval('innerWidth');
  const restoreFont = await page.eval('document.documentElement.style.fontSize');
  const paperTops = async () => {
    const tops = [];
    for (const width of paperWidths) {
      await page.viewport(width, 900);
      await page.eval(`document.documentElement.style.fontSize = '${width === 320 ? 200 : 100}%'`);
      tops.push(await page.eval(`new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(() =>
        resolve(document.querySelector('#editor-paper').getBoundingClientRect().top + scrollY))))`));
    }
    await page.viewport(restoreWidth, 900);
    await page.eval(`document.documentElement.style.fontSize = ${JSON.stringify(restoreFont)}`);
    return tops;
  };
  const beforeRecovery = await paperTops();
  await page.eval("document.querySelector('#save').focus()");
  await page.key('Enter');
  await page.waitFor("document.querySelector('#editor-body-title-error')?.checkVisibility()", '#263 visible H1 error beside the body');
  check(await page.eval("document.querySelector('[data-testid=save-status]').textContent === 'Tiêu đề cần sửa'"),
    '#1009 AC-01 title error names itself in the save readout');
  await page.capture('editor-save-invalid-title', { target: '[data-testid=save-status]' });
  const shown = await page.draft(id);
  check(shown.version === 2 && shown.document.source === source &&
    await page.eval(`${SAME_VIEW} && ${SOURCE} === ${JSON.stringify(bad)} &&
      document.querySelector('.cm-content').getAttribute('aria-describedby').split(' ').includes('editor-body-title-error') &&
      document.querySelector('#editor-body-title-error').textContent.includes('200')`),
  '#263 long H1 refusal preserves the typed buffer, saved source and version, with linked field guidance');
  await page.waitFor("document.activeElement?.id === 'save-recovery-jump'", 'focused save action hands focus to the title recovery action');
  const afterRecovery = await paperTops();
  check(afterRecovery.every((top, i) => Math.abs(top - beforeRecovery[i]) <= 1) &&
    await page.eval("document.activeElement?.id === 'save-recovery-jump'"),
  `#1007 AC-02 Sửa tiêu đề replaces Lưu without moving the paper at ${paperWidths.join('/')} ${JSON.stringify({ beforeRecovery, afterRecovery })}`);
  await page.key('Enter');
  await page.waitFor(`document.activeElement === ${CM}.contentDOM &&
    ${CM}.state.selection.main.head === ${bad.indexOf('\n\n', bad.indexOf('# '))}`, 'title recovery puts the caret on the first H1');
  await page.capture('markdown-title-error', { target: '#editor-body-title-error', boundary: 'Chrome CDP, actual App 422 on PostgreSQL scratch' });
  const writes = [];
  const observe = event => {
    const request = event.params?.request;
    if (event.sessionId === page.sessionId && event.method === 'Network.requestWillBeSent' && request.method === 'PUT') {
      writes.push(new URL(request.url).pathname);
    }
  };
  page.cdp.listeners.push(observe);
  try {
    await page.key('s', page.mod);
    await openPanel(page);
  await page.eval(`
      const select = document.querySelector('#work-tags-form-select');
      select.value = select.options[1].value;
      select.dispatchEvent(new Event('change', { bubbles: true }));`);
    await page.waitFor("document.querySelector('#save')?.textContent.includes('Lưu thẻ')", 'the eligible save action names the tags');
    await page.click(SAVE);
    await page.waitFor("document.querySelector('#save-recovery-jump')?.textContent.includes('Sửa tiêu đề')", 'saving tags preserves title recovery');
    check(writes.length === 1 && writes[0] === `/api/v1/drafts/${id}/tags`
      && (await page.draft(id)).version === shown.version && await page.eval(`${SOURCE} === ${JSON.stringify(bad)}`),
    '#263 shortcut and tag-only save never resend the rejected text or replace the buffer');
  } finally {
    page.cdp.listeners.splice(page.cdp.listeners.indexOf(observe), 1);
  }
  await replaceSource(page, source.replace('Tên hợp lệ', 'Đã sửa H1'));
  await page.waitStatus('unsaved');
  check(await page.eval(`${SAME_VIEW} && document.querySelector('#editor-body-title-error').textContent.trim() === ''`),
    '#263 editing clears the field guidance on the same editor');
  await page.waitStatus('saved', 'corrected H1 autosaves');
  const corrected = await page.draft(id);
  check(corrected.title === 'Đã sửa H1' && await page.eval(SAME_VIEW), '#263 corrected H1 autosaves from the same buffer');
  await page.typeInBody(' Dòng mới.');
  await page.waitStatus('saved', 'body-only Markdown autosave');
  const bodyOnly = await page.draft(id);
  check(bodyOnly.version === corrected.version + 1 && bodyOnly.title === corrected.title &&
    bodyOnly.document.source === corrected.document.source + ' Dòng mới.', 'body-only autosave preserves the Markdown H1');


  for (const untitled of ['#\n\n# H1 thứ hai\n\n' + notes, notes + '\n\n# Chương sau', notes]) {
    await replaceSource(page, untitled);
    await save(page);
    const saved = await page.draft(id);
    check(saved.title === '' && saved.document.source === untitled,
      '#263 an empty, late or absent H1 saves as an untitled draft with its exact source');
    check(await page.eval("!document.querySelector('#preview, #draft-preview')"), 'untitled drafts have no standalone preview');
    await expectMissingSnapshotTitle(page, check, id, saved.version);
  }

  const plain = '# Dấu thăng là chữ\n\n' + notes;
  const plainId = await openDraft(page, args.base, check, { format: 'default', source: plain }, 'Tên riêng');
  const changeTitle = value => page.eval(`(() => {
    const input = document.querySelector('#draft-title');
    input.value = ${JSON.stringify(value)};
    input.dispatchEvent(new InputEvent('input', {bubbles: true}));
  })()`);
  await changeTitle('Tên\u2028lỗi');
  await page.click(SAVE);
  await page.waitFor("document.querySelector('#draft-title[aria-invalid=true]')", 'Default invalid state is attached to the native title field');
  await page.click('#save-recovery-jump');
  check(await page.eval("document.activeElement?.id === 'draft-title'") && (await page.draft(plainId)).title === 'Tên riêng',
    '#263 Default title refusal and recovery stay on its own field');
  const invalid = await page.eval(`(() => {
    const title = document.querySelector('#draft-title'), style = getComputedStyle(title);
    return style.outlineStyle === 'solid' && parseFloat(style.outlineWidth) >= 2 &&
      title.getAttribute('aria-describedby').split(/\\s+/).some(id => document.getElementById(id)?.textContent.includes('200'));
  })()`);
  check(invalid, 'rejected title retains both its visible error outline and linked guidance');
  await page.capture('writing-invalid-title', {target:'#draft-title'});
  await changeTitle('Tên riêng đã sửa');
  await save(page);
  check((await page.draft(plainId)).title === 'Tên riêng đã sửa' && await page.eval(`${SAME_VIEW} && ${SOURCE} === ${JSON.stringify(plain)}`),
    '#263 a saved Default title remains independent of literal # source');
  await changeTitle('');
  await save(page);
  const untitled = await page.draft(plainId);
  check(untitled.title === '', '#263 blank Default title remains valid for a working draft');
  await expectMissingSnapshotTitle(page, check, plainId, untitled.version);
}

async function outlineOffsets(page, { args, check }) {
  const label = 'Mục trùng';
  const first = '# Tên\n\n👩🏽‍💻 Vie\u0323\u0302t\n\n## ' + label + '\n\n';
  const fence = '~~~text\n## ' + label + '\n~~~\n\n';
  const source = first + fence + 'Một đoạn đi ngang cánh đồng.\n\n'.repeat(6520) + '## ' + label + '\n\n### Mục sau\n';
  const tail = source.lastIndexOf('## ' + label);
  const labelStart = tail + 3;
  const end = labelStart + label.length;
  const item = from => `#editor-panel-outline button:has([data-heading-from="${from}"])`;
  const at = from => `document.querySelector(${JSON.stringify(item(from))})`;
  const finalHeading = source.lastIndexOf('### Mục sau');
  const expected = [
    ['Tên', 1, 0],
    [label, 2, first.indexOf('## ')],
    [label, 2, tail],
    ['Mục sau', 3, finalHeading],
  ];
  async function checkReadyOutline() {
    await page.waitFor(`${at(finalHeading)} && !document.querySelector('#editor-panel-outline .vk-editor-outline__empty')`,
      'the final heading is present and partial parsing has finished');
    const headings = await page.eval(`[...document.querySelectorAll('#editor-panel-outline [data-heading-from]')]
      .map(el => [el.textContent, Number(el.dataset.headingLevel), Number(el.dataset.headingFrom)])`);
    deepStrictEqual(headings, expected, 'only AST headings appear, with their levels and UTF-16 offsets');
  }
  await openDraft(page, args.base, check, { format: 'default', source }, 'Đối chứng văn bản');
  check(await page.eval(`${SAME_VIEW} && ${SOURCE} === ${JSON.stringify(source)} &&
    !document.querySelector('#editor-panel-outline [data-heading-from]')`),
  '#553 the same source opens verbatim as Default without a Markdown outline');

  const id = await openDraft(page, args.base, check, { format: 'markdown', source });
  await openPanel(page, 'outline');
  await checkReadyOutline();

  check(await page.eval(`(() => {
    const v = ${CM}, old = ${at(tail)};
    const original = v.state.sliceDoc(2, 5);
    v.dispatch({changes: {from: 2, to: 5, insert: 'Tên khác'}, selection: {anchor: 0}});
    v.dispatch({changes: {from: 2, to: 2 + 'Tên khác'.length, insert: original}, selection: {anchor: 0}});
    const connected = old.isConnected;
    old.click();
    return connected && v.state.selection.main.head === 0 && v.state.doc.toString() === ${JSON.stringify(source)};
  })()`), '#257 connected pre-edit outline command is refused across A→B→A even when the source matches again');
  await twoFrames(page);
  await page.click(item(tail));
  await page.waitFor(`${at(tail)}.closest('[aria-current="location"]') && ${CM}.state.selection.main.head === ${end}`, 'current outline command jumps to the second duplicate at the document tail');

  await page.eval(`${CM}.dispatch({changes: {from: ${labelStart}, to: ${end}, insert: 'Mục vừa sửa'}, userEvent: 'input'})`);
  await page.waitFor(`${at(tail)}.textContent === 'Mục vừa sửa'`, 'outline tracks a local edit at the end of the document');
  await page.key('z', page.mod);
  await page.waitFor(`${at(tail)}.textContent === '${label}' && ${SOURCE} === ${JSON.stringify(source)}`, 'Undo restores outline label and source at the same offset');

  await page.viewport(320, 900);
  await page.eval("document.documentElement.dataset.text = '200'");
  await openPanel(page, 'outline');
  await page.waitFor("document.querySelector('#editor-panel-content:modal')?.contains(document.activeElement)", 'wide outline becomes a focused sheet at 320px / text200');
  await page.key('Escape');
  await page.waitFor("document.activeElement?.id === 'editor-mobile-panel-toggle' && !document.querySelector('#editor-panel-content').open", 'Escape restores the sheet trigger');
  await page.key('Enter');
  await page.waitFor("document.querySelector('#editor-panel-content:modal')?.contains(document.activeElement)", 'keyboard reopens the outline sheet');
  await page.click(item(tail));
  await page.waitFor(`!document.querySelector('#editor-panel-content').open && document.activeElement === ${CM}.contentDOM &&
    ${CM}.state.selection.main.head === ${end}`, 'sheet selection returns focus to the chosen heading');
  await page.viewport(1440, 900);
  await page.eval("delete document.documentElement.dataset.text");

  const advanced = await write(page, '/api/v1/drafts/' + id, 'PUT', {
    expected_version: 2, document: { format: 'markdown', source: '# Bản khác\n\nMới hơn.' },
  });
  check(advanced.status === 200 && advanced.body.version === 3, '#257 separate write advances the scratch draft version');
  await page.click(SAVE);
  await page.waitStatus('conflict');
  check(await page.eval(`${SAME_VIEW} && ${SOURCE} === ${JSON.stringify(source)}`), '#257 a version conflict preserves the local source and editor');
  await openPanel(page, 'outline');
  await page.waitFor(at(tail), 'the local outline remains usable during a save conflict');
  await page.click('#save-recovery-jump');
  await page.waitFor("document.querySelector('#editor-text-conflict')?.open", 'text conflict confirmation');
  await page.click('#keep-mine');
  await page.waitStatus('saved');
  await page.reload();
  await page.waitFor(CM, 'resolved draft reloads');
  await openPanel(page, 'outline');
  await checkReadyOutline();
  check(await page.eval(`${SOURCE} === ${JSON.stringify(source)}`), '#257 reload restores full source and rebuilds the tail outline after explicit conflict recovery');
  await page.capture('markdown-outline-reopened', {
    scenario: 'editor.outline-headings', target: '#editor-tab-outline',
    state: 'saved Markdown reopened, full AST with four headings',
    boundary: 'Product SSR/hydrate, local fixture principal, real PostgreSQL draft',
  });
}

export async function editorDeskRegressions(page, options) {
  await markdownLinks(page, options);
  await titleValidation(page, options);
  await outlineOffsets(page, options);
}
