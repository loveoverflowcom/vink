// R9 exercises only the isolated Editor fixture. No manuscript content in diagnostics.
export async function writingHistory(page, check, lowestContrast) {
  const dialog = '#writing-history[open]';
  const visible = selector => page.waitFor(`document.querySelector('${selector}')?.getClientRects().length`, selector);
  const focus = id => page.waitFor(`document.activeElement.id === '${id}'`, 'focus ' + id);
  const settled = async () => {
    await page.waitFor(`!document.querySelector('${dialog}') && !history.state`, 'return to Editor');
    await page.settle();
  };
  const capture = name => page.capture('r9-' + name, {fullPage: false});
  const open = async (scenario = 'ready') => {
    await page.eval(`(() => {
      const select = document.querySelector('#history-scenario');
      select.value = '${scenario}';
      select.dispatchEvent(new Event('change', {bubbles:true}));
    })()`);
    if (!await page.eval("document.querySelector('#editor-save-details').open")) {
      await page.click('#editor-save-details summary');
    }
    await page.click('#writing-history-entry');
    await visible(dialog);
    await page.settle();
  };
  const fits = async () => page.eval(`['#writing-history', '#history-body', '#history-reader', '#history-reader-text',
    '#history-reader-meta', '#history-header', '#history-footer-confirm', '#history-footer-restore']
    .map(s => document.querySelector(s)).filter(Boolean).every(e => e.scrollWidth <= e.clientWidth + 1)`);
  await page.open('screen.editor');
  await page.viewport(1280,800);
  await page.choose('theme', 'Sáng');
  await page.choose('scale','100%');
  await page.eval("window.r9Field = document.querySelector('#sample-body'); r9Field.setSelectionRange(2,8)");
  for (const theme of ['Sáng', 'Tối']) {
    await page.choose('theme',theme);
    await page.click('#history-focus');
    await open();
    await page.waitFor("document.activeElement.matches('#history-list button[aria-current]')", 'newest selected');
    await page.key('ArrowDown');
    check(await page.eval("document.activeElement.matches('[aria-current]') && document.activeElement.textContent.includes('20:10') && document.querySelector('#history-reader-text').textContent.includes('\\n\\n')"), 'R9 arrows update selection and preserve stanzas');
    check(await page.eval("!!document.querySelector('.vkp-writing-focus') && !document.querySelector('#catalog-nav').getClientRects().length"), 'R9 keeps focus layout');
    check(await page.eval("!document.querySelector('#history-footer-restore p') && getComputedStyle(document.querySelector('#history-reader-meta')).borderBottomWidth==='0px'"), 'R9 quiet reading surface');
    await capture('reading-' + theme);
    await page.click('#history-restore');
    await focus('history-cancel');
    check(await page.eval("document.querySelectorAll('dialog[open]').length === 1"), 'R9 confirms inline');
    const contrast = await lowestContrast(page,'#history-cancel, #history-question, #history-list [aria-current], #history-reader-meta p');
    check(contrast >= 4.5, 'R9 ' + theme + ' text contrast ' + contrast.toFixed(2));
    await capture('confirm-' + theme);
    await page.key('Escape');
    await focus('history-restore');
    await page.key('Escape');
    await settled();
    await focus('writing-history-entry');
    check(await page.eval("r9Field === document.querySelector('#sample-body') && r9Field.selectionStart===2 && r9Field.selectionEnd===8"), 'R9 retains editor and selection');
    await page.click('#history-focus');
  }
  await open('error');
  await page.click('#history-body button');
  await visible('#history-reader');
  await page.click('#history-close');
  await settled();
  for (const [scenario, selector] of [
    ['loading', '#history-body [role=status]'], ['generation', '#history-enable'],
    ['expired', '#history-status:not(:empty)'], ['missing', '#save-details-checkpoint-note'],
    ['same', '#history-restore[aria-disabled=true]'], ['conflict', '#history-unblock'],
  ]) {
    await open(scenario);
    await visible(selector);
    if (scenario === 'conflict') {
      await page.click('#history-unblock');
    } else {
      await page.click('#history-close');
    }
    await settled();
  }
  await page.eval(`r9Field.dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true}))`);
  await page.click('#writing-history-entry');
  check(await page.eval("!document.querySelector('#writing-history[open]')"), 'R9 waits for compositionend');
  await page.eval(`r9Field.dispatchEvent(new CompositionEvent('compositionend',{bubbles:true}))`);
  await visible(dialog);
  await page.click('#history-close');
  await settled();
  await open('dirty');
  check(await page.eval("document.querySelector('#history-restore').ariaDisabled==='true'"),'R9 dirty draft blocks restore');
  await page.click('#history-unblock');
  await page.waitFor("!document.querySelector('#history-restore').ariaDisabled", 'save unblocks restore');
  await page.click('#history-options-trigger');
  await visible('#history-options [role=menuitem]');
  await page.click('#history-options [role=menuitem]');
  await focus('history-cancel');
  await page.click('#history-accept');
  await visible('#history-enable button');
  await page.click('#history-enable button');
  await page.waitFor("!document.querySelector('#history-enable, #history-restore, #history-list')", 'empty after enable');
  await page.click('#history-close');
  await settled();
  for (const [width, scale] of [[390,'100%'], [320,'200%']]) {
    await page.viewport(width,844);
    await page.choose('scale',scale);
    await open();
    await focus('writing-history-title');
    check(await fits(), 'R9 list fits ' + width);
    await capture('list-' + width);
    await page.eval("document.querySelector('.vk-history-items button').focus()");
    await page.key('ArrowDown');
    check(await page.eval("!document.querySelector('#history-reader') && document.activeElement.matches('[aria-current]')"), 'R9 narrow arrows stay in list');
    // Sample the first frame even on runners where the transition finishes before the next click.
    await page.eval(`(() => {
      const pause = document.createElement('style');
      pause.id = 'pause-slide';
      pause.textContent = '#history-reader { animation-play-state: paused }';
      document.head.append(pause);
    })()`);
    await page.click('.vk-history-items button:last-child');
    await focus('history-reader-meta');
    check(await fits(), 'R9 slide fits ' + width);
    await page.eval(`document.querySelector('#pause-slide').remove();
      document.querySelector('#history-reader').getAnimations().forEach(a => a.finish())`);
    check(await page.eval(`(() => {
      const meta = document.querySelector('#history-reader-meta');
      const body = document.querySelector('#history-reader-text');
      const modes = [...document.querySelectorAll('#history-reader-mode button')];
      return [meta, body].every(el => getComputedStyle(el).overflowY === 'visible') &&
        modes.length === 2 && modes[0].offsetTop === modes[1].offsetTop &&
        document.querySelector('#history-time').textContent.includes('09:45');
    })()`), 'R9 one reading surface and one row of modes ' + width);
    await page.click('#history-date summary');
    await visible('#history-date p');
    check(await fits(), 'R9 expanded checkpoint times fit ' + width);
    await page.click('#history-date summary');
    await page.click('#history-reader-mode button:last-child');
    check(await page.eval("document.querySelector('#history-reader-text').textContent.startsWith('# ')"), 'R9 Markdown source');
    check(await fits(), 'R9 detail fits ' + width);
    check(await page.css('#history-reader-mode','border-top-width') === '0px', 'R9 borderless mode switch');
    check(await page.eval("document.querySelector('#history-reader-mode button:last-child').ariaPressed === 'true' && document.querySelector('#history-reader-mode button:first-child').ariaPressed === 'false'"), 'R9 exposes the selected mode');
    check(await page.eval(`(() => {
      const title = document.querySelector('#history-reader-title').getBoundingClientRect();
      const action = document.querySelector('#history-restore');
      return title.height <= 1 && action.innerText.trim() === 'Khôi phục' &&
        document.querySelector('.vk-history-format').innerText.includes('Markdown');
    })()`), 'R9 source avoids duplicate title and shows the format change ' + width);
    await capture('detail-' + width);
    await page.click('#history-restore');
    await focus('history-cancel');
    check(await fits(), 'R9 confirmation fits ' + width);
    check(await page.eval(`(() => {
      const buttons = ['#history-cancel', '#history-accept'].map(s => document.querySelector(s).getBoundingClientRect());
      return buttons.every(b => b.top > 0 && b.bottom <= innerHeight && b.width >= 44) &&
        buttons[0].right <= buttons[1].left && buttons[0].bottom > buttons[1].top;
    })()`), 'R9 confirmation actions stay visible side by side ' + width);
    await page.key('Escape');
    if (width === 390) await page.click('#history-back');
    else await page.eval('history.back()');
    await page.waitFor("document.activeElement.matches('#history-list [aria-current]')", 'Back restores selection');
    await page.eval('history.back()');
    await settled();
    await focus('writing-history-entry');
  }
  await page.viewport(1280,800);
  await page.choose('scale','100%');
  await open('restore-conflict');
  await page.click('#history-restore');
  await page.click('#history-accept');
  await visible('#history-unblock');
  await page.click('#history-unblock');
  await settled();
  await open('uncertain');
  await page.click('#history-restore');
  await page.click('#history-accept');
  await visible('#history-footer-pending');
  await page.key('Escape');
  check(await page.eval("!!document.querySelector('#writing-history[open]')"), 'R9 blocks dismissal during reconciliation');
  await settled();
  await focus('sample-body');
  check(await page.eval("r9Field.selectionStart===0 && !document.querySelector('#editor-save-details').open"), 'R9 restore returns to start');
  await page.eval('delete window.r9Field');
  await page.choose('theme','Sáng');
  await page.viewport(1440);
}
