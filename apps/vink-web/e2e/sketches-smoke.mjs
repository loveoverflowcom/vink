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
  check(list.length === 6, 'six synthetic public sketches');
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
      isolated:!root.querySelector('#discussion,#work-endorsement,.vk-reader,button')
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
    for (const selector of ['.vk-sketch-ending a','a[href^="mailto:"]','#sketch-tags + ul a','nav[aria-labelledby="sketch-more"] a']) {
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
  await indexChecks(page,{args,check,csr,list,detail,direct});
  await page.goto('about:blank');
}

// Route state must survive navigation through the public list and the linear reader.
export async function sketchReturn(page, {args,check}) {
  await page.viewport(360);
  await page.goto(args.base + '/sketches');
  await page.waitFor("document.querySelector('#sketch-filter')", 'filter offered');
  await page.eval("document.querySelector('#sketch-filter').focus()");
  await page.key('Enter');
  await page.waitFor("document.querySelectorAll('.vk-sketch-choice').length === 3", 'all and two nonempty tags');
  const choices=await page.eval("[...document.querySelectorAll('.vk-sketch-choice')].map(a=>a.innerText.replace(/\\s+/g,' '))");
  check(choices.join('|') === 'Tất cả 6 bài|Thẻ thử 5 bài|Thẻ mới 1 bài', 'live counts and order ' + JSON.stringify(choices));
  await page.eval("document.querySelectorAll('.vk-sketch-choice')[1].focus()");
  await page.key('Enter');
  await page.waitFor("document.activeElement.id==='sketch-results'",'filter focuses results heading');
  const {nodes}=await page.send('Accessibility.getFullAXTree');
  check(nodes.some(n=>n.role.value==='heading' && n.name?.value==='Thẻ thử' && n.description?.value==='5 bài'),
    'results H2 announces the result count');
  check(await page.eval("document.querySelectorAll('.vk-sketch-entry').length===5 && !document.querySelector('.vk-sketch-lead') && new URLSearchParams(location.search).get('tag')==='thẻ-thử' && document.querySelector('meta[name=robots]')?.content.includes('noindex')"), 'one applied tag, rows only, noindex');
  await page.eval("document.querySelector('#sketch-filter').focus()");
  await page.key('Enter');
  await page.waitFor("document.querySelector('.vk-sketch-choice[aria-current]')", 'active filter in sheet');
  await page.eval("document.querySelector('.vk-sketch-choice[aria-current]').focus()");
  await page.key('Enter');
  await page.waitFor("!document.querySelector('.vk-sketch-choice') && document.activeElement.id==='sketch-results'", 'reselect focuses the same results without pushing history');
  const last='.vk-sketch-rows li:last-child .vk-sketch-link';
  for (const back of ['history.back()', "document.querySelector('#sketch-back').click()"]) {
    await page.waitFor("document.querySelectorAll('.vk-sketch-entry').length===5", 'filtered list ready');
    const before=await page.eval(`(async()=>{const a=document.querySelector('${last}');await document.fonts.ready;a.focus();a.scrollIntoView({block:'center',behavior:'instant'});await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));return [location.href,a.id,scrollY]})()`);
    await page.key('Enter');
    await page.waitFor("document.querySelector('#sketch-title')", 'open filtered entry');
    await page.eval(back);
    await page.waitFor('document.activeElement.id==='+JSON.stringify(before[1]), 'return focus '+back);
    const after=await page.eval('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r([location.href,document.activeElement.id,scrollY,history.state,document.documentElement.scrollHeight,innerHeight]))))');
    check(after[0]===before[0] && before[2]>0 && Math.abs(after[2]-before[2])<=2,
      'URL and scroll restored '+JSON.stringify({before,after}));
  }
  await page.eval("history.back()");
  await page.waitFor("!location.search && document.querySelector('.vk-sketch-lead')", 'Back undoes the filter');
  await page.eval("document.querySelector('.vk-sketch-meta a').click()");
  await page.waitFor("document.activeElement.id==='sketch-results'",'entry tag selects results');
  await page.eval("document.querySelector('section[aria-labelledby=sketch-results] a').click()");
  await page.waitFor("!location.search && document.activeElement.id==='sketch-filter'", 'clear returns focus');
  await page.viewport(1280);
}

async function indexChecks(page,{args,check,csr,list,detail,direct}) {
  const index=args.base+'/sketches';
  const tag=index+'?tag='+encodeURIComponent(detail.tags[0].slug);
  for (const url of [index,tag]) {
    const res=await fetch(url,{headers:{accept:'text/html'}});
    const html=await res.text();
    const raw=await page.eval('(doc=>({title:doc.title,canonical:doc.querySelector("link[rel=canonical]")?.href,description:doc.querySelector("meta[name=description]")?.content}))(new DOMParser().parseFromString('+JSON.stringify(html.split('</head>')[0]+'</head>')+',"text/html"))');
    check(res.status===200 && raw.title==='Nét — Vink' && raw.canonical===index &&
      raw.description==='Chuyện văn chương do Vink biên tập' &&
      !!res.headers.get('x-robots-tag')===(url===tag),'index initial head '+url);
  }
  if(!csr){
    await page.send('Emulation.setScriptExecutionDisabled',{value:true});
    try {
      await page.goto(index);
      check(await page.eval("document.querySelectorAll('.vk-sketch-link').length===6 && !document.querySelector('#sketch-filter') && document.querySelector('#navigation a[href=\"/sketches\"]').ariaCurrent==='page'"),'no-JS index with real navigation');
      await page.goto(direct);
      await page.eval("document.querySelector('#sketch-tags + ul a').click()");
      await page.waitFor("document.querySelectorAll('.vk-sketch-entry').length===5",'reader tag without JS');
      check(await page.eval("document.querySelector('#sketch-results')?.textContent==='Thẻ thử' && document.querySelector('meta[name=robots]').content==='noindex'"),'no-JS applied filter');
    } finally {await page.send('Emulation.setScriptExecutionDisabled',{value:false});}
  }
  await page.goto(index+'?tag=unknown');
  await page.waitFor("document.querySelector('#sketch-results')?.textContent==='Không có Nét nào mang thẻ này' && document.querySelector('a[href=\"/sketches\"].vk-ui-button')", 'unknown tag has recovery');
  await page.goto(index);
  await page.waitFor("document.querySelector('#sketch-filter')", 'enhanced list');
  const items=await page.eval("[...document.querySelectorAll('.vk-sketches article')].map(a=>[a.querySelector('.vk-sketch-link').textContent,a.querySelector('p').textContent,a.querySelector('.vk-sketch-meta span').textContent])");
  check(JSON.stringify(items)===JSON.stringify(list.map(s=>[s.title,s.description,s.frame_count+' khung'])), 'all public entries and frame counts in API order');
  if(!csr){
    for(const width of [1280,834,390,360,320]) for(const percent of [100,200]) for(const theme of ['light','dark']){
      await page.viewport(width);
      const sizes=await page.eval(`(async()=>{
        const root=document.documentElement;
        root.style.fontSize='${percent}%';root.dataset.theme='${theme}';
        await document.fonts.ready;
        const nav=[...document.querySelectorAll('${width<760?'#bottom-navigation':'#navigation'} a[data-destination]')];
        return [root.scrollWidth<=innerWidth,nav.map(a=>a.getAttribute('href')).join('|'),nav.find(a=>a.ariaCurrent==='page')?.querySelector('svg')?.dataset.icon,
          nav.every(a=>{const r=a.getBoundingClientRect();return r.width>=48&&r.height>=48&&a.scrollWidth<=a.clientWidth+1}),
          [...document.querySelectorAll('.vk-sketch-meta a')].every(a=>a.offsetWidth>=48&&a.offsetHeight>=48)];
      })()`);
      const name='index-'+width+'-'+percent+'-'+theme;
      check(sizes.join(',')==='true,/|/sketches|/desk|/me,article,true,true',name+' '+JSON.stringify(sizes));
      await page.capture(name,{target:'.vk-sketch-head'});
    }
  }
  await page.viewport(1280);
  await page.goto(direct);
  await page.waitFor("document.querySelector('#sketch-tags + ul a') && (document.documentElement.dataset.hydrated==='true'||"+csr+")", 'reader tag mounted');
  await page.eval("window.__net=true;document.querySelector('#sketch-tags + ul a').click()");
  await page.waitFor("document.querySelectorAll('.vk-sketch-entry').length===5",'reader to filtered tab');
  check(await page.eval("window.__net===true && document.querySelector('#sketch-results').textContent==='Thẻ thử' && location.href==="+JSON.stringify(tag)), '#1519 AC-10 end of article to filtered index');
  await sketchReturn(page,{args,check});
}
