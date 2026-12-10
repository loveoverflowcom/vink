// Loopback lab only. Measures the split CSR shell before opt-in and checks the packaged
// browser registration independently of push permission and provider delivery.
import assert from 'node:assert/strict';
import { writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';

const monitor = `(() => {
  const ready = new MutationObserver(() => {
    if (document.querySelector('#noi-dung') && !document.querySelector('body > [role=status][data-nosnippet]')) {
      window.__pushBootMs = performance.now();
      ready.disconnect();
    }
  });
  ready.observe(document, {subtree:true,childList:true,attributes:true});
})()`;

export async function webPushStartup(page, { args, openPage, check }) {
  const origins = Object.fromEntries(['baseline', 'base'].map(name => {
    const url = new URL(args[name]);
    assert.equal(url.href, `http://127.0.0.1:${url.port}/`, 'expected a loopback edge origin');
    return [name, url];
  }));
  assert.notEqual(origins.base.href, origins.baseline.href);
  const rows = [];
  for (let pair = 0; pair < 10; pair++) {
    for (const variant of pair % 2 ? ['base', 'baseline'] : ['baseline', 'base']) {
      const { browserContextId } = await page.cdp.send('Target.createBrowserContext');
      try {
        const tab = await openPage(browserContextId);
        await tab.viewport(390, 844);
        await tab.send('Emulation.setCPUThrottlingRate', { rate: 4 });
        await tab.send('Network.enable');
        await tab.send('Network.clearBrowserCache');
        await tab.send('Page.addScriptToEvaluateOnNewDocument', { source: monitor });
        await tab.goto(origins[variant].href);
        for (const cache of ['cold', 'warm']) {
          await tab.waitFor('window.__pushBootMs > 0', `${variant} ${cache} CSR mount`);
          const sample = await tab.eval(`(async () => ({
            bootMs: window.__pushBootMs,
            registered: (await navigator.serviceWorker.getRegistrations()).length,
            requests: performance.getEntriesByType('resource').map(entry => new URL(entry.name).pathname),
          }))()`);
          assert.equal(sample.registered, 0);
          assert(sample.requests.some(path => path.endsWith('/vink_bg.wasm')));
          assert(!sample.requests.some(path => path === '/vink-service-worker.js' || path.startsWith('/api/v1/me/notifications/push/')));
          rows.push({ pair: pair + 1, variant, cache, ...sample });
          if (cache === 'cold') {
            await tab.eval('window.__pushBootMs = 0');
            await tab.send('Page.reload');
          }
        }
      } finally {
        await page.cdp.send('Target.disposeBrowserContext', { browserContextId });
      }
    }
  }
  const browser = (await page.cdp.send('Browser.getVersion')).product;
  const summary = Object.fromEntries(['cold', 'warm'].map(cache => [cache,
    Object.fromEntries(['baseline', 'base'].map(variant => {
      const times = rows.filter(row => row.cache === cache && row.variant === variant)
        .map(row => row.bootMs).sort((a, b) => a - b);
      return [variant, { p50: (times[4] + times[5]) / 2, p95: times[9] }];
    })),
  ]));
  writeFileSync(join(dirname(args.state), 'web-push-startup.json'), JSON.stringify({ browser, rows, summary }, null, 2));
  check(rows.length === 40, 'paired cold/warm CSR boots and zero Web Push requests before opt-in');
  for (const [cache, { baseline, base }] of Object.entries(summary)) {
    check(base.p50 <= baseline.p50 * 1.10 + 100 && base.p95 <= baseline.p95 * 1.15 + 100,
      `${cache} startup within paired lab budget`);
  }

  await page.goto(origins.base.href);
  for (const theme of ['light', 'dark']) {
    await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: theme }] });
    await page.waitFor(`document.querySelector('#vink-manifest').href.endsWith('-${theme}.webmanifest')`, `${theme} manifest selected`);
    const manifest = await page.eval(`(async () => {
      const response = await fetch(document.querySelector('#vink-manifest').href);
      return { type: response.headers.get('content-type'), ...await response.json() };
    })()`);
    check(manifest.type === 'application/manifest+json' && manifest.id === '/' && manifest.start_url === '/'
      && manifest.display === 'standalone', `${theme} manifest preserves the Product app identity`);
  }
  await page.eval(`navigator.serviceWorker.register('/vink-service-worker.js', { scope: '/', updateViaCache: 'none' })`);
  await page.waitFor(`navigator.serviceWorker.getRegistrations().then(entries => entries.length === 1 &&
    entries[0].scope === location.origin + '/' && entries[0].active?.scriptURL === location.origin + '/vink-service-worker.js')`,
  'Product Service Worker active at root scope through edge');
  check(true, 'Product Service Worker registration through the packaged edge');
}
