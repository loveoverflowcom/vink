// #492: when the private Desk list becomes ready, separately from hydration. Run it against a
// signed-in App with injected per-request latency, e.g. the loopback fixture author:
//   node browser-smoke.mjs --phase desk-startup --base URL --chrome BIN --state FILE \
//     [--latency 180] [--runs 10] [--cpu 1]
// Each sample prints one DESK_STARTUP line: milestones in ms and every API request of the
// journey (path only, no query values, headers, cookies or bodies).
const ROW = "document.querySelector('[data-testid=draft-row], [data-testid=draft-empty], [data-testid=desk-tab-empty]')";
const HYDRATED = `(document.documentElement?.dataset.hydrated === 'true' ||
  (document.documentElement?.dataset.renderMode === 'csr' && document.querySelector('#noi-dung')))`;

const setup = `(() => {
  const timing = window.deskStartup = {hydrated: 0, ready: 0};
  const scan = () => {
    if (!timing.hydrated && ${HYDRATED}) timing.hydrated = performance.now();
    if (!timing.ready && ${ROW}) timing.ready = performance.now();
    if (timing.hydrated && timing.ready) observer.disconnect();
  };
  const observer = new MutationObserver(scan);
  observer.observe(document, {childList: true, subtree: true, attributes: true});
})();`;

const requests = (since) => `performance.getEntriesByType('resource')
  .filter(r => r.startTime >= ${since} && new URL(r.name).pathname.startsWith('/api/'))
  .map(r => ({path: new URL(r.name).pathname, start: Math.round(r.startTime - ${since}),
    end: Math.round(r.responseEnd - ${since})}))`;

function summarize(api) {
  const count = (path) => api.filter(r => r.path === path).length;
  const works = api.filter(r => r.path === '/api/v1/author/works');
  return {
    session: count('/api/v1/auth/session'),
    account: count('/api/v1/auth/session/account'),
    works: works.length,
    worksStart: works[0]?.start ?? null,
  };
}

export async function deskStartup(page, {args, check, newPage}) {
  const latency = Number(args.latency ?? 180);
  const runs = Number(args.runs ?? 10);
  const cpu = Number(args.cpu ?? 1);
  const url = args.base + '/desk';
  const prepare = async (tab) => {
    await tab.send('Page.addScriptToEvaluateOnNewDocument', {source: setup});
    await tab.send('Emulation.setCPUThrottlingRate', {rate: cpu});
    await tab.send('Network.emulateNetworkConditions',
      {offline: false, latency, downloadThroughput: -1, uploadThroughput: -1});
  };
  await prepare(page);
  await page.goto(url);
  await page.waitFor(`window.deskStartup?.ready`, 'first Desk list');
  const samples = [];
  const record = (sample) => {
    samples.push(sample);
    console.log('DESK_STARTUP ' + JSON.stringify(sample));
  };
  for (let run = 0; run < runs; run++) {
    // Reload of an open Bàn viết.
    await page.reload();
    await page.waitFor(`window.deskStartup?.ready && window.deskStartup?.hydrated`, 'Desk list after reload');
    const reload = await page.eval(`(async () => {
      await new Promise(resolve => setTimeout(resolve, ${latency * 3}));
      const nav = performance.getEntriesByType('navigation')[0];
      return {...deskStartup, ttfb: nav.responseStart, api: ${requests(0)}};
    })()`);
    record({journey: 'reload', run, latency, cpu, ...reload, gap: reload.ready - reload.hydrated, ...summarize(reload.api)});

    // A new tab of the same profile (warm cache) opening Bàn viết.
    const tab = await newPage();
    await prepare(tab);
    await tab.goto(url);
    await tab.waitFor(`window.deskStartup?.ready && window.deskStartup?.hydrated`, 'Desk list in a new tab');
    const reopen = await tab.eval(`(async () => {
      await new Promise(resolve => setTimeout(resolve, ${latency * 3}));
      const nav = performance.getEntriesByType('navigation')[0];
      return {...deskStartup, ttfb: nav.responseStart, api: ${requests(0)}};
    })()`);
    record({journey: 'reopen', run, latency, cpu, ...reopen, gap: reopen.ready - reopen.hydrated, ...summarize(reopen.api)});
    await tab.send('Page.close').catch(() => {});

    // SPA navigation into Bàn viết from Khám phá after the session settled.
    await page.goto(args.base + '/');
    await page.waitFor(HYDRATED, 'hydrated home');
    await page.eval(`new Promise(resolve => setTimeout(resolve, ${latency * 6}))`);
    const start = await page.eval(`(() => {
      window.deskSpa = {start: performance.now(), ready: 0};
      const scan = () => { if (!deskSpa.ready && ${ROW}) { deskSpa.ready = performance.now(); observer.disconnect(); } };
      const observer = new MutationObserver(scan);
      observer.observe(document, {childList: true, subtree: true});
      document.querySelector('.vk-ui-rail a[href="/desk"], .vk-ui-bottom-nav a[href="/desk"]').click();
      return deskSpa.start;
    })()`);
    await page.waitFor(`window.deskSpa?.ready`, 'Desk list after SPA navigation');
    const spa = await page.eval(`(async () => {
      await new Promise(resolve => setTimeout(resolve, ${latency * 3}));
      return {ready: deskSpa.ready - ${start}, api: ${requests(start)}};
    })()`);
    record({journey: 'spa', run, latency, cpu, ...spa, ...summarize(spa.api)});
  }
  const median = (values) => {
    const sorted = values.filter(Number.isFinite).sort((a, b) => a - b);
    const mid = sorted.length >> 1;
    return sorted.length % 2 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
  };
  for (const journey of ['reload', 'reopen', 'spa']) {
    const rows = samples.filter(s => s.journey === journey);
    const pick = (key) => rows.map(r => r[key]);
    console.log('DESK_STARTUP_MEDIAN ' + JSON.stringify({
      journey, latency, cpu, runs: rows.length,
      hydrated: median(pick('hydrated')), ready: median(pick('ready')), gap: median(pick('gap')),
      worksStart: median(pick('worksStart')),
      session: [Math.min(...pick('session')), Math.max(...pick('session'))],
      account: [Math.min(...pick('account')), Math.max(...pick('account'))],
      works: [Math.min(...pick('works')), Math.max(...pick('works'))],
    }));
  }
  check(samples.length === runs * 3 && samples.every(s => s.ready > 0),
    `measured ${samples.length} Desk startups at ${latency} ms latency, CPU ${cpu}x`);
}
