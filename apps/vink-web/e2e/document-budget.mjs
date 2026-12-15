// #229: an opt-in phase of the existing CDP harness. Only synthetic fixtures from the
// SQLx scratch database. Timings are observations, never mobile SLAs or CI thresholds.
import { createHash } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { execFileSync } from 'node:child_process';
import { cpus, totalmem } from 'node:os';
import { paragraphs } from './document.mjs';
import { requestBody, requestBytes, SCHEMAS } from './protobuf-request.mjs';
import { distribution, measureBundleArtifacts, measureCompressedBytes } from './web-perf-baseline.mjs';

export async function documentBudget(page, { args, check }) {
  const dir = dirname(args.state);
  const fixtures = JSON.parse(readFileSync(join(dir, 'fixtures.json'), 'utf8'));
  const results = { status: 'RUNNING', source_sha: execFileSync('git', ['rev-parse', 'HEAD'], {encoding:'utf8'}).trim(), boundary: 'desktop Chrome headless; synthetic CDP input; local debug WASM', reader: [], editor: [] };
  const flush = () => writeFileSync(join(dir, 'browser.json'), JSON.stringify(results, null, 2));
  const view = `document.querySelector('.cm-content').cmTile.root.view`;
  const ready = `document.documentElement.dataset.hydrated === 'true'`;
  const observer = await page.send('Page.addScriptToEvaluateOnNewDocument', { source: `
    window.__budgetHydratedAt=null;
    new MutationObserver(()=>{if(document.documentElement?.dataset.hydrated==='true' && window.__budgetHydratedAt===null)
      window.__budgetHydratedAt=performance.now();}).observe(document,{subtree:true,attributes:true,attributeFilter:['data-hydrated']});
  ` });
  await page.send('Performance.enable');
  await page.send('Network.enable', { maxPostDataSize: 8 * 1024 * 1024 });
  const requests = new Map(), transfer = [], writes = [];
  let lastPutRequestId, lastPutHeaders;
  const listener = event => {
    if (event.sessionId !== page.sessionId) return;
    if (event.method === 'Page.javascriptDialogOpening' && event.params.type === 'beforeunload') {
      page.send('Page.handleJavaScriptDialog', { accept: true }).catch(() => {});
    }
    if (event.method === 'Network.requestWillBeSent' && event.params.request.method === 'PUT') {
      const r = event.params.request;
      lastPutRequestId = event.params.requestId;
      lastPutHeaders = r.headers;
      writes.push({path:new URL(r.url).pathname,post_data_bytes:requestBytes(r)?.length ?? null});
    }
    if (event.method === 'Network.responseReceived') requests.set(event.params.requestId, {
      type: event.params.type, url: new URL(event.params.response.url).pathname,
      status: event.params.response.status, fromDiskCache: !!event.params.response.fromDiskCache,
    });
    if (event.method === 'Network.loadingFinished' && requests.has(event.params.requestId)) {
      transfer.push({ ...requests.get(event.params.requestId), encodedDataLength: event.params.encodedDataLength });
      requests.delete(event.params.requestId);
    }
  };
  page.cdp.listeners.push(listener);
  try {
    results.browser = await page.cdp.send('Browser.getVersion');
    for (const fixture of fixtures) {
      const scenes = fixture.case.endsWith('-200000')
        ? [[1440, 100], [390, 100], [390, 200], [1440, 200]] : [[1440, 100]];
      for (const [width, scale] of scenes) {
        await page.viewport(width);
        // Text preference uses the real root font-size path, without changing production code.
        await page.send('Page.addScriptToEvaluateOnNewDocument', { source: `
          try { localStorage.setItem('vink-text-size','${scale}'); } catch {}
          document.addEventListener('DOMContentLoaded',()=>document.documentElement.style.fontSize='${16 * scale / 100}px',{once:true});
        ` }).then(async injection => {
          transfer.length = 0;
          const start = performance.now();
          await page.goto(`${args.base}/tac-pham/${fixture.work_id}`);
          await page.waitFor(`${ready} && document.querySelector('.vk-reader .vk-document')`, 'budget reader', 120000);
          await page.eval('document.fonts.ready.then(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r))))');
          const readyWallMs = performance.now() - start;
          const metrics = await page.eval(`(() => {
            const body=document.querySelector('.vk-reader .vk-document');
            const nav=performance.getEntriesByType('navigation')[0].toJSON();
            const scripts=[...document.scripts].filter(s=>!s.src);
            const bytes=s=>new TextEncoder().encode(s).length;
            return { navigation:nav, hydrated_flag_ms:window.__budgetHydratedAt,
              hydration_after_response_ms:window.__budgetHydratedAt-nav.responseEnd,
              blocks:body.querySelectorAll('p').length, body_text_scalars:[...body.textContent].length,
              inline_script_bytes:scripts.reduce((n,s)=>n+bytes(s.textContent),0),
              hydration_resource_script_bytes:scripts.filter(s=>s.textContent.includes('__RESOLVED_RESOURCES')).reduce((n,s)=>n+bytes(s.textContent),0),
              inline_script_sizes:scripts.map(s=>({id:s.id,type:s.type,bytes:bytes(s.textContent)})),
              dom_elements:document.querySelectorAll('*').length,
              font_size:getComputedStyle(document.documentElement).fontSize,
              horizontal_overflow:document.documentElement.scrollWidth>innerWidth+1,
              resources:performance.getEntriesByType('resource').map(r=>({name:new URL(r.name).pathname,
                duration:r.duration,encodedBodySize:r.encodedBodySize,decodedBodySize:r.decodedBodySize,transferSize:r.transferSize})) };
          })()`);
          const shown = paragraphs(fixture.document);
          const expectedScalars = shown.flatMap(b => b.lines).reduce((n, s) => n + [...s].length, 0)
            + shown.reduce((n, b) => n + b.lines.length - 1, 0);
          check(metrics.blocks === shown.length && metrics.body_text_scalars === expectedScalars,
            `${fixture.case}/${width}/${scale}: Reader renders every block/scalar`);
          const heap = await page.send('Runtime.getHeapUsage');
          const dom = await page.send('Memory.getDOMCounters');
          results.reader.push({ case: fixture.case, width, scale, ready_wall_ms: readyWallMs, ...metrics,
            v8_heap: heap, dom, network: [...transfer], cache_state: results.reader.length ? 'warm process and bundle cache; new document URL or reload' : 'fresh browser profile, cold bundle cache' });
          flush();
          if (fixture.case === 'poem_tabs-200000') {
            await page.capture(`budget-reader-${width}-${scale}`, { synthetic_corpus: fixture.case });
          }
          await page.send('Page.removeScriptToEvaluateOnNewDocument', { identifier: injection.identifier });
        });
      }
      // Actual desk mount/load, CodeMirror virtual DOM, production getText and manual save.
      await page.viewport(1440);
      await page.goto(`${args.base}/ban-viet/${fixture.work_id}`);
      await page.waitFor(`${ready} && document.querySelector('.cm-content[contenteditable=true]')`, 'budget editor', 120000);
      const loadedHeap = await page.send('Runtime.getHeapUsage');
      const loadedDom = await page.send('Memory.getDOMCounters');
      const source = fixture.document.source;
      await page.eval(`window.__budgetExpected=${JSON.stringify(source)};window.__budgetView=${view};void 0`);
      check(await page.eval(`__budgetView.state.doc.toString()===__budgetExpected`), `${fixture.case}: actual loaded buffer retains every line`);
      const snapshots = await page.eval(`(async()=>{const m=await import('/pkg/vink-editor.js');return Array.from({length:5},()=>{
        const t=performance.now(),text=m.getText({view:__budgetView,destroyed:false});
        return {ms:performance.now()-t,utf8_bytes:new TextEncoder().encode(text).length,utf16_units:text.length};});})()`);
      const row = { case: fixture.case, snapshots, dom: loadedDom, v8_heap: loadedHeap, scenes: [] };
      if (fixture.case === 'emoji-200000') {
        row.oversized_cache = await page.eval(String.raw`(async()=>{
          const bundle=await(await fetch('/pkg/vink.js')).text();
          const path=bundle.match(/['"](\.\/snippets\/[^'"]+\/public-cache\/indexeddb.js)['"]/)[1];
          const pc=await import(new URL(path,location.origin+'/pkg/vink.js'));
          const notOpened=!(await indexedDB.databases()).some(d=>d.name===pc.DATABASE);
          const work=location.pathname.split('/').pop();
          const publication=await fetch('/api/v1/works/'+work+'/publication').then(r=>r.json());
          const text=JSON.stringify({schema:1,origin:location.origin,policy:'public-snapshot-v1',key:{Reader:work},
            provenance:'origin_response',validated_at_ms:Date.now(),payload:{kind:'published',data:publication}});
          const adapters=[];
          for(const Adapter of [pc.MemoryStorage,pc.NoOpStorage,pc.IndexedDbStorage]) {
            const storage=new Adapter(),ticket=await storage.run({kind:'capture'});
            const ack=await storage.run({kind:'write',ticket,text});
            const restored=await storage.run({kind:'read',ticket,key:pc.keyOf({Reader:work})});
            adapters.push({adapter:Adapter.name,durable_ack:ack===true,miss:restored===null});storage.close?.();
          }
          return {production_gate_kept_closed:notOpened,bytes:new TextEncoder().encode(text).length,
            record_limit:pc.LIMITS.record,decode_miss:pc.decode(text)===null,adapters};
        })()`);
        check(row.oversized_cache.production_gate_kept_closed && row.oversized_cache.decode_miss
          && row.oversized_cache.adapters.every(a=>!a.durable_ack && a.miss), 'oversized valid public record: closed rollout gate, cache miss, no fake durable ACK');
      }
      for (const [width, scale] of [[1440, 100], [390, 100], [390, 200], [1440, 200]]) {
        await page.viewport(width);
        const scene = await page.eval(`(async()=>{document.documentElement.style.fontSize='${16 * scale / 100}px';
          const v=__budgetView,mid=Math.floor(v.state.doc.length/2);v.focus();
          await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));
          v.dispatch({selection:{anchor:mid,head:mid+1}});
          await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));
          const held=v.state.selection.toJSON(),raw=v.state.doc.toString();
          const drawer=document.querySelector('#editor-panel-content');
          const opened=drawer.open;
          for (let i=0; i<2; i++) {
            const trigger=drawer.open ? '#work-options-toggle' : innerWidth<768 ? '#editor-mobile-panel-toggle' : '#editor-rail-expand';
            document.querySelector(trigger).click();
            await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));
            if (drawer.open !== (i===0 ? !opened : opened)) throw new Error('panel toggle failed');
          }
          return {same_view:v===${view},same_text:raw===v.state.doc.toString(),same_selection:JSON.stringify(held)===JSON.stringify(v.state.selection.toJSON()),
            rendered_cm_lines:document.querySelectorAll('.cm-line').length,total_lines:v.state.doc.lines,
            horizontal_overflow:document.documentElement.scrollWidth>innerWidth+1};})()`);
        check(scene.same_view && scene.same_text && scene.same_selection, `${fixture.case}/${width}/${scale}: article options retain buffer, view and selection anchor`);
        row.scenes.push({ width, scale, ...scene });
      }
      // A real server save, followed by an intentionally stale version. Rejected requests must
      // leave the live buffer available. No transport response is mocked or intercepted here.
      await page.eval(`__budgetView.focus();__budgetView.dispatch({selection:{anchor:0}})`);
      await page.send('Input.imeSetComposition', { text: 'ư', selectionStart: 1, selectionEnd: 1 });
      await page.send('Input.insertText', { text: 'ư' });
      await page.waitFor(`!${view}.composing`, 'composition commit');
      // Remove one original scalar to keep the already maximal corpus at its domain boundary.
      await page.eval(`(() => {const v=__budgetView;const from=1;const cp=v.state.doc.sliceString(from).codePointAt(0);v.dispatch({changes:{from,to:from+(cp>65535?2:1),insert:''}});})()`);
      await page.typeAtEnd('#draft-title', '  ');
      const before = await page.draft(fixture.work_id);
      await page.eval('window.__budgetBeforeSave=__budgetView.state.doc.toString()');
      const saveStart = performance.now();
      const priorWrites = writes.length;
      await page.click('#save');
      await page.waitFor(`['saved','failed','conflict'].includes(document.querySelector('[data-testid=save-status]')?.dataset.status)`, 'budget save result', 120000);
      row.manual_save_wall_ms = performance.now() - saveStart;
      row.save_status = await page.status();
      row.manual_save_requests = writes.slice(priorWrites);
      row.ime_simulation = 'CDP composition followed by committed insertion';
      const after = await page.draft(fixture.work_id);
      check(after.version === before.version + 1 && row.save_status === 'saved',
        `${fixture.case}: valid document receives ACK and advances server version`);
      const liveSource = await page.eval('__budgetBeforeSave');
      check(after.document.format === 'default' && after.document.source === liveSource,
        `${fixture.case}: exact source including NFD survives manual save`);
      check(await page.eval(`__budgetView===${view} && __budgetView.state.doc.toString()===__budgetBeforeSave`), `${fixture.case}: exact live buffer survives save outcome`);
      check(row.manual_save_requests.length === 1 && row.manual_save_requests[0].path === `/api/v1/drafts/${fixture.work_id}`,
        `${fixture.case}: manual save sends one draft-content PUT`);
      const { postData, base64Encoded } = await page.send('Network.getRequestPostData', { requestId: lastPutRequestId });
      const sent = requestBody({ headers: lastPutHeaders,
        postDataEntries: [{ bytes: base64Encoded ? postData : Buffer.from(postData, 'utf8').toString('base64') }] }, SCHEMAS.saveDraft);
      check(sent.document.source === liveSource && sent.document.format === 'default',
        `${fixture.case}: request carries the exact editor source`);
      check(sent.title === before.title && after.title === before.title
        && await page.eval(`document.querySelector('#draft-title').value`) === before.title + '  ',
        `${fixture.case}: request and stored title omit padding while the live input retains it`);
      if (fixture.case === 'tiny_blocks-200000') {
        await page.eval(`(()=>{const v=__budgetView;v.dispatch({changes:{from:v.state.doc.length,insert:'X'}});window.__budgetRejected=v.state.doc.toString();})()`);
        await page.click('#save'); await page.waitStatus('failed');
        check(await page.eval(`__budgetView.state.doc.toString()===__budgetRejected`), 'domain refusal retains the full 200001-scalar live buffer');
        check(JSON.stringify(await page.draft(fixture.work_id)) === JSON.stringify(after), 'failed manual save keeps exact durable document/version');
        await page.eval(`(()=>{const v=__budgetView;v.dispatch({changes:{from:v.state.doc.length-1,to:v.state.doc.length,insert:''}});})()`);
        row.failed_save_preserves_buffer = true;
      }
      row.stale_status = await page.eval(`(async()=>{const r=await fetch('/api/v1/drafts/${fixture.work_id}',{method:'PUT',headers:{'content-type':'application/json'},
        body:JSON.stringify({expected_version:1,title:'[Mẫu #229]',document:{format:'default',source:'Xung đột thử nghiệm'}})});return r.status;})()`);
      check(row.stale_status === 409, `${fixture.case}: stale saved-version remains 409`);
      {
        const external = await page.eval(`(async()=>{const d=await fetch('/api/v1/drafts/${fixture.work_id}').then(r=>r.json());
          const r=await fetch('/api/v1/drafts/${fixture.work_id}',{method:'PUT',headers:{'content-type':'application/json'},
            body:JSON.stringify({expected_version:d.version,title:d.title,document:d.document})});return r.status;})()`);
        check(external === 200, 'a second writer advances the durable version');
        await page.eval(`(()=>{const v=__budgetView;v.dispatch({changes:{from:0,to:1,insert:'Z'}});window.__budgetBeforeSave=v.state.doc.toString();})()`);
        await page.click('#save');await page.waitStatus('conflict');
        check(await page.eval(`__budgetView.state.doc.toString()===__budgetBeforeSave`), `${fixture.case}: UI conflict preserves exact unsaved text`);
        row.ui_conflict_preserves_buffer = true;
      }
      row.final_v8_heap = await page.send('Runtime.getHeapUsage');
      row.final_heap_includes_test_expected_and_preserved_buffer_copies = true;
      results.editor.push(row);flush();
      // The listener accepts native beforeunload only in this synthetic scratch context.
    }
    results.status = 'PASS';
    results.not_run = ['physical mobile hardware', 'OS Telex/VNI IME', 'Safari/Firefox', 'browser process RSS/total WASM memory', 'OS/PostgreSQL page-cache cold restart'];
    flush();
  } finally {
    page.cdp.listeners.splice(page.cdp.listeners.indexOf(listener), 1);
    await page.send('Page.removeScriptToEvaluateOnNewDocument', { identifier: observer.identifier });
  }
}

function chromeTreeRssKiB(rootPid) {
  if (!rootPid) return null;
  try {
    const out = execFileSync('ps', ['-axo', 'pid=,ppid=,rss=,comm='], { encoding: 'utf8' });
    const rows = out
      .trim()
      .split('\n')
      .map(line => {
        const m = line.trim().match(/^(\d+)\s+(\d+)\s+(\d+)\s+(.*)$/);
        return m ? { pid: Number(m[1]), ppid: Number(m[2]), rss: Number(m[3]), comm: m[4] } : null;
      })
      .filter(Boolean);
    const byParent = new Map();
    const byPid = new Map();
    for (const r of rows) {
      byPid.set(r.pid, r);
      if (!byParent.has(r.ppid)) byParent.set(r.ppid, []);
      byParent.get(r.ppid).push(r);
    }
    const queue = [rootPid];
    const visited = new Set();
    let totalRss = 0;
    let maxChildRss = 0;
    let processCount = 0;
    while (queue.length) {
      const pid = queue.shift();
      if (visited.has(pid)) continue;
      visited.add(pid);
      const row = byPid.get(pid);
      if (row) {
        totalRss += row.rss;
        if (pid !== rootPid && row.rss > maxChildRss) maxChildRss = row.rss;
        processCount++;
      }
      for (const child of byParent.get(pid) ?? []) queue.push(child.pid);
    }
    return { total_kib: totalRss, max_child_kib: maxChildRss, process_count: processCount };
  } catch {
    return null;
  }
}

async function perfMetricsMs(page) {
  const { metrics } = await page.send('Performance.getMetrics');
  return Object.fromEntries(
    metrics
      .filter(m => ['LayoutDuration', 'RecalcStyleDuration', 'ScriptDuration', 'TaskDuration'].includes(m.name))
      .map(m => [m.name, m.value * 1000]),
  );
}

function deltaMetrics(after, before) {
  return Object.fromEntries(
    Object.keys(after).map(k => [k, Number((after[k] - (before[k] ?? 0)).toFixed(3))]),
  );
}

const READER_NEW_DOC_OBSERVER = `(() => {
  const b = window.__vinkReaderBudget = {
    fcp_ms: null,
    article_in_dom_ms: null,
    hydrated_ms: null,
    long_tasks: [],
    layout_shifts: [],
    wasm_memories: [],
    spa_click_at: null,
    spa_article_at: null,
  };
  for (const fn of ['instantiateStreaming', 'instantiate']) {
    const orig = WebAssembly[fn];
    if (typeof orig === 'function') {
      WebAssembly[fn] = function(...a) {
        return Promise.resolve(orig.apply(this, a)).then(res => {
          const inst = res && (res.instance || res);
          const mem = inst && inst.exports && inst.exports.memory;
          if (mem && mem.buffer) b.wasm_memories.push(mem);
          return res;
        });
      };
    }
  }
  const observe = (type, cb) => {
    if (!PerformanceObserver.supportedEntryTypes?.includes(type)) return;
    new PerformanceObserver(list => {
      for (const e of list.getEntries()) cb(e);
    }).observe({ type, buffered: true });
  };
  observe('paint', e => {
    if (e.name === 'first-contentful-paint' && b.fcp_ms === null) b.fcp_ms = e.startTime;
  });
  observe('longtask', e => b.long_tasks.push({ start_ms: e.startTime, duration_ms: e.duration }));
  observe('layout-shift', e => b.layout_shifts.push({ start_ms: e.startTime, value: e.value, had_recent_input: e.hadRecentInput }));
  const checkDom = () => {
    if (b.article_in_dom_ms === null && document.querySelector('.vk-reader .vk-document')) {
      b.article_in_dom_ms = performance.now();
    }
    if (b.spa_click_at !== null && b.spa_article_at === null && document.querySelector('.vk-reader .vk-document')) {
      b.spa_article_at = performance.now();
    }
    if (b.hydrated_ms === null && document.documentElement?.dataset.hydrated === 'true') {
      b.hydrated_ms = performance.now();
    }
  };
  new MutationObserver(checkDom).observe(document, {
    childList: true, subtree: true, attributes: true, attributeFilter: ['data-hydrated'],
  });
  document.addEventListener('DOMContentLoaded', checkDom, { once: true });
  checkDom();
})()`;

// #274: release guest Reader benchmark + native reading checks on representative & 200k corpus.
export async function readerLongDocumentBudget(page, { args, check, chromePid }) {
  if (!/^http:\/\/127\.0\.0\.1:\d+$/.test(args.base)) throw new Error('#274 lab requires loopback scratch App');
  const dir = dirname(args.state);
  const fixtures = JSON.parse(readFileSync(join(dir, 'fixtures.json'), 'utf8'));
  const tool = (name, ...argv) => execFileSync(name, argv, { encoding: 'utf8' }).trim();
  const ready = "document.documentElement.dataset.hydrated === 'true'";
  const frames = 'new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))';
  const COLD_RUNS = Number(process.env.VINK_READER_COLD_RUNS ?? 5);
  const WARM_RUNS = Number(process.env.VINK_READER_WARM_RUNS ?? 5);
  const MOBILE_RUNS = Number(process.env.VINK_READER_MOBILE_RUNS ?? 3);
  const SPA_CYCLES = Number(process.env.VINK_READER_SPA_CYCLES ?? 5);
  const KEY_CASES = new Set(['ordinary_essay', 'ordinary_long_story', 'poem_tabs-200000', 'tiny_blocks-200000']);

  const results = {
    issue: 274,
    status: 'RUNNING',
    source_sha: tool('git', 'rev-parse', 'HEAD'),
    dirty: tool('git', 'status', '--porcelain'),
    environment: {
      browser: await page.cdp.send('Browser.getVersion'),
      platform: process.platform,
      arch: process.arch,
      cpu_model: cpus()[0]?.model ?? 'unknown',
      total_ram_bytes: totalmem(),
      node: process.version,
      rustc: tool('rustc', '--version'),
      wasm_bindgen: tool('wasm-bindgen', '--version'),
      build_profile: args['build-profile'] ?? 'unknown',
      viewer: 'guest (AnonymousIdentity; no fixture principal)',
      network: 'loopback / unthrottled HTTP/1.1',
      bundle_artifacts: measureBundleArtifacts('target/site/pkg'),
      sampling: {
        ssr_http_runs: 5,
        cold_desktop_runs: COLD_RUNS,
        warm_reload_runs: WARM_RUNS,
        mobile_viewport_4x_cpu_runs: MOBILE_RUNS,
        spa_repeated_cycles: SPA_CYCLES,
      },
    },
    ssr_http: {},
    cold_desktop: {},
    cold_mobile_4x: {},
    warm_reload: {},
    spa_repeated: {},
    layout_paint_probe: {},
    native_checks: [],
    responsive_matrix: [],
    no_js_checks: [],
    limitations: [
      `Desktop Chrome headless via CDP on loopback (${process.platform} ${process.arch}); physical mobile hardware, Safari, Firefox, OS screen readers and production networks are untested.`,
      'Mobile sensitivity probe uses 390x844 CSS viewport with CDP 4x CPU throttle; CDP throttle is a lab proxy, not an Android/iOS SLA.',
      '200% text scale uses root html font-size 200% (32px), not native browser zoom.',
      'Chrome OS process-tree RSS from ps may double-count shared pages across processes; V8 heap (Runtime.getHeapUsage) and WASM linear memory (WebAssembly.Memory.buffer.byteLength) are recorded separately.',
      'Cold samples clear Chrome HTTP cache per run; OS page cache and PostgreSQL remain warm.',
    ],
  };
  const flush = () => writeFileSync(join(dir, 'reader-budget.json'), JSON.stringify(results, null, 2));
  const recordCheck = (name, ok, detail = null) => {
    results.native_checks.push({ name, ok, ...(detail ? { detail } : {}) });
    check(ok, name);
  };

  const observer = await page.send('Page.addScriptToEvaluateOnNewDocument', { source: READER_NEW_DOC_OBSERVER });
  await page.send('Performance.enable');
  await page.send('Network.enable');

  const transfer = [];
  const inflight = new Map();
  const netListener = event => {
    if (event.sessionId !== page.sessionId) return;
    if (event.method === 'Network.responseReceived') {
      inflight.set(event.params.requestId, {
        type: event.params.type,
        url: new URL(event.params.response.url).pathname,
        status: event.params.response.status,
        fromDiskCache: !!event.params.response.fromDiskCache,
      });
    } else if (event.method === 'Network.loadingFinished' && inflight.has(event.params.requestId)) {
      transfer.push({ ...inflight.get(event.params.requestId), encodedDataLength: event.params.encodedDataLength });
      inflight.delete(event.params.requestId);
    }
  };
  page.cdp.listeners.push(netListener);

  const summarizeLoadSamples = samples => ({
    count: samples.length,
    ttfb_ms: distribution(samples.map(s => s.ttfb_ms)),
    response_end_ms: distribution(samples.map(s => s.response_end_ms)),
    fcp_ms: distribution(samples.map(s => s.fcp_ms)),
    article_in_dom_ms: distribution(samples.map(s => s.article_in_dom_ms)),
    dom_content_loaded_ms: distribution(samples.map(s => s.dom_content_loaded_ms)),
    hydrated_ms: distribution(samples.map(s => s.hydrated_ms)),
    hydration_after_response_ms: distribution(samples.map(s => s.hydration_after_response_ms)),
    ready_wall_ms: distribution(samples.map(s => s.ready_wall_ms)),
    doc_transfer_bytes: distribution(samples.map(s => s.doc_transfer_bytes)),
    total_transfer_bytes: distribution(samples.map(s => s.total_transfer_bytes)),
    long_tasks_total_ms: distribution(samples.map(s => s.long_tasks_total_ms)),
    long_tasks_max_ms: distribution(samples.map(s => s.long_tasks_max_ms)),
    long_tasks_post_response_ms: distribution(samples.map(s => s.long_tasks_post_response_ms)),
    layout_ms: distribution(samples.map(s => s.perf_delta.LayoutDuration)),
    recalc_style_ms: distribution(samples.map(s => s.perf_delta.RecalcStyleDuration)),
    script_ms: distribution(samples.map(s => s.perf_delta.ScriptDuration)),
    task_ms: distribution(samples.map(s => s.perf_delta.TaskDuration)),
    dom_elements: distribution(samples.map(s => s.dom_elements)),
    dom_paragraphs: distribution(samples.map(s => s.dom_paragraphs)),
    dom_doc_comments: distribution(samples.map(s => s.dom_doc_comments)),
    dom_nodes_counter: distribution(samples.map(s => s.dom_counters?.nodes)),
    js_event_listeners: distribution(samples.map(s => s.dom_counters?.jsEventListeners)),
    v8_heap_used_bytes: distribution(samples.map(s => s.v8_heap?.usedSize)),
    wasm_linear_memory_bytes: distribution(samples.map(s => s.wasm_linear_memory_bytes)),
    chrome_rss_total_kib: distribution(samples.map(s => s.chrome_rss?.total_kib)),
    chrome_rss_max_child_kib: distribution(samples.map(s => s.chrome_rss?.max_child_kib)),
  });

  async function measureSingleNavigation(fixture, { clearCache }) {
    await page.goto('about:blank');
    await page.send('HeapProfiler.collectGarbage').catch(() => {});
    if (clearCache) await page.send('Network.clearBrowserCache');
    transfer.length = 0;
    inflight.clear();
    const beforePerf = await perfMetricsMs(page);
    const start = performance.now();
    await page.goto(`${args.base}/tac-pham/${fixture.work_id}`);
    await page.waitFor(`${ready} && !!document.querySelector('.vk-reader .vk-document')`, `${fixture.case} reader ready`, 180000);
    await page.eval(`document.fonts.ready.then(() => ${frames})`);
    const readyWallMs = performance.now() - start;
    const afterPerf = await perfMetricsMs(page);
    const snap = await page.eval(`(() => {
      const nav = performance.getEntriesByType('navigation')[0];
      const b = window.__vinkReaderBudget || {};
      const body = document.querySelector('.vk-reader .vk-document');
      const scripts = [...document.scripts].filter(s => !s.src);
      const byteLen = s => new TextEncoder().encode(s).length;
      const walker = document.createTreeWalker(body, NodeFilter.SHOW_COMMENT);
      let docComments = 0;
      while (walker.nextNode()) docComments++;
      const lts = b.long_tasks || [];
      const respEnd = nav ? nav.responseEnd : 0;
      const postLts = lts.filter(e => e.start_ms + e.duration_ms > respEnd);
      const postSum = postLts.reduce((acc, e) => acc + Math.max(0, (e.start_ms + e.duration_ms) - Math.max(e.start_ms, respEnd)), 0);
      const wasmMem = (b.wasm_memories || []).reduce((acc, m) => acc + (m?.buffer?.byteLength || 0), 0);
      return {
        ttfb_ms: nav ? nav.responseStart - nav.requestStart : null,
        response_end_ms: nav ? nav.responseEnd : null,
        dom_content_loaded_ms: nav ? nav.domContentLoadedEventEnd : null,
        fcp_ms: b.fcp_ms,
        article_in_dom_ms: b.article_in_dom_ms,
        hydrated_ms: b.hydrated_ms,
        hydration_after_response_ms: (b.hydrated_ms !== null && nav) ? (b.hydrated_ms - nav.responseEnd) : null,
        long_tasks_count: lts.length,
        long_tasks_total_ms: lts.reduce((a, e) => a + e.duration_ms, 0),
        long_tasks_max_ms: lts.length ? Math.max(...lts.map(e => e.duration_ms)) : 0,
        long_tasks_post_response_count: postLts.length,
        long_tasks_post_response_ms: postSum,
        cls: (b.layout_shifts || []).filter(e => !e.had_recent_input).reduce((a, e) => a + e.value, 0),
        inline_script_bytes: scripts.reduce((a, s) => a + byteLen(s.textContent), 0),
        hydration_resource_script_bytes: scripts.filter(s => s.textContent.includes('__RESOLVED_RESOURCES')).reduce((a, s) => a + byteLen(s.textContent), 0),
        dom_elements: document.querySelectorAll('*').length,
        dom_paragraphs: body.querySelectorAll('p').length,
        dom_chunks: body.querySelectorAll('.vk-doc-chunk').length,
        dom_doc_comments: docComments,
        body_text_length: body.textContent.length,
        revision: document.querySelector('#reader-paper')?.dataset.revision ?? null,
        wasm_linear_memory_bytes: wasmMem,
        guest_shell: !document.querySelector('meta[name=vink-local-discussion-fixture]'),
      };
    })()`);
    check(snap.guest_shell && snap.revision === fixture.revision_id, `${fixture.case}: guest shell and exact revision`);
    if (fixture.document.format === 'default') {
      check(snap.dom_paragraphs === fixture.expected_blocks, `${fixture.case}: exact paragraph count (${snap.dom_paragraphs} === ${fixture.expected_blocks})`);
    }
    const docTransfer = transfer.filter(t => t.type === 'Document').reduce((a, t) => a + t.encodedDataLength, 0);
    const totalTransfer = transfer.reduce((a, t) => a + t.encodedDataLength, 0);
    return {
      ready_wall_ms: Number(readyWallMs.toFixed(3)),
      ...snap,
      doc_transfer_bytes: docTransfer,
      total_transfer_bytes: totalTransfer,
      perf_delta: deltaMetrics(afterPerf, beforePerf),
      dom_counters: await page.send('Memory.getDOMCounters'),
      v8_heap: await page.send('Runtime.getHeapUsage'),
      chrome_rss: chromeTreeRssKiB(chromePid),
    };
  }

  try {
    // 1. Direct loopback SSR HTTP time + raw/compressed HTML bytes (5 samples each)
    console.log('#274 1/6: direct HTTP SSR timing and byte budgets...');
    for (const fixture of fixtures) {
      const times = [];
      let htmlBuf = null;
      for (let i = 0; i < 5; i++) {
        const t0 = performance.now();
        const res = await fetch(`${args.base}/tac-pham/${fixture.work_id}`, { headers: { Accept: 'text/html' } });
        htmlBuf = Buffer.from(await res.arrayBuffer());
        const dt = performance.now() - t0;
        check(res.status === 200 && res.headers.get('cache-control') === 'no-store', `${fixture.case}: HTTP SSR 200 no-store`);
        times.push(dt);
      }
      const htmlText = htmlBuf.toString('utf8');
      const htmlNormalized = htmlText.replaceAll('<!>', '');
      check(htmlText.includes(`data-revision="${fixture.revision_id}"`), `${fixture.case}: SSR HTML carries exact revision`);
      if (fixture.case === 'boundary_probe') {
        check(htmlNormalized.includes('PROBE_START_0001') && htmlNormalized.includes('PROBE_END_0320') && !htmlText.includes('<script>&amp;'),
          'boundary_probe SSR contains full escaped text');
      }
      if (fixture.case === 'ordinary_markdown') {
        check(htmlText.includes('id="muc-1"') && htmlText.includes('id="muc-2"') && htmlNormalized.includes('&lt;script&gt;alert(1)&lt;/script&gt;'),
          'ordinary_markdown SSR contains headings and inert raw HTML');
      }
      results.ssr_http[fixture.case] = {
        category: fixture.category,
        format: fixture.document.format,
        expected_blocks: fixture.expected_blocks,
        source_utf8_bytes: Buffer.byteLength(fixture.document.source),
        reader_api_bytes: fixture.reader_api_bytes,
        in_process_ssr_ms: distribution(fixture.in_process_ssr_ms),
        http_ssr_ms: distribution(times),
        html_bytes: measureCompressedBytes(htmlBuf),
      };
      flush();
    }

    // 2. Cold Desktop (1440x900, 1x CPU) across all fixtures
    console.log('#274 2/6: cold desktop (1440x900) SSR + hydration + DOM + memory...');
    await page.viewport(1440, 900);
    for (const fixture of fixtures) {
      const samples = [];
      for (let i = 0; i < COLD_RUNS; i++) {
        samples.push(await measureSingleNavigation(fixture, { clearCache: true }));
      }
      results.cold_desktop[fixture.case] = {
        summary: summarizeLoadSamples(samples),
        samples,
      };
      console.log(`  cold ${fixture.case}: ssr=${results.ssr_http[fixture.case].http_ssr_ms.median.toFixed(1)}ms html=${results.ssr_http[fixture.case].html_bytes.raw}B fcp=${results.cold_desktop[fixture.case].summary.fcp_ms.median?.toFixed(1)}ms hyd=${results.cold_desktop[fixture.case].summary.hydration_after_response_ms.median?.toFixed(1)}ms wall=${results.cold_desktop[fixture.case].summary.ready_wall_ms.median?.toFixed(1)}ms dom=${results.cold_desktop[fixture.case].summary.dom_elements.median} nodes=${results.cold_desktop[fixture.case].summary.dom_nodes_counter.median}`);
      flush();
    }

    // 3. Warm reload (warm HTTP bundle cache, fresh HTML) on key cases
    console.log('#274 3/6: warm reload (cached bundle, fresh SSR HTML) on key cases...');
    for (const fixture of fixtures.filter(f => KEY_CASES.has(f.case))) {
      // Prime bundle cache once before measured runs
      await measureSingleNavigation(fixture, { clearCache: false });
      const samples = [];
      for (let i = 0; i < WARM_RUNS; i++) {
        samples.push(await measureSingleNavigation(fixture, { clearCache: false }));
      }
      results.warm_reload[fixture.case] = { summary: summarizeLoadSamples(samples), samples };
      flush();
    }

    // 4. Mobile viewport (390x844, 4x CDP CPU throttle) cold lab sensitivity probe on key cases
    console.log('#274 4/6: mobile viewport (390x844, 4x CDP CPU throttle) lab probe...');
    await page.viewport(390, 844);
    await page.send('Emulation.setCPUThrottlingRate', { rate: 4 });
    try {
      for (const fixture of fixtures.filter(f => KEY_CASES.has(f.case))) {
        const samples = [];
        for (let i = 0; i < MOBILE_RUNS; i++) {
          samples.push(await measureSingleNavigation(fixture, { clearCache: true }));
        }
        results.cold_mobile_4x[fixture.case] = { summary: summarizeLoadSamples(samples), samples };
        console.log(`  mobile-4x ${fixture.case}: fcp=${results.cold_mobile_4x[fixture.case].summary.fcp_ms.median?.toFixed(1)}ms hyd=${results.cold_mobile_4x[fixture.case].summary.hydration_after_response_ms.median?.toFixed(1)}ms wall=${results.cold_mobile_4x[fixture.case].summary.ready_wall_ms.median?.toFixed(1)}ms layout=${results.cold_mobile_4x[fixture.case].summary.layout_ms.median?.toFixed(1)}ms`);
        flush();
      }
    } finally {
      await page.send('Emulation.setCPUThrottlingRate', { rate: 1 });
      await page.viewport(1440, 900);
    }

    // 5. Warm SPA navigation + Repeated navigation (5 cycles Explore <-> Reader) + Layout/paint isolation
    console.log('#274 5/6: warm SPA repeated navigation and layout/paint isolation...');
    for (const fixture of fixtures.filter(f => KEY_CASES.has(f.case))) {
      await page.goto('about:blank');
      await page.goto(`${args.base}/`);
      await page.waitFor(`${ready} && !!document.querySelector('#work-${fixture.work_id} .vk-public-row__link')`, `explore link for ${fixture.case}`, 60000);
      const timeOrigin = await page.eval('performance.timeOrigin');
      const cycles = [];
      for (let c = 0; c < SPA_CYCLES; c++) {
        await page.eval(`(() => {
          const b = window.__vinkReaderBudget;
          b.spa_click_at = performance.now();
          b.spa_article_at = null;
          window.__spaLtStart = b.long_tasks.length;
        })()`);
        const beforePerf = await perfMetricsMs(page);
        const navStart = performance.now();
        await page.click(`#work-${fixture.work_id} .vk-public-row__link`);
        await page.waitFor(`location.pathname === '/tac-pham/${fixture.work_id}' && !!document.querySelector('.vk-reader .vk-document')`, `SPA open ${fixture.case} #${c}`, 180000);
        await page.eval(frames);
        const settleMs = performance.now() - navStart;
        const afterPerf = await perfMetricsMs(page);
        const openSnap = await page.eval(`(() => {
          const b = window.__vinkReaderBudget;
          const lts = b.long_tasks.slice(window.__spaLtStart || 0);
          return {
            same_document: performance.timeOrigin === ${timeOrigin},
            click_to_article_ms: b.spa_article_at !== null ? (b.spa_article_at - b.spa_click_at) : null,
            long_tasks_count: lts.length,
            long_tasks_ms: lts.reduce((a, e) => a + e.duration_ms, 0),
            dom_elements: document.querySelectorAll('*').length,
            dom_paragraphs: document.querySelectorAll('.vk-document p').length,
            wasm_linear_memory_bytes: (b.wasm_memories || []).reduce((a, m) => a + (m?.buffer?.byteLength || 0), 0),
          };
        })()`);
        check(openSnap.same_document, `${fixture.case} cycle ${c}: stayed in same SPA document`);
        const openCounters = await page.send('Memory.getDOMCounters');
        const openHeap = await page.send('Runtime.getHeapUsage');
        const openRss = chromeTreeRssKiB(chromePid);

        // Return to Explore via #reader-return
        const retStart = performance.now();
        await page.click('#reader-return');
        await page.waitFor(`location.pathname === '/' && !!document.querySelector('#work-${fixture.work_id}')`, `SPA return ${fixture.case} #${c}`, 120000);
        await page.eval(frames);
        const returnMs = performance.now() - retStart;
        await page.send('HeapProfiler.collectGarbage').catch(() => {});
        const retCounters = await page.send('Memory.getDOMCounters');
        const retHeap = await page.send('Runtime.getHeapUsage');
        const retWasm = await page.eval(`(window.__vinkReaderBudget?.wasm_memories || []).reduce((a, m) => a + (m?.buffer?.byteLength || 0), 0)`);
        const retRss = chromeTreeRssKiB(chromePid);
        cycles.push({
          cycle: c,
          settle_ms: Number(settleMs.toFixed(3)),
          return_ms: Number(returnMs.toFixed(3)),
          ...openSnap,
          perf_delta: deltaMetrics(afterPerf, beforePerf),
          dom_counters_open: openCounters,
          v8_heap_open: openHeap,
          chrome_rss_open: openRss,
          dom_counters_after_return: retCounters,
          v8_heap_after_return: retHeap,
          wasm_linear_memory_after_return: retWasm,
          chrome_rss_after_return: retRss,
        });
      }
      results.spa_repeated[fixture.case] = {
        cycles,
        summary: {
          click_to_article_ms: distribution(cycles.map(x => x.click_to_article_ms)),
          settle_ms: distribution(cycles.map(x => x.settle_ms)),
          return_ms: distribution(cycles.map(x => x.return_ms)),
          long_tasks_ms: distribution(cycles.map(x => x.long_tasks_ms)),
          layout_ms: distribution(cycles.map(x => x.perf_delta.LayoutDuration)),
          recalc_style_ms: distribution(cycles.map(x => x.perf_delta.RecalcStyleDuration)),
          script_ms: distribution(cycles.map(x => x.perf_delta.ScriptDuration)),
          dom_nodes_after_return: cycles.map(x => x.dom_counters_after_return?.nodes),
          v8_heap_after_return: cycles.map(x => x.v8_heap_after_return?.usedSize),
          wasm_bytes_after_return: cycles.map(x => x.wasm_linear_memory_after_return),
          chrome_rss_after_return_kib: cycles.map(x => x.chrome_rss_after_return?.total_kib),
        },
      };
      flush();
    }

    // Layout / paint isolation probe on ordinary_long_story and tiny_blocks-200000
    for (const caseName of ['ordinary_long_story', 'tiny_blocks-200000']) {
      const fixture = fixtures.find(f => f.case === caseName);
      await page.viewport(1440, 900);
      await page.goto('about:blank');
      await page.goto(`${args.base}/tac-pham/${fixture.work_id}`);
      await page.waitFor(`${ready} && !!document.querySelector('.vk-reader .vk-document')`, `layout probe ${caseName}`, 180000);
      await page.eval(frames);

      const measureAction = async (fn) => {
        const before = await perfMetricsMs(page);
        const t0 = performance.now();
        await fn();
        await page.eval(frames);
        const wall = performance.now() - t0;
        const after = await perfMetricsMs(page);
        return { wall_ms: Number(wall.toFixed(3)), ...deltaMetrics(after, before) };
      };

      const scrollProbe = await measureAction(async () => {
        for (const frac of [0.25, 0.5, 0.75, 1.0, 0]) {
          await page.eval(`window.scrollTo(0, Math.floor((document.documentElement.scrollHeight - innerHeight) * ${frac}))`);
          await page.eval(frames);
        }
      });
      const font200Probe = await measureAction(async () => {
        await page.eval(`document.documentElement.style.fontSize = '200%'`);
      });
      const font100Probe = await measureAction(async () => {
        await page.eval(`document.documentElement.style.fontSize = ''`);
      });
      const resize390Probe = await measureAction(async () => {
        await page.viewport(390, 844);
      });
      const resize1440Probe = await measureAction(async () => {
        await page.viewport(1440, 900);
      });
      results.layout_paint_probe[caseName] = {
        scroll_sweep: scrollProbe,
        font_scale_200: font200Probe,
        font_scale_100: font100Probe,
        resize_390: resize390Probe,
        resize_1440: resize1440Probe,
      };
      flush();
    }

    // 6. AC-03 & AC-04 Native reading functional checks, responsive matrix, and No-JS SSR
    console.log('#274 6/6: AC-03 native reading checks, responsive matrix, and No-JS SSR...');
    await page.cdp.send('Browser.grantPermissions', {
      origin: args.base,
      permissions: ['clipboardReadWrite', 'clipboardSanitizedWrite'],
    });
    const probeFix = fixtures.find(f => f.case === 'boundary_probe');
    const mdFix = fixtures.find(f => f.case === 'ordinary_markdown');
    const poemFix = fixtures.find(f => f.case === 'poem_tabs-200000');
    const tinyFix = fixtures.find(f => f.case === 'tiny_blocks-200000');

    // 6a. Exact text / poetry / Unicode / emoji SHA-256 parity on boundary_probe, poem_tabs-200000, tiny_blocks-200000
    for (const fix of [probeFix, poemFix, tinyFix]) {
      await page.viewport(1440, 900);
      await page.goto(`${args.base}/tac-pham/${fix.work_id}`);
      await page.waitFor(`${ready} && !!document.querySelector('.vk-reader .vk-document')`, `parity ${fix.case}`, 180000);
      const expectedText = paragraphs(fix.document).map(b => b.lines.join('\n')).join('\n\n');
      const expectedSha = createHash('sha256').update(expectedText, 'utf8').digest('hex');
      const actualSha = await page.eval(`(async () => {
        const text = Array.from(document.querySelectorAll('.vk-document p'), p => p.textContent).join('\\n\\n');
        const buf = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text));
        return Array.from(new Uint8Array(buf), b => b.toString(16).padStart(2, '0')).join('');
      })()`);
      recordCheck(`${fix.case}: exact rendered text SHA-256 matches source projection`, actualSha === expectedSha);
    }

    // 6b. Boundary probe: cross-boundary selection/copy, Find in Page, Print, Fragment/Back, Keyboard, Accessibility
    await page.viewport(1440, 900);
    await page.goto(`${args.base}/`);
    await page.waitFor(`${ready} && !!document.querySelector('#work-${probeFix.work_id} .vk-public-row__link')`, 'explore before probe');
    await page.click(`#work-${probeFix.work_id} .vk-public-row__link`);
    await page.waitFor(`location.pathname === '/tac-pham/${probeFix.work_id}' && document.querySelectorAll('.vk-document p').length === 320`, 'probe mounted via SPA');
    await page.eval(frames);

    // Compare both browser outputs with the fixture, including interior tabs and indentation.
    const probeParagraphs = paragraphs(probeFix.document).map(block => block.lines.join('\n'));
    const tinyParagraphs = paragraphs(tinyFix.document).map(block => block.lines.join('\n'));
    // Browsers insert platform-dependent line breaks between block elements when copying.
    const selectionText = text => text.replace(/\r\n?/g, '\n').replace(/\n+/g, '\n');

    for (const [label, startIdx, endIdx] of [['para_48_52', 47, 51], ['para_98_102', 97, 101]]) {
      const selected = await page.eval(`(() => {
        const ps = document.querySelectorAll('.vk-document p');
        ps[${startIdx}].scrollIntoView({ block: 'center' });
        const r = document.createRange();
        r.setStart(ps[${startIdx}].firstChild, 0);
        const endNode = ps[${endIdx}].lastChild;
        r.setEnd(endNode, endNode.textContent.length);
        const sel = getSelection();
        sel.removeAllRanges();
        sel.addRange(r);
        return sel.toString();
      })()`);
      await page.eval(frames);
      const copyKey = { key: 'c', code: 'KeyC', modifiers: page.mod, windowsVirtualKeyCode: 67 };
      await page.send('Input.dispatchKeyEvent', { ...copyKey, type: 'rawKeyDown', commands: ['copy'] });
      await page.send('Input.dispatchKeyEvent', { ...copyKey, type: 'keyUp' });
      const copied = await page.eval('navigator.clipboard.readText()');
      const expected = selectionText(probeParagraphs.slice(startIdx, endIdx + 1).join('\n'));
      recordCheck(`boundary_probe ${label}: cross-paragraph/chunk selection & clipboard copy`,
        selectionText(selected) === expected && selectionText(copied) === expected,
        { selected_chars: selected.length, copied_chars: copied.length });
    }
    await page.eval('getSelection().removeAllRanges(); window.scrollTo(0, 0);');
    await page.eval(frames);

    // Native Find in Page (start, middle, end — far off-screen)
    for (const needle of ['PROBE_START_0001', 'PROBE_MARK_0150', 'PROBE_END_0320']) {
      await page.eval('getSelection().removeAllRanges(); window.scrollTo(0, 0);');
      await page.eval(frames);
      const found = await page.eval(`window.find(${JSON.stringify(needle)}, false, false, true)`);
      const selText = await page.eval('getSelection().toString()');
      recordCheck(`boundary_probe: native window.find("${needle}")`, found && selText === needle);
    }

    // Print media + real printToPDF
    await page.send('Emulation.setEmulatedMedia', { media: 'print' });
    await page.eval(frames);
    const printVisible = await page.eval(`(() => {
      const chunks = [...document.querySelectorAll('.vk-document .vk-doc-chunk')];
      const ps = document.querySelectorAll('.vk-document p');
      return ps.length === 320 && chunks.every(c => getComputedStyle(c).contentVisibility === 'visible');
    })()`);
    const pdf = await page.send('Page.printToPDF', { printBackground: false });
    const pdfBuffer = Buffer.from(pdf.data, 'base64');
    writeFileSync(join(dir, 'boundary-probe.pdf'), pdfBuffer);
    const pdfBytes = pdfBuffer.length;
    await page.send('Emulation.setEmulatedMedia', { media: 'screen' });
    recordCheck('boundary_probe: print media disables containment and generates non-empty PDF', printVisible && pdfBytes > 1000, { pdf_bytes: pdfBytes });

    // Fragment (#feedback-region) + scroll + Keyboard (Tab, Home, End) + Back to Explore
    await page.eval("location.hash = 'feedback-region'");
    await page.eval(frames);
    const fragExposed = await page.eval("Math.abs(document.querySelector('#feedback-region').getBoundingClientRect().top) < innerHeight && window.scrollY > 500");
    recordCheck('boundary_probe: fragment navigation scrolls past long document to #feedback-region', fragExposed);

    // Check visual vertical spacing continuity across paragraph/chunk boundaries (<= 1px seam delta)
    const spacingSeam = await page.eval(`(() => {
      const ps = document.querySelectorAll('.vk-document p');
      ps[99].scrollIntoView({ block: 'center' });
      const intra = ps[99].getBoundingClientRect().top - ps[98].getBoundingClientRect().bottom;
      const across = ps[100].getBoundingClientRect().top - ps[99].getBoundingClientRect().bottom;
      return { intra: Number(intra.toFixed(2)), across: Number(across.toFixed(2)), delta: Number(Math.abs(across - intra).toFixed(2)) };
    })()`);
    recordCheck('boundary_probe: vertical rhythm across chunk boundary matches intra-chunk spacing', spacingSeam.delta <= 1, spacingSeam);

    await page.eval('window.scrollTo(0, 0); document.querySelector("#reader-return").focus();');
    await page.eval(frames);
    const focusedReturn = await page.eval("document.activeElement?.id === 'reader-return'");
    await page.key('Tab');
    const tabbedForward = await page.eval("document.activeElement !== document.querySelector('#reader-return') && !!document.activeElement");
    await page.eval('document.querySelector("#noi-dung").focus(); window.scrollTo(0, 0);');
    await page.eval(frames);
    await page.send('Input.dispatchKeyEvent', { type: 'keyDown', key: ' ', code: 'Space', text: ' ', windowsVirtualKeyCode: 32, nativeVirtualKeyCode: 32 });
    await page.send('Input.dispatchKeyEvent', { type: 'keyUp', key: ' ', code: 'Space', windowsVirtualKeyCode: 32, nativeVirtualKeyCode: 32 });
    await page.eval(`new Promise(r => setTimeout(() => requestAnimationFrame(() => requestAnimationFrame(r)), 150))`);
    const scrolledByKey = await page.eval('window.scrollY > 100');
    recordCheck('boundary_probe: keyboard focus traversal and Space page-scroll', focusedReturn && tabbedForward && scrolledByKey,
      { focusedReturn, tabbedForward, scrollY: await page.eval('window.scrollY') });

    // Accessibility tree check on #reader-paper
    const axTree = await page.send('Accessibility.getFullAXTree', { depth: 8 });
    const axNodes = axTree.nodes ?? [];
    const hasArticle = axNodes.some(n => n.role?.value === 'article');
    const hasHeading = axNodes.some(n => n.role?.value === 'heading' && String(n.name?.value ?? '').includes('Kiểm ranh giới đọc bản địa'));
    const {root} = await page.send('DOM.getDocument');
    const {nodeId} = await page.send('DOM.querySelector', {
      nodeId: root.nodeId, selector: '.vk-document > p:last-child, .vk-document > .vk-doc-chunk:last-child > p:last-child',
    });
    const {nodes: [paragraph]} = await page.send('Accessibility.getPartialAXTree', {nodeId, fetchRelatives: false});
    const hasParagraph = paragraph?.role?.value === 'paragraph' && !paragraph.ignored;
    recordCheck('boundary_probe: AX tree exposes article, H1 heading, and paragraph semantics', hasArticle && hasHeading && hasParagraph,
      { ax_nodes: axNodes.length, hasArticle, hasHeading, hasParagraph });

    // History Back returns cleanly to Explore (note: we pushed #feedback-region hash, so back twice or once)
    await page.eval('history.back()');
    await page.eval(frames);
    await page.eval('history.back()');
    await page.waitFor("location.pathname === '/' && !!document.querySelector('.vk-public-row')", 'history.back returns to Explore');
    recordCheck('boundary_probe: history.back() returns to Explore cleanly', true);

    // 6c. Markdown regression: headings, fragment #muc-2, inert raw HTML, Print PDF
    await page.goto(`${args.base}/tac-pham/${mdFix.work_id}#muc-2`);
    await page.waitFor(`${ready} && !!document.querySelector('.vk-document.vk-markdown #muc-2')`, 'markdown loaded with fragment');
    await page.eval(frames);
    const mdOk = await page.eval(`(() => {
      const doc = document.querySelector('.vk-document.vk-markdown');
      const h1s = document.querySelectorAll('#reader-paper h1');
      const h2 = document.querySelector('#muc-2');
      return h1s.length === 1 && h1s[0].id === 'muc-1' && !!h2
        && doc.textContent.includes('<script>alert(1)</script>')
        && !doc.querySelector('script');
    })()`);
    recordCheck('ordinary_markdown: single H1, #muc-2 anchor, inert raw HTML preserved', mdOk);

    // 6d. Native Find on 200k-char poem_tabs-200000 (end stanza) + cross-boundary selection/copy & print on 200k-paragraph tiny_blocks-200000
    await page.viewport(1440, 900);
    await page.goto(`${args.base}/tac-pham/${poemFix.work_id}`);
    await page.waitFor(`${ready} && document.querySelectorAll('.vk-document p').length === ${poemFix.expected_blocks}`, 'poem_tabs-200000 for find check', 180000);
    await page.eval('getSelection().removeAllRanges(); window.scrollTo(0, 0);');
    await page.eval(frames);
    const lastPoemLine = paragraphs(poemFix.document).at(-1).lines.at(-1).trim().slice(0, 32);
    const foundPoemEnd = await page.eval(`window.find(${JSON.stringify(lastPoemLine)}, false, false, true)`);
    recordCheck('poem_tabs-200000: native window.find reaches final stanza (~200k chars)', foundPoemEnd);

    await page.goto(`${args.base}/tac-pham/${tinyFix.work_id}`);
    await page.waitFor(`${ready} && document.querySelectorAll('.vk-document p').length === 200000`, 'tiny_blocks-200000 for native checks', 180000);
    await page.eval(frames);
    for (const [label, sIdx, eIdx] of [['para_199_203', 198, 202], ['para_99999_100003', 99998, 100002]]) {
      const tinySel = await page.eval(`(() => {
        const ps = document.querySelectorAll('.vk-document p');
        ps[${sIdx}].scrollIntoView({ block: 'center' });
        const r = document.createRange();
        r.setStart(ps[${sIdx}].firstChild, 0);
        r.setEnd(ps[${eIdx}].firstChild, ps[${eIdx}].firstChild.textContent.length);
        const sel = getSelection();
        sel.removeAllRanges();
        sel.addRange(r);
        return sel.toString();
      })()`);
      await page.eval(frames);
      const tinyCopyKey = { key: 'c', code: 'KeyC', modifiers: page.mod, windowsVirtualKeyCode: 67 };
      await page.send('Input.dispatchKeyEvent', { ...tinyCopyKey, type: 'rawKeyDown', commands: ['copy'] });
      await page.send('Input.dispatchKeyEvent', { ...tinyCopyKey, type: 'keyUp' });
      const tinyCopied = await page.eval('navigator.clipboard.readText()');
      const expected = tinyParagraphs.slice(sIdx, eIdx + 1).join('\n');
      recordCheck(`tiny_blocks-200000 ${label}: cross-chunk selection & clipboard copy`,
        selectionText(tinySel) === expected && selectionText(tinyCopied) === expected);
    }
    await page.send('Emulation.setEmulatedMedia', { media: 'print' });
    await page.eval(frames);
    const tinyPrintVis = await page.eval(`[...document.querySelectorAll('.vk-document .vk-doc-chunk')].every(c => getComputedStyle(c).contentVisibility === 'visible')`);
    await page.send('Emulation.setEmulatedMedia', { media: 'screen' });
    recordCheck('tiny_blocks-200000: print media exposes all chunks as content-visibility: visible', tinyPrintVis);

    // 6e. Responsive & font scale matrix (320, 390, 834, 1024, 1440 x light/dark x 100%/200%) on boundary_probe & poem_tabs-200000
    for (const fix of [probeFix, poemFix]) {
      await page.goto(`${args.base}/tac-pham/${fix.work_id}`);
      await page.waitFor(`${ready} && !!document.querySelector('.vk-reader .vk-document')`, `matrix ${fix.case}`, 180000);
      for (const width of [320, 390, 834, 1024, 1440]) {
        await page.viewport(width, 900);
        for (const theme of ['light', 'dark']) {
          for (const scale of [100, 200]) {
            const cell = await page.eval(`(async () => {
              document.documentElement.dataset.theme = '${theme}';
              document.documentElement.style.fontSize = '${scale}%';
              await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
              const html = document.documentElement;
              const doc = document.querySelector('.vk-document');
              return {
                page_overflow: html.scrollWidth - html.clientWidth,
                doc_overflow: doc.scrollWidth - doc.clientWidth,
                font_px: parseFloat(getComputedStyle(html).fontSize),
              };
            })()`);
            const ok = cell.page_overflow <= 1 && cell.doc_overflow <= 1 && cell.font_px === (16 * scale) / 100;
            results.responsive_matrix.push({ case: fix.case, width, theme, scale, ok, ...cell });
            check(ok, `${fix.case} ${width}/${theme}/${scale}%: no horizontal overflow (${JSON.stringify(cell)})`);
          }
        }
      }
      await page.eval("document.documentElement.removeAttribute('data-theme'); document.documentElement.style.fontSize = ''");
    }
    await page.viewport(1440, 900);

    // 6f. JS-disabled SSR check on boundary_probe and tiny_blocks-200000
    await page.send('Network.setBlockedURLs', { urls: [`${args.base}/pkg/vink.js*`, `${args.base}/pkg/vink_bg.wasm*`] });
    await page.send('Emulation.setScriptExecutionDisabled', { value: true });
    try {
      for (const fix of [probeFix, tinyFix]) {
        await page.goto(`${args.base}/tac-pham/${fix.work_id}`);
        const noJs = await page.eval(`(() => {
          const doc = document.querySelector('.vk-reader .vk-document');
          const ps = doc ? doc.querySelectorAll('p') : [];
          return {
            hydrated: document.documentElement.dataset.hydrated === 'true',
            has_return: !!document.querySelector('#reader-return'),
            has_h1: !!document.querySelector('#reader-header h1'),
            paragraphs: ps.length,
            first_text: ps[0]?.textContent ?? '',
            last_text: ps[ps.length - 1]?.textContent ?? '',
          };
        })()`);
        const ok = !noJs.hydrated && noJs.has_return && noJs.has_h1 && noJs.paragraphs === fix.expected_blocks;
        results.no_js_checks.push({ case: fix.case, ok, ...noJs });
        check(ok, `${fix.case}: full SSR article renders with JavaScript disabled (${noJs.paragraphs} paragraphs)`);
      }
    } finally {
      await page.send('Emulation.setScriptExecutionDisabled', { value: false });
      await page.send('Network.setBlockedURLs', { urls: [] });
    }

    results.status = 'PASS';
    flush();
  } catch (error) {
    results.status = 'FAIL';
    results.error = error.message;
    flush();
    throw error;
  } finally {
    page.cdp.listeners = page.cdp.listeners.filter(l => l !== netListener);
    await page.send('Performance.disable').catch(() => {});
    await page.send('Page.removeScriptToEvaluateOnNewDocument', { identifier: observer.identifier }).catch(() => {});
  }
}
