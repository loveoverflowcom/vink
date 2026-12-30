import { holdAnswer } from './auth-browser-network.mjs';

const key = 'vink.ui.reading-language';
const selected = mode => `document.querySelector('#language-options input:checked')?.value === '${mode}'`;
const saved = value => `localStorage.getItem('${key}') === ${JSON.stringify(value)}`;
const dialog = "document.querySelector('#language-dialog[open]')";
const radio = mode => `#language-options input[value=${mode}]`;

export async function guestLanguage(parent, {base, check, openPage}) {
  const { browserContextId } = await parent.cdp.send('Target.createBrowserContext');
  try {
    const page = await openPage(browserContextId);
    await page.viewport(1280);
    // Observe the very first translated subtree, even before the guest session is settled.
    await page.send('Page.addScriptToEvaluateOnNewDocument', { source: `
      Object.defineProperty(navigator, 'languages', {value: sessionStorage.viDevice ? ['vi'] : ['fr', 'en-GB', 'vi']});
      const observer = new MutationObserver(() => {
        const title = document.querySelector('#language-title');
        if (title) {
          window.firstLanguage = title.closest('dialog').lang + '/' + title.textContent;
          observer.disconnect();
        }
      });
      observer.observe(document, {childList: true, subtree: true});
    ` });
    const url = base + '/me?lang=vi#test';
    await page.goto(url);
    await page.waitFor("document.querySelector('#password-login-email') && document.querySelector('#language-rail')", 'guest picker');
    check(await page.eval(`firstLanguage === 'en/Language' && ${selected('auto')} && ${saved(null)} &&
      document.documentElement.lang === 'vi' && !document.querySelector('form .vk-language-trigger, #bottom-navigation .vk-language-trigger')`),
      '#1161 Auto follows ordered device tags without writing or interpreting the URL');
    await page.typeAtEnd('#password-login-email', 'mùa.thu@example.test');
    await page.eval(`window.field = document.querySelector('#password-login-email');
      field.setSelectionRange(1, 4); window.beforePicker = [location.href,history.length,scrollY].join();
      document.querySelector('#language-rail').focus()`);
    await page.key('Enter');
    await page.waitFor(`${dialog} && document.activeElement.value === 'auto'`, 'open on current choice');
    const ax = (await page.send('Accessibility.getFullAXTree')).nodes;
    check(ax.some(n => n.role?.value === 'dialog' && n.description?.value?.includes('this browser')) &&
      ax.some(n => n.role?.value === 'radio' && n.name?.value?.includes('currently English')),
      '#1161 AX gives scope, storage and Auto result');
    await page.key('Tab');
    check(await page.eval("document.activeElement.matches('#language-dialog button[aria-label=Close]')"),
      '#1161 Tab wraps to the close control');
    await page.click(radio('en'));
    check(await page.eval(`${saved('en')} && ${selected('en')} && ${dialog} && !document.querySelector('#language-error')`),
      '#1161 choosing the Auto result pins English without dismissing');
    await page.key('ArrowUp');
    check(await page.eval(`${selected('vi')} && ${saved('vi')} && ${dialog}.lang === 'vi'`),
      '#1161 native arrows change both the choice and its UI');
    await page.key('ArrowDown');
    await page.key('Escape');
    check(await page.eval(`document.activeElement.id === 'language-rail' && field === document.querySelector('#password-login-email') &&
      field.value === 'mùa.thu@example.test' && field.selectionStart === 1 && field.selectionEnd === 4 &&
      [location.href,history.length,scrollY].join() === beforePicker && ${saved('en')}`),
      '#1161 focus, form node, selection, text, URL, history and scroll survive');
    await composingLanguage(page, check, '#password-login-email', 'en');
    await readerLanguage(page, base, check);
    await page.goto(url);
    await page.waitFor("document.querySelector('#language-rail')", 'return to guest picker');
    await page.eval("sessionStorage.viDevice = '1'");
    const session = await holdAnswer(page, 'GET', '/api/v1/auth/session');
    await page.reload();
    await session.held();
    check(await page.eval(`firstLanguage === 'en/Language' && ${selected('en')}`),
      '#1161 saved English is present before a slow session answer');
    await session.finish();
    await page.waitFor("document.querySelector('#language-rail')", 'guest after reload');

    await page.eval(`window.rejectWrites = true;
      for (const method of ['setItem', 'removeItem']) {
        const original = Storage.prototype[method];
        Storage.prototype[method] = function(k, ...values) {
          if (k === '${key}' && window.rejectWrites) throw new DOMException('blocked', 'SecurityError');
          return original.call(this, k, ...values);
        };
      }`);
    await page.click('#language-rail');
    await page.click(radio('auto'));
    check(await page.eval(`${selected('auto')} && ${saved('en')} && document.querySelector('#language-error[role=alert]')?.innerText.includes('Thử lại')`),
      '#1161 refused deletion leaves the durable key and exposes Retry');
    await page.click(radio('vi'));
    await page.key('Escape');
    await page.click('#language-rail');
    check(await page.eval(`${selected('vi')} && ${saved('en')} && document.querySelector('#language-error')?.innerText.includes('Chưa lưu được')`),
      '#1161 unsaved Vietnamese remains selected on reopen');
    await page.eval('window.rejectWrites = false');
    await page.click('#language-error button');
    check(await page.eval(`${saved('vi')} && !document.querySelector('#language-error') && document.activeElement.value === 'vi'`),
      '#1161 retry saves the latest intent and focuses the choice');
    await page.click(radio('auto'));
    check(await page.eval(`${saved(null)} && ${dialog}.lang === 'vi'`), '#1161 Auto only removes the key');
    await page.key('Escape');
    await page.viewport(834);
    await page.click('#navigation-toggle');
    await page.click('#language-expanded');
    check(await page.eval(`${dialog} && document.querySelectorAll('dialog:modal').length === 1`),
      '#1161 the medium rail yields to one dialog');
    await page.key('Escape');
    check(await page.eval("document.activeElement.id === 'language-rail'"), '#1161 focus returns to the visible compact rail');
    await layout(page, check);

    await page.send('Page.addScriptToEvaluateOnNewDocument', { source: `
      const read = Storage.prototype.getItem;
      Storage.prototype.getItem = function(k) {
        if (k === '${key}') throw new DOMException('blocked', 'SecurityError');
        return read.call(this, k);
      };` });
    await page.goto(base + '/settings', base + '/me');
    await page.waitFor("document.querySelector('#password-login')", 'redirect from guest settings');
    check(await page.eval(`!document.querySelector('#page-appearance,#language-settings') &&
      document.querySelector('#language-dialog [role=status]')?.textContent.includes('Chưa đọc được')`),
      '#1161 denied read keeps the app available and settings private');
    check(page.errors.length === 0, '#1161 no guest console errors');
  } finally {
    await parent.cdp.send('Target.disposeBrowserContext', {browserContextId});
    await parent.send('Page.bringToFront');
  }
}

async function layout(page, check) {
  for (const width of [1280, 390, 320]) {
    await page.viewport(width, 720);
    const trigger = width >= 760 ? '#language-rail' : '#language-mobile';
    for (const theme of ['light', 'dark']) {
      await page.send('Emulation.setEmulatedMedia', {features: [{name: 'prefers-color-scheme', value: theme}]});
      for (const size of [100, 200]) {
        await page.eval(`document.documentElement.style.fontSize='${size}%'`);
        await page.click(trigger);
        check(await page.eval(`(() => {
          const d = ${dialog}, t = document.querySelector('${trigger}');
          return d && d.scrollWidth <= d.clientWidth + 1 && d.offsetWidth <= 361 &&
            t.offsetHeight >= 40 && (${size} !== 100 || t.offsetHeight === 40) && t.scrollWidth <= t.clientWidth + 1 &&
            [...document.querySelectorAll('.vk-language-trigger')].filter(e => e.checkVisibility()).length === 1 &&
            [...d.querySelectorAll('label')].every(row => row.offsetHeight >= 52 && row.scrollWidth <= row.clientWidth + 1);
        })()`), `#1161 visible trigger and dialog geometry ${width}/${theme}/${size}%`);
        if (size === 100 || (width === 320 && theme === 'dark')) {
          await page.capture(`language-${width}-${theme}-${size}`, {
            target: '#language-dialog', textScale: size,
            textScaleLane: size === 100 ? 'default-100' : 'dom-override-geometry-only',
          });
        }
        await page.key('Escape');
      }
    }
  }
}

export async function pinGuestLanguage(page, check) {
  check(await page.eval(saved(null)), '#1161 isolated browser context did not change the main profile');
  await page.click('#language-rail');
  await page.click(radio('en'));
  await page.key('Escape');
}

export async function memberLanguage(page, check) {
  check(await page.eval(`${saved('en')} && !document.querySelector('.vk-language-trigger') &&
      document.querySelector('#page-appearance #language-settings')?.innerText.includes('English')`),
    '#1161 member reads guest choice only through Settings');
  await page.click('#language-settings');
  await page.click(radio('auto'));
  await page.key('Escape');
  const ax = (await page.send('Accessibility.getFullAXTree')).nodes;
  check(ax.some(n => n.role?.value === 'button' && /Ngôn ngữ đọc.*(hiện là|currently).*?(Tiếng Việt|English)/.test(n.name?.value)),
    '#1162 automatic settings value includes the resolved language');
  await page.click('#language-settings');
  await page.click(radio('vi'));
  await page.click('#language-dialog button');
  check(await page.eval(`${saved('vi')} && document.activeElement.id === 'language-settings'`),
    '#1161 member uses same dialog and browser key');
}

export async function retainedLanguage(page, check, member) {
  check(await page.eval(`${saved('vi')} && ${selected('vi')} && !!document.querySelector('${member ? '#language-settings' : '#language-rail'}')`),
    '#1161 browser choice survives ' + (member ? 'account switch' : 'logout'));
}

export async function legacyLanguage(page, check) {
  await page.eval(`localStorage.setItem('${key}','en')`);
  await page.reload();
  await page.waitFor("document.querySelector('#password-login')", 'legacy sign-in after hydration');
  check(await page.eval(`document.documentElement.lang === 'vi' && !document.querySelector('#language-dialog, .vk-language-trigger') && ${saved('en')}`),
    '#1161 legacy SSR and hydration stay in Vietnamese without rewriting the key');
  await page.eval(`localStorage.removeItem('${key}')`);
}

// The closed picker is mounted even on member routes. Activate its native radio
// without moving focus or adding a product control to the editor.
async function switchInPlace(page, mode) {
  await page.eval(`document.querySelector('${radio(mode)}').click()`);
  await page.waitFor(`${selected(mode)} && document.querySelector('#language-dialog').lang === '${mode}'`,
    'language updates without opening the dialog');
  await page.eval('new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
}

export async function composingLanguage(page, check, selector, original) {
  await page.eval(`window.draftField = document.querySelector('${selector}');
    draftField.focus();
    draftField.setSelectionRange(1, 4);
    window.originalDraft = draftField.value`);
  await page.send('Input.imeSetComposition', {text: 'ướ', selectionStart: 0, selectionEnd: 2});
  await page.eval(`window.draftSnapshot = () => JSON.stringify([draftField.value, draftField.selectionStart,
    draftField.selectionEnd, draftField.scrollTop, scrollY, location.href, history.length]);
    window.composingDraft = draftSnapshot();
    window.ended = false;
    draftField.addEventListener('compositionend', () => { window.ended = true }, {once: true})`);
  for (const lang of [original === 'vi' ? 'en' : 'vi', original]) {
    await switchInPlace(page, lang);
    check(await page.eval(`document.activeElement === draftField && draftField === document.querySelector('${selector}') &&
      !window.ended && draftField.value.includes('ướ') && composingDraft === draftSnapshot()`),
      `#1162 ${selector} keeps IME, selection, node, focus and position in ${lang}`);
  }
  await page.send('Input.insertText', {text: await page.eval('originalDraft.slice(1, 4)')});
  check(await page.eval('draftField.value === originalDraft'), '#1162 the original draft can still be committed');
}

async function readerLanguage(page, base, check) {
  const work = '33333333-3333-4333-8333-333333333333';
  const url = base + '/w/' + work + '/mau-mua-tren-pho-cu';
  const path = '/api/v1/works/' + work + '/reader';
  const publication = await (await fetch(base + path, {headers: {Accept: 'application/json'}})).json();
  const poem = 'Mưa rơi\nTrên phố cũ\n\nGió về\nQua ngõ nhỏ';
  publication.document = {format: 'default', source: poem};
  // JSON fixtures are scoped to this guest document. The signed-in case uses the real API.
  const {identifier} = await page.send('Page.addScriptToEvaluateOnNewDocument', {source: `
    const observeCodec = new MutationObserver(() => {
      if (!document.head) return;
      let meta = document.querySelector('meta[name=vink-api-codec]') || document.createElement('meta');
      meta.name = 'vink-api-codec';
      meta.content = 'json';
      document.head.prepend(meta);
      observeCodec.disconnect();
    });
    observeCodec.observe(document, {childList:true, subtree:true});
  `});
  let pending;
  let answer;
  const requests = [];
  const respond = (requestId, status, body) => page.send('Fetch.fulfillRequest', {
    requestId, responseCode: status, body: Buffer.from(JSON.stringify(body)).toString('base64'),
    responseHeaders: [{name: 'Content-Type', value: 'application/json'}, {name: 'Cache-Control', value: 'no-store'}],
  });
  const listener = event => {
    if (event.sessionId !== page.sessionId) return;
    if (event.method === 'Network.requestWillBeSent') {
      const {request} = event.params;
      const target = new URL(request.url).pathname;
      if (target === path || target.endsWith('/views') || /\/submit$/.test(target)) requests.push(target);
    }
    if (event.method !== 'Fetch.requestPaused') return;
    if (answer) return respond(event.params.requestId, ...answer);
    pending = event.params.requestId;
  };
  page.cdp.listeners.push(listener);
  try {
    await page.send('Fetch.enable', {patterns: [{urlPattern: base + path, requestStage: 'Request'}]});
    await page.goto(url);
    await page.waitFor("document.querySelector('.vk-pending-read[lang=en]')?.textContent.includes('Still loading…')", 'slow English Reader');
    answer = [200, publication];
    await respond(pending, 503, {});
    await page.waitFor("document.querySelector('#retry-public')?.innerText.includes('Retry')", 'English retry');
    check(await page.eval("document.querySelector('[data-testid=public-unavailable]').innerText.includes('Couldn’t load this work.') && !document.querySelector('#reader-paper')"),
      '#1162 temporary failure before first read');
    await page.click('#retry-public');
    await page.waitFor("document.querySelector('#reader-paper .vk-document') && document.querySelector('link[rel=canonical]')", 'recovered poem');
    await page.eval('window.paper = document.querySelector("#reader-paper")');
    const before = requests.length;
    for (const lang of ['vi', 'en']) {
      await switchInPlace(page, lang);
      check(await page.eval(`paper === document.querySelector('#reader-paper') && paper.lang === 'vi' &&
        document.documentElement.lang === 'vi' && document.querySelector('#reader-return').lang === '${lang}' &&
        document.querySelector('#reader-return').textContent.includes('${lang === 'vi' ? 'Khám phá' : 'Explore'}') &&
        [...paper.querySelectorAll('.vk-document p')].map(p => p.textContent).join('\\n\\n') === ${JSON.stringify(poem)} &&
        location.href === ${JSON.stringify(url)} && document.querySelector('link[rel=canonical]').href === location.href`),
        '#1162 preserves poem, URL and canonical in ' + lang);
    }
    check(requests.length === before, '#1162 no extra reader, view or submission request');
    // Expire the current snapshot and verify both notices with keyboard focus.
    answer = [503, {}];
    await page.eval(`(() => {
      const real = performance.now.bind(performance);
      performance.now = () => real() + 121000;
      window.dispatchEvent(new Event('focus'));
    })()`);
    for (const [notice, vi, en] of [['reader-refresh-failed', 'Thử lại', 'Retry'], ['reader-update', 'Xem bản mới', 'Open update']]) {
      const button = `[data-testid=${notice}] button`;
      await page.waitFor(`document.querySelector('${button}')`, notice);
      await page.eval(`window.recovery = document.querySelector('${button}'); recovery.focus()`);
      for (const [mode, label] of [['vi', vi], ['en', en]]) {
        await switchInPlace(page, mode);
        check(await page.eval(`recovery === document.activeElement && recovery === document.querySelector('${button}') &&
          recovery.textContent.includes('${label}') && paper === document.querySelector('#reader-paper')`),
          '#1162 keeps focus on ' + notice + ' in ' + mode);
      }
      if (notice === 'reader-refresh-failed') {
        answer = [200, {...publication, revision_id: '55555555-5555-4555-8555-555555555555'}];
        await page.click(button);
      }
    }
    for (const [status, heading] of [['missing', 'Work not found'], ['hidden', 'This work is hidden'],
      ['author_deleted', 'This work has been deleted'], ['review_withdrawn', 'This version was removed after review.']]) {
      answer = status === 'missing' ? [404, {}] : [200, {status, work_id: work,
        ...(status === 'review_withdrawn' ? {author_name: 'Nhật Ánh'} : {})}];
      await page.reload();
      await page.waitFor(`document.querySelector('#noi-dung h1')?.textContent.includes('${heading}')`, status);
      check(await page.eval(`!document.querySelector('#retry-public,[data-testid=public-unavailable],#root-composer,.vk-document') &&
        !!document.querySelector('#reader-return,[data-panel="error:not-found"] a')`), '#1162 read-only recovery for ' + status);
      if (status === 'review_withdrawn') check(await page.eval(`document.querySelector('#reader-header[lang=en] [lang=vi]')?.textContent === 'Nhật Ánh'`),
        '#1162 byline retains Vietnamese');
    }
  } finally {
    page.cdp.listeners = page.cdp.listeners.filter(item => item !== listener);
    await page.send('Fetch.disable');
    await page.send('Page.removeScriptToEvaluateOnNewDocument', {identifier});
  }
}
