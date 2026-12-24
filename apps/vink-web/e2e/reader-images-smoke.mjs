// WR-08 #1222. All successful bytes come from the current App with its trial store.
// The optional API Worker runs in the repository's loopback-only workerd host.
import { APPEARANCE_SETTLED } from './visual-evidence.mjs';

const frame = '.vk-reader-picture__frame';
const picture = frame + ' img';
const problem = '.vk-reader-picture__error';
const loaded = `document.querySelectorAll('${picture}').length === 2 &&
  [...document.querySelectorAll('${picture}')].every(img => img.complete && img.naturalWidth)`;
const geometry = `(() => {
  const root = document.querySelector('#reader-paper .vk-document');
  const boxes = [...root.querySelectorAll('${frame}')].map(el => el.getBoundingClientRect());
  return { positions: boxes.map(b=>[b.x,b.y,b.width,b.height]), scroll:scrollY,
    end: root.lastElementChild.getBoundingClientRect().y, overflow:document.documentElement.scrollWidth-innerWidth };
})()`;

async function current(base, path, check) {
  const first = await fetch(base+path);
  const tag = first.headers.get('etag');
  const bytes = Buffer.from(await first.arrayBuffer());
  check(first.status===200 && !!tag && first.headers.get('cache-control')?.includes('no-store') &&
    bytes.subarray(8,12).toString()==='WEBP','Reader serves WebP with a validator and no-store');
  for (const method of ['HEAD','GET']) {
    const r = await fetch(base+path,{method,headers:{'If-None-Match':tag}});
    check(r.status===304 && r.headers.get('cache-control')?.includes('no-store') &&
      !(await r.arrayBuffer()).byteLength,'authorized conditional '+method);
  }
  return tag;
}

async function revoked(base, path, tag, check) {
  for (const method of ['GET','HEAD']) for (const headers of [{},{'If-None-Match':tag}]) {
    const r = await fetch(base+path,{method,headers});
    const bytes = Buffer.from(await r.arrayBuffer());
    check(r.status===404 && !r.headers.has('etag') && r.headers.get('cache-control')?.includes('no-store') &&
      !bytes.includes('WEBP'),'withdrawn '+method+' cannot reuse a cached image');
  }
}

async function matrix(page, check, mode) {
  for (const width of [320,390,1024,1280]) for (const theme of ['light','dark']) for (const scale of [100,200]) {
    await page.viewport(width,720);
    await page.eval(`document.documentElement.dataset.theme='${theme}'; document.documentElement.style.fontSize='${scale}%';
      document.querySelector('${frame}').scrollIntoView({block:'center'}); document.fonts.ready.then(()=>true)`);
    await page.waitFor(APPEARANCE_SETTLED, 'Reader theme transitions settle');
    const g=await page.eval(geometry);
    check(g.overflow<=1 && g.positions.length===2 && g.positions.every(([x,y,w,h],i)=>
      x>=0 && x+w<=width+1 && w>0 && w<=400 && h<=468 && Math.abs(w-(i ? 2/3 : 2)*h)<=1),
      'Reader '+mode+' ratio and reflow '+[width,theme,scale].join('/'));
    if (width===320 || width===1280) await page.capture(`reader-images-${mode}-${width}-${theme}-${scale}`,{target:frame});
    if (width===1280 && scale===100) {
      const portrait=await page.eval(`(() => {
        const el=document.querySelectorAll('${frame}')[1];
        el.scrollIntoView({block:'end'});
        // Soft breaks are preserved newlines. Count rendered baselines, not markup.
        const poem=el.closest('p').previousElementSibling;
        const range=document.createRange();
        range.selectNodeContents(poem);
        const rows=[...range.getClientRects()].filter(rect=>rect.width>0);
        return {
          top:poem.getBoundingClientRect().top,
          lines:new Set(rows.map(rect=>Math.round(rect.top))).size,
          bottom:el.getBoundingClientRect().bottom,
          matte:getComputedStyle(el).backgroundColor
        };
      })()`);
      check(portrait.top>=0 && portrait.lines===4 && portrait.bottom<=721 &&
        portrait.matte===(theme==='dark' ? 'rgb(227, 216, 236)' : 'rgb(255, 250, 255)'),
        'portrait leaves four complete lines and correct matte '+JSON.stringify(portrait));
      await page.capture('reader-portrait-'+mode+'-'+theme,{target:frame});
    }
  }
  await page.eval("document.documentElement.style.removeProperty('font-size');delete document.documentElement.dataset.theme");
  await page.viewport(1280,900);
}

export async function readImages({base,work,revision,assets,author,check,openPage,Wire,withdraw,otherRoute,otherRevision}) {
  const {browserContextId}=await author.cdp.send('Target.createBrowserContext',{disposeOnDetach:true});
  const reader = await openPage(browserContextId);
  await reader.send('Page.addScriptToEvaluateOnNewDocument',{source:`
    window.readerNavigation=[];
    addEventListener('pageshow',e=>window.readerNavigation.push({persisted:e.persisted,
      type:performance.getEntriesByType('navigation')[0]?.type}));
    addEventListener('popstate',()=>window.readerNavigation.push({type:'popstate'}));`});
  const route = '/w/'+work+'/suong';
  const paths = assets.map(id=>'/api/v1/works/'+work+'/reader/'+revision+'/images/'+id+'/content');
  const ssr = await (await fetch(base+route,{headers:{accept:'text/html'}})).text();
  check(paths.every(path=>ssr.includes('src="'+path+'"')) && ssr.includes('alt="Bờ tre"') &&
    !ssr.includes('src="https://preview-network.invalid'), 'SSR renders exactly authorized Reader addresses');
  const listing=await (await fetch(base+'/api/v1/works?q='+encodeURIComponent('Sương'))).json();
  const card=listing.works.find(item=>item.work_id===work);
  check(card?.title==='Sương' && card.excerpt?.startsWith('Đầu bài') && !('images' in card) &&
    assets.every(id=>!JSON.stringify(card).includes(id)), 'the card keeps the title and plain excerpt without image metadata');
  const tag=await current(base,paths[0],check);
  const wire=new Wire(reader);
  await wire.enable(['*/reader/*/images/*']);
  let edge;
  try {
    wire.holdResponse={method:'GET',suffix:paths[0]};
    wire.failBefore={method:'GET',suffix:paths[1]};
    await reader.goto(base+route);
    await wire.heldAnswer();
    await reader.waitFor(`document.documentElement.dataset.hydrated === 'true' && document.querySelector('${problem} button')`,'hydrated retry after failed SSR image');
    check(await reader.eval(`location.pathname==='${route}' && document.title.startsWith('Sương — ') &&
      document.querySelector('link[rel=canonical]')?.href.endsWith('${route}') &&
      document.querySelector('meta[name=description]')?.content.startsWith('Đầu bài')`),
      'hydration keeps the canonical work, title and description');
    await reader.viewport(320,720);
    await reader.eval(`document.documentElement.dataset.theme='dark';document.documentElement.style.fontSize='200%';
      document.querySelector('${problem} button').focus();document.fonts.ready.then(()=>true)`);
    await reader.waitFor(APPEARANCE_SETTLED, 'retry colors settle after theme switch');
    await reader.capture('reader-images-error-320-dark-200',{target:problem});
    check(await reader.eval(`document.activeElement.matches('${problem} button') &&
      document.documentElement.scrollWidth <= innerWidth+1 && document.activeElement.getBoundingClientRect().right<=innerWidth+1`),
      'retry can receive focus without horizontal overflow at 320 and 200%');
    await reader.eval("document.documentElement.style.removeProperty('font-size');delete document.documentElement.dataset.theme");
    await reader.viewport(1280,900);
    await reader.eval(`document.querySelector('${frame}').scrollIntoView({block:'start'});document.fonts.ready.then(()=>true)`);
    await reader.waitFor(APPEARANCE_SETTLED, 'restore default Reader colors');
    const before=await reader.eval(geometry);
    await reader.capture('reader-images-slow-error',{target:problem});
    await wire.releaseAnswer();
    await reader.waitFor(`document.querySelector('${picture}')?.naturalWidth`, 'delayed image arrives');
    const retry = async () => {
      await reader.eval(`window.previousRetry=document.querySelector('${problem} button');window.previousRetry.focus({preventScroll:true})`);
      await reader.key('Enter');
    };
    const failedAgain = `!window.previousRetry.isConnected && document.querySelector('${problem} button')`;
    const { nodes } = await reader.send('Accessibility.getFullAXTree');
    check(nodes.some(n => n.role?.value==='button' && n.name?.value==='Thử lại ảnh 2') &&
      nodes.some(n => n.role?.value==='image' && n.name?.value==='Bờ tre'), 'retry and alt in the accessibility tree');
    const network = offline => reader.send('Network.emulateNetworkConditions',
      {offline, latency:0, downloadThroughput:-1, uploadThroughput:-1});
    await network(true);
    try {
      await retry();
      await reader.waitFor(failedAgain, 'offline retry keeps its slot');
    } finally { await network(false); }
    wire.holdResponse={method:'GET', suffix:paths[1]};
    await retry();
    const requestId=await wire.heldAnswer();
    wire.heldResponse=null;
    wire.holdResponse=null;
    await reader.send('Fetch.fulfillRequest', {requestId, responseCode:200, responseHeaders:[
      {name:'Content-Type',value:'image/webp'}, {name:'Cache-Control',value:'no-store'}],
      body:Buffer.from('broken WebP').toString('base64')});
    await reader.waitFor(failedAgain, 'corrupt image keeps its retry');
    await retry();
    await reader.waitFor(loaded, 'keyboard retries the failed slot only');
    const after=await reader.eval(geometry);
    check(JSON.stringify(before)===JSON.stringify(after), 'same scroll, frame and following paragraph before and after decode '+JSON.stringify({before,after}));
    check(await reader.eval(`document.querySelector('${picture}').alt==='Bờ tre' &&
      document.querySelectorAll('${picture}')[1].alt==='Ảnh' &&
      !document.querySelector('${frame}').innerText.includes('Bờ tre') &&
      !performance.getEntriesByType('resource').some(r => r.name.includes('preview-network.invalid'))`),
      'accessible description, no caption and no arbitrary network access');
    check(wire.requests.filter(r=>r.path.includes('/images/')).every(r=>paths.includes(r.path)), 'code and unlinked sources never request bytes');
    await matrix(reader,check,'hydrated');
    await reader.eval('scrollTo(0,0)');
    wire.holdResponse={method:'GET',suffix:paths[0]};
    await reader.reload();
    await wire.heldAnswer();
    const secondWork = `document.querySelector('#reader-paper')?.dataset.revision === '${otherRevision}'`;
    await reader.eval(`(() => {
      const link=document.createElement('a');
      link.href=${JSON.stringify(otherRoute)};
      document.body.append(link); link.click(); link.remove();
    })()`);
    await reader.waitFor(secondWork, 'switch to another published work with a response held');
    await wire.releaseAnswer().catch(()=>{}); // Chrome cancels the request if the document was discarded.
    await reader.eval('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))');
    check(await reader.eval(`${secondWork} && !document.querySelector('${frame}')`),
      'a late image cannot remount on a different public work');
    await reader.eval('history.back()');
    await reader.waitFor(loaded,'Back rechecks the illustrated revision');
    await reader.eval('history.forward()');
    await reader.waitFor(secondWork, 'Forward restores the other published work');
    await reader.eval('history.back()');
    await reader.waitFor(loaded,'old Reader tab before withdrawal');
    edge=process.env.VINK_READER_EDGE;
    let edgeTag, csr;
    if (edge) {
      csr=await openPage(browserContextId);
      edgeTag=await current(edge,paths[0],check);
      await csr.goto(process.env.VINK_READER_CSR+route);
      await csr.waitFor(`document.documentElement.dataset.renderMode==='csr' && ${loaded}`, 'standalone CSR reads the same work');
      await matrix(csr,check,'csr');
      check(!csr.errors.length, 'no CSR exceptions');
    }
    console.log('WR-08 guest Back/Forward',JSON.stringify(await reader.eval('window.readerNavigation')));
    await reader.send('Page.bringToFront');
    wire.holdResponse={method:'GET',suffix:paths[0]};
    await reader.reload();
    await wire.heldAnswer();
    await reader.waitFor(`document.documentElement.dataset.hydrated==='true' && document.querySelector('${frame}')`,'Guest has an outstanding image before withdrawal');
    const checks=wire.count('GET','/works/'+work+'/reader');
    // The isolated guest never receives the author's ACK. Advance the same
    // monotonic clock as READ-02 after checking origin and proxy independently.
    await withdraw();
    await revoked(base,paths[0],tag,check);
    console.log('WR-08 App: known URL and old ETag denied for GET and HEAD');
    if (edge) {
      await revoked(edge,paths[0],edgeTag,check);
      console.log('WR-08 workerd loopback: previously readable URL, HEAD, validator and unconditional requests denied');
    }
    await reader.eval(`(() => {
      const now = performance.now.bind(performance);
      performance.now=()=>now()+121000;
      window.dispatchEvent(new Event('focus'));
    })()`);
    await reader.waitFor("document.querySelector('[data-testid=reader-hidden]')", 'old tab drops an inaccessible work');
    check(wire.count('GET','/works/'+work+'/reader')>checks,'guest receives a fresh Reader result after the READ-02 window');
    await wire.releaseAnswer().catch(()=>{}); // Cancelled if removal disposed the element.
    await reader.eval('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))');
    check(await reader.eval(`!document.querySelector('${frame},[alt="Bờ tre"]') && !document.querySelector('#reader-paper').innerText.includes('Bờ tre')`),
      'typed removal drops the image, description and late response');
    await reader.goto(base+'/');
    await reader.eval('history.back()');
    await reader.waitFor("document.querySelector('[data-testid=reader-hidden]') && window.readerNavigation?.length",
      'Back after withdrawal keeps the replacement');
    console.log('WR-08 guest document Back',JSON.stringify(await reader.eval('window.readerNavigation')));
    if (csr) {
      await csr.send('Page.bringToFront');
      await csr.reload();
      await csr.waitFor("document.querySelector('[data-testid=reader-hidden]') && !document.querySelector('.vk-reader-picture')",
        'cold CSR reload drops the withdrawn image');
    }
    check(!reader.errors.length, 'no Reader exceptions '+reader.errors.join(' | '));
  } catch (error) {
    const state=await reader.eval(`({path:location.pathname,ready:document.readyState,hydrated:document.documentElement.dataset.hydrated,
      frames:document.querySelectorAll('${frame}').length, retries:document.querySelectorAll('${problem}').length,
      visibility:document.visibilityState, navigation:window.readerNavigation})`).catch(()=>null);
    console.error('WR-08 Guest diagnostics',state,reader.errors,wire.requests.filter(r=>r.path.includes('/reader')).slice(-10));
    throw error;
  } finally {
    await wire.close();
    await author.cdp.send('Target.disposeBrowserContext',{browserContextId});
    await author.send('Page.bringToFront');
  }
}
