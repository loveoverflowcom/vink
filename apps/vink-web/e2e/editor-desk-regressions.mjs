import { collectElementAccessibility } from './visual-evidence.mjs';
import { Wire } from './page-wire.mjs';
import { holdEditorDebounce } from './editor-autosave.mjs';
import { chooseAudience, openPanel, pickTopic, saveDraft, SENDS, sendToReview } from './editor-panel.mjs';
import { deepStrictEqual } from 'node:assert';

const CM = "document.querySelector('.cm-content')?.cmTile?.root?.view";
const SAVE = '#save';

async function checkLeaveTone(page, check, destructive, stacked) {
  const colors = await page.eval(`(async () => {
    const button = document.querySelector('#leave-discard');
    await Promise.all(button.getAnimations().map(animation => animation.finished));
    const probe = document.createElement('span');
    const tone = ${destructive} ? 'error' : 'secondary';
    probe.style.backgroundColor = ${stacked} ? 'var(--vk-' + tone + '-container)' : 'transparent';
    probe.style.color = ${stacked} ? 'var(--vk-on-' + tone + '-container)' : ${destructive} ? 'var(--vk-error)' : 'var(--vk-primary)';
    button.after(probe);
    const style = getComputedStyle(button), expected = getComputedStyle(probe);
    const matches = style.backgroundColor === expected.backgroundColor && style.color === expected.color;
    probe.remove();
    return matches;
  })()`);
  check(colors, `leave action tone matches destructive=${destructive}, stacked=${stacked}`);
}

async function pickLocalForm(page, index = 1) {
  await openPanel(page);
  await page.waitFor("document.querySelector('#work-tags-form-select')?.options.length > 1", 'local catalog');
  return page.eval(`(() => {
    const select = document.querySelector('#work-tags-form-select');
    select.selectedIndex = ${index};
    select.dispatchEvent(new Event('change', {bubbles: true}));
    return select.value;
  })()`);
}

export async function firstDraftFormat(page, { args, check }) {
  const format = 'markdown';
  const theme = args['first-theme'];
  await page.viewport(320, 900);
  await page.goto(args.base + '/desk');
  await page.waitFor("document.querySelector('[data-testid=draft-empty]') && document.querySelector('#create-draft:enabled')", 'real zero-draft account');
  const captureDesk = async (state, width, height, scale = 100) => {
    await page.viewport(width, height);
    await page.eval(`document.documentElement.dataset.theme = '${theme}';
      document.documentElement.style.fontSize = '${scale}%';
      if (${scale} > 100) document.querySelector('#desk-tabs').scrollIntoView({ block: 'start', behavior: 'instant' });
      else scrollTo(0, 0);
      document.fonts.ready.then(() => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r))))`);
    check(await page.eval(`document.documentElement.scrollWidth <= innerWidth + 1 &&
      !document.querySelector('#draft-sort-trigger')?.checkVisibility()`), `${state}: no draft sorting control or overflow at ${width}/${scale}`);
    if (state !== 'empty' && scale === 100) {
      const gap = await page.eval(`document.querySelector('[data-testid=draft-row]').getBoundingClientRect().top -
        document.querySelector('#desk-tabs').getBoundingClientRect().bottom`);
      check(gap >= 0 && gap <= 20, `${state}: first row follows tabs without a toolbar gap (${gap}px)`);
    }
    await page.capture(`desk-${state}-${theme}-${width}-${scale}`, {
      scenario: 'first-draft-desk', boundary: 'Chrome CDP, real owner row via scratch PostgreSQL',
    });
    await page.eval("document.documentElement.style.fontSize = ''");
  };
  await captureDesk('empty', 1440, 900);
  await page.viewport(320, 900);
  const { nodes } = await page.send('Accessibility.getFullAXTree');
  check(nodes.filter(n => n.role?.value === 'button' && n.name?.value?.includes('Viết')).length === 1 &&
    !nodes.some(n => /Định dạng bản thảo|AsciiDoc|Mặc định/.test(n.name?.value ?? '')),
    '#1141 one accessible action with no format picker');
  await page.eval(`document.documentElement.dataset.text = '200'; document.documentElement.dataset.theme = '${theme}'`);
  await page.eval("document.querySelector('#desk-title').focus()");
  await page.key('Tab');
  check(await page.eval(`document.activeElement === document.querySelector('#heading a[href="/desk/collections"]')`),
    '#262 Tab reaches the Collections link in the desk header before first-draft controls');
  await page.key('Tab');
  check(await page.eval(`(() => {
    const cta = document.querySelector('#create-draft'), r = cta.getBoundingClientRect();
    return document.activeElement === cta && cta.querySelector('.vk-desk-prompt__cta-label')?.textContent.trim() === 'Viết' &&
      (cta.querySelector('[data-testid=desk-prompt-text]')?.textContent.trim().length ?? 0) > 0 &&
      !document.querySelector('#create-draft-format') && r.height >= 48 &&
      r.left >= 0 && r.right <= innerWidth + 1 && getComputedStyle(cta).outlineStyle !== 'none';
  })()`), '#1141 keyboard goes straight to the visible CTA at 320px / text200');
  check(await page.eval(`(() => {
    const prompt = document.querySelector('#create-draft'), empty = document.querySelector('[data-testid=draft-empty]');
    return prompt.getBoundingClientRect().bottom <= empty.getBoundingClientRect().top &&
      empty.querySelector('img') && empty.querySelector('.vk-empty-state__text').childElementCount === 1 &&
      !empty.querySelector('button') && document.documentElement.scrollWidth <= innerWidth + 1;
  })()`), 'first use keeps the account and write bar above the illustrated sentence');
  await page.capture(`first-draft-${theme}-320-200`, {
    scenario: 'first-draft-format', requiredTargets: ['#create-draft'], boundary: 'Chrome CDP, fresh PostgreSQL fixture principal',
  });
  await page.key('Enter');
  await page.waitFor(CM, 'first draft opens through the hydrated CTA');
  await page.waitFor("document.activeElement?.matches('.cm-content')", 'Enter on Viết puts the caret in Markdown');
  check(await page.eval("location.pathname === '/desk/new'"), 'the blank editor is local');
  await page.reload();
  await page.waitFor(CM, 'blank editor can reload without creating a work');
  await markdownPlaceholder(page, { check });
  let emptyWrites = 0;
  const watchEmpty = ({sessionId, method, params}) => {
    if (sessionId === page.sessionId && method === 'Network.requestWillBeSent'
        && ['POST', 'PUT'].includes(params.request.method)
        && new URL(params.request.url).pathname.startsWith('/api/v1/drafts')) emptyWrites++;
  };
  page.cdp.listeners.push(watchEmpty);
  await markdownPlaceholderComposition(page, { check });
  const cleanExit = `!document.querySelector('#leave-editor[open]') &&
    document.querySelector('[data-testid=save-status]').textContent === '' &&
    window.dispatchEvent(new Event('beforeunload', {cancelable:true}))`;
  check(await page.eval(cleanExit), 'backspace after IME commit immediately clears both leave guards');
  await page.key('s', page.mod);
  await page.waitFor("document.querySelector('[data-testid=save-status]').textContent.includes('Chưa có nội dung')", 'empty save gives a hint');
  await page.typeInBody('#  ');
  await new Promise(r => setTimeout(r, 3250));
  check(await page.eval("fetch('/api/v1/drafts').then(r=>r.json()).then(d=>d.drafts.length===0)"),
    '#1189 neither the placeholder nor an empty H1 creates a draft');
  check(await page.eval(cleanExit), 'empty heading stays clean after the autosave delay');
  await page.click('.vk-editor-heading__back');
  await page.waitFor("document.querySelector('[data-testid=draft-empty]')", 'back to the empty desk without a dialog');
  page.cdp.listeners = page.cdp.listeners.filter(listener => listener !== watchEmpty);
  check(emptyWrites === 0, 'manual save, autosave and back never submit a blank draft');
  await page.viewport(1440, 900);
  await page.eval(`document.documentElement.dataset.theme = '${theme}'`);
  await page.waitFor("document.querySelector('#create-draft .vk-desk-prompt__avatar')?.checkVisibility()", 'desktop keeps the account avatar on first use');
  await page.capture('empty-desk-' + theme, {requiredTargets: ['#create-draft', '[data-testid=draft-empty]']});
  await page.click('#create-draft');
  await page.waitFor(CM, 'new local buffer');
  await page.eval("delete document.documentElement.dataset.text");
  page.cdp.listeners.push(watchEmpty);
  await openPanel(page);
  await page.waitFor("document.querySelector('#work-tags-query')", 'local tag controls');
  // #1435 AC-02: the audience is chosen before the first save. The choice changes the button and
  // its explanation, and sends nothing (emptyWrites, below).
  const offers = (label, note) => `document.querySelector('#save').textContent === '${label}' &&
    document.querySelector('#publication-note').textContent === '${note}'`;
  check(await page.eval(`document.querySelector('#audience-visibility-public').checked && ${offers('Lưu và gửi duyệt', 'Người khác đọc được sau khi bài được duyệt.')}`),
    'a new draft starts on Công khai beside its classification');
  await chooseAudience(page, 'private');
  await page.waitFor(offers('Lưu', 'Chỉ mình bạn đọc được.'), 'only for me: the button only saves');
  await chooseAudience(page, 'public');
  await page.waitFor(offers('Lưu và gửi duyệt', 'Người khác đọc được sau khi bài được duyệt.'), 'and back');
  await page.capture('draft-options-empty-' + theme, {requiredTargets: ['#audience-choice', '#work-tags-form-select']});
  await pickLocalForm(page);
  await pickLocalForm(page, 0);
  check(await page.eval("!document.querySelector('.vk-local-tags') && window.dispatchEvent(new Event('beforeunload', {cancelable:true}))"),
    'clearing the only local classification releases the leave guard');
  await pickLocalForm(page);
  await page.typeInBody('  \n   ');
  await page.click('.vk-editor-heading__back');
  await page.waitFor("document.querySelector('#leave-editor[open] #leave-discard')?.textContent.trim() === 'Bỏ lựa chọn và rời đi'", 'whitespace leaves only local choices');
  await page.click('#leave-discard');
  await page.waitFor("document.querySelector('[data-testid=draft-empty]')", 'discard choices returns to the empty desk');
  await page.click('#create-draft');
  await page.waitFor(CM, 'fresh draft after discard');
  await openPanel(page);
  await page.waitFor("document.querySelector('#work-tags-form-select')?.options.length > 1", 'new local catalog');
  check(emptyWrites === 0 && await page.body() === '' && await page.eval("document.querySelector('#work-tags-form-select').value === ''"),
    'no local tag, text or write survives discard');
  const form = await pickLocalForm(page);
  await pickTopic(page, 'Ký ức');
  await page.waitFor("document.querySelector('#work-tags-themes .vk-tag-chip__label')?.textContent === 'Ký ức'", 'local topic');
  check(await page.eval("document.activeElement.id === 'work-tags-query' && document.activeElement.value === ''"), '#1435 AC-04 the field is empty and keeps the caret');
  await new Promise(resolve => setTimeout(resolve, 3250));
  await page.key('s', page.mod);
  await page.click('.vk-editor-heading__back');
  await page.waitFor("document.querySelector('#leave-editor[open] #leave-stay')", 'local tags hold leave');
  check(await page.eval("!document.querySelector('#leave-save:enabled')"), 'no save and leave for tags alone');
  await page.click('#leave-stay');
  await page.waitFor("document.querySelector('.vk-local-tags') && !document.querySelector('#leave-editor[open]')", 'stay with tags');
  check(emptyWrites === 0 && await page.eval("fetch('/api/v1/drafts').then(r=>r.json()).then(d=>d.drafts.length===0)"),
    'local classification, save and back produced no draft or tag writes');
  page.cdp.listeners = page.cdp.listeners.filter(listener => listener !== watchEmpty);
  await holdEditorDebounce(page);
  await page.typeInBody('# Mưa đầu mùa');
  await page.waitStatus('unsaved');
  check(await page.eval(`Boolean(${SENDS}) && document.querySelector('.vk-local-tags') && document.querySelector('#publication').dataset.phase === 'local'`),
    'typing offers one press that saves and sends');
  await chooseAudience(page, 'private');
  await page.waitFor("document.querySelector('#save.vk-ui-button--filled [data-action=draft]')?.textContent === 'Lưu'", 'or a private save');
  await page.capture('draft-options-dirty-' + theme, {requiredTargets: ['#audience-choice', '#save']});
  await page.eval("window.__restoreEditorClock(); document.documentElement.dataset.text = '200'");
  await page.click('#navigation-primary a[href="/desk"]');
  await page.waitFor("document.querySelector('#leave-editor[open] #leave-save:enabled')", 'real unsaved title offers save and leave');
  await checkLeaveTone(page, check, true, false);
  await page.capture('leave-unsaved-' + theme, {requiredTargets: ['#leave-close', '#leave-discard', '#leave-save']});
  await page.viewport(320, 900);
  await checkLeaveTone(page, check, true, true);
  await page.capture('leave-unsaved-mobile-' + theme, {requiredTargets: ['#leave-discard', '#leave-save']});
  await page.key('Escape');
  await page.waitFor(`${CM}.hasFocus`, 'Escape returns to the editor');
  await page.waitFor("location.pathname !== '/desk/new'", 'first title autosaves');
  const id = await page.eval("location.pathname.split('/').pop()");
  check(await page.eval("document.querySelector('#audience-visibility-private').checked && document.querySelector('#work-info')"), 'the confirmed draft keeps the options and the audience chosen before it');
  await page.waitFor("document.querySelector('#work-info[data-tag-status=saved]')", 'title and local tags acknowledged');
  const created = await page.draft(id);
  check(created.version === 1 && created.title === 'Mưa đầu mùa' && created.document.source === '# Mưa đầu mùa',
    '#1189 version one already has the authored title');
  await page.reload();
  await page.waitFor(CM, 'first draft reloads from PostgreSQL');
  await page.waitFor(`document.querySelector('#work-tags-form-select')?.value === ${JSON.stringify(form)} &&
    document.querySelector('#work-tags-themes .vk-tag-chip__label')?.textContent === 'Ký ức'`, 'title-only form and topic persisted');
  check(await page.eval(`document.querySelector('.vk-editor').dataset.format === '${format}' &&
    !document.querySelector('#draft-title,#editor-format-region,#format-convert-dialog') &&
    (document.querySelector('#editor-markdown-toolbar') !== null) === ${format === 'markdown'} &&
    document.querySelectorAll('.cm-editor').length === 1`), `#262 reload opens the stored ${format} editor and controls`);
  await page.viewport(390, 844);
  await page.eval("delete document.documentElement.dataset.text");
  await openPanel(page, 'options');
  check(await page.eval(`(() => {
    const drawer = document.querySelector('#editor-panel-content');
    const header = drawer.querySelector('.vk-editor-panel__header');
    const style = getComputedStyle(drawer);
    const dr = drawer.getBoundingClientRect(), hr = header.getBoundingClientRect();
    const audienceTargets = [...document.querySelectorAll('#audience-visibility .vk-ui-segmented__target')].map(el => el.getBoundingClientRect());
    return style.overflow === 'hidden' && parseFloat(style.paddingTop) >= 20 &&
      hr.top >= dr.top + 18 && hr.left >= dr.left + 14 && hr.right <= dr.right - 14 &&
      !document.querySelector('#editor-format-region') &&
      audienceTargets.length === 2 && Math.abs(audienceTargets[0].top - audienceTargets[1].top) <= 2;
  })()`), 'mobile options bottom sheet keeps header inside top radius without format picker');
  await page.key('Escape');
  await page.waitFor("!document.querySelector('#editor-panel-content').open", 'Escape closes options bottom sheet');
  await page.viewport(320, 900);
  const row = '#draft-row-' + id;
  // #1153: the card reads first; Sửa is the editor's entry.
  const link = row + ' [data-testid=author-work-edit]';
  const title = 'Bên cửa sổ mùa mưa';
  const body = 'Mưa đi qua mái hiên từ lúc chạng vạng. Bà để sẵn ấm trà trên bàn, bảo tôi ngồi thêm một lát cho phố lên đèn.';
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
    check(nodes.filter(node => node.role?.value === 'button' && node.name?.value?.includes('Viết')).length === 1 &&
      !nodes.some(node => /Định dạng bản thảo|AsciiDoc|Đổi định dạng/.test(node.name?.value ?? '')),
      '#1141 populated Desk exposes a single direct write action');
    // #1371 AC-07: the main link is named by the title; the row still says it is a draft.
    check(nodes.some(node => !node.ignored && node.role?.value === 'link' && node.name?.value === label) &&
      await page.eval(`document.querySelector('${row} .vk-author-work__status').textContent.includes('Bản nháp')`),
      '#842 the main link is named by its title and the row states “Bản nháp” ' + stage);
    check(await page.eval(`(() => {
      const card = document.querySelector('${row}'), pen = document.querySelector('${link}');
      return !card.querySelector('[data-icon=insert-drive-file-outline], [data-icon=lock-outline], .vk-author-work__metrics') &&
        pen.getAttribute('href') === '/desk/${id}' && pen.innerText.trim() === 'Sửa' &&
        pen.title === 'Sửa ' + ${JSON.stringify(label)} && pen.title === pen.ariaLabel;
    })()`), '#1189 the draft has an accessible pen and no lock or metrics ' + stage);
    const stamp = await page.eval(`(() => {
      const times = [...document.querySelectorAll('${row} time')];
      return { visible: document.visibilityState, label: times.map(t => t.textContent).join(' · '),
        instant: times.map(t => t.dateTime), title: times.map(t => t.title),
        accessible: times.every(t => t.title.includes('GMT') && t.getAttribute('aria-description') === t.title) };
    })()`);
    // #1421: a new work was only created; a later save is named beside that.
    check(stamp.visible === 'visible' && stamp.label === (version === 1 ? 'Vừa tạo' : 'Vừa tạo · Vừa sửa') && stamp.accessible,
      `#1015 ${format} ${stage}: fresh work has a short label and exact local description ${JSON.stringify(stamp)}`);
    await page.capture(`private-draft-${format}-${stage}`, {
      scenario: 'first-draft-private', requiredTargets: [link],
      boundary: 'Chrome CDP, real owner row via scratch PostgreSQL',
    });
    return stamp;
  };

  await page.click('.vk-editor-heading__back');
  // The editor was reloaded, so the way back opens the default tab; a new work is a draft.
  await page.waitFor(`location.pathname === '/desk' && document.querySelector('#desk-tab-drafts')`, 'back on Bàn viết');
  await page.eval(`document.documentElement.dataset.theme = '${theme}'`);
  await page.click('#desk-tab-published');
  await page.waitFor("document.querySelector('[data-testid=desk-tab-empty] svg[data-illustration=works]')", 'empty published tab uses the shared illustration');
  check(await page.eval(`document.querySelector('[data-testid=desk-tab-empty] .vk-empty-state__text').childElementCount === 1 &&
    document.querySelector('#desk-tab-elsewhere').textContent.includes('1 bản nháp')`), 'single sentence and a link to existing drafts');
  check(await page.eval(`(() => {
    const totals = [...document.querySelectorAll('.vk-desk-tabs .vk-ui-tab__count')];
    return totals.length === 2 && totals.every(el => {
      const label = document.createRange();
      label.selectNodeContents(el.parentNode);
      label.setEndBefore(el);
      return el.getBoundingClientRect().left - label.getBoundingClientRect().right >= 3;
    });
  })()`), 'tab totals have space after the label');
  await page.capture('empty-published-' + theme, {requiredTargets: ['#create-draft', '#desk-tab-elsewhere']});
  await page.click('#desk-tab-elsewhere');
  await expectPrivate('Mưa đầu mùa', 1, 'created');
  await page.click(row + ' .vk-draft-row__link');
  await page.waitFor(`/^[0-9]{2}:[0-9]{2}, [0-9]{2}[/][0-9]{2}[/][0-9]{4}$/.test(document.querySelector('#draft-read-meta time')?.textContent)`, 'full local time and date');
  check(await page.eval(`document.querySelector('#draft-read-empty svg[data-illustration=works]') &&
    document.querySelector('#draft-read-empty .vk-empty-state__message')?.innerText === 'Bản nháp chưa có nội dung.' &&
    document.querySelector('#draft-read-continue')?.pathname === '/desk/${id}' &&
    document.querySelector('#draft-read-continue').getBoundingClientRect().height >= 44 && !document.querySelector('.vk-read-rail, #read-toc-open')`), 'title-only draft offers to continue writing');
  await page.capture('title-only-' + theme, {requiredTargets: ['#draft-read-meta', '#draft-read-empty', '#draft-read-continue']});
  const { ax: linkAX } = await collectElementAccessibility(page, '#draft-read-continue');
  check(!linkAX.ignored && linkAX.role === 'link' && linkAX.name === 'Viết tiếp', 'continue has a descriptive link name');
  await page.eval("document.querySelector('#draft-read-continue').focus()");
  await page.key('Enter');
  await page.waitFor(`location.pathname === '/desk/${id}' && ${CM}`, 'continue opens the same draft in the editor');
  await page.eval('history.back()');
  await page.waitFor("document.querySelector('#draft-read-empty')", 'Back returns to the empty draft');
  await page.click('#draft-read-back');
  await page.waitFor(`document.querySelector('${link}')`, 'return to drafts after reading');
  await page.click(link);
  await page.waitFor(CM, 'opens the private work from its Desk row');
  const typed = `# ${title}\n\n${body}`;
  await page.eval(`${CM}.dispatch({changes:{from:0,to:${CM}.state.doc.length,insert:${JSON.stringify(typed)}}})`);
  await page.waitStatus('unsaved');
  await page.waitStatus('saved');
  const firstSave = await page.draft(id);
  check(firstSave.title === title, '#842 version-one autosave persists the renamed H1');
  check(firstSave.document.source === typed && !PLACEHOLDER_WORDS.some(word => firstSave.document.source.includes(word)),
    `#1008 AC-01 the saved ${format} source is exactly the typed text, never the hint`);
  await page.eval('history.back()');
  const saved = await expectPrivate(title, 2, 'saved-back');
  await page.reload();
  deepStrictEqual(await expectPrivate(title, 2, 'reloaded'), saved, '#1015 reload preserves the same update instant and label');
  await page.click(link);
  await page.waitFor(CM, 'reopen a persisted work before clearing it');
  await page.eval(`document.documentElement.dataset.theme = '${theme}'`);
  await page.eval(`${CM}.dispatch({changes:{from:0,to:${CM}.state.doc.length,insert:''}})`);
  await page.waitFor("document.body.innerText.includes('Hãy nhập tiêu đề hoặc nội dung')", 'empty buffer is visibly unsaved');
  check((await page.draft(id)).version === 2 && (await page.draft(id)).document.source === typed,
    '#1189 clearing the buffer keeps the last server version intact');
  await page.click('.vk-editor-heading__back');
  await page.waitFor("document.querySelector('#leave-editor[open]')", 'leaving an empty edit requires a decision');
  check(await page.eval(`(() => {
    const dialog = document.querySelector('#leave-editor');
    const title = dialog.querySelector('h2').getBoundingClientRect();
    const close = dialog.querySelector('#leave-close').getBoundingClientRect();
    return close.left >= title.right && Math.abs(close.top + close.height/2 - title.top - title.height/2) < 2
      && dialog.scrollWidth <= dialog.clientWidth + 1 && !dialog.querySelector('#leave-save')
      && dialog.querySelector('#leave-stay').innerText.includes('Ở lại viết');
  })()`), 'close sits beside the title and empty text cannot be saved');
  await checkLeaveTone(page, check, false, true);
  await page.capture('leave-empty-' + theme, {requiredTargets: ['#leave-close', '#leave-discard', '#leave-stay']});
  await page.viewport(1440, 900);
  await checkLeaveTone(page, check, false, false);
  await page.viewport(320, 900);
  await page.click('#leave-close');
  await page.waitFor("!document.querySelector('#leave-editor[open]')", 'staying protects the local edit');
  check(await page.eval(`${CM}.state.doc.length === 0`), '#1189 no server text silently replaces the empty buffer');
  await page.eval(`${CM}.dispatch({changes:{from:0,insert:${JSON.stringify(typed)}}})`);
  await page.waitFor(cleanExit, 'restoring the confirmed text clears both guards');
  await page.eval(`${CM}.dispatch({changes:{from:0,to:${CM}.state.doc.length,insert:''}})`);
  await page.click('.vk-editor-heading__back');
  await page.click('#leave-discard');
  await expectPrivate(title, 2, 'discard-empty');
  check(await page.eval(`(async () => {
    const reader = await fetch('/api/v1/works/${id}/reader');
    const deskHtml = await fetch('/desk').then(response => response.text());
    return reader.status === 404 && !deskHtml.includes('${id}') &&
      !deskHtml.includes(${JSON.stringify(body)});
  })()`), '#842 public Reader refuses the private work and Desk SSR does not embed private rows or text');

  await captureDesk('drafts', 1440, 900);
  await captureDesk('drafts', 390, 844);
  await page.click(link);
  await page.waitFor(CM, 'edit the draft before first submission');
  await chooseAudience(page, 'public');
  await sendToReview(page, 'ready to submit');
  await page.waitFor(`location.pathname === '/desk' && document.querySelector('${row} .vk-author-work__status')?.innerText.includes('Bản mới chờ duyệt')`,
    'a first submission returns to drafts with its pending state');
  check(await page.eval(`!document.querySelector('#draft-tools') &&
    !document.querySelector('${row}').textContent.includes('Chưa có bản công khai') &&
    document.querySelector('#desk-review-trigger-${id}')?.checkVisibility()`),
    'drafts omit the redundant visibility label and keep the review action');
  for (const [width, height, scale] of [[1440, 900, 100], [390, 844, 100], [320, 844, 200]]) {
    await captureDesk('pending', width, height, scale);
  }
}

const PLACEHOLDER = '[data-vink-editor=document] > .vk-editor-placeholder';
const HINT_SHOWN = `Boolean(document.querySelector('${PLACEHOLDER}')?.checkVisibility())`;
const PLACEHOLDER_WORDS = ['Tiêu đề bài viết'];

// #1008: an empty Markdown body shows how the first H1 names the work. The hint is CodeMirror's
// aria-hidden placeholder: never source, never saved, never a title, and gone while composing.
async function markdownPlaceholder(page, { check }) {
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
  check(fixture.text === '# Tiêu đề bài viết' && fixture.hidden === 'true' && fixture.shown && fixture.color === fixture.role &&
    fixture.font === fixture.reading && fixture.outsideEditable && fixture.empty,
  `#1008 AC-01 an empty Markdown body shows the H1 hint in on-surface-variant reading type outside the source ${JSON.stringify(fixture)}`);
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
        geometry.lineHeight >= geometry.fontSize * 1.2 && (scale === 100 ? geometry.lines === 1 : geometry.lines >= 1) &&
        geometry.focused && geometry.empty && geometry.head === 0 && geometry.caret && Math.abs(geometry.caret.left - geometry.line.left) <= 1 &&
        geometry.caret.top >= geometry.line.top - 1 && geometry.caret.bottom <= geometry.line.bottom + 1,
      `${stem}: #1008 AC-05 the hint fits inside the paper with room for diacritics and the caret stays at the margin ${JSON.stringify(geometry)}`);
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

async function openDraft(page, base, check, document) {
  const created = await write(page, '/api/v1/drafts', 'POST', {work_id: crypto.randomUUID(), document: {format: 'markdown',source: 'Bản mẫu'}});
  check(created.status === 201, `scratch ${document.format} fixture created through the API`);
  const id = created.body.work_id;
  const saved = await write(page, '/api/v1/drafts/' + id, 'PUT', { expected_version: 1, document });
  check(saved.status === 200 && saved.body.version === 2, 'scratch source persisted before opening the editor');
  await page.goto(`${base}/desk/${id}`);
  await page.waitFor(CM, 'saved source opens on the writing desk');
  // These cases save drafts. Sending has its own scenario (publication).
  await chooseAudience(page, 'private');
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
  await page.waitStatus('saved', 'Undo restores the confirmed draft without another write');
  const restored = await page.draft(id);
  check(restored.version === 2 && restored.document.source === source, '#256 persisted bytes still contain the multiline URL and both line breaks');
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


  // #1435 AC-03: sending a work without a name keeps the draft, opens no review and says so.
  await chooseAudience(page, 'public');
  for (const untitled of ['#\n\n# H1 thứ hai\n\n' + notes, notes + '\n\n# Chương sau', notes]) {
    await replaceSource(page, untitled);
    await sendToReview(page, 'a press on an untitled work');
    await page.waitStatus('saved');
    await page.waitFor("document.querySelector('#submission-summary').textContent === 'Đã lưu nháp. Thêm tên bài để gửi duyệt.'", 'the press says what was kept and what is missing');
    const sent = await page.eval(`fetch('/api/v1/works/${id}/publication/state').then(r => r.json())`);
    check(sent.audience === 'private' && sent.revisions.length === 0 && !sent.intent, '#1435 AC-03 no revision and no review case');
    const saved = await page.draft(id);
    check(saved.title === '' && saved.document.source === untitled,
      '#263 an empty, late or absent H1 saves as an untitled draft with its exact source');
    check(await page.eval("!document.querySelector('#preview, #draft-preview')"), 'untitled drafts have no standalone preview');
    await expectMissingSnapshotTitle(page, check, id, saved.version);
  }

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
  // Undo restored the confirmed source. Make a real change after the last heading
  // so the conflict exercises a write without changing heading offsets.
  const extra = '\nGhi chú của tôi.';
  const local = source + extra;
  await page.eval(`${CM}.dispatch({changes: {from: ${CM}.state.doc.length, insert: ${JSON.stringify(extra)}}, userEvent: 'input'})`);
  await page.waitStatus('unsaved');
  await page.click(SAVE);
  await page.waitStatus('conflict');
  check(await page.eval(`${SAME_VIEW} && ${SOURCE} === ${JSON.stringify(local)}`), '#257 a version conflict preserves the local source and editor');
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
  check(await page.eval(`${SOURCE} === ${JSON.stringify(local)}`), '#257 reload restores full source and rebuilds the tail outline after explicit conflict recovery');
  await page.capture('markdown-outline-reopened', {
    scenario: 'editor.outline-headings', target: '#editor-tab-outline',
    state: 'saved Markdown reopened, full AST with four headings',
    boundary: 'Product SSR/hydrate, local fixture principal, real PostgreSQL draft',
  });
}

async function touchChoice(page, selector) {
  const point = await page.eval(`(async () => {
    const el = document.querySelector(${JSON.stringify(selector)});
    el.scrollIntoView({block: 'center', behavior:'instant'});
    await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
    const rect = el.getBoundingClientRect();
    return { x: rect.x + rect.width/2, y: rect.y + rect.height/2, id:1 };
  })()`);
  await page.send('Input.dispatchTouchEvent', {type:'touchStart', touchPoints:[point]});
  await page.send('Input.dispatchTouchEvent', {type:'touchEnd', touchPoints:[]});
}

async function dragBefore(page, from, to) {
  await twoFrames(page);
  const [start, end] = await page.eval(`[${from}, ${to}].map((id,i) => {
    const r = document.getElementById('outline-jump-' + id).closest('.outline-row').getBoundingClientRect();
    return {x:r.left + r.width / 2, y:r.top + r.height * (i ? 0.25 : 0.5)};
  })`);
  // Drive Chrome's actual mouse dragstart. Native headless window managers need
  // not deliver the last dragover before mouseup, so explicitly relay the drag
  // Chrome started and wait for the application to mark its insertion boundary.
  const mouse = (type, point, buttons) => page.send('Input.dispatchMouseEvent',
    {type, ...point, button:buttons || type === 'mouseReleased' ? 'left' : 'none', buttons, clickCount:type === 'mouseMoved' ? 0 : 1});
  let data;
  const intercept = message => {
    if (message.sessionId === page.sessionId && message.method === 'Input.dragIntercepted') {
      data = message.params.data;
    }
  };
  await page.send('Input.setInterceptDrags', {enabled:true});
  page.cdp.listeners.push(intercept);
  try {
    await mouse('mouseMoved', start, 0);
    await mouse('mousePressed', start, 1);
    await mouse('mouseMoved', {x:start.x + 12, y:start.y}, 1);
    await mouse('mouseMoved', end, 1);
    const deadline = Date.now() + 5000;
    while (!data && Date.now() < deadline) await new Promise(r => setTimeout(r, 16));
    if (!data) throw new Error('Chrome did not start the mouse drag for the selected chapter');
    for (const type of ['dragEnter', 'dragOver']) {
      await page.send('Input.dispatchDragEvent', {type, ...end, data});
    }
    await page.waitFor(`document.getElementById('outline-jump-${to}')?.closest('.outline-row').classList.contains('before')`,
      'the real dragover marks the boundary before the target chapter', 5000);
    await page.send('Input.dispatchDragEvent', {type:'drop', ...end, data});
  } finally {
    page.cdp.listeners = page.cdp.listeners.filter(fn => fn !== intercept);
    await mouse('mouseReleased', end, 0);
    await page.send('Input.setInterceptDrags', {enabled:false});
  }
}

async function localStructure(page, { args, check }) {
  await page.viewport(1440, 900);
  await page.goto(args.base + '/desk/new');
  await page.waitFor(CM, 'new body-only draft');
  await holdEditorDebounce(page);
  await chooseAudience(page, 'private');
  const initial = await pickLocalForm(page);
  const wire = new Wire(page);
  wire.holdResponse = {method:'POST', suffix:'/drafts'};
  wire.failBefore = {method:'PUT', suffix:'/tags'};
  await wire.enable(['*/api/v1/drafts*']);
  const intro = 'Mở đầu chưa đặt tên.';
  let form;
  try {
    await page.typeInBody(intro);
    await page.click(SAVE);
    await wire.heldAnswer();
    form = await pickLocalForm(page, 2);
    check(initial && form && initial !== form && wire.count('PUT','/tags') === 0,
      'a newer choice while waiting for create stays local');
    await wire.releaseAnswer();
    await page.waitFor("document.querySelector('#tags-retry')", 'only metadata failed');
    const id = await page.eval("location.pathname.split('/').pop()");
    check((await page.draft(id)).document.source === intro && await page.body() === intro &&
      await page.eval(`document.querySelector('#work-tags-form-select').value === ${JSON.stringify(form)}`),
      'failed tag save keeps persisted body and selection');
    wire.holdResponse = {method:'PUT',suffix:'/tags'};
    await page.click('#tags-retry');
    await wire.heldAnswer();
    await pickLocalForm(page, 0);
    await wire.releaseAnswer();
    await page.waitFor("document.querySelector('#work-info[data-tag-status=unsaved]') && document.querySelector('#work-tags-form-select').value === ''",
      'older tag ACK cannot overwrite a newer removal');
    await pickLocalForm(page, 2);
    await page.waitFor("document.querySelector('#work-info[data-tag-status=saved]')", 'confirmed form matches the retry');
    check(wire.count('POST','/drafts') === 1 && wire.count('PUT','/tags') === 2 &&
      (await page.draft(id)).version === 1, 'tag retry neither recreates nor rewrites text');
  } finally {
    await wire.close();
  }
  await page.reload();
  await page.waitFor(`${CM} && document.querySelector('#work-tags-form-select')?.value === ${JSON.stringify(form)}`, 'body-only form persisted');
  await holdEditorDebounce(page);
  await openPanel(page, 'outline');
  await page.click('#outline-append');
  await page.waitFor("document.activeElement.id === 'outline-name'", 'append field focused');
  await page.send('Input.insertText', {text:'Bến cũ'});
  await page.key('Enter');
  await page.waitFor("document.activeElement.id === 'outline-name' && document.activeElement.value === ''", 'ready for next chapter');
  await page.key('Escape');
  check(await page.body() === intro + '\n\n## Bến cũ', 'append then cancel retains exactly one new heading');
  const first = '## Bến cũ\n\n[Mây](/)\n\n### Thơ\n\nNước lên  \nđầy bến.';
  const second = '## Sáng\n\nGió mới.';
  const prefix = '# Dòng sông\n\n';
  const original = prefix + first + '\n\n' + second;
  const moved = prefix + second + '\n\n' + first;
  await replaceSource(page, original);
  const item = '#outline-jump-' + prefix.length;
  await page.waitFor(`document.querySelector('${item}')?.textContent === 'Bến cũ'`, 'chapter row');
  await page.click('#editor-panel-outline .outline-fold button');
  check(await page.eval(`!document.querySelector('#outline-jump-${original.indexOf('### Thơ')}').checkVisibility()`),
    'collapse hides only descendants');
  await page.click('#editor-panel-outline .outline-fold button');
  await page.eval(`document.querySelector('${item}').focus()`);
  await page.send('Input.dispatchKeyEvent', {type:'rawKeyDown', key:'F2', code:'F2', windowsVirtualKeyCode:113});
  await page.send('Input.dispatchKeyEvent', {type:'keyUp', key:'F2', code:'F2', windowsVirtualKeyCode:113});
  await page.waitFor("document.activeElement.id === 'outline-name'", 'rename field focused');
  await page.send('Input.insertText', {text:'Không giữ'});
  await page.key('Escape');
  check(await page.body() === original, 'cancel rename is byte-preserving');
  await page.waitFor(`document.activeElement.id === '${item.slice(1)}'`, 'cancel returns to chapter');
  await page.key('ArrowDown', 1);
  check(await page.body() === moved, 'Alt+Down moves the full subtree, preserving link, poem and blanks');
  await selectSource(page, 0);
  await twoFrames(page);
  await page.key('z', page.mod);
  check(await page.body() === original, 'one Undo restores original chapter order and bytes');
  // A physical Shift+Z reports uppercase KeyboardEvent.key, including on Linux.
  await page.key('Z', page.mod | 8);
  check(await page.body() === moved, 'one Redo restores the move');
  // A laptop can report a coarse primary pointer and still have a mouse.
  await page.send('Emulation.setTouchEmulationEnabled', {enabled:true});
  await twoFrames(page);
  const dragMode = await page.eval(`(() => {
    const row = document.querySelector('#outline-jump-${moved.indexOf('## Bến cũ')}').closest('.outline-row');
    const r = row.getBoundingClientRect();
    return {
      noHover: matchMedia('(hover:none)').matches, coarse: matchMedia('(pointer:coarse)').matches,
      drag: getComputedStyle(row).webkitUserDrag, draggable: row.draggable,
      hit: row.contains(document.elementFromPoint(r.left+r.width/2,r.top+r.height/2)),
    };
  })()`);
  check(dragMode.draggable && dragMode.hit && dragMode.drag === 'element',
    'chapter accepts mouse drag independently of the primary pointer ' + JSON.stringify(dragMode));
  await dragBefore(page, moved.indexOf('## Bến cũ'), prefix.length);
  check(await page.body() === original, 'mouse drag reorders whole chapters without changing the nested poem');
  // The drop handler focuses the moved row on the next frame. Let it finish before
  // handing focus to CodeMirror, otherwise Undo can land on the outline button.
  await page.waitFor(`document.activeElement.matches('${item}') && document.activeElement.textContent === 'Bến cũ'`,
    'focus follows the dropped chapter');
  await selectSource(page, 0);
  check(await page.eval(`${CM}.hasFocus`), 'the editor receives Undo after drag');
  await page.key('z', page.mod);
  check(await page.body() === moved, 'one Undo after drag');
  await touchChoice(page, '#outline-more-' + moved.indexOf('## Bến cũ'));
  await page.waitFor("document.querySelector('.outline-actions')", 'touch opens the chapter actions');
  await touchChoice(page, '.outline-actions > .vk-ui-action:nth-last-child(2) button');
  await page.waitFor(`${SOURCE} === ${JSON.stringify(original)}`, 'touch move up preserves the subtree');
  await touchChoice(page, '#outline-more-' + prefix.length);
  await page.waitFor("document.querySelector('.outline-actions')", 'touch opens rename');
  await touchChoice(page, '.outline-actions > .vk-ui-action:first-child button');
  await page.waitFor("document.activeElement.id === 'outline-name'", 'rename ready');
  await page.send('Input.insertText', {text:'Bến mới'});
  await page.key('Enter');
  check(await page.body() === original.replace('Bến cũ','Bến mới'), 'outline rename updates only the heading');
  await page.send('Emulation.setTouchEmulationEnabled', {enabled:false});
  await twoFrames(page);
  await selectSource(page, 0);
  await page.key('z', page.mod);
  check(await page.body() === original, 'one Undo after rename');
  await page.key('z', page.mod);
  check(await page.body() === moved, 'one Undo after touch move');
  await selectSource(page, 3);
  await page.click('#md-heading-tool');
  await page.waitFor("document.activeElement?.matches('#md-choice-1[role=menuitemradio][aria-checked=true]')", 'first H1 focused as title');
  await page.key('ArrowDown');
  await page.waitFor("document.activeElement?.matches('#md-choice-2[role=menuitemradio][aria-checked=false]')", 'keyboard focuses the next style without applying it');
  await page.key('Enter');
  await page.waitFor("document.querySelector('.vk-title-loss button')", 'author can restore a demoted title');
  check(await page.body() === '#' + moved, 'changing the first H1 keeps its text');
  await page.click('.vk-title-loss button');
  check(await page.body() === moved, 'restore title is the same single history step');
  await selectSource(page, moved.indexOf('## Sáng'), moved.indexOf('Gió mới') + 2);
  await page.waitFor("document.querySelector('#md-heading-tool')?.textContent.includes('Nhiều kiểu')", 'mixed selection');
  await page.click('#md-heading-tool');
  await page.waitFor("document.querySelector('#md-choice-3')", 'style menu');
  await page.capture('writing-outline-mixed-1440');
  await page.click('#md-choice-3');
  check(await page.body() === moved.replace('## Sáng\n\nGió mới.', '### Sáng\n\n### Gió mới.'), 'applies style to nonblank lines');
  await page.key('z', page.mod);
  check(await page.body() === moved, 'one Undo restores mixed styles');
  await page.eval('window.__restoreEditorClock()');
  await saveDraft(page);
  await page.waitStatus('saved');
  const path = await page.eval('location.pathname');
  await page.goto(args.base + path + '/read');
  await page.waitFor("document.querySelector('#draft-read-content') && document.querySelector('.vk-read-rail a')?.checkVisibility()", 'desktop reading outline on private version');
  check(await page.eval(`[...document.querySelectorAll('.vk-read-rail a')].map(a => a.innerText).join('|') === 'Đầu bài|Sáng|Bến cũ|Thơ' &&
    getComputedStyle(document.querySelector('#draft-read-content h2')).fontSize === '24px' &&
    getComputedStyle(document.querySelector('#draft-read-content h3')).fontSize === '20px'`), 'private order and heading sizes follow the saved revision');
  check(await page.eval(`getComputedStyle(document.querySelector('.vk-read-rail button')).color ===
    getComputedStyle(document.querySelector('#draft-read-meta')).color`), 'contents name is as quiet as the metadata');
  await page.capture('draft-read-outline-1440');
  const width = await page.eval("document.querySelector('#draft-read-content').getBoundingClientRect().width");
  check(await page.eval(`(() => {
    const rail = document.querySelector('.vk-read-rail').getBoundingClientRect();
    const article = document.querySelector('#draft-read-content').getBoundingClientRect();
    const rem = parseFloat(getComputedStyle(document.documentElement).fontSize);
    const label = document.querySelector('.vk-read-rail button');
    const first = document.querySelector('.vk-read-rail a');
    return label.getBoundingClientRect().top === document.querySelector('#draft-read-header').getBoundingClientRect().top &&
      first.getBoundingClientRect().top - label.getBoundingClientRect().bottom === 12 &&
      getComputedStyle(label).backgroundColor === 'rgba(0, 0, 0, 0)' && label.querySelector('.vk-ui-icon') &&
      !document.querySelector('#draft-read-continue') && rail.width === 15 * rem && rail.left - article.right === 40 && article.width === 42 * rem &&
      !document.querySelector('#read-toc-open').checkVisibility();
  })()`), 'desktop contents sit to the right, outside the full reading measure');
  await page.click('.vk-read-rail button');
  check(await page.eval(`!document.querySelector('.vk-read-rail a').checkVisibility() &&
    document.querySelector('#draft-read-content').getBoundingClientRect().width === ${width}`), 'folding keeps the reading measure');
  await page.click('.vk-read-rail button');
  await page.click('.vk-read-rail a[href="#muc-2"]');
  await page.waitFor("location.hash === '#muc-2' && document.activeElement.id === 'muc-2'", 'jump into the first chapter');
  await page.click('.vk-read-rail a[href="#muc-3"]');
  await page.waitFor("location.hash === '#muc-3' && document.activeElement.id === 'muc-3'", 'jump again');
  await page.eval('history.back()');
  await page.waitFor(`location.pathname === '${path}/read' && location.hash === '' && scrollY < 2`,'Back restores the reading position in one step');
  for (const [viewport, icon] of [[834, false], [390, true]]) {
    await page.viewport(viewport, 900);
    await twoFrames(page);
    check(await page.eval(`(() => {
      const open = document.querySelector('#read-toc-open'), box = open.getBoundingClientRect();
      const label = open.querySelector('.vk-ui-button__label').getBoundingClientRect();
      const more = document.querySelector('#draft-read-actions-trigger').getBoundingClientRect();
      return !document.querySelector('.vk-read-rail').checkVisibility() && open.textContent === 'Mục lục' &&
        box.height >= 44 && box.width >= 44 && (label.width <= 1) === ${icon} && box.right <= more.left &&
        document.documentElement.scrollWidth <= innerWidth;
    })()`), `contents button stays in the top row at ${viewport}`);
    const { ax } = await collectElementAccessibility(page, '#read-toc-open');
    check(!ax.ignored && ax.role === 'button' && ax.name === 'Mục lục', 'the contents button keeps its name');
    await page.capture('draft-read-toggle-' + viewport);
    await page.eval("document.querySelector('#draft-read-back').focus()");
    await page.key('Tab');
    check(await page.eval("document.activeElement.id === 'read-toc-open'"), 'Tab reaches contents before the actions menu');
    await page.key('Enter');
    await page.waitFor(`document.querySelector('#read-toc-sheet:modal button') === document.activeElement`, 'focus starts on close');
    await page.key('Escape');
    const restored = "!document.querySelector('#read-toc-sheet[open]') && document.activeElement.id === 'read-toc-open'";
    await page.waitFor(restored, 'Escape returns focus to the contents button');
    await page.key('Enter');
    await page.waitFor("document.querySelector('#read-toc-sheet:modal button') === document.activeElement", 'close focused again');
    await page.key('Enter');
    await page.waitFor(restored, 'close button returns focus to the contents button');
    await page.click('#read-toc-open');
    await page.waitFor("document.querySelector('#read-toc-sheet:modal') && !document.querySelector('#read-toc-sheet').getAnimations().length", 'contents drawer');
    check(await page.eval(`(() => {
      const box = document.querySelector('#read-toc-sheet').getBoundingClientRect();
      return box.right === document.documentElement.clientWidth && box.left >= 56 && box.top === 0 && box.height === innerHeight;
    })()`), `drawer opens from the right at ${viewport}`);
    await page.capture('draft-read-drawer-' + viewport);
    for (const type of ['mousePressed', 'mouseReleased']) {
      await page.send('Input.dispatchMouseEvent', {type, x: 20, y: 450, button: 'left', clickCount: 1});
    }
    await page.waitFor(restored, 'the scrim closes the drawer and focus returns');
  }
  await page.viewport(320,900);
  await page.eval("document.documentElement.dataset.theme = 'dark'; document.documentElement.style.fontSize = '200%'");
  await page.send('Emulation.setTouchEmulationEnabled', {enabled:true});
  await page.send('Emulation.setEmulatedMedia', {features:[{name:'prefers-reduced-motion',value:'reduce'}]});
  await touchChoice(page, '#read-toc-open');
  await page.waitFor("document.querySelector('#read-toc-sheet:modal')", 'mobile reading drawer');
  check(await page.eval(`document.querySelector('#read-toc-sheet').getBoundingClientRect().left >= 56`),
    'at least 56px of scrim remain with large text and a vertical scrollbar');
  check(await page.eval(`[document.documentElement, document.querySelector('#read-toc-sheet'),
    document.querySelector('.read-drawer')].every(el => el.scrollWidth <= el.clientWidth)`), 'no scroll across at 320/200%');
  check(await page.eval(`matchMedia('(prefers-reduced-motion: reduce)').matches &&
    !document.querySelector('#read-toc-sheet').getAnimations().length`), 'no drawer animation in reduced motion');
  await page.capture('draft-read-outline-dark-320-200');
  await touchChoice(page, '#read-toc-sheet a[href="#muc-4"]');
  await page.send('Emulation.setTouchEmulationEnabled', {enabled:false});
  await page.send('Emulation.setEmulatedMedia', {features:[]});
  await page.waitFor("!document.querySelector('#read-toc-sheet[open]') && document.activeElement.id === 'muc-4'", 'touch choice closes and focuses section');
}

export async function editorDeskRegressions(page, options) {
  await markdownLinks(page, options);
  await titleValidation(page, options);
  await outlineOffsets(page, options);
  await localStructure(page, options);
}
