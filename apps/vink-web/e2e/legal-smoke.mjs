import { inspectSnippet } from './public-head.mjs';
// #1238: drafts are public by default but never presented as terms in force.
const STATUS = 'Bản nháp · Chưa có hiệu lực';
const PAGES = [
  { path: '/privacy', title: 'Chính sách quyền riêng tư', copy: 'tối đa 30 ngày kể từ khi tạo', next: '/terms' },
  { path: '/terms', title: 'Điều khoản sử dụng', copy: 'được gắn nhãn Bot', next: '/privacy' },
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

/** An explicitly disabled App: nothing names the drafts, and Khám phá still says what Vink is. */
export async function legalClosed(page, { args, check }) {
  for (const { path } of PAGES) {
    const answer = await html(args.base, path);
    check(answer.status === 404 && !answer.text.includes(STATUS), `#1238 ${path} is 404 when drafts are disabled`);
  }
  await page.goto(`${args.base}/`);
  await page.waitFor(HYDRATED, 'Explore without the drafts');
  check(await page.eval(`document.querySelector('#about-vink').innerText.includes(${JSON.stringify(DESCRIBE)}) &&
    document.querySelector('#about-vink .vk-brand__lockup') &&
    !document.querySelector('.vk-about__links') && !document.querySelector(${JSON.stringify(LINKS)})`), '#1238 Khám phá describes Vink and links no unapproved page');
  await page.goto(`${args.base}/settings`);
  await page.waitFor(`${HYDRATED} && document.querySelector('#page-appearance')`, 'settings without the drafts');
  check(await page.eval(`!document.querySelector('#settings-about')`), '#1238 Cài đặt has no empty Về Vink group');
}

async function documents(page, { args, check, textContrast }) {
  for (const { path, title, copy, next } of PAGES) {
    const answer = await html(args.base, path);
    const canonical = answer.text.match(/<link[^>]+rel="canonical"[^>]*>/g) ?? [];
    check(answer.status === 200 && !answer.headers.get('set-cookie') && answer.text.includes(`<h1 id="legal-title" tabindex="-1">${title}</h1>`),
      `#1238 ${path} answers a reader without cookies from the server`);
    check(answer.text.includes(STATUS) && answer.text.includes(copy) && answer.text.includes('vink.forum@gmail.com') && !answer.text.includes('Có hiệu lực từ') &&
      (path !== '/terms' || answer.text.includes('đủ 16 tuổi, kể cả khi đăng ký bằng Google')),
      `#1238 ${path} identifies the draft before hydration and shows the applicable age`);
    check(canonical.length === 1 && canonical[0].includes(path) && /name="robots"[^>]+noindex/.test(answer.text),
      `#1238 ${path} has one canonical and the draft stays out of search`);

    await page.viewport(1280, 900);
    await page.goto(args.base + path);
    await page.waitFor(HYDRATED, `hydrated ${path}`);
    const wide = await page.eval(`(() => {
      const box = s => document.querySelector(s).getBoundingClientRect();
      const main = box('.vk-main'), article = box('#legal');
      const items = [...document.querySelectorAll('.vk-legal__summary li')].map(li => li.getBoundingClientRect());
      const paragraphs = [...document.querySelectorAll('.vk-legal__text')];
      return { path: location.pathname, width: article.width, centred: Math.abs(article.x + article.width / 2 - main.x - main.width / 2),
        rows: new Set(items.map(r => Math.round(r.y))).size, items: items.length,
        h1: getComputedStyle(document.querySelector('h1')).fontSize, h1s: document.querySelectorAll('h1').length,
        text: Math.max(...paragraphs.map(p => p.getBoundingClientRect().width)),
        aligned: paragraphs.every(p => Math.abs(p.getBoundingClientRect().left -
          p.closest('section').querySelector('h2 span:last-child').getBoundingClientRect().left) <= 1),
        hasCopy: document.querySelector('#legal').textContent.includes(${JSON.stringify(copy)}),
        current: document.querySelectorAll('.vk-ui-nav-item[aria-current]').length };
    })()`);
    check(wide.path === path && wide.width === 768 && wide.centred <= 1 && wide.rows === 2 && wide.items === 4 && wide.h1 === '40px' &&
      wide.h1s === 1 && wide.text <= 640 && wide.aligned && wide.hasCopy && wide.current === 0, `#1238 ${path} wide layout ${JSON.stringify(wide)}`);
    await readable(page, args, textContrast, `legal${path.replace('/', '-')}`,
      ['#legal-title', '.vk-legal__header p', '.vk-legal__text', '.vk-legal__summary li', '.vk-legal__next a',
        '.vk-legal__section h2 .vk-ui-icon', '.vk-legal__summary .vk-ui-icon']);
    await page.eval(`delete document.documentElement.dataset.theme`);

    await page.viewport(834, 900);
    await page.eval(`document.documentElement.style.fontSize = '200%'`);
    const reflow = await page.eval(`(() => {
      const items = document.querySelectorAll('.vk-legal__summary li');
      const row = document.querySelector('.vk-legal__facts > div');
      return items[1].getBoundingClientRect().top >= items[0].getBoundingClientRect().bottom &&
        (!row || row.querySelector('dd').getBoundingClientRect().top >= row.querySelector('dt').getBoundingClientRect().bottom);
    })()`);
    check(reflow && await fits(page), `#1238 ${path} stacks by available width on a tablet with enlarged text`);
    await page.eval(`document.documentElement.style.fontSize = ''`);
    await page.viewport(390, 844);
    const narrow = await page.eval(`({ h1: getComputedStyle(document.querySelector('h1')).fontSize,
      fullWidth: [...document.querySelectorAll('.vk-legal__text')].every(p =>
        Math.abs(p.getBoundingClientRect().width - document.querySelector('#legal').getBoundingClientRect().width) <= 1),
      rows: new Set([...document.querySelectorAll('.vk-legal__summary li')].map(li => Math.round(li.getBoundingClientRect().y))).size,
      targets: [...document.querySelectorAll('#legal a')].every(a => a.getBoundingClientRect().height >= 44) })`);
    check(narrow.h1 === '32px' && narrow.rows === 4 && narrow.fullWidth && narrow.targets, `#1238 ${path} narrow layout ${JSON.stringify(narrow)}`);
    await page.capture(`legal${path.replace('/', '-')}-390`);
    await page.viewport(320, 800);
    check(await fits(page), `#1238 ${path} does not scroll sideways at 320px`);
    await page.eval(`document.documentElement.style.fontSize = '200%'`);
    check(await fits(page), `#1238 ${path} does not scroll sideways at 320px with 200% text`);
    await page.capture(`legal${path.replace('/', '-')}-320-large`, { textScale: 200, textScaleLane: 'dom-override-geometry-only' });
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

// The rail changes the column independently of the viewport. Measure both groups in that column.
async function footerLayout(page, check, prefix = '') {
  for (const width of [320, 390, 768, 1440]) {
    await page.viewport(width, 844);
    for (const scale of [100, 150, 200]) for (const theme of ['light', 'dark']) {
      const result = await page.eval(`(async () => {
        const root = document.documentElement;
        root.style.fontSize = '${scale}%';
        root.dataset.theme = '${theme}';
        await document.fonts.ready;
        const footer = document.querySelector('#about-vink[data-nosnippet]');
        const rect = selector => footer.querySelector(selector).getBoundingClientRect();
        const box = footer.getBoundingClientRect(), intro = rect('.vk-about__intro'), group = rect('.vk-about__links');
        const links = [...footer.querySelectorAll('a')], [terms, privacy] = links.map(a => a.getBoundingClientRect());
        const style = getComputedStyle(footer), stacked = group.top >= intro.bottom;
        const rem = parseFloat(getComputedStyle(root).fontSize);
        const near = (a, b) => Math.abs(a - b) <= 1;
        const transparent = el => getComputedStyle(el).backgroundColor === 'rgba(0, 0, 0, 0)';
        return {
          flat: transparent(footer) && style.borderTopWidth === '1px' && style.borderRadius === '0px' &&
            style.marginTop === '0px' && style.boxShadow === 'none' && links.every(a => transparent(a) && !a.children.length),
          title: footer.querySelector('h2').textContent === 'Về Vink' && rect('h2').width <= 1 &&
            footer.getAttribute('aria-labelledby') === footer.querySelector('h2').id,
          text: near(rect('.vk-brand__lockup').width, 1.75 * rem) && style.fontWeight === '400' &&
            parseFloat(style.fontSize) === 0.875 * rem && links.every(a => getComputedStyle(a).fontWeight === '500'),
          fit: root.scrollWidth <= root.clientWidth && links.every(a => a.scrollWidth <= a.clientWidth + 1 &&
            a.getBoundingClientRect().height >= 48 && a.getBoundingClientRect().right <= box.right + 1),
          groups: stacked ? near(group.left, box.left) : intro.right <= group.left && near(group.right, box.right),
          layout: stacked === (box.width < 44 * rem),
          padding: near(parseFloat(style.paddingTop), (box.width < 44 * rem ? 1.25 : 1.5) * rem) &&
            near(parseFloat(style.paddingBottom), (box.width < 44 * rem ? 0.5 : 1) * rem),
          links: privacy.top >= terms.bottom ? near(privacy.left, terms.left) : near(privacy.left - terms.right, 1.25 * rem),
          targets: links.map(a => a.getAttribute('href') + '=' + a.textContent).join() ===
            '/terms=Điều khoản sử dụng,/privacy=Chính sách quyền riêng tư',
        };
      })()`);
      check(Object.values(result).every(Boolean), `#1406 footer ${width}px ${scale}% ${theme} ${JSON.stringify(result)}`);
      if (width === 390 && scale === 100 && theme === 'light') {
        await page.eval(`document.querySelector('#about-vink').scrollIntoView({ block: 'center' })`);
        await page.capture(prefix + 'about-vink-390');
      }
    }
  }
  await page.eval(`document.documentElement.style.fontSize = ''; delete document.documentElement.dataset.theme`);
}

async function about(page, { args, check, textContrast }) {
  const answer = await html(args.base, '/');
  const block = answer.text.match(/<section id="about-vink"[^>]*data-nosnippet[^>]*>[\s\S]*?<\/section>/)?.[0] ?? '';
  check(answer.status === 200 && block.includes(DESCRIBE) && block.includes('Về Vink</h2>') && PAGES.every(({ path }) => block.includes(`href="${path}"`)),
    '#1238 the server HTML of Khám phá describes Vink and links both pages');
  await page.viewport(1280, 900);
  await page.goto(`${args.base}/`);
  await page.waitFor(HYDRATED, 'Explore with the drafts');
  for (const [stage, doc] of [['SSR', `new DOMParser().parseFromString(${JSON.stringify(answer.text)}, 'text/html')`], ['hydrated', 'document']]) {
    const snippet = await page.eval(`(${inspectSnippet})(${doc}, [])`);
    check(snippet.leaks.length === 0, `#1238 ${stage} Về Vink and its links stay out of the search snippet ${JSON.stringify(snippet)}`);
  }
  await page.eval(`document.querySelector('#about-vink').scrollIntoView({ block: 'center' })`);
  await readable(page, args, textContrast, 'about-vink', ['.vk-about p', '.vk-about__links a']);
  await page.eval(`delete document.documentElement.dataset.theme`);
  const { nodes } = await page.send('Accessibility.getFullAXTree');
  check(nodes.some(node => node.role?.value === 'heading' && node.name?.value === 'Về Vink' &&
    node.properties.some(prop => prop.name === 'level' && prop.value.value === 2)), '#1406 the invisible title remains an H2');
  await footerLayout(page, check);
  await page.eval(`document.querySelector('#about-vink a').focus()`);
  await page.key('Tab');
  check(await page.eval(`(() => {
    const link = document.activeElement, style = getComputedStyle(link);
    return link.matches('#about-vink a[href="/privacy"]:focus-visible') && style.outlineStyle === 'solid' &&
      parseFloat(style.outlineWidth) >= 2;
  })()`), '#1406 Tab reaches the privacy link with a visible focus ring');
  await page.click('.vk-about__links a[href="/terms"]');
  await page.waitFor(`location.pathname === '/terms' && document.querySelector('#legal-title')`, 'Khám phá to the terms');
}

async function poetryPath(base) {
  const catalog = await (await fetch(base + '/api/v1/tags')).json();
  return '/tags/' + catalog.tags.find(tag => tag.slug === 'thơ').tag_id + '/tho';
}

/** A guest of an App that shows the drafts: pages, Khám phá and the links under the form of /me. */
export async function legalGuest(page, { args, check, textContrast }) {
  await documents(page, { args, check, textContrast });
  await about(page, { args, check, textContrast });
  const tagPath = await poetryPath(args.base);
  const tag = await html(args.base, tagPath);
  check(tag.status === 200 && tag.text.includes('id="about-vink"') && tag.text.includes('href="/terms"') &&
    tag.text.includes('href="/privacy"'), '#1238 tag detail carries both entry points in server HTML');
  await page.goto(args.base + tagPath);
  await page.waitFor(`${HYDRATED} && document.querySelectorAll('#about-vink[data-nosnippet] a').length === 2`, 'tag links after hydration');
  await footerLayout(page, check, 'tag-');
  await page.click('#about-vink a[href="/terms"]');
  await page.waitFor(`location.pathname === '/terms' && document.querySelector('#legal-title')`, 'tag to the terms');
  await page.viewport(390, 844);
  await page.goto(`${args.base}/me`);
  await page.waitFor(`${HYDRATED} && document.querySelector('#auth-legal')`, 'legal links of the guest account');
  const nav = await page.eval(`(() => {
    const nav = document.querySelector('#auth-legal'), bar = document.querySelector('.vk-ui-bottom-nav').getBoundingClientRect();
    return { links: [...nav.querySelectorAll('a')].map(a => a.getAttribute('href') + '=' + a.textContent).join(), font: getComputedStyle(nav).fontSize,
      underlined: [...nav.querySelectorAll('a')].every(a => getComputedStyle(a).textDecorationLine === 'underline'),
      targets: [...nav.querySelectorAll('a')].every(a => a.getBoundingClientRect().height >= 48),
      clear: nav.getBoundingClientRect().bottom <= Math.max(bar.top, document.documentElement.scrollHeight - bar.height) };
  })()`);
  check(nav.links === '/terms=Điều khoản sử dụng,/privacy=Chính sách quyền riêng tư' && nav.font === '13px' && nav.underlined && nav.targets && nav.clear, `#1238 /me links both pages under the form ${JSON.stringify(nav)}`);
  await readable(page, args, textContrast, 'auth-legal', ['#auth-legal a']);
  await page.eval(`delete document.documentElement.dataset.theme`);
  await page.click('#auth-legal a[href="/privacy"]');
  await page.waitFor(`location.pathname === '/privacy' && document.querySelector('#legal-title')`, 'account to the policy');
  check(page.errors.length === 0, `#1238 no guest console errors ${page.errors.join(' | ')}`);
}

/** A member finds the same two pages in Cài đặt; the privacy setting keeps its own address.
 * The fixture principal has no sign-out row to compare with. */
export async function legalMember(page, { args, check }) {
  for (const path of ['/', await poetryPath(args.base)]) {
    await page.goto(args.base + path);
    await page.waitFor(`${HYDRATED} && document.querySelectorAll('#about-vink[data-nosnippet] a').length === 2`, 'member footer');
    await footerLayout(page, check, path === '/' ? 'member-' : 'member-tag-');
  }
  await page.viewport(1280, 900);
  await page.goto(`${args.base}/settings`);
  await page.waitFor(`${HYDRATED} && document.querySelector('#settings-about')`, 'Về Vink in settings');
  const group = await page.eval(`(() => {
    const group = document.querySelector('#settings-about'), after = (a, b) => Boolean(a && b && a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);
    const left = node => node.getBoundingClientRect().left, peer = document.querySelector('#profile-privacy-link');
    const links = [...group.querySelectorAll('a')];
    const aligned = links.every(a => Math.abs(left(a.querySelector('svg')) - left(peer.querySelector('svg'))) <= 1 &&
      Math.abs(left(a.querySelector('.vk-account-setting-label')) - left(peer.querySelector('.vk-account-setting-label'))) <= 1);
    return { title: group.querySelector('h2').textContent, aligned, links: links.map(a => a.getAttribute('href')).join(),
      afterAppearance: after(document.querySelector('#page-appearance'), group),
      setting: Boolean(document.querySelector('a[href="/settings/privacy"]')) };
  })()`);
  check(group.title === 'Về Vink' && group.links === '/terms,/privacy' && group.afterAppearance && group.setting && group.aligned, `#1238 Cài đặt groups both pages after the preferences ${JSON.stringify(group)}`);
  await page.eval(`document.querySelector('#settings-about').scrollIntoView({ block: 'center' })`);
  await page.capture('settings-about');
  await page.viewport(390, 844);
  await page.eval(`document.querySelector('#settings-about').scrollIntoView({ block: 'center' })`);
  await page.capture('settings-about-390');
  await page.viewport(320, 800);
  await page.eval(`document.documentElement.style.fontSize = '200%'`);
  check(await fits(page) && await page.eval(`[...document.querySelectorAll('#settings-about a')].every(a =>
    a.scrollWidth <= a.clientWidth + 1 && a.getBoundingClientRect().height >= 48)`), '#1238 both settings rows fit at 320px/200%');
  await page.eval(`document.documentElement.style.fontSize = ''`);
  await page.click('#settings-about a[href="/privacy"]');
  await page.waitFor(`location.pathname === '/privacy' && document.querySelector('#legal-title')`, 'settings to the policy');
  check(page.errors.length === 0, `#1238 no member console errors ${page.errors.join(' | ')}`);
}

/** Check the real default CSR shell first, then simulate a shell built with drafts disabled. */
export async function legalStandalone(parent, { args, check, openPage }) {
  const { browserContextId } = await parent.cdp.send('Target.createBrowserContext');
  try {
    const page = await openPage(browserContextId);
    await page.viewport(1280, 900);
    await page.goto(`${args.base}/privacy`);
    await page.waitFor(`document.querySelector('#legal-title')`, 'CSR privacy draft');
    check(await page.eval(`document.querySelector('meta[name="vink-legal-draft"]')?.content === 'enabled' &&
      document.querySelector('.vk-legal__header').textContent.includes(${JSON.stringify(STATUS)}) &&
      document.querySelector('#legal').textContent.includes(${JSON.stringify(PAGES[0].copy)}) && document.title === ${JSON.stringify(PAGES[0].title + ' — Vink')} &&
      document.querySelectorAll('meta[name=robots][content*=noindex]').length === 1`), '#1238 CSR renders the draft and keeps it out of search');
    await page.click('.vk-legal__next a[href="/terms"]');
    await page.waitFor(`location.pathname === '/terms' && document.querySelector('#legal-title')?.textContent === ${JSON.stringify(PAGES[1].title)} &&
      document.querySelector('#legal').textContent.includes(${JSON.stringify(PAGES[1].copy)})`, 'CSR policy to the terms');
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
      check(at.gap >= 20 && at.axis <= 1 && at.fits, `#1238 the legal links sit under the sign-in form on its axis at ${width}px ${JSON.stringify(at)}`);
      await page.capture(`auth-legal-form-${width}`);
    }
    await page.click('#use-registration');
    await page.waitFor(`document.querySelector('#registration-email')`, 'registration form');
    check(await page.eval(`document.querySelectorAll('#auth-legal a').length === 2 &&
      !document.querySelector('#page-account').textContent.includes('bạn đồng ý') &&
      !document.querySelector('#registration-email #auth-legal')`), '#1238 registration offers reading without implying acceptance');
    await page.eval(`document.documentElement.style.fontSize = '200%'`);
    check(await fits(page), '#1238 registration links fit at 320px with enlarged text');
    await page.eval(`document.documentElement.style.fontSize = ''`);
    await page.click('#auth-legal a[href="/terms"]');
    await page.waitFor(`location.pathname === '/terms' && document.querySelector('#legal-title')`, 'registration to terms');
    await page.send('Page.addScriptToEvaluateOnNewDocument', { source: `
      new MutationObserver((_, observer) => {
        const marker = document.querySelector('meta[name="vink-legal-draft"]');
        if (!marker) return;
        observer.disconnect();
        marker.remove();
      }).observe(document, { childList: true, subtree: true });` });
    await page.goto(`${args.base}/privacy`);
    await page.waitFor(`document.querySelector('#noi-dung')?.innerText.trim() && document.querySelector('h1')`, 'CSR disabled');
    check(await page.eval(`!document.querySelector('#legal, meta[name="vink-legal-draft"]')`), '#1238 disabled CSR shell hides the policy');
    await page.goto(`${args.base}/`);
    await page.waitFor(`document.querySelector('#about-vink .vk-brand__lockup')`, 'CSR introduction with drafts disabled');
    check(await page.eval(`!document.querySelector('.vk-about__links')`), '#1406 disabled CSR leaves no link container');
    await page.goto(`${args.base}/me`);
    await page.waitFor(`document.querySelector('#password-login')`, 'sign-in without legal links');
    check(await page.eval(`!document.querySelector('#auth-legal')`), '#1238 no legal navigation in the disabled shell');
    check(page.errors.length === 0, `#1238 no CSR console errors ${page.errors.join(' | ')}`);
  } finally {
    await parent.cdp.send('Target.disposeBrowserContext', { browserContextId });
    await parent.send('Page.bringToFront');
  }
}
