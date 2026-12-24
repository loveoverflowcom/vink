import { inspectSnippet } from './public-head.mjs';
// #1238: /privacy, /terms and every link to them. The text is an unapproved draft, so the App
// shows them only with VINK_LEGAL_DRAFT=enabled.
const PAGES = [
  { path: '/privacy', title: 'Chính sách quyền riêng tư', blanks: 9, next: '/terms' },
  { path: '/terms', title: 'Điều khoản sử dụng', blanks: 7, next: '/privacy' },
];
const LINKS = `a[href="/privacy"], a[href="/terms"]`;
const HYDRATED = `document.documentElement.dataset.hydrated === 'true'`;
const DESCRIBE = 'Nơi người Việt viết, đọc và góp ý cho thơ, tản văn và truyện ngắn.';

const fits = page => page.eval(`document.documentElement.scrollWidth <= document.documentElement.clientWidth`);
const html = async (base, path) => {
  const response = await fetch(base + path, { headers: { Accept: 'text/html' }, redirect: 'manual' });
  return { status: response.status, headers: response.headers, text: await response.text() };
};
const readable = (page, args, textContrast, surface, targets) => ['light', 'dark'].reduce(async (before, theme) => {
  await before;
  await page.eval(`document.documentElement.dataset.theme = '${theme}'`);
  await textContrast(page, theme, surface, targets);
  await page.capture(`${surface}-${theme}`);
}, Promise.resolve());

/** The shared App has no flag: nothing names the drafts, and Khám phá still says what Vink is. */
export async function legalClosed(page, { args, check }) {
  for (const { path } of PAGES) {
    const answer = await html(args.base, path);
    check(answer.status === 404 && !answer.text.includes('vk-legal__pending'), `#1238 ${path} is 404 while its text is unapproved`);
  }
  await page.goto(`${args.base}/`);
  await page.waitFor(HYDRATED, 'Explore without the drafts');
  check(await page.eval(`document.querySelector('#about-vink').innerText.includes(${JSON.stringify(DESCRIBE)}) &&
    !document.querySelector(${JSON.stringify(LINKS)})`), '#1238 Khám phá describes Vink and links no unapproved page');
  await page.goto(`${args.base}/settings`);
  await page.waitFor(`${HYDRATED} && document.querySelector('#page-appearance')`, 'settings without the drafts');
  check(await page.eval(`!document.querySelector('#settings-about')`), '#1238 Cài đặt has no empty Về Vink group');
}

async function documents(page, { args, check, textContrast }) {
  for (const { path, title, blanks, next } of PAGES) {
    const answer = await html(args.base, path);
    const canonical = answer.text.match(/<link[^>]+rel="canonical"[^>]*>/g) ?? [];
    check(answer.status === 200 && !answer.headers.get('set-cookie') && answer.text.includes(`<h1 id="legal-title" tabindex="-1">${title}</h1>`),
      `#1238 ${path} answers a reader without cookies from the server`);
    check(canonical.length === 1 && canonical[0].includes(path) && /name="robots"[^>]+noindex/.test(answer.text),
      `#1238 ${path} has one canonical and the draft stays out of search`);

    await page.viewport(1280, 900);
    await page.goto(args.base + path);
    await page.waitFor(HYDRATED, `hydrated ${path}`);
    const wide = await page.eval(`(() => {
      const box = s => document.querySelector(s).getBoundingClientRect();
      const main = box('.vk-main'), article = box('#legal');
      const items = [...document.querySelectorAll('.vk-legal__summary li')].map(li => li.getBoundingClientRect());
      return { path: location.pathname, width: article.width, centred: Math.abs(article.x + article.width / 2 - main.x - main.width / 2),
        rows: new Set(items.map(r => Math.round(r.y))).size, items: items.length,
        h1: getComputedStyle(document.querySelector('h1')).fontSize, h1s: document.querySelectorAll('h1').length,
        text: Math.max(...[...document.querySelectorAll('.vk-legal__text')].map(p => p.getBoundingClientRect().width)),
        blanks: document.querySelectorAll('.vk-legal__pending').length,
        current: document.querySelectorAll('.vk-ui-nav-item[aria-current]').length };
    })()`);
    check(wide.path === path && wide.width === 768 && wide.centred <= 1 && wide.rows === 2 && wide.items === 4 && wide.h1 === '40px' &&
      wide.h1s === 1 && wide.text <= 640 && wide.blanks === blanks && wide.current === 0, `#1238 ${path} wide layout ${JSON.stringify(wide)}`);
    await readable(page, args, textContrast, `legal${path.replace('/', '-')}`,
      ['#legal-title', '.vk-legal__header p', '.vk-legal__text', '.vk-legal__pending', '.vk-legal__summary li', '.vk-legal__next a']);
    await page.eval(`delete document.documentElement.dataset.theme`);

    await page.viewport(390, 844);
    const narrow = await page.eval(`({ h1: getComputedStyle(document.querySelector('h1')).fontSize,
      rows: new Set([...document.querySelectorAll('.vk-legal__summary li')].map(li => Math.round(li.getBoundingClientRect().y))).size,
      targets: [...document.querySelectorAll('#legal a')].every(a => a.getBoundingClientRect().height >= 44) })`);
    check(narrow.h1 === '32px' && narrow.rows === 4 && narrow.targets, `#1238 ${path} narrow layout ${JSON.stringify(narrow)}`);
    await page.capture(`legal${path.replace('/', '-')}-390`);
    await page.viewport(320, 800);
    check(await fits(page), `#1238 ${path} does not scroll sideways at 320px`);
    await page.eval(`document.documentElement.style.fontSize = '200%'`);
    check(await fits(page), `#1238 ${path} does not scroll sideways at 320px with 200% text`);
    await page.eval(`document.documentElement.style.fontSize = ''`);

    await page.viewport(1280, 900);
    await page.click(`.vk-legal__next a[href="${next}"]`);
    await page.waitFor(`location.pathname === '${next}' && document.querySelector('#legal-title')?.textContent !== ${JSON.stringify(title)}`, `${path} to ${next}`);
  }
  await page.goto(`${args.base}/privacy#google`);
  await page.waitFor(HYDRATED, 'privacy at the Google section');
  check(await page.eval(`(() => { const r = document.querySelector('#google').getBoundingClientRect(); return r.top >= 0 && r.top < innerHeight / 2; })()`),
    '#1238 /privacy#google opens at the Google section');
}

async function about(page, { args, check, textContrast }) {
  const answer = await html(args.base, '/');
  const block = answer.text.slice(answer.text.indexOf('id="about-vink"'));
  check(answer.status === 200 && block.includes(DESCRIBE) && PAGES.every(({ path }) => block.includes(`href="${path}"`)),
    '#1238 the server HTML of Khám phá describes Vink and links both pages');
  await page.viewport(1280, 900);
  await page.goto(`${args.base}/`);
  await page.waitFor(HYDRATED, 'Explore with the drafts');
  for (const [stage, doc] of [['SSR', `new DOMParser().parseFromString(${JSON.stringify(answer.text)}, 'text/html')`], ['hydrated', 'document']]) {
    const snippet = await page.eval(`(${inspectSnippet})(${doc}, [])`);
    check(snippet.leaks.length === 0, `#1238 ${stage} Về Vink and its links stay out of the search snippet ${JSON.stringify(snippet)}`);
  }
  const links = () => page.eval(`[...document.querySelectorAll('.vk-about__links a')].map(a => { const r = a.getBoundingClientRect(); return { y: Math.round(r.y), bottom: r.bottom, height: r.height }; })`);
  const wide = await links();
  check(wide.length === 2 && wide[0].y === wide[1].y && wide.every(r => r.height === 48), `#1238 Về Vink shows two pills side by side ${JSON.stringify(wide)}`);
  await page.eval(`document.querySelector('#about-vink').scrollIntoView({ block: 'center' })`);
  await readable(page, args, textContrast, 'about-vink', ['.vk-about h2', '.vk-about p', '.vk-about__links a']);
  await page.eval(`delete document.documentElement.dataset.theme`);
  await page.viewport(390, 844);
  const narrow = await links();
  check(narrow[1].y > narrow[0].y && Math.abs(narrow[1].y - narrow[0].bottom - 2) <= 1 && narrow.every(r => r.height >= 60),
    `#1238 Về Vink stacks two rows on a phone ${JSON.stringify(narrow)}`);
  await page.eval(`document.querySelector('#about-vink').scrollIntoView({ block: 'center' })`);
  await page.capture('about-vink-390');
  await page.viewport(320, 800);
  await page.eval(`document.documentElement.style.fontSize = '200%'`);
  check(await fits(page), '#1238 Về Vink does not scroll sideways at 320px with 200% text');
  await page.eval(`document.documentElement.style.fontSize = ''`);
  await page.click('.vk-about__links a[href="/terms"]');
  await page.waitFor(`location.pathname === '/terms' && document.querySelector('#legal-title')`, 'Khám phá to the terms');
}

/** A guest of an App that shows the drafts: pages, Khám phá and the links under the form of /me. */
export async function legalGuest(page, { args, check, textContrast }) {
  await documents(page, { args, check, textContrast });
  await about(page, { args, check, textContrast });
  await page.viewport(390, 844);
  await page.goto(`${args.base}/me`);
  await page.waitFor(`${HYDRATED} && document.querySelector('#auth-legal')`, 'legal links of the guest account');
  const nav = await page.eval(`(() => {
    const nav = document.querySelector('#auth-legal'), bar = document.querySelector('.vk-ui-bottom-nav').getBoundingClientRect();
    return { links: [...nav.querySelectorAll('a')].map(a => a.getAttribute('href') + '=' + a.textContent).join(), font: getComputedStyle(nav).fontSize,
      targets: [...nav.querySelectorAll('a')].every(a => a.getBoundingClientRect().height >= 48),
      clear: nav.getBoundingClientRect().bottom <= Math.max(bar.top, document.documentElement.scrollHeight - bar.height) };
  })()`);
  check(nav.links === '/terms=Điều khoản,/privacy=Quyền riêng tư' && nav.font === '12px' && nav.targets && nav.clear, `#1238 /me links both pages under the form ${JSON.stringify(nav)}`);
  await readable(page, args, textContrast, 'auth-legal', ['#auth-legal a']);
  await page.eval(`delete document.documentElement.dataset.theme`);
  await page.click('#auth-legal a[href="/privacy"]');
  await page.waitFor(`location.pathname === '/privacy' && document.querySelector('#legal-title')`, 'account to the policy');
  check(page.errors.length === 0, `#1238 no guest console errors ${page.errors.join(' | ')}`);
}

/** A member finds the same two pages in Cài đặt; the privacy setting keeps its own address.
 * The fixture principal has no sign-out row to compare with. */
export async function legalMember(page, { args, check }) {
  await page.viewport(1280, 900);
  await page.goto(`${args.base}/settings`);
  await page.waitFor(`${HYDRATED} && document.querySelector('#settings-about')`, 'Về Vink in settings');
  const group = await page.eval(`(() => {
    const group = document.querySelector('#settings-about'), after = (a, b) => Boolean(a && b && a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);
    return { title: group.querySelector('h2').innerText, links: [...group.querySelectorAll('a')].map(a => a.getAttribute('href')).join(),
      afterAppearance: after(document.querySelector('#page-appearance'), group),
      setting: Boolean(document.querySelector('a[href="/settings/privacy"]')) };
  })()`);
  check(group.title === 'Về Vink' && group.links === '/terms,/privacy' && group.afterAppearance && group.setting, `#1238 Cài đặt groups both pages after the preferences ${JSON.stringify(group)}`);
  await page.eval(`document.querySelector('#settings-about').scrollIntoView({ block: 'center' })`);
  await page.capture('settings-about');
  await page.viewport(390, 844);
  await page.eval(`document.querySelector('#settings-about').scrollIntoView({ block: 'center' })`);
  await page.capture('settings-about-390');
  await page.click('#settings-about a[href="/privacy"]');
  await page.waitFor(`location.pathname === '/privacy' && document.querySelector('#legal-title')`, 'settings to the policy');
  check(page.errors.length === 0, `#1238 no member console errors ${page.errors.join(' | ')}`);
}

/** The CSR bundle: hidden by default, and the same pages from the `legal` WASM group when its meta is present. */
export async function legalStandalone(parent, { args, check, openPage }) {
  const { browserContextId } = await parent.cdp.send('Target.createBrowserContext');
  try {
    const page = await openPage(browserContextId);
    await page.viewport(1280, 900);
    await page.goto(`${args.base}/privacy`);
    await page.waitFor(`document.querySelector('#noi-dung')?.innerText.trim() && document.querySelector('h1')`, 'CSR privacy without the draft');
    check(await page.eval(`!document.querySelector('#legal')`), '#1238 CSR shows no unapproved policy by default');
    await page.send('Page.addScriptToEvaluateOnNewDocument', { source: `
      new MutationObserver((_, observer) => {
        if (!document.head) return;
        observer.disconnect();
        document.head.append(Object.assign(document.createElement('meta'), { name: 'vink-legal-draft', content: 'enabled' }));
      }).observe(document, { childList: true, subtree: true });` });
    await page.goto(`${args.base}/privacy`);
    await page.waitFor(`document.querySelector('#legal-title')`, 'CSR privacy draft');
    check(await page.eval(`document.querySelectorAll('.vk-legal__pending').length === ${PAGES[0].blanks} && document.title === ${JSON.stringify(PAGES[0].title + ' — Vink')} &&
      document.querySelectorAll('meta[name=robots][content*=noindex]').length === 1`), '#1238 CSR renders the draft and keeps it out of search');
    await page.click('.vk-legal__next a[href="/terms"]');
    await page.waitFor(`location.pathname === '/terms' && document.querySelectorAll('.vk-legal__pending').length === ${PAGES[1].blanks}`, 'CSR policy to the terms');
    await page.click('.vk-legal__home');
    await page.waitFor(`location.pathname === '/' && document.querySelectorAll('#about-vink a').length === 2`, 'CSR terms to Khám phá');
    await page.goto(`${args.base}/me`);
    await page.waitFor(`document.querySelector('#password-login') && document.querySelector('#auth-legal')`, 'CSR sign-in with its legal links');
    for (const [width, height] of [[1280, 900], [390, 844], [320, 640]]) {
      await page.viewport(width, height);
      const at = await page.eval(`(() => {
        const box = s => document.querySelector(s).getBoundingClientRect(), form = box('.vk-auth-entry'), nav = box('#auth-legal');
        return { gap: nav.top - form.bottom, axis: Math.abs(form.x + form.width / 2 - nav.x - nav.width / 2),
          fits: document.documentElement.scrollWidth <= document.documentElement.clientWidth };
      })()`);
      check(at.gap >= 16 && at.axis <= 1 && at.fits, `#1238 the legal links sit under the sign-in form on its axis at ${width}px ${JSON.stringify(at)}`);
      await page.capture(`auth-legal-form-${width}`);
    }
    check(page.errors.length === 0, `#1238 no CSR console errors ${page.errors.join(' | ')}`);
  } finally {
    await parent.cdp.send('Target.disposeBrowserContext', { browserContextId });
    await parent.send('Page.bringToFront');
  }
}
