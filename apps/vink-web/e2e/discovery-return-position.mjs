import { pagedWake } from './paged-wake.mjs';
// #236: same-document return geometry and focus. Run via the existing CDP / scratch App.
import { execFileSync } from 'node:child_process';
import { dirname, join } from 'node:path';
import { writeFileSync } from 'node:fs';

const READY = "document.documentElement.dataset.hydrated==='true'";
const ROWS = "document.querySelectorAll('.vk-public-row').length";
const frames = 'new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)))';
const TOLERANCE_PX = 2;
const offline = value => ({ offline: value, latency: 0, downloadThroughput: -1, uploadThroughput: -1 });

async function heldList(page, base, action, release, pattern = '/api/v1/works?*') {
  let signal;
  let requestId;
  const paused = new Promise(resolve => { signal = resolve; });
  const listener = event => {
    if (event.sessionId !== page.sessionId || event.method !== 'Fetch.requestPaused') return;
    requestId = event.params.requestId;
    signal(requestId);
  };
  page.cdp.listeners.push(listener);
  try {
    await page.send('Fetch.enable', { patterns: [{ urlPattern: base + pattern, requestStage: 'Request' }] });
    await action();
    let timer;
    const id = await Promise.race([paused, new Promise((_, reject) => {
      timer = setTimeout(() => reject(new Error('missing held list attempt')), 10000);
    })]).finally(() => clearTimeout(timer));
    const { status, body } = await release();
    await page.send('Fetch.fulfillRequest', { requestId: id, responseCode: status,
      responseHeaders: [{ name: 'Content-Type', value: 'application/json' }, { name: 'Cache-Control', value: 'no-store' }],
      body: Buffer.from(JSON.stringify(body)).toString('base64') });
    requestId = null;
  } finally {
    if (requestId) await page.send('Fetch.failRequest', { requestId, errorReason: 'Aborted' }).catch(() => {});
    await page.send('Fetch.disable');
    page.cdp.listeners = page.cdp.listeners.filter(item => item !== listener);
  }
}

export async function discoveryReturnPosition(page, { args, check }) {
  const git = (...argv) => execFileSync('git', argv, { encoding: 'utf8' }).trim();
  const out = join(dirname(args.state), 'discovery-return-position.json');
  const raw = {
    issue: 236, source_sha: git('rev-parse', 'HEAD'), dirty: git('status', '--porcelain'),
    browser: await page.cdp.send('Browser.getVersion'), build_profile: args['build-profile'] ?? 'unknown',
    boundary: 'loopback App/PostgreSQL guest, #100/#234 synthetic corpus; labelled CDP controls only',
    tolerance_css_px: TOLERANCE_PX, status: 'FAIL', cases: [], cycles: [], post_gc: [],
  };
  const result = (case_id, pass, evidence = {}) => raw.cases.push({ case_id, pass, ...evidence });
  const flush = () => writeFileSync(out, JSON.stringify(raw, null, 2));
  const navigate = href => page.eval(`(() => {
    const a = document.createElement('a'); a.href = ${JSON.stringify(href)};
    document.body.append(a); a.click(); a.remove();
  })()`);
  const refocus = selector => page.eval(`document.querySelector(${JSON.stringify(selector)}).focus()`);

  try {
    await page.viewport(1280, 900);
    const tagsResponse = await fetch(args.base + '/api/v1/tags');
    check(tagsResponse.ok, 'real scratch catalog for the return journey');
    const { tags } = await tagsResponse.json();
    const first = '/?q=kiem%20thu' + ['Thơ', 'Ký ức'].map(label =>
      '&tag=' + encodeURIComponent(tags.find(tag => tag.label === label).slug)).join('');
    await page.goto(args.base + first);
    await page.waitFor(`${READY} && ${ROWS}===12`, 'first filtered page');
    const secondPageHref = await page.eval("document.querySelector('#public-next')?.getAttribute('href')");
    await page.click('#public-next');
    await page.waitFor(`${ROWS}>12`, 'in-place append adds the second page');
    await pagedWake(page, check, 'work-list', '.vk-public-row:nth-child(15) .vk-public-row__link', ROWS, 24, true);
    // Use the large unfiltered scratch corpus so each boundary is real.
    await page.goto(args.base + '/');
    await page.waitFor(`${READY} && ${ROWS}===12`, 'public head for paged refresh');
    for (const depth of [2, 3, 4]) {
      await page.click('#public-next');
      await page.waitFor(`${ROWS}===${depth * 12}`, 'real continuation ' + depth);
      if (depth === 2) continue;
      await pagedWake(page, check, 'work-list', `.vk-public-row:nth-child(${depth * 12 - 3}) .vk-public-row__link`, ROWS, depth * 12, true);
    }
    const ids = "[...document.querySelectorAll('.vk-public-row')].map(row => row.dataset.workId)";
    const original = await page.eval(ids);
    const advance = () => page.eval(`(() => {
      const now = performance.now.bind(performance);
      performance.now = () => now() + 136000;
      window.dispatchEvent(new Event('online'));
    })()`);
    const cursorURLs = await page.eval("performance.getEntriesByType('resource').filter(e => new URL(e.name).pathname==='/api/v1/works' && new URL(e.name).searchParams.has('cursor')).map(e => e.name)");
    const tail = await (await fetch(cursorURLs[1])).json();
    check(original[24] === tail.works[0].work_id, 'independent page-three oracle matches the real cursor');
    // Only page three changes. The head has the same IDs and cursor.
    const edited = { ...tail, works: tail.works.slice(1).map((w, i) => i ? w : {...w, title:'Metadata 1122'}) };
    await heldList(page, args.base, advance, async () => {
      await page.eval("document.querySelector('#public-next').click()");
      check(await page.eval(ROWS+'===48 && !location.search.includes("cursor")'), 'refresh fences continuation at the four-page limit');
      return {status:200, body:edited};
    }, new URL(cursorURLs[1]).pathname + new URL(cursorURLs[1]).search);
    await page.waitFor(`${ROWS}===47 && document.querySelector('#public-collection[aria-busy=false]')`, 'held page-three update committed');
    const wanted = original.filter(id => id !== original[24]);
    check(JSON.stringify(await page.eval(ids)) === JSON.stringify(wanted) &&
      await page.eval("document.querySelectorAll('.vk-public-row__link')[24].textContent.includes('Metadata 1122') && document.activeElement===window.pagedProbe.node"),
      'CDP withdrawal and metadata edit with identical head retain order, focus and unique IDs');
    // Reintroduce a work in a new origin response. The fixture does not
    // authorize resurrection from an unverified local tail.
    await advance();
    await page.waitFor(`${ROWS}===48 && document.querySelector('#public-collection[aria-busy=false]')`, 'fresh origin adds a work on page three');
    check(JSON.stringify(await page.eval(ids)) === JSON.stringify(original), 'freshly inserted work shifts the boundary without overlap or gaps');

    // Persisted history invalidates attribution for all pages, including
    // work cards outside the head managed by the tab's read coordinator.
    const anchorId = original[44];
    await heldList(page, args.base, () => page.eval(`(() => {
      performance.clearResourceTimings();
      const link = document.querySelectorAll('.vk-public-row__link')[44];
      link.focus(); link.scrollIntoView({block:'center'});
      window.restoreTop = link.getBoundingClientRect().top;
      window.dispatchEvent(new PageTransitionEvent('pageshow',{persisted:true}));
    })()`), async () => {
      await page.eval(frames);
      check(await page.eval(`${ROWS}===48 && !document.querySelector('.vk-public-row__byline a')`),
        'simulated persisted check redacts all bylines without losing work pages');
      return {status:200, body:await (await fetch(args.base + '/api/v1/works')).json()};
    }, '/api/v1/works*');
    await page.waitFor("performance.getEntriesByType('resource').filter(e => new URL(e.name).pathname==='/api/v1/works').length>=4 && document.querySelector('#public-collection[aria-busy=false]')", 'all four pages rechecked on simulated restore');
    await page.eval(frames);
    check(JSON.stringify(await page.eval(ids)) === JSON.stringify(original) && await page.eval(`
      document.activeElement.closest('.vk-public-row')?.dataset.workId===${JSON.stringify(anchorId)} &&
      Math.abs(document.activeElement.getBoundingClientRect().top - restoreTop)<=2`),
      'simulated persisted restore keeps the focused work and its viewport offset');

    await page.goto(args.base + '/');
    await page.waitFor(`${READY} && ${ROWS}===12`, 'head before delayed continuation');
    await heldList(page, args.base, () => page.click('#public-next'), async () => {
      await page.eval("performance.clearResourceTimings(); document.querySelector('.vk-public-row__link').focus()");
      await advance();
      await page.waitFor("performance.getEntriesByType('resource').some(e => new URL(e.name).pathname==='/api/v1/works' && !new URL(e.name).searchParams.has('cursor')) && document.querySelector('#public-collection[aria-busy=false]')", 'refresh supersedes a held append');
      return {status:200, body:await (await fetch(cursorURLs[0])).json()};
    }, '/api/v1/works*cursor=*');
    await page.eval(frames);
    check(await page.eval(ROWS+"===12 && document.activeElement===document.querySelector('.vk-public-row__link')"), 'late public continuation cannot append after a head check or steal focus');
    // Also exercise the canonical cursor URL directly so the 50-cycle return checks keep
    // testing the exact bounded 12-row page-two document and its mounted readers.
    await page.goto(args.base + secondPageHref);
    await page.waitFor(`${READY} && new URLSearchParams(location.search).has('cursor') && ${ROWS}===12`, 'bounded second page with a real cursor');
    const scope = await page.eval('location.pathname+location.search');
    const anchor = await page.eval("document.querySelectorAll('.vk-public-row')[6].id");
    const href = scope + '#' + anchor;
    const link = '#' + anchor + ' .vk-public-row__link';
    const readerPath = await page.eval(`new URL(document.querySelector(${JSON.stringify(link)}).href).pathname`);
    // A restored list omits the title slug until the work is verified again.
    // Accept only the original canonical path or the same row's ID-only path.
    const workPath = '/w/' + anchor.slice('work-'.length);
    check(readerPath.startsWith(workPath + '/'), 'verified row links to its canonical work');
    const read = `${JSON.stringify([readerPath, workPath])}.includes(location.pathname) &&
      !!document.querySelector('#reader-paper[data-revision]')`;
    const arrived = `location.pathname+location.search+location.hash===${JSON.stringify(href)} && !!document.querySelector(${JSON.stringify(link)})`;
    const settle = async () => { await page.eval('document.fonts.ready.then(()=>true)'); await page.eval(frames); };
    const readOwner = () => page.eval("import('/pkg/vink.js').then(m=>m.public_read_counts ? JSON.parse(m.public_read_counts()) : null)");
    await settle();
    raw.initial_owner = await readOwner();
    const timeOrigin = await page.eval('performance.timeOrigin');
    const geometry = () => page.eval(`(() => {
      const anchor = document.getElementById(${JSON.stringify(anchor)});
      const a = anchor.querySelector('.vk-public-row__link');
      const scroller = document.scrollingElement;
      const margin = parseFloat(getComputedStyle(anchor).scrollMarginTop) || 0;
      const desired = Math.max(0, Math.min(scroller.scrollHeight - scroller.clientHeight,
        scroller.scrollTop + anchor.getBoundingClientRect().top - margin));
      const rect = a.getBoundingClientRect();
      const bar = document.querySelector('.vk-ui-bottom-nav');
      const viewportBottom = bar?.getClientRects().length ? bar.getBoundingClientRect().top : innerHeight;
      return { focused: document.activeElement===a, visible: rect.top>=0 && rect.bottom<=viewportBottom,
        error_px: Math.abs(desired-scroller.scrollTop), anchor_top_px: anchor.getBoundingClientRect().top,
        scroll_margin_px: margin, width: innerWidth, height: innerHeight, dpr: devicePixelRatio,
        root_font_px: parseFloat(getComputedStyle(document.documentElement).fontSize),
        overflow_px: document.documentElement.scrollWidth - document.documentElement.clientWidth,
        retained_reader: document.querySelectorAll('#reader-paper').length,
        explore_instances: document.querySelectorAll('#explore').length, same_document: performance.timeOrigin===${timeOrigin} };
    })()`);
    const fits = g => g.visible && g.focused && g.error_px <= TOLERANCE_PX && g.overflow_px <= 1 &&
      !g.retained_reader && g.explore_instances === 1 && g.same_document;
    const leave = async keyboard => {
      if (keyboard) { await refocus(link); await page.key('Enter'); }
      else await page.click(link);
      await page.waitFor(read, 'native link reaches Reader in the same document');
      if (!await page.eval(`performance.timeOrigin===${timeOrigin} && !document.querySelector('#explore') &&
        document.querySelector('#reader-return')?.getAttribute('href')===${JSON.stringify(href)}`)) {
        throw new Error('Reader must keep q, both tags, cursor and row, and dispose the Explore tree');
      }
    };
    const restore = async history => {
      if (history) await page.eval('history.back()');
      else await page.click('#reader-return');
      await page.waitFor(arrived, 'exact URL and saved row are back');
      await settle();
      return geometry();
    };

    // A modifier opens a new tab and never edits the original history entry.
    const cdpPages = async () => (await page.cdp.send('Target.getTargets')).targetInfos.filter(t => t.type === 'page');
    const existing = new Set((await cdpPages()).map(t => t.targetId));
    await page.click(link, page.mod);
    let tab;
    for (const deadline = Date.now() + 10000; !tab && Date.now() < deadline;) {
      tab = (await cdpPages()).find(t => !existing.has(t.targetId) && t.url.startsWith(args.base + readerPath));
      if (!tab) await new Promise(resolve => setTimeout(resolve, 50));
    }
    result('modified-link-new-tab', !!tab && await page.eval(`location.pathname+location.search+location.hash===${JSON.stringify(scope)}`));
    if (tab) await page.cdp.send('Target.closeTarget', { targetId: tab.targetId });
    await page.send('Page.bringToFront');

    await leave(true);
    const keyboardBack = await restore(true);
    result('keyboard-back', fits(keyboardBack), keyboardBack);
    await page.capture('return-position-desktop', { boundary: 'real-public-api', scenario: '#236-keyboard-history-return' });
    await page.eval('history.forward()');
    await page.waitFor(read, 'Forward opens the same Reader');
    const forwardBack = await restore(true);
    result('forward-then-back', fits(forwardBack), forwardBack);

    await leave(false);
    await page.viewport(390, 844);
    await page.eval("document.documentElement.style.fontSize='200%'");
    await page.send('Emulation.setEmulatedMedia', { features: [
      { name: 'prefers-color-scheme', value: 'light' }, { name: 'prefers-reduced-motion', value: 'reduce' },
    ] });
    const narrow = await restore(false);
    result('resize-text200-reduced-motion', fits(narrow), { ...narrow, text_scale: 'root font CSS override' });
    await page.capture('return-position-narrow-text200', { boundary: 'real-public-api', scenario: '#236-return-after-resize' });
    await page.eval("document.documentElement.style.fontSize=''");
    await page.viewport(1280, 900);
    await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: 'light' }] });

    // Real local files with distinct experiment URLs. The public row currently has no cover;
    // reserve the test image's box before restoration, as required by the media layout contract.
    await leave(false);
    const media = new Map();
    const collect = event => {
      if (event.sessionId === page.sessionId && event.method === 'Fetch.requestPaused')
        media.set(event.params.resourceType, event.params.requestId);
    };
    page.cdp.listeners.push(collect);
    try {
      await page.send('Fetch.enable', { patterns: [{urlPattern: args.base + '/pkg/*?return-probe', requestStage:'Response'}] });
      await page.eval(`(() => {
        const style = document.createElement('style');
        style.id='return-probe-style';
        style.textContent="@font-face{font-family:ReturnProbe;font-display:swap;src:url('/pkg/fonts/literata-variable.woff2?return-probe')} .vk-public-row__link{font-family:ReturnProbe,serif} .vk-public-row:first-of-type::before{content:'';display:block;width:32px;height:32px;background-image:url('/pkg/brand/quote-badge-96.png?return-probe')}";
        document.head.append(style);
      })()`);
      await page.click('#reader-return');
      await page.waitFor(arrived, 'return before font or image settles');
      const deadline=Date.now()+10000;
      while (media.size<2 && Date.now()<deadline) await new Promise(r=>setTimeout(r,20));
      check(media.has('Font') && media.has('Image'), 'both late media responses are pending');
      await page.eval(frames);
      const before=await geometry();
      // Release the whole gate, including requests restarted when a keyed row remounts.
      await page.send('Fetch.disable');
      await page.waitFor("performance.getEntriesByType('resource').filter(r=>r.name.endsWith('?return-probe') && r.responseEnd>0).length>=2", 'held font and image finish loading');
      await settle();
      const after=await geometry();
      const decoded = await page.eval("document.fonts.check('16px ReturnProbe') && getComputedStyle(document.querySelector('.vk-public-row'),'::before').width==='32px'");
      result('late-font-and-sized-image', decoded && fits(before) && fits(after), { before, after, decoded });
    } finally {
      await page.send('Fetch.disable');
      page.cdp.listeners=page.cdp.listeners.filter(l=>l!==collect);
      await page.eval("document.querySelector('#return-probe-style')?.remove()");
    }

    // Temporarily offline, a recent navigation snapshot can render; controls still own authority.
    await leave(false);
    await page.send('Network.emulateNetworkConditions', offline(true));
    try {
      const warmOffline = await restore(true);
      result('offline-warm-return', fits(warmOffline) && await page.eval('navigator.onLine===false'), warmOffline);
    } finally { await page.send('Network.emulateNetworkConditions', offline(false)); }

    for (let i = 1; i <= 50; i++) {
      const start = performance.now();
      await leave(false);
      const geometry = await restore(i % 2 === 0);
      raw.cycles.push({ iteration: i, method: i % 2 === 0 ? 'back' : 'return-link', pass: fits(geometry),
        wall_ms: performance.now() - start, ...geometry });
      if ([5, 10, 20, 30, 40, 50].includes(i)) {
        await page.send('HeapProfiler.collectGarbage');
        raw.post_gc.push({ iteration: i, ...await page.send('Memory.getDOMCounters'),
          heap: await page.send('Runtime.getHeapUsage'),
          read_owner: await readOwner() });
        flush();
      }
    }
    result('repeat-50-no-retained-views', raw.cycles.every(cycle => cycle.pass));

    const owners = raw.post_gc.map(sample => sample.read_owner);
    raw.read_owner_status = raw.initial_owner && owners.every(Boolean) ? 'MEASURED' : 'NOT_RUN';
    if (raw.read_owner_status === 'MEASURED') {
      // DiscoveryHeader and WorkResults follow the query. AppliedFilters shares the results signal.
      // Check lifecycle hooks against the fresh page too, before the first trip to Reader.
      const mounted = o => o.observers === 2 && o.read_event_subscriptions === 2 &&
        o.scheduler_timers === 1 && o.waiters === 0 && o.flights === 0;
      // SSR seeds the page. The first client read adds a single resource ticket.
      result('bounded-read-owner', mounted(raw.initial_owner) && raw.initial_owner.resource_tickets === 0 &&
        owners.every(o => mounted(o) && o.resource_tickets === 1));
    }

    const listed = await (await fetch(args.base + '/api/v1/works' + scope.slice(1))).json();
    check(listed.works.some(work => 'work-' + work.work_id === anchor), 'real oracle page contains the saved row');
    const someOther = listed.works.find(work => 'work-' + work.work_id !== anchor);
    const changed = { ...listed, works: listed.works.filter(work => work !== someOther) };
    // A background result changes the list while the reader uses the search field. Restoring
    // again on list membership elsewhere is visible as a wrong focus and scroll jump.
    await heldList(page, args.base, () => page.eval(`(() => {
      const now = performance.now(); performance.now = () => now + 121000;
      window.dispatchEvent(new Event('focus'));
    })()`), async () => {
      await page.typeAtEnd('#public-query', ' — đang gõ');
      return { status: 200, body: changed };
    });
    await page.waitFor(`${ROWS}===11`, 'the delayed updated list is actually applied');
    await page.eval(frames);
    result('late-refresh-keeps-search-focus', await page.eval("document.activeElement?.id==='public-query' && document.querySelector('#public-query').value.endsWith(' — đang gõ')"), { injection: 'clock +121s; held altered list response (anchor still present)' });
    await page.capture('return-position-after-delayed-read', { boundary: 'CDP-held-list', scenario: '#236-late-refresh-focus' });

    // Hold B, return to the cached A with its exact cursor, then deliver a different list.
    await page.eval('document.activeElement.blur()');
    await heldList(page, args.base, () => navigate('/?q=scope-b#community-stream'), async () => {
      await navigate(href);
      await page.waitFor(arrived, 'cached A before obsolete B is released');
      await settle();
      return { status:200, body:{ ...listed, works:[] } };
    }, '/api/v1/works?q=scope-b*');
    await settle();
    const afterABA = await geometry();
    result('query-A-B-A-late', await page.eval(arrived) && fits(afterABA) && await page.eval(ROWS+'===11'), afterABA);

    // Force pressure through actual distinct list keys, then revisit A offline. A network
    // attempt and unavailable state distinguish eviction from a warm offline render.
    for (let i=0;i<18;i++) {
      const q='pressure-'+i;
      await navigate('/?q='+q);
      await page.waitFor(`location.search==='?q=${q}' && document.querySelector('[data-testid=public-no-results]')`, 'distinct query settled');
    }
    await page.send('Network.emulateNetworkConditions', offline(true));
    try {
      await navigate(href);
      await page.waitFor("!!document.querySelector('[data-testid=public-unavailable]')", 'evicted A is unavailable offline');
      await settle();
      result('evicted-offline-fallback', await page.eval(`location.search+location.hash===${JSON.stringify(href.slice(1))} &&
        !document.getElementById(${JSON.stringify(anchor)}) && document.activeElement?.id==='community-stream'`));
    } finally { await page.send('Network.emulateNetworkConditions', offline(false)); }

    for (const status of [200, 503]) {
      // Cold client navigation from a new document: no tab snapshot to invent a result.
      await page.goto(args.base + '/me');
      await page.waitFor(READY, 'fresh utility document');
      await heldList(page, args.base, () => navigate(href), async () => ({ status, body: status === 200 ?
        { ...listed, works: listed.works.filter(work => 'work-' + work.work_id !== anchor) } :
        { error: { code: 'dependency_unavailable' } } }));
      await page.waitFor(status === 200 ? `${ROWS}===11` : "!!document.querySelector('[data-testid=public-unavailable]')", 'missing row settles');
      await page.eval(frames);
      result(status === 200 ? 'missing-row-fallback' : 'unavailable-page-fallback', await page.eval(`
        !document.getElementById(${JSON.stringify(anchor)}) && document.activeElement?.id==='community-stream' &&
        document.activeElement?.getAttribute('aria-label')==='Tác phẩm khám phá'`), { injection: 'only list transport', status });
    }
    check(raw.cases.every(c => c.pass), 'return-position regression: ' + raw.cases.filter(c => !c.pass).map(c => c.case_id).join(', '));
    // xtask clears VINK_* capabilities before starting Node. Opt in with
    // RUN_PAGED_WAKE_TIMER=1 cargo xtask verify web --scenario return-position --capture checks.
    if (process.env.RUN_PAGED_WAKE_TIMER === '1') {
      await page.send('Emulation.setFocusEmulationEnabled', { enabled:false });
      // A second, genuinely hidden tab has the same real 120 s budget as
      // the foreground timer. No clock overrides in either document.
      const { targetId } = await page.cdp.send('Target.createTarget', {url:'about:blank'});
      const { sessionId } = await page.cdp.send('Target.attachToTarget', {targetId, flatten:true});
      const hidden = new page.constructor(page.cdp, sessionId);
      await hidden.send('Page.enable');
      await hidden.send('Runtime.enable');
      await hidden.send('Network.enable');
      await hidden.send('Page.bringToFront');
      await hidden.goto(args.base + first);
      await hidden.waitFor(`${READY} && ${ROWS}===12`, 'wake: filtered head');
      await hidden.click('#public-next');
      await hidden.waitFor(`${ROWS}===24`, 'wake: filtered page two');
      await hidden.eval(`window.initialRow = document.querySelectorAll('.vk-public-row__link')[15];
        initialRow.focus(); initialRow.scrollIntoView({block:'center'});
        window.initialY = initialRow.getBoundingClientRect().top; performance.clearResourceTimings()`);
      const hiddenSince = Date.now();
      await page.send('Page.bringToFront');
      await hidden.waitFor('document.hidden', 'real hidden document');
      await page.goto(args.base + '/');
      await page.waitFor(`${READY} && ${ROWS}===12`, 'timer: newly hydrated head');
      await page.click('#public-next');
      await page.waitFor(`${ROWS}===24`, 'timer: second page ready');
      await page.eval(`window.timerRow = document.querySelectorAll('.vk-public-row__link')[18];
        timerRow.focus(); timerRow.scrollIntoView({block:'center'});
        window.timerY = timerRow.getBoundingClientRect().top; performance.clearResourceTimings()`);
      const started = Date.now();
      await page.waitFor("performance.getEntriesByType('resource').filter(e => new URL(e.name).pathname==='/api/v1/works').length>=2", 'real head timer and continuation', 155000);
      const elapsed = Date.now() - started;
      check(await page.eval(`${ROWS}===24 && timerRow.isConnected && timerRow===document.activeElement && Math.abs(timerY - timerRow.getBoundingClientRect().top)<=2`), 'real 120–135s timer retains the second page, node and focus');
      console.log('1122 real timer ms after append', elapsed);
      await new Promise(resolve => setTimeout(resolve, Math.max(0, 121000 - (Date.now() - hiddenSince))));
      check(await hidden.eval("document.hidden && !performance.getEntriesByType('resource').some(e => new URL(e.name).pathname==='/api/v1/works')"), 'hidden tab did not poll');
      console.log('1122 real hidden ms', Date.now() - hiddenSince);
      await hidden.send('Page.bringToFront');
      await hidden.waitFor("performance.getEntriesByType('resource').filter(e => new URL(e.name).pathname==='/api/v1/works').length>=2", 'two live checks after foregrounding');
      await hidden.eval(frames);
      check(await hidden.eval(`${ROWS}===24 && initialRow.isConnected && initialRow===document.activeElement && Math.abs(initialY-initialRow.getBoundingClientRect().top)<=2`), 'real tab switch retains filtered page two');
      // Cross-document traversal. A fresh document is not a BFCache hit.
      await hidden.eval(`window.addEventListener('pageshow', event => {
        window.realRestore = event.isTrusted && event.persisted;
      }, {once:true}); window.savedRowId = initialRow.closest('li').id; performance.clearResourceTimings()`);
      await hidden.goto('about:blank');
      await hidden.eval('history.back()');
      await hidden.waitFor(`location.origin === ${JSON.stringify(args.base)} && ${READY}`, 'cross-document Back');
      const persisted = await hidden.eval('window.realRestore === true');
      console.log('1122 natural public persisted pageshow', persisted);
      if (persisted) {
        await hidden.waitFor("performance.getEntriesByType('resource').filter(e => new URL(e.name).pathname==='/api/v1/works').length>=2", 'restored document verifies both pages');
        await hidden.eval(frames);
        check(await hidden.eval(`${ROWS}===24 && document.getElementById(savedRowId) && Math.abs(initialY - document.getElementById(savedRowId).querySelector('.vk-public-row__link').getBoundingClientRect().top)<=2`), 'natural restore retains the second-page anchor');
      }
      check(!hidden.errors.length, 'no console errors in the second tab');
      await page.cdp.send('Target.closeTarget', {targetId});
      await page.send('Page.bringToFront');
      await page.send('Emulation.setFocusEmulationEnabled', { enabled:true });
    }
    raw.status = raw.read_owner_status === 'MEASURED' ? 'PASS' : 'MEASURED_PARTIAL';
  } catch (error) {
    raw.error = error.message;
    throw error;
  } finally { flush(); }
}
