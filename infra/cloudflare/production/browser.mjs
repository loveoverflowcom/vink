import { readFileSync } from 'node:fs';

async function readOnlyApex(page, origin) {
  await page.send('Network.setBypassServiceWorker', { bypass: true });
  await page.send('Network.setBlockedURLs', { urls: ['ws://*', 'wss://*'] });
  page.cdp.listeners.push(message => {
    if (message.sessionId !== page.sessionId || message.method !== 'Fetch.requestPaused') return;
    const { requestId, request } = message.params;
    const allowed = ['GET', 'HEAD'].includes(request.method) && new URL(request.url).origin === origin;
    const action = allowed
      ? page.send('Fetch.continueRequest', { requestId })
      : page.send('Fetch.failRequest', { requestId, errorReason: 'BlockedByClient' });
    action.catch(error => page.errors.push(error.message));
  });
  await page.send('Fetch.enable', { patterns: [{ urlPattern: '*' }] });
}

// Let the App's sitemap owner supply the published title slug, including on loopback.
async function readerRoute(page, reader, origin, check) {
  const prefix = origin + '/w/' + reader + '/';
  const urls = await page.eval(`(async () => {
    const response = await fetch('/sitemap-works.xml', { cache: 'no-store', redirect: 'error' });
    if (!response.ok) return [];
    const xml = new DOMParser().parseFromString(await response.text(), 'application/xml');
    return [...xml.getElementsByTagNameNS('http://www.sitemaps.org/schemas/sitemap/0.9', 'loc')]
      .map(node => node.textContent).filter(url => url.startsWith(${JSON.stringify(prefix)}));
  })()`);
  check(urls.length === 1 && /^(?=.{1,80}$)[a-z0-9]+(?:-[a-z0-9]+)*$/.test(urls[0].slice(prefix.length)),
    'works sitemap identifies one canonical Reader URL');
  return urls[0].slice(origin.length);
}

// A read-only journey for the release controller and its isolated qualification host.
export async function productionEdge(page, { args, check }) {
  const reader = args.reader;
  const emptyCatalog = args['empty-catalog'] === 'true';
  check(/^[0-9a-f]{40}$/.test(args.revision) &&
    (emptyCatalog ? reader === undefined : /^[0-9a-f-]{36}$/.test(reader)), 'explicit guest smoke case and release provided');
  if (args.base === 'https://vink.forum') await readOnlyApex(page, args.base);
  if (args['cached-html']) {
    check(new URL(args.base).hostname === '127.0.0.1' && /^[0-9a-f]{40}$/.test(args['cached-revision']),
      'stale document replay is local only');
    const html = readFileSync(args['cached-html']);
    const old = '/_v/' + args['cached-revision'] + '/pkg/';
    check(html.includes(old + 'vink.js'), 'captured SSR document references previous release');
    await page.send('Fetch.enable', { patterns:[{urlPattern:args.base + '/', resourceType:'Document'}] });
    const held = message => {
      if (message.sessionId === page.sessionId && message.method === 'Fetch.requestPaused') {
        page.send('Fetch.fulfillRequest', { requestId:message.params.requestId, responseCode:200,
          responseHeaders:[{name:'Content-Type',value:'text/html; charset=utf-8'}], body:html.toString('base64'),
        }).catch(e => page.errors.push(e.message));
      }
    };
    page.cdp.listeners.push(held);
    await page.goto(args.base + '/');
    await page.waitFor("document.documentElement.dataset.hydrated === 'true'", 'cached HTML hydrates on current edge');
    check(await page.eval(`performance.getEntriesByType('resource').some(e => new URL(e.name).pathname === ${JSON.stringify(old + 'vink_bg.wasm')})`),
      'cached HTML loads its original WASM');
    await page.send('Fetch.disable');
    page.cdp.listeners.splice(page.cdp.listeners.indexOf(held), 1);
  }
  const prefix = `/_v/${args.revision}/pkg/`;
  const hydrated = "document.documentElement.dataset.hydrated === 'true'";
  const routes = emptyCatalog ? ['/', '/desk', '/me'] : ['/', 'reader', '/desk', '/me'];
  for (const step of routes) {
    const route = step === 'reader' ? await readerRoute(page, reader, args.base, check) : step;
    await page.goto(args.base + route);
    await page.waitFor(hydrated, `hydrated ${route}`);
    check(await page.eval(`document.querySelector('link[rel=modulepreload]').getAttribute("href") === ${JSON.stringify(prefix + 'vink.js')}`),
      `SSR and browser load the selected JS on ${route}`);
    const paths = await page.eval("performance.getEntriesByType('resource').map(e => new URL(e.name).pathname)");
    check(paths.includes(prefix + 'vink_bg.wasm') && paths.includes(prefix + 'vink.css'), 'versioned WASM and CSS loaded');
    if (emptyCatalog && route === '/') {
      check(await page.eval(`(async () => {
        const answer = await fetch('/api/v1/works', { cache: 'no-store' });
        if (!answer.ok) return false;
        const catalog = await answer.json();
        return Array.isArray(catalog.works) && catalog.works.length === 0 && catalog.next_cursor === null;
      })()`), 'guest catalog is empty; Reader with a published work NOT_RUN');
    }
    if (step === 'reader') {
      check(await page.eval(`location.href === ${JSON.stringify(args.base + route)} &&
        performance.getEntriesByType('navigation')[0]?.redirectCount === 0 &&
        document.querySelector('link[rel=canonical]')?.href === location.origin + location.pathname &&
        document.querySelector('meta[property="og:url"]')?.content === location.origin + location.pathname`),
        'Reader opens its sitemap URL directly');
      check(await page.eval(`(async () => {
        const result = await fetch('/api/v1/works/${reader}/reader');
        if (!result.ok) return false;
        const work = await result.json();
        return work.status === 'published' && work.work_id === ${JSON.stringify(reader)};
      })()`), 'reader has published public API data');
      check(await page.eval(`(() => {
        const text = document.querySelector('#reader-paper[data-revision] .vk-document');
        return Boolean(text?.textContent.trim() && text.getBoundingClientRect().height > 0);
      })()`), 'published Reader text renders for the guest');
      await page.reload();
    }
  }
  await page.eval(`document.querySelector('a[href="/desk"]').click()`);
  await page.waitFor(`location.pathname === '/desk' && ${hydrated}`, 'navigation from account to desk');
}
