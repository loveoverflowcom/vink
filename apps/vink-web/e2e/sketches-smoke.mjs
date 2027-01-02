// #1519: identical public destinations through SSR and the standalone document probe.
import { readFileSync } from 'node:fs';
import { inspectHead } from './public-head.mjs';

const { sketch_documents: vectors } = JSON.parse(readFileSync(
  new URL('../../../docs/architecture/canonical-urls-fixtures.json', import.meta.url)));
const head = '(' + inspectHead.toString() + ')';
const title = '#sketch-title';

export async function sketches(page, {args, check, csr = false}) {
  const base = args.base;
  for (const {input, location} of vectors) {
    for (const method of ['GET', 'HEAD']) {
      const response = await fetch(base + input, {headers: {accept:'text/html'}, method, redirect:'manual'});
      check(response.status === (location ? 301 : 200) && response.headers.get('location') === location
        && response.headers.get('cache-control') === 'no-store', 'Nét ' + method + ' ' + input);
    }
  }
  const first = vectors.find(v => !v.location).input;
  const list = (await (await fetch(base + '/api/v1/sketches')).json()).sketches;
  check(list.length === 2, 'two synthetic public sketches');
  for (const item of list) {
    const url = base + '/sketches/' + item.id + '/' + item.slug;
    if (!csr) {
      const html = await (await fetch(url)).text();
      const raw = await page.eval(head + '(new DOMParser().parseFromString(' +
        JSON.stringify(html.split('</head>')[0] + '</head>') + ',"text/html"))');
      check(raw.canonical === url && raw.card.url === url && raw.card.title === item.title &&
        raw.title.includes(item.title) && raw.description === item.description &&
        raw.card.description === item.description, 'raw metadata from this revision');
    }
  }
  const detail = await (await fetch(base + '/api/v1/sketches/' + first.split('/')[2])).json();
  const text = detail.frames.flatMap(f => f.blocks.map(b => b.text)).concat(detail.ending.text);
  const direct = base + first;
  await page.viewport(1280);
  if (!csr) {
    await page.send('Emulation.setScriptExecutionDisabled', {value:true});
    try {
      await page.goto(direct);
      check(await page.eval('!document.documentElement.dataset.hydrated && ' +
        'document.querySelector("#sketch-title").textContent === ' + JSON.stringify(detail.title)),
        'Chrome no-JS title');
      const copy = await page.eval('document.querySelector(".vk-sketch").textContent');
      check([detail.sources[0].credit, detail.ai_assistance, 'Ban biên tập Vink', ...text]
        .every(s => copy.includes(s)), 'no-JS full content, credits, prompt');
    } finally {
      await page.send('Emulation.setScriptExecutionDisabled', {value:false});
    }
    await page.goto('about:blank');
  }
  await page.goto(direct);
  if (!csr) await page.waitFor("document.documentElement.dataset.hydrated === 'true'", 'Nét hydrates');
  await page.waitFor('document.querySelector("#sketch-title")', 'mounted sketch');
  check(JSON.stringify(await page.eval('Array.from(document.querySelectorAll(".vk-sketch-text"), p=>p.textContent)'))
    === JSON.stringify(text), 'lines, stanzas, Unicode and block order survive mounting');
  const facts = await page.eval(`(() => {
    const root = document.querySelector('.vk-sketch');
    const report = new URL(root.querySelector('a[href^="mailto:"]').href);
    let clicked = false;
    root.addEventListener('click', e => { e.preventDefault(); clicked = true; }, {once: true});
    root.querySelector('a[href^="mailto:"]').click();
    return {clicked, recipient:report.pathname, subject:report.searchParams.get('subject'),
      link:report.searchParams.get('body'), quote:root.querySelector('figure blockquote + figcaption')?.textContent,
      after:!!(root.querySelector('.vk-sketch-ending').compareDocumentPosition(root.querySelector('#sketch-tags')) & 4),
      desk:root.querySelector('.vk-sketch-ending a').getAttribute('href'),
      isolated:!root.querySelector('#discussion,#work-endorsement,.vk-reader,button,a[href^="/sketches?"]')
        && !/Thấm|Nhận xét|Lưu bài/.test(root.textContent)};
  })()`);
  check(facts.clicked && facts.recipient === 'vink.forum@gmail.com' && facts.subject.includes(detail.title)
    && facts.link === direct, 'report click selects actual contact, title and canonical without sending');
  check(facts.quote === detail.sources[0].credit && facts.after && facts.isolated && facts.desk === '/desk/new?sketch=' + detail.id,
    'attributed blockquote, typed writing destination, no Work actions');
  if (!csr) {
    const {nodes} = await page.send('Accessibility.getFullAXTree');
    const byId = new Map(nodes.map(n=>[n.nodeId,n]));
    const visit = n => n.role.value === 'StaticText' ? n.name.value : (n.childIds ?? []).map(id=>visit(byId.get(id))).join(' ');
    const words = visit(nodes[0]).replace(/\s+/g, ' ');
    const order = ['Dòng thử', 'Dòng thứ hai', 'Khổ thơ cuối', detail.sources[0].credit,
      text[1], detail.ending.text].map(s=>words.indexOf(s));
    check(order.every((i,n)=>i>=0 && (!n || i>order[n-1])), 'AX reads every line, source and editorial copy in order ' + JSON.stringify(order));
    await page.capture('sketch-wide', {target:title});
    for (const width of [320, 360]) for (const theme of ['light','dark']) {
      await page.viewport(width);
      await page.eval("document.documentElement.dataset.theme='" + theme +
        "'; document.documentElement.style.fontSize='200%'; document.fonts.ready");
      const ok = await page.eval(`document.documentElement.scrollWidth <= innerWidth &&
        [...document.querySelectorAll('.vk-sketch a')].every(a=>{
          const r=a.getBoundingClientRect();
          return r.width>=48 && r.height>=48 && r.left>=0 && r.right<=innerWidth+0.5;
        })`);
      check(ok, '200% type, no overflow or lost targets ' + width + ' ' + theme);
      await page.capture('sketch-' + width + '-' + theme, {target:title});
    }
    await page.eval("document.querySelector('.vk-sketch a').focus()");
    for (const selector of ['.vk-sketch-ending a','a[href^="mailto:"]','nav[aria-labelledby="sketch-more"] a']) {
      await page.key('Tab');
      check(await page.eval('document.activeElement.matches(' + JSON.stringify(selector) + ')'),
        'keyboard reaches ' + selector);
    }
    await page.capture('sketch-end', {target:'.vk-sketch footer nav a'});
    await page.eval(`window.__lastSketchLink=document.activeElement;
      performance.clearResourceTimings();window.dispatchEvent(new Event('focus'))`);
    await page.waitFor("performance.getEntriesByType('resource').some(r=>r.name.endsWith('/api/v1/sketches'))", 'wake checks public revision');
    check(await page.eval("new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(()=>resolve(document.activeElement===window.__lastSketchLink))))"),
      'unchanged public revision preserves keyboard focus');
  }
  const next = await page.eval("document.querySelector('.vk-sketch footer nav a').href");
  await page.eval("window.__sketchVisit=true;document.querySelector('.vk-sketch footer nav a').click()");
  await page.waitFor("document.querySelector('link[rel=canonical]')?.href===" + JSON.stringify(next), 'next canonical');
  const mounted = await page.eval(head + '(document)');
  check(await page.eval('window.__sketchVisit === true') && mounted.card.title === list.find(s=>s.id!==detail.id).title &&
    mounted.card.url === next, 'in-app navigation updates metadata without reloading');
  await page.viewport(1280);
  await page.goto('about:blank');
}
