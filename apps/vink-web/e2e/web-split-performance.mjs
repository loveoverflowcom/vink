// Paired standalone CSR qualification in the existing Chrome/xtask browser scenario.
import assert from 'node:assert/strict';
import { writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { distribution } from './web-perf-baseline.mjs';

const observer = `(() => {
  const m = window.__splitPerf = {heading:0, ready:0, longTasks:[]};
  new PerformanceObserver(records => m.longTasks.push(...records.getEntries()
    .map(e=>[e.startTime,e.duration]))).observe({type:'longtask',buffered:true});
  const nodes = new MutationObserver(() => {
    if (!m.heading && document.querySelector('main h1')?.textContent.trim()) m.heading=performance.now();
    if (!m.ready && document.querySelector('a.vk-public-row__link')) m.ready=performance.now();
    if (m.heading && m.ready) nodes.disconnect();
  });
  nodes.observe(document,{subtree:true,childList:true,attributes:true});
})()`;

async function configure(tab, cpu) {
  await tab.viewport(390,844);
  await tab.send('Emulation.setCPUThrottlingRate',{rate:cpu});
  await tab.send('Network.enable');
  await tab.send('Network.emulateNetworkConditions',{
    offline:false,latency:40,downloadThroughput:2500000,uploadThroughput:500000,
  });
  await tab.send('Page.addScriptToEvaluateOnNewDocument',{source:observer});
}

async function sample(tab, origin, state) {
  if (state==='warm') await tab.send('Page.reload');
  else await tab.send('Page.navigate',{url:origin+'/'});
  await tab.waitFor("window.__splitPerf?.ready > 0 && document.readyState === 'complete'", 'guest actionable');
  // Give buffered performance observers their delivery turn after the DOM milestone.
  await tab.eval('new Promise(resolve=>setTimeout(resolve,150))');
  return tab.eval(`(() => {
    const {heading,ready,longTasks}=window.__splitPerf;
    if (!(heading > 0 && ready >= heading)) throw Error('Invalid milestone order');
    const code=performance.getEntriesByType('resource').filter(e=>/\\.(wasm|js)$/.test(new URL(e.name).pathname));
    return {heading,ready,longMs:longTasks.reduce((t,[s,d])=>t+Math.max(0,Math.min(s+d,ready)-s),0),
      files:code.map(e=>[new URL(e.name).pathname,e.transferSize,e.encodedBodySize])};
  })()`);
}

// For a new document, include core in its closure. For client-side navigation only expect
// modules this document has not fetched yet. CodeMirror has a separate editor budget.
export function assertWasmClosure(requests, expected, label) {
  assert.deepEqual(requests.slice().sort(), expected.slice().sort(), label);
}

export async function splitJourney(page) {
  const source = await page.eval(`performance.getEntriesByType('resource')
    .map(entry => new URL(entry.name)).find(url => url.pathname.endsWith('/vink_bg.wasm'))?.href`);
  assert(source, 'standalone must have loaded core WASM');
  const linked = await page.eval(`performance.getEntriesByType('resource').some(
    entry => new URL(entry.name).pathname.endsWith('/__wasm_split.js'))`);
  const graph = linked ? await fetch(new URL('vink-split.json', source)).then(response => {
    assert(response.ok, 'standalone should serve its split manifest');
    return response.json();
  }) : null;
  const seen = new Set();
  return {
    async expect(label, domain) {
      const requests = await page.eval(`performance.getEntriesByType('resource')
        .map(entry => new URL(entry.name).pathname).filter(path => path.endsWith('.wasm'))`);
      const modules = requests.map(path => {
        assert.equal(path.slice(0, path.lastIndexOf('/') + 1), new URL('.', source).pathname,
          label + ' stays in the revision of its core');
        return path.split('/').pop();
      });
      seen.add('vink_bg.wasm');
      if (domain && graph) {
        assert(Array.isArray(graph.routes[domain]), label + ' requires a manifest closure for ' + domain);
        for (const dep of graph.routes[domain]) seen.add(dep + '.wasm');
      }
      assertWasmClosure(modules, [...seen], label);
    },
  };
}

const sampleCount = cpu => cpu === 4 ? 20 : 5;

export function readinessGate(rows) {
  const distributions = [];
  for (const cpu of [1, 4]) {
    for (const state of ['cold', 'warm', 'reopen']) {
      const group = rows.filter(row => row.cpu === cpu && row.state === state);
      const metrics = {};
      for (const metric of ['heading', 'ready', 'longMs', 'codeTransfer']) {
        const summary = variant => distribution(group.filter(row => row.variant === variant).map(row => row[metric]));
        const monolith = summary('monolith');
        const split = summary('split');
        const count = sampleCount(cpu);
        if (split.count !== count || monolith.count !== count) {
          throw Error(`Expected ${count} pairs for ${metric}, CPU ${cpu}, ${state}`);
        }
        if ((metric === 'heading' || metric === 'ready') &&
            (split.median > monolith.median * 1.10 + 100 || split.p95_lab > monolith.p95_lab * 1.15 + 100)) {
          throw Error(`Regression in ${metric}, CPU ${cpu}, ${state}: ${JSON.stringify({ monolith, split })}`);
        }
        metrics[metric] = { monolith, split };
      }
      distributions.push({ cpu, state, metrics });
    }
  }
  return distributions;
}

async function firstAndRepeatAuthor(tab) {
  const work = 'a.vk-public-row__link';
  await tab.click(work);
  await tab.waitFor("document.querySelector('.vk-document .vk-block')", 'Reader from Explore');
  const byline = '.vk-work-byline a[href^="/@"]';
  await tab.waitFor(`document.querySelector(${JSON.stringify(byline)})`, 'Reader author link');
  const journey = await splitJourney(tab);
  await journey.expect('Explore to Reader');
  const results = [];
  for (const visit of ['first', 'repeat']) {
    const start = await tab.eval('performance.now()');
    await tab.click(byline);
    await tab.waitFor("document.querySelector('#author-profile-heading')", visit + ' author heading');
    const ms = await tab.eval('performance.now()') - start;
    await journey.expect(visit + ' author route', 'author');
    results.push({ visit, ms });
    if (visit === 'first') {
      await tab.eval('history.back()');
      await tab.waitFor("document.querySelector('.vk-document .vk-block')", 'back to Reader');
    }
  }
  return results;
}

export async function measureStandalonePair(page, {args,openPage,reference}) {
  const origins = { monolith: new URL(reference), split: new URL(args.base) };
  for (const url of Object.values(origins)) {
    if (url.protocol!=='http:' || !['localhost','127.0.0.1','[::1]'].includes(url.hostname) ||
        url.pathname!=='/' || url.search || url.hash || url.username || url.password)
      throw Error('Expected two loopback fixture origins');
  }
  if(origins.monolith.origin===origins.split.origin) throw Error('Expected distinct fixture origins');
  const out=join(dirname(args.state),'wasm-split-performance.json');
  const rows = [];
  const author = [];
  for (const cpu of [1, 4]) for (let i = 0; i < sampleCount(cpu); i++) {
    for(const variant of (i%2?['split','monolith']:['monolith','split'])) {
      const {browserContextId}=await page.cdp.send('Target.createBrowserContext');
      try {
        let tab=await openPage(browserContextId);
        await configure(tab,cpu);
        for(const state of ['cold','warm','reopen']){
          if(state==='reopen'){
            const {targetInfo}=await tab.send('Target.getTargetInfo');
            tab=await openPage(browserContextId);
            await page.cdp.send('Target.closeTarget',{targetId:targetInfo.targetId});
            await configure(tab,cpu);
          }
          // A reload can briefly expose the old window. Remove its milestone first.
          if(state==='warm') await tab.eval('window.__splitPerf.ready=0');
          const result=await sample(tab,origins[variant].origin,state).catch(error=>{throw Error(`CPU ${cpu}, pair ${i+1}, ${variant} ${state}: ${error.message}`, {cause:error});});
          const lazy=result.files.filter(([path])=>/\/(?:split_|chunk_|vink-editor\.js)/.test(path));
          if(lazy.length) throw Error('Guest fetched deferred code: '+JSON.stringify(lazy));
          const linked=result.files.some(([path])=>path.endsWith('/__wasm_split.js'));
          if(linked!==(variant==='split')) throw Error('Artifact variant differs from requested fixture');
          const codeTransfer = result.files.reduce((sum, [, transferred]) => sum + transferred, 0);
          rows.push({ cpu, pair: i + 1, variant, state, codeTransfer, ...result });
        }
        for (const visit of await firstAndRepeatAuthor(tab)) {
          author.push({ cpu, pair: i + 1, variant, ...visit });
        }
      } finally { await page.cdp.send('Target.disposeBrowserContext',{browserContextId}); }
    }
  }
  writeFileSync(out, JSON.stringify({ rows, author }, null, 2));
  const readiness = readinessGate(rows);
  const authorReadiness = [1, 4].flatMap(cpu => ['first', 'repeat'].map(visit => {
    const summary = variant => distribution(author.filter(
      row => row.cpu === cpu && row.visit === visit && row.variant === variant,
    ).map(row => row.ms));
    return { cpu, visit, monolith: summary('monolith'), split: summary('split') };
  }));
  writeFileSync(out, JSON.stringify({ rows, author, readiness, authorReadiness }, null, 2));
  return { readiness, authorReadiness };
}
