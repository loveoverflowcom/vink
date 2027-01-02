import { checkHover } from '../../../packages/ui-system/leptos/e2e/pointer-feedback.mjs';
import { pagedWake } from './paged-wake.mjs';
// TAG-PR-06. Real server reads unless a case explicitly says transport fixture.
// SQL publications in the dedicated phase qualify public reading, never author publication.
import { discoveryChipGeometry } from './discovery-chip-geometry.mjs';
import { holdAnswer } from './auth-browser-network.mjs';
import { APPEARANCE_SETTLED, collectElementAccessibility } from './visual-evidence.mjs';
import { taxonomyRequestLedger } from './discovery-taxonomy-ledger.mjs';

// The fixture disables reputation reads. Following is available only to a member.
function expectedExploreModes(member) {
  const destinations = [['explore-mode-works', 'Tất cả']];
  if (member) destinations.push(['explore-mode-following', 'Đang theo dõi']);
  return destinations;
}

async function publicLoading(page, args, check) {
  // This is a client navigation into public results; the server resolves direct SSR entry.
  await page.goto(args.base + '/?mode=authors');
  await page.waitFor("document.documentElement.dataset.hydrated === 'true' && document.querySelector('#close-public-search')", 'authors ready for public navigation');
  const held = await holdAnswer(page, 'GET', '/api/v1/works');
  await page.click('#close-public-search');
  check(await held.held() === 200, 'All results waits on the public list provider');
  const shimmer = "document.querySelector('[data-testid=discovery-loading] [data-shown=true] .vk-ui-skeleton--work-row')";
  await page.waitFor(shimmer, 'public loading gate elapsed');
  const box = selector => page.eval(`(() => { const {x, y, width} = document.querySelector('${selector}').getBoundingClientRect(); return [x, y, width]; })()`);
  const waiting = await box('[data-testid=discovery-loading] .vk-ui-skeleton--work-row');
  check(await page.eval(`(() => {
    const rows = [...document.querySelectorAll('[data-testid=discovery-loading] .vk-ui-skeleton--work-row')];
    if (rows.length !== 3) return false;
    const first = getComputedStyle(rows[0]), second = getComputedStyle(rows[1]);
    const rem = parseFloat(getComputedStyle(document.documentElement).fontSize);
    const pad = rows[0].clientWidth >= 32 * rem ? 1.5 * rem : 1.25 * rem;
    return first.backgroundColor === 'rgba(0, 0, 0, 0)' && first.borderTopLeftRadius === '0px'
      && first.borderTopWidth === '0px' && second.borderTopWidth === '1px'
      && parseFloat(first.paddingTop) === rem / 2 && parseFloat(first.paddingBottom) === pad
      && parseFloat(second.paddingTop) === pad && parseFloat(second.paddingBottom) === pad;
  })()`), 'a waiting work list shows three flat work-row skeletons');
  const shell = () => page.eval("JSON.stringify([...document.querySelectorAll('.vk-explore__top, .vk-explore-modes, #bottom-navigation')].map(el=>{const {x,y,width,height}=el.getBoundingClientRect();return [x,y,width,height]}))");
  const before = await shell();
  const focus = await page.eval('document.activeElement.id');
  await page.send('Emulation.setEmulatedMedia', {features:[{name:'prefers-reduced-motion',value:'no-preference'}]});
  check(await page.eval("getComputedStyle("+shimmer+").animationName==='vk-ui-shimmer' && getComputedStyle("+shimmer+").animationIterationCount==='infinite' && !!"+shimmer+".closest('[aria-busy=true]') && !document.querySelector('[data-feed-state=loading]')"), 'public results expose their own active Shimmer');
  await page.send('Emulation.setEmulatedMedia', {features:[{name:'prefers-reduced-motion',value:'reduce'}]});
  check(await page.eval("getComputedStyle("+shimmer+").animationIterationCount==='0' || getComputedStyle("+shimmer+").animationName==='none'"), 'reduced motion leaves a static public indicator');
  await held.finish();
  await page.waitFor("document.querySelector('#public-results') && !document.querySelector('[data-testid=discovery-loading]')", 'All results releases independently');
  const landed = await box('#public-results .vk-public-row');
  check(waiting.every((value, i) => Math.abs(value - landed[i]) <= 1), 'the first card lands on its placeholder ' + JSON.stringify({ waiting, landed }));
  check(before === await shell() && focus === await page.eval('document.activeElement.id'), 'loading and success preserve shell geometry and focus');
  await page.send('Emulation.setEmulatedMedia', {features:[]});
}

async function appliedFiltersLoading(page, args, check, tag) {
  const entry = '/?search=authors&q=mua&tag=' + encodeURIComponent(tag);
  await page.goto(args.base + entry);
  const scope = '#search-scope-works';
  await page.waitFor('document.documentElement.dataset.hydrated === "true" && document.querySelector("#search-scope-works")',
    'Authors are ready to switch to the URL-filtered Works scope');
  const held = await holdAnswer(page, 'GET', '/api/v1/works', url => url.searchParams.getAll('tag').includes(tag));
  await page.click(scope);
  check(await held.held() === 200, '#860 held the tagged work result');
  await page.waitFor('document.querySelector("#community-stream [data-testid=discovery-loading]")', 'Works stream mounts while it waits for tag facts');
  await page.send('Emulation.setEmulatedMedia', {features:[{name:'prefers-reduced-motion', value:'reduce'}]});
  check(await page.eval(`(() => {
    const pill = document.querySelector('#applied-filters a');
    const placeholder = pill?.querySelector('.vk-applied-tag__placeholder');
    return placeholder && getComputedStyle(placeholder).animationIterationCount === '0' &&
      !pill.innerText.trim() && pill.getAttribute('aria-label') === ${JSON.stringify('Bỏ lọc ' + tag)};
  })()`), 'the pending filter is removable and static under reduced motion');
  await page.capture('tag-filter-loading', { requiredTargets: ['.vk-applied-tag', '.vk-tag-loading-card'] });
  await page.send('Emulation.setEmulatedMedia', {features:[]});
  const before = await page.eval('window.vink860Stream = document.querySelector("#community-stream"); window.vink860Stream.getBoundingClientRect().top + scrollY');
  await held.finish(false, true);
  await page.waitFor('!!document.querySelector("#applied-filters a") && !!document.querySelector("#public-results")', 'applied filters and matching result render');
  const after = await page.eval('({ y: window.vink860Stream.getBoundingClientRect().top + scrollY, same: window.vink860Stream === document.querySelector("#community-stream"), containsFilters: !!window.vink860Stream.querySelector("#applied-filters") })');
  check(after.same && after.containsFilters && Math.abs(before - after.y) <= 1,
    '#860 resolved filter labels stay within the mounted results region ' + JSON.stringify({ before, after }));
}

/** A real missing slug, or the tag retired by the restart scenario. */
export async function publicFilterRecovery(page, { args, check }, slug, status) {
  const path = '/?search=works&q=mua&tag=' + encodeURIComponent(slug);
  const html = await (await fetch(args.base + path)).text();
  check(html.includes('public-tag-unavailable') && !html.includes('vk-applied-tag__placeholder'),
    status + ' SSR renders the settled filter immediately');
  await page.goto(args.base + path);
  await page.waitFor(`document.documentElement.dataset.hydrated === 'true' &&
    document.querySelector('.vk-applied-filter[data-status="${status}"]') && document.querySelector('#clear-public-tags')`,
  status + ' public filter hydrated');
  for (const width of [360, 390, 1024]) for (const theme of ['light', 'dark']) for (const scale of [100, 200]) {
    await page.viewport(width, 900);
    const measured = await page.eval(`(async () => {
      document.documentElement.dataset.theme = '${theme}';
      document.documentElement.style.fontSize = '${scale}%';
      await document.fonts.ready;
      await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
      const pill = document.querySelector('.vk-applied-tag');
      const note = document.getElementById(pill.getAttribute('aria-describedby'));
      const clear = document.querySelector('#clear-public-tags');
      const box = pill.getBoundingClientRect();
      const close = pill.querySelector('[data-icon="close"]').getBoundingClientRect();
      const panel = clear.closest('[data-testid="public-tag-unavailable"]');
      const rect = panel.getBoundingClientRect(), action = clear.getBoundingClientRect();
      const results = document.querySelector('#public-results').getBoundingClientRect();
      const aligned = [panel.querySelector('h2'), panel.querySelector('p'), clear]
        .every(element => Math.abs(element.getBoundingClientRect().left - results.left) < 2);
      const href = new URL(clear.href);
      return {
        pill: box.height >= 44 && parseFloat(getComputedStyle(pill).borderRadius) >= box.height / 2 &&
          close.right <= box.right && close.top >= box.top && close.bottom <= box.bottom,
        note: note.innerText, below: note.getBoundingClientRect().top >= box.bottom,
        recovery: clear.classList.contains('vk-ui-button--tonal') && action.height >= 44 &&
          aligned && rect.top >= note.getBoundingClientRect().bottom &&
          !!panel.querySelector('[role=status]') && !panel.querySelector('img, svg'),
        url: href.searchParams.get('q') === 'mua' && !href.searchParams.has('tag') && !href.searchParams.has('cursor'),
        fits: document.documentElement.scrollWidth <= innerWidth && [pill, panel, note].every(n => n.scrollWidth <= n.clientWidth + 1),
      };
    })()`);
    const key = `tag-${status}-${width}-${theme}-${scale}`;
    check(measured.pill && measured.below && measured.recovery && measured.url && measured.fits &&
      measured.note === (status === 'retired' ? 'Thẻ này đã ngừng dùng.' : 'Không tìm thấy thẻ này.'),
    key + ' ' + JSON.stringify(measured));
    await page.capture(key, { requiredTargets: ['.vk-applied-tag', '#clear-public-tags'] });
  }
  await page.eval("delete document.documentElement.dataset.theme; document.documentElement.style.fontSize = ''");
  await page.viewport(1440, 900);
  await page.click('#clear-public-tags');
  await page.waitFor("!document.querySelector('#applied-filters') && new URL(location.href).searchParams.get('q') === 'mua' && !new URL(location.href).searchParams.has('tag')", 'clear tags preserves search');
}

async function invalidCursorRecovery(page, args, check) {
  const invalid = await fetch(args.base + '/?cursor=khong-hop-le');
  check(invalid.status === 422 && (await invalid.text()).includes('Về trang đầu'), 'invalid cursor is recoverable SSR 422');
  await page.viewport(320, 480);
  await page.goto(args.base + '/?cursor=khong-hop-le');
  await page.waitFor("document.querySelector('#restart-public')", 'native invalid recovery');
  check(await page.eval("!document.querySelector('.vk-empty-state__art')"), '#258 invalid cursor is an error, without artwork');
  check(await page.eval(`(async () => {
    document.documentElement.style.fontSize = '200%';
    await document.fonts.ready;
    const panel = document.querySelector('[data-testid=public-invalid]');
    const restart = panel.querySelector('#restart-public');
    restart.focus();
    const rect = restart.getBoundingClientRect();
    return panel.querySelectorAll('a').length === 1 && restart.getAttribute('href') === '/'
      && restart.textContent.trim() === 'Về trang đầu' && panel.querySelector('h2')
      && panel.querySelectorAll('[role=alert]').length === 1
      && getComputedStyle(restart).textDecorationLine === 'none'
      && rect.width <= innerWidth && rect.height >= 44;
  })()`), 'bare invalid cursor has one usable recovery at 320px / 200%');
  // The recovery links are server-rendered. Let each idle WASM bootstrap finish
  // before navigating away or blocking the bundle for the next no-JS case.
  await page.waitFor("document.documentElement.dataset.hydrated === 'true'", 'bare invalid cursor hydrated');
  await page.goto(args.base + '/?q=mua&cursor=khong-hop-le');
  await page.waitFor("document.querySelector('#restart-public')", 'filtered invalid recovery');
  check(await page.eval(`(() => {
    const [first, clear] = document.querySelectorAll('[data-testid=public-invalid] a');
    const a = first.getBoundingClientRect(), b = clear.getBoundingClientRect();
    return first.getAttribute('href') === '/?q=mua' && clear.getAttribute('href') === '/'
      && clear.textContent.trim() === 'Xóa tìm kiếm' && (b.top >= a.bottom || a.right <= b.left);
  })()`), 'filtered cursor has two distinct usable native destinations');
  await page.waitFor("document.documentElement.dataset.hydrated === 'true'", 'filtered invalid cursor hydrated');
  await page.viewport(1440);
}

// A full document navigation must not let Back leave while the tag sheet is open.
export async function searchTagHistoryAcrossDocuments(page, {args, check}) {
  await page.viewport(390);
  await page.goto(args.base + '/me');
  await page.waitFor("document.documentElement.dataset.hydrated === 'true'", 'previous document ready');
  await page.goto(args.base + '/?q=mua&tag=t%E1%BA%A3n-v%C4%83n&search=works');
  await page.waitFor("document.documentElement.dataset.hydrated === 'true' && document.querySelector('#edit-search-tags')", 'deep-link editor ready');
  await page.eval("window.__tagHistoryDocument = 'destination'");
  const url = await page.eval('location.href');
  const state = () => page.eval("({url:location.href, document:window.__tagHistoryDocument ?? null, open:document.querySelector('#tag-picker')?.open ?? null, focus:document.activeElement?.id})");
  const open = async () => { await page.click('#edit-search-tags'); await page.waitFor("document.querySelector('#tag-picker')?.open", 'tag editor opens'); };
  const closed = "!document.querySelector('#tag-picker')?.open && document.activeElement?.id==='edit-search-tags'";
  await open();
  await page.eval('history.back()');
  await page.waitFor(closed, 'first Back closes editor');
  const first = await state();
  check(first.url === url && first.document === 'destination', 'first Back retains the exact destination document and URL');
  await page.eval('history.forward()');
  await page.waitFor("document.querySelector('#tag-picker')?.open", 'Forward returns to editor entry');
  check((await state()).document === 'destination', 'Forward keeps the destination document');
  await page.eval('location.reload()');
  await page.waitFor("document.documentElement.dataset.hydrated === 'true' && document.querySelector('#tag-picker')?.open", 'reload restores the editor owned by its history entry');
  await page.key('Escape');
  await page.waitFor(closed, 'Escape consumes editor entry and restores focus');
  await open();
  await page.eval("document.querySelector('#close-tag-filters').click(); document.querySelector('#close-tag-filters').click()");
  await page.waitFor(closed, 'repeated close consumes one editor entry and restores focus');
  await page.eval('history.back()');
  await page.waitFor("location.pathname==='/me'", 'Back after repeated dismissal reaches the previous document');
  await page.eval('history.forward()');
  await page.waitFor("document.documentElement.dataset.hydrated === 'true' && document.querySelector('#edit-search-tags')", 'Forward returns to deep link');
  await open();
  const selected = '#modal-tag-form a[aria-current="true"]';
  await page.waitFor(`document.querySelector(${JSON.stringify(selected)})`, 'current tag is ready');
  check(await page.eval(`document.querySelector('${selected}')?.href === ${JSON.stringify(url)}`),
    'the catalog provides an already-active tag with the exact same destination');
  await page.click(selected);
  await page.waitFor(closed, 'choosing the active tag dismisses the editor and restores focus');
  const {currentIndex, entries} = await page.send('Page.getNavigationHistory');
  const previousUrl = entries[currentIndex - 1]?.url;
  check(previousUrl === args.base + '/me', 'the previous browser entry is the prior document after choosing the active tag (' + previousUrl + ')');
  await page.eval('history.back()');
  await page.waitFor("location.pathname==='/me'", 'activating an unchanged tag leaves no duplicate Back stop');
  await page.eval('history.forward()');
  await page.waitFor("document.documentElement.dataset.hydrated === 'true' && document.querySelector('#edit-search-tags')", 'Forward restores the exact tagged query');
  await open();
  const other = '#modal-tag-form a:not([aria-current])';
  await page.waitFor(`document.querySelector(${JSON.stringify(other)})`, 'another tag is ready');
  const destination = await page.eval(`document.querySelector('${other}')?.href`);
  await page.click(other);
  await page.waitFor(`location.href === ${JSON.stringify(destination)} && !document.querySelector('#tag-picker')?.open`, 'Apply selects tag and closes editor');
  await page.eval('history.back()');
  await page.waitFor(`location.href === ${JSON.stringify(url)} && !document.querySelector('#tag-picker')?.open`, 'Back after Apply returns to deep link without an editor stop');
  await page.eval('history.forward()');
  await page.waitFor(`location.href === ${JSON.stringify(destination)}`, 'Forward after Apply returns to tag results');
  console.log('#717 cross-document first Back ' + JSON.stringify(first));
}

export async function discoveryReading(page, { args, check, textContrast }) {
  await searchTagHistoryAcrossDocuments(page, {args, check});
  const ready = async () => page.waitFor("document.documentElement.dataset.hydrated === 'true' && document.querySelector('#public-query, #open-public-search')", 'discovery hydration');
  const goto = async path => { await page.goto(args.base + path); await ready(); };
  const submit = async q => {
    // R4.2 (#404): the search icon opens the dock at every width.
    await page.eval(`(() => {
      const open = document.querySelector('#open-public-search');
      if (open && open.getClientRects().length > 0) open.click();
    })()`);
    await page.waitFor("document.querySelector('#public-query').getClientRects().length > 0", 'visible search field');
    if (await page.eval("document.querySelector('#search-scope-all')?.getAttribute('aria-current') === 'page'")) {
      await page.click('#search-scope-works');
    }
    await page.eval("document.querySelector('#public-query').focus(); document.querySelector('#public-query').select()");
    await page.send('Input.insertText', { text: q });
    await page.click('#public-search button[type=submit]');
    await page.waitFor("document.querySelector('#public-query')?.value === " + JSON.stringify(q) + " && new URL(location.href).searchParams.get('q') === " + JSON.stringify(q), 'applied query URL');
    await page.waitFor("document.querySelector('#public-results')", 'new query result');
  };
  await goto('/');
  await page.click('#open-public-search');
  await page.waitFor("document.activeElement?.id === 'public-query'", 'Search opens before checking its label');
  check(await page.eval("document.querySelector('#public-query').placeholder === 'Tìm tác phẩm hoặc tác giả' && document.querySelector('#public-query').labels[0]?.textContent === 'Tìm tác phẩm hoặc tác giả' && !document.querySelector('#public-query-help, #explore-heading p')"), '#308 r1 search keeps distinct placeholder and accessible label without duplicate scope copy');
  await submit('không có tác phẩm này #100');
  await page.waitFor("document.querySelector('[data-testid=public-no-results]')", 'real no-results');
  check(await page.eval("document.querySelectorAll('#public-results [role=status]').length===1 && document.querySelector('.vk-empty-state__title').textContent==='Không tìm thấy tác phẩm' && document.querySelector('.vk-empty-state__message').textContent==='Thử một từ khóa khác.'"), '#621 query miss offers one concise status without redundant 0-count');
  check(await page.eval("!!document.querySelector('#clear-public-search') && !document.querySelector('#public-results a') && new URL(location.href).searchParams.get('q')==='không có tác phẩm này #100'"), '#713 plain query miss keeps q and the dock X without an extra action');
  await page.waitFor("document.querySelector('.vk-empty-state__art')?.complete", '#258 empty artwork completes');
  check(await page.eval(`(async () => {
    const art = document.querySelector('.vk-empty-state__art'); await art.decode();
    const region = document.querySelector('#community-stream');
    return art.naturalWidth === 512 && art.naturalHeight === 427 && art.alt === '' &&
      art.getAttribute('width') === '512' && art.getAttribute('height') === '427' &&
      art.decoding === 'async' && art.getAttribute('loading') !== 'lazy' &&
      region.querySelectorAll('h2').length === 1 && !region.querySelector('h3') && !region.textContent.includes('0 tác phẩm') &&
      region.getAttribute('aria-label') === 'Tác phẩm khám phá' && region.tabIndex === -1 &&
      performance.getEntriesByType('resource').filter(r => r.name.includes('/pkg/empty/')).length === 1;
  })()`), '#258 actual WebP decode, one image request, HTML status and named focus landmark');
  await page.waitFor("document.activeElement?.id==='community-stream'", '#258 submitted search focuses the named landmark');
  await page.key('Tab', 8);
  check(await page.eval("document.activeElement?.id === 'edit-search-tags'"), '#717 keyboard reaches the Search tag editor');
  await page.key('Tab', 8);
  check(await page.eval(`(() => {
    const chip=document.querySelector('#search-scope-authors'), style=getComputedStyle(chip);
    return document.activeElement===chip && chip.matches(':focus-visible') &&
      style.outlineStyle!=='none' && parseFloat(style.outlineWidth)>0;
  })()`), '#713 keyboard reaches the scope chip with a visible focus ring');
  const emptyMatrix = async surface => {
  for (const theme of ['light','dark']) for (const width of [320,390,834,1440]) for (const scale of [100,150,200]) {
    await page.viewport(width);
    await page.eval(`document.documentElement.dataset.theme=${JSON.stringify(theme)}; document.documentElement.style.fontSize='${scale}%'; document.fonts.ready`);
    await page.eval("Promise.all(document.getAnimations().filter(a=>Number.isFinite(a.effect?.getComputedTiming().endTime)).map(a=>a.finished.catch(()=>{})))");
    const layout = await page.eval(`(() => {
      const art=document.querySelector('.vk-empty-state__art'), message=document.querySelector('.vk-empty-state__message');
      const r=art.getBoundingClientRect(), m=message.getBoundingClientRect();
      const region=document.querySelector('#community-stream').getBoundingClientRect();
      const state=art.closest('.vk-empty-state').getBoundingClientRect();
      // Search dock spans the same content column as the empty result.
      const tools=document.querySelector('#discovery-search-dock, .vk-discovery--tag > .vk-explore__top').getBoundingClientRect();
      return {width:r.width, height:r.height, font:getComputedStyle(message).fontSize,
        overflow:document.documentElement.scrollWidth-innerWidth,
        order:r.bottom<=m.top && (${JSON.stringify(surface)} === 'tag' ? document.querySelectorAll('.vk-empty-state__actions a').length === 1 && document.querySelector('#clear-public-tags')?.textContent.trim() === 'Bỏ lọc thẻ' : !document.querySelector('.vk-empty-state__actions a')),
        centerX:(r.left + r.right - tools.left - tools.right)/2,
        centerY:(state.top + state.bottom - region.top - region.bottom)/2};
    })()`);
    check(layout.width <= (width<760?192:240) + 1 && Math.abs(layout.height/layout.width-427/512)<0.01 &&
      layout.font===(16 * scale / 100) + 'px' && layout.overflow<=1 && layout.order,
      '#258 empty composition reflow/ratio/type/order '+[theme,width,scale].join('/')+' '+JSON.stringify(layout));
    check(Math.abs(layout.centerX)<=1 && Math.abs(layout.centerY)<=1, '#308 empty cluster centered on both axes '+[surface,theme,width,scale].join('/')+' CSS px '+[layout.centerX,layout.centerY]);
    if (width === 390 && scale === 100) {
      await textContrast(page, theme, 'empty', surface === 'tag' ? ['.vk-empty-state__message', '#clear-public-tags', '#public-query'] : ['.vk-empty-state__message', '#search-scope-authors', '#public-query']);
    }
    await page.capture('empty258-'+surface+'-'+[theme,width,scale].join('-'), {boundary:'real-public-api',scenario:'filtered-empty-WebP'});
  }
  };
  await emptyMatrix('explore');
  await emptyRefreshFocus(page, {args, check});
  await page.viewport(1440);
  await page.eval("document.documentElement.style.fontSize='100%'");

  await page.click('#clear-public-search');
  await page.waitFor("!new URL(location.href).searchParams.has('q') && document.activeElement?.id === 'public-query' && document.querySelector('.vk-public-row')",
    '#621 clearing applied query keeps focus in the search field');
  await page.click('#close-public-search');
  await page.waitFor("document.querySelector('#explore').dataset.search === 'closed' && document.activeElement?.id === 'open-public-search'",
    '#404 closing the cleared search returns to browse and restores launcher focus');
  check(await page.eval("!document.querySelector('.vk-empty-state__art') && performance.getEntriesByType('resource').filter(r=>r.name.includes('/pkg/empty/')).every(r=>r.name.endsWith('vink-empty-no-results.webp'))"), '#258 ready branch mounts no artwork and never fetches unrelated illustrations');
  await page.waitFor("document.querySelector('#open-tag-filters')", 'public tag catalog ready');

  // VIEW-07 hides numbers on the retained list after clearing search. Start the
  // DISC-CARD-01 layout matrix with a server-confirmed list, including its stats.
  await goto('/');
  await page.waitFor("document.querySelector('#open-tag-filters') && document.querySelector('.vk-public-row [data-testid=public-work-stats]')", 'confirmed public cards and catalog ready');
  await page.send('Input.dispatchMouseEvent',{type:'mouseMoved',x:5,y:5});
  for (const theme of ['light', 'dark']) {
    await page.eval("document.documentElement.dataset.theme="+JSON.stringify(theme));
    await page.eval("Promise.all(document.getAnimations().filter(a=>Number.isFinite(a.effect?.getComputedTiming().endTime)).map(a=>a.finished.catch(()=>{})))");
    await textContrast(page, theme, 'explore');
  }
  const expectedModeIds = expectedExploreModes(true).map(([id]) => id);
  for (const theme of ['light', 'dark']) for (const width of [320,374,390,834,1024,1200,1440]) for (const scale of [100,125,200]) {
    await page.viewport(width, width === 320 ? 800 : width === 390 ? 844 : 900);
    await page.eval(`document.documentElement.dataset.theme=${JSON.stringify(theme)};
      if (${scale} !== 100) document.documentElement.dataset.text = '${scale}';
      else delete document.documentElement.dataset.text;
      document.documentElement.style.fontSize = '';
      scrollTo(0,0); document.fonts.ready`);
    await page.eval("Promise.all(document.getAnimations().filter(a=>Number.isFinite(a.effect?.getComputedTiming().endTime)).map(a=>a.finished.catch(()=>{})))");
    check(await page.eval("getComputedStyle(document.documentElement).fontSize") === `${16 * scale / 100}px`,
      'Explore applies the expected root text size ' + [theme,width,scale].join('/'));
    check(await page.eval("document.documentElement.scrollWidth <= innerWidth"), 'Explore reflows ' + [theme,width,scale].join('/'));
    if ([390,1440].includes(width) && scale===100) {
      const wide = width === 1440;
      const header = await page.eval(`(() => {
        const explore=document.querySelector('#explore');
        const input=document.querySelector('#public-query');
        const top=document.querySelector('.vk-explore__top').getBoundingClientRect();
        const h1=document.querySelector('#explore-heading h1'), title=h1.getBoundingClientRect(), font=getComputedStyle(h1);
        const launcherEl=document.querySelector('#open-public-search'), launcher=launcherEl.getBoundingClientRect();
        const filter=document.querySelector('#open-tag-filters').getBoundingClientRect();
        const brand=document.querySelector('#discovery-tools .vk-brand').getBoundingClientRect();
        const row=document.querySelector('.vk-public-row').getBoundingClientRect();
        const modes=document.querySelector('.vk-explore-modes').getBoundingClientRect();
        const mid=r=>(r.top+r.bottom)/2;
        return {order: modes.top >= top.bottom - 1 && row.top >= modes.bottom,
          closed: explore.dataset.search==='closed' && !input && launcherEl.getAttribute('aria-expanded')==='false' && launcherEl.getAttribute('aria-label')==='Tìm tác phẩm hoặc tác giả',
          title: h1.textContent==='Khám phá' && font.fontWeight==='600' && font.fontFamily.startsWith('"Be Vietnam Pro"') && font.fontSize===(${wide}?'24px':'22px') && title.width>1,
          row: title.right < launcher.left && Math.abs(mid(title)-mid(launcher))<=2 && Math.abs(mid(modes)-mid(filter))<=2 && filter.left>=modes.right-1 && Math.abs(mid(brand)-mid(launcher))<=2,
          titleGap: title.left - brand.right,
          edges: Math.abs(brand.left-row.left)<=1 && Math.abs(launcher.right-row.right)<=1,
          size: [launcher.width, launcher.height, filter.width, filter.height],
          radius: getComputedStyle(launcherEl).borderTopLeftRadius,
          label: launcherEl.getAttribute('aria-label')};
      })()`);
      const gap = 12, side = wide ? 56 : 48;
      check(header.order && header.closed && header.title && header.row && header.edges && header.label === 'Tìm tác phẩm hoặc tác giả' &&
        Math.abs(header.titleGap - gap) <= 1 && header.size.every(value => Math.abs(value - side) < 1) &&
        header.radius === (wide ? '16px' : '14px'),
        '#404 header: logo then page title left, search at the end, filter trailing the modes above results ' + [theme,width,JSON.stringify(header)].join('/'));
    }
    if ([320,390].includes(width)) {
      const mobile = await page.eval(`(() => {
        const heading = document.querySelector('#explore-heading');
        const bounds = heading.getBoundingClientRect();
        const style = getComputedStyle(heading);
        const items = ['#open-public-search', '#discovery-tools .vk-brand']
          .map(selector => document.querySelector(selector).getBoundingClientRect());
        const first = document.querySelector('.vk-public-row__title').getBoundingClientRect();
        const mid = rect => (rect.top + rect.bottom) / 2;
        return {
          clippedHeading: bounds.width <= 1 && bounds.height <= 1
            && style.overflow === 'hidden' && style.clipPath === 'inset(50%)',
          visible: items.every(rect => rect.width > 0 && rect.left >= 0 && rect.right <= innerWidth),
          oneRow: items.every(rect => Math.abs(mid(rect) - mid(items[0])) <= 2),
          firstTop: first.top + scrollY,
          usable: innerHeight - (document.querySelector('#bottom-navigation')?.getBoundingClientRect().height ?? 0),
        };
      })()`);
      const label = [theme,width,scale].join('/');
      if (scale <= 125 || width === 320) {
        check(mobile.visible && mobile.oneRow,
          '#427 search and logo are visible on the same row ' + label + '/' + JSON.stringify(mobile));
      }
      if (scale > 100) {
        check(mobile.firstTop < mobile.usable,
          '#404/#427 first work starts above the bottom bar ' + label + '/' + JSON.stringify(mobile));
        if (width === 320) {
          await page.send('Accessibility.enable');
          const {present, ax} = await collectElementAccessibility(page, '#explore-heading h1');
          check(mobile.clippedHeading && present && !ax.ignored && ax.role === 'heading' && ax.name === 'Khám phá',
            '#404/#427 at 320px the heading is visually clipped and remains in Chrome AX ' + label + '/' +
            JSON.stringify({mobile, ax}));
        }
      }
    }
    if ([320,390,834,1440].includes(width)) {
      check(await page.eval(`(() => {
        const launcher = document.querySelector('#open-public-search');
        const style = getComputedStyle(launcher);
        const box = launcher.getBoundingClientRect();
        return style.backgroundColor === 'rgba(0, 0, 0, 0)' && style.borderTopColor === 'rgba(0, 0, 0, 0)' &&
          style.boxShadow === 'none' && box.width >= 48 && box.height >= 48 &&
          launcher.getAttribute('aria-expanded') === 'false';
      })()`), '#522 flat Explore search launcher ' + [theme,width,scale].join('/'));
      check(await page.eval(`(() => {
        const button=document.querySelector('#open-tag-filters'), r=button.getBoundingClientRect();
        const icon=button.querySelector('svg[data-icon=filter-list][aria-hidden=true]');
        return button.type==='button' && button.getAttribute('aria-label')==='Lọc thẻ' && button.textContent==='' && !!icon &&
          button.querySelectorAll('svg').length===1 && button.classList.contains('vk-ui-icon-button') &&
          getComputedStyle(button).backgroundColor==='rgba(0, 0, 0, 0)' && getComputedStyle(button).boxShadow==='none' && button.getAttribute('aria-expanded')==='false' &&
          !document.querySelector('.vk-tag-launcher__badge') &&
          icon.getBoundingClientRect().left>=r.left && icon.getBoundingClientRect().right<=r.right &&
          !button.hasAttribute('aria-pressed') && !button.querySelector('button,a,input') &&
          r.width>=48 && r.height>=48 && r.left>=0 && r.right<=innerWidth;
      })()`), '#225/#404 Lọc thẻ is one named borderless icon target >=48px '+[theme,width,scale].join('/'));
    }
    check(await page.eval("(() => { const heading=document.querySelector('#explore-heading h1'); if(heading.getBoundingClientRect().width<=1) return true; const walker=document.createTreeWalker(heading,NodeFilter.SHOW_TEXT); for(let node=walker.nextNode();node;node=walker.nextNode()) for(const word of node.textContent.matchAll(/\\S+/g)) { const range=document.createRange(); range.setStart(node,word.index); range.setEnd(node,word.index+word[0].length); const rects=[...range.getClientRects()]; if(rects.some(r=>Math.abs(r.top-rects[0].top)>1)) return false; } return true; })()"), 'Vietnamese heading words remain intact '+[theme,width,scale].join('/'));

    const modes = await page.eval(`(() => {
      const nav = document.querySelector('.vk-explore-modes');
      const links = [...nav.querySelectorAll('a')];
      const current = [...nav.querySelectorAll('[aria-current="page"]')];
      const boxes = links.map(link => link.getBoundingClientRect());
      const owner = document.querySelector('#explore > header').getBoundingClientRect();
      const row = document.querySelector('.vk-public-row').getBoundingClientRect();
      const indicator = getComputedStyle(current[0], '::after');
      const near = (left, right) => Math.abs(left - right) <= 1;
      const labels = links.map(link => {
        const range = document.createRange();
        range.selectNodeContents(link);
        return range.getBoundingClientRect();
      });
      const intrinsic = links.every((link, index) => {
        const text = labels[index];
        const style = getComputedStyle(link);
        const expected = text.width + parseFloat(style.paddingInlineStart) + parseFloat(style.paddingInlineEnd);
        return near(boxes[index].width, Math.max(parseFloat(style.minInlineSize), expected))
          && text.left >= boxes[index].left && text.right <= boxes[index].right;
      });
      // Not expanded and not distributed: links on one row sit exactly one column-gap apart.
      // Free space after the last link depends on label widths (0.23px at 320/100), so it only
      // has to stay inside the header.
      const gap = parseFloat(getComputedStyle(nav).columnGap) || 0;
      const packed = boxes.every((box, index) => index === 0
        || Math.abs(box.top - boxes[index - 1].top) > 1
        || near(box.left, boxes[index - 1].right + gap));
      return {
        current: current.map(link => link.id),
        ids: links.map(link => link.id),
        intrinsic,
        packed,
        aligned: near(labels[0].left, owner.left) && near(labels[0].left, row.left),
        targetsWithinViewport: boxes.every(box => box.left >= 0 && box.right <= innerWidth),
        leftEdges: { firstTab: boxes[0].left, firstTabLabel: labels[0].left, exploreHeader: owner.left, firstPublicWorkRow: row.left },
        endSpace: owner.right - Math.max(...boxes.map(box => box.right)),
        height: Math.min(...boxes.map(box => box.height)),
        indicator: indicator.height === '3px' && parseFloat(indicator.insetInlineStart) > 0
          && links.slice(1).every(link => getComputedStyle(link, '::after').height !== '3px'),
        icons: nav.querySelectorAll('svg').length,
      };
    })()`);
    check(JSON.stringify(modes.ids) === JSON.stringify(expectedModeIds) && modes.current.join() === 'explore-mode-works'
      && modes.intrinsic && modes.packed && modes.aligned && modes.targetsWithinViewport
      && modes.endSpace >= -1 && modes.height >= 48 && modes.indicator && modes.icons === 0,
      '#566 first label aligns with the Explore column and intrinsic tabs keep a local 3px underline ' + [theme,width,scale,JSON.stringify(modes)].join('/'));
    if (theme === 'light' && ([320,390,1440].includes(width) && [100,125].includes(scale) ||
        [320,390].includes(width) && scale === 200)) {
      await checkExploreModesTabAndAx(page, {check, label: `${width}px/${scale}%`});
    }

    const dock = await page.eval("document.querySelector('#tag-dock').getBoundingClientRect().width>0");
    check(!dock, '#308 hydrated discovery has no filter column ' + [theme,width,scale].join('/'));

    const cardLayout = await page.eval(`(() => {
      const list = document.querySelector('.vk-discovery .vk-public-list');
      const rows = [...document.querySelectorAll('.vk-discovery .vk-public-row')];
      const row = rows[0], second = rows[1] ?? null;
      const rowStyle = getComputedStyle(row);
      const probe = document.createElement('span');
      probe.style.borderTop = '1px solid var(--vk-outline-variant)';
      probe.style.color = 'var(--vk-tertiary)';
      document.body.append(probe);
      const expectedOutline = getComputedStyle(probe).borderTopColor;
      const expectedTertiary = getComputedStyle(probe).color;
      probe.remove();
      const title = row.querySelector('h2.vk-public-row__title');
      const eyebrow = row.querySelector('.vk-public-row__eyebrow');
      const tag = row.querySelector('.vk-public-row__tag');
      const time = row.querySelector('.vk-public-row__eyebrow time.vk-feed-date');
      // VDR-DESK-TABS@r2 (#1346): flat rows directly on bg-page with 1px hairlines, plain
      // form · date eyebrow, up to 4-line excerpt, author left (unclamped) and quiet stats right.
      const avatar = row.querySelector('.vk-public-row__byline .vk-ui-avatar');
      const circle = avatar.getBoundingClientRect();
      const initials = document.createRange();
      initials.selectNodeContents(avatar.querySelector('.vk-ui-avatar__initials'));
      const ink = initials.getBoundingClientRect();
      const excerptEl = row.querySelector('.vk-public-row__excerpt');
      const excerpt = excerptEl.getBoundingClientRect();
      const bylineEl = row.querySelector('.vk-public-row__byline');
      const byline = bylineEl.getBoundingClientRect();
      const name = row.querySelector('.vk-ui-byline__name');
      const meta = eyebrow.getBoundingClientRect();
      const main = row.querySelector('.vk-public-row__main').getBoundingClientRect();
      const stats = row.querySelector('[data-testid=public-work-stats]');
      const statsBox = stats?.getBoundingClientRect();
      const rem = parseFloat(getComputedStyle(document.documentElement).fontSize);
      const wide = main.width >= 32 * rem;
      const narrowFoot = main.width < 20 * rem;
      const expectedDate = time ? new Intl.DateTimeFormat('vi-VN', {}).format(new Date(time.dateTime)) : null;
      const statsOrdered = !stats || (
        Boolean(bylineEl.compareDocumentPosition(stats) & Node.DOCUMENT_POSITION_FOLLOWING)
        && statsBox.top >= excerpt.bottom + 5
        && (
          (byline.right <= statsBox.left + 1
            && Math.abs((statsBox.top + statsBox.bottom) - (byline.top + byline.bottom)) <= 12
            && Math.abs(statsBox.right - main.right) <= 2)
          || (statsBox.top >= byline.bottom - 1
            && (narrowFoot
              ? Math.abs(statsBox.left - main.left) <= 2
              : Math.abs(statsBox.right - main.right) <= 2))
        )
      );
      return {
        named: document.getElementById(row.querySelector('a').getAttribute('aria-labelledby')) === title,
        flat: rowStyle.borderTopLeftRadius === '0px' && rowStyle.borderBottomRightRadius === '0px'
          && rowStyle.backgroundColor === 'rgba(0, 0, 0, 0)' && rowStyle.borderBottomWidth === '0px'
          && rowStyle.borderTopWidth === '0px'
          && (!second || (getComputedStyle(second).borderTopWidth === '1px'
            && getComputedStyle(second).borderTopColor === expectedOutline))
          && getComputedStyle(list).rowGap === '0px' && row.querySelectorAll('a a').length === 0,
        date: !!time && !time.closest('a') && time.textContent === expectedDate
          && getComputedStyle(eyebrow).color === expectedTertiary
          && (!tag || getComputedStyle(tag).backgroundColor === 'rgba(0, 0, 0, 0)'),
        ordered: meta.bottom + 5 <= title.getBoundingClientRect().top
          && title.getBoundingClientRect().bottom <= excerpt.top + 1 && excerpt.height > 0
          && excerpt.height <= 4 * parseFloat(getComputedStyle(excerptEl).lineHeight) + 2
          && Math.abs(parseFloat(getComputedStyle(excerptEl).fontSize) - (wide ? 17 : 15) * ${scale} / 100) <= 0.6
          && byline.top >= excerpt.bottom + 5 && byline.left <= main.left + 1
          && statsOrdered
          && parseFloat(getComputedStyle(name).fontSize) < parseFloat(getComputedStyle(title).fontSize)
          && getComputedStyle(name).fontFamily !== getComputedStyle(title).fontFamily
          && getComputedStyle(name).color === getComputedStyle(title).color
          && getComputedStyle(name).overflow === 'visible'
          && !row.querySelector('.vk-public-row__chevron'),
        diameter: circle.width, square: circle.width === circle.height,
        fits: initials.getClientRects().length === 1 && ink.left >= circle.left - 1 && ink.right <= circle.right + 1
          && ink.top >= circle.top - 1 && ink.bottom <= circle.bottom + 1,
      };
    })()`);
    check(cardLayout.named && cardLayout.flat && cardLayout.date && cardLayout.ordered && cardLayout.square && cardLayout.fits && Math.abs(cardLayout.diameter - 28 * scale / 100) < 1,
      '#1346 VDR-DESK-TABS@r2 flat row on bg-page with 1px hairline, plain tertiary eyebrow, 4-line excerpt, author left and quiet stats right ' + [theme,width,scale,JSON.stringify(cardLayout)].join('/'));
    if (width === 390 && [100, 200].includes(scale)) {
      // VDR-DESK-TABS@r2 / VDR-WORK-VIEWS@r6 (#1346): quiet stats with 20px icons, 14/400 numbers,
      // 5px/14px gaps, secondary ink; a zero is the icon alone and its full name lives in tooltip and AX.
      const stats = await page.eval(`(() => {
        const row = document.querySelector('.vk-public-row [data-testid=public-work-stats]');
        if (!row) return null;
        const probe = document.createElement('span');
        probe.style.color = 'var(--vk-on-surface-variant)';
        document.body.append(probe);
        const expectedColor = getComputedStyle(probe).color;
        probe.remove();
        const rowStyle = getComputedStyle(row);
        return {
          variant: row.dataset.variant,
          color: rowStyle.color,
          expectedColor,
          fontSize: rowStyle.fontSize,
          fontWeight: rowStyle.fontWeight,
          columnGap: rowStyle.columnGap,
          items: [...row.querySelectorAll('.vk-work-stat')].map(stat => {
            const icon = stat.querySelector('[data-icon]');
            const shown = [...stat.querySelectorAll('[aria-hidden=true]')].map(n => n.textContent).join('');
            return { icon: icon.dataset.icon, width: icon.getBoundingClientRect().width,
              gap: getComputedStyle(stat).columnGap, title: stat.title,
              said: stat.querySelector('.vk-ui-visually-hidden').textContent, shown, zero: stat.dataset.zero === 'true' };
          }),
        };
      })()`);
      check(
        stats && stats.variant === 'quiet' && stats.color === stats.expectedColor
          && parseFloat(stats.fontSize) === 14 * scale / 100 && stats.fontWeight === '400' && stats.columnGap === '14px'
          && Array.isArray(stats.items) && stats.items.length >= 2
          && stats.items.map(s => s.icon).join(',').startsWith('pen-flight,chat-bubble-outline')
          && stats.items.every(s => s.width === 20 && s.gap === '5px' && s.title === s.said
            && (s.zero ? s.shown === '' && s.title.startsWith('Chưa có') : s.shown !== '')),
        `${theme}: public row quiet stats in D-01 order (20px icons, 14/400, 5/14px gaps, secondary ink) (${JSON.stringify(stats)})`,
      );
    }
    if (width === 320 && scale === 200) {
      const card = await page.eval(`(() => {
        const row = document.querySelector('.vk-public-row');
        const box = selector => row.querySelector(selector).getBoundingClientRect();
        const author = box('.vk-public-row__byline .vk-ui-byline__name'), title = box('.vk-public-row__title'), excerpt = box('.vk-public-row__excerpt');
        return {
          ordered: title.bottom <= excerpt.top + 1 && excerpt.bottom <= author.top + 1,
          overflow: document.documentElement.scrollWidth - document.documentElement.clientWidth,
        };
      })()`);
      check(
        card.ordered && card.overflow <= 1,
        `320px / 200% ${theme}: enlarged card stacks without overflow (${JSON.stringify(card)})`,
      );
    }
    if ([320,390,834,1440].includes(width) && [100,200].includes(scale)) {
      await page.eval("document.querySelector('#community-stream').focus({preventScroll:true})");
      await page.key('Tab');
      const ring = await page.eval(`(() => {
        const row = document.querySelector('.vk-public-row');
        const link = row.querySelector('.vk-public-row__link');
        const box = row.getBoundingClientRect(), style = getComputedStyle(link, '::after');
        const offset = parseFloat(style.outlineOffset), ink = offset + parseFloat(style.outlineWidth);
        return link.matches(':focus-visible') && style.outlineStyle === 'solid'
          && box.left >= ink && box.right + ink <= innerWidth + 1
          && box.top + parseFloat(style.top) - offset < row.querySelector('.vk-public-row__eyebrow').getBoundingClientRect().top
          && parseFloat(style.bottom) >= ink && row.scrollWidth <= row.clientWidth + 1;
      })()`);
      check(ring, '#1346 keyboard ring clears the eyebrow, viewport and divider ' + [theme,width,scale].join('/'));
      await page.eval('document.activeElement.blur(); scrollTo(0, 0)');
    }
    if ([320,390,834,1440].includes(width)) await page.capture('discovery-' + [theme,width,scale].join('-'), {
      boundary: 'real-public-api',
      scenario: 'TAG-PR-06',
      textScaleLane: scale === 200 ? 'dom-override-geometry-only' : 'app-text-scale',
    });
  }
  await page.eval("delete document.documentElement.dataset.text");
  await desktopSearchDock(page, {args, check, ready});
  await page.viewport(390);
  await page.eval("document.documentElement.style.fontSize='100%'");

  // Khám phá Web r1 mobile full-screen search, IME/Escape, Back LIFO layering & scroll restoration.
  await page.click('#open-public-search');
  await page.waitFor("document.querySelector('#explore').dataset.search==='open' && document.activeElement?.id==='public-query'", '#308 r1 mobile search opens and focuses query');
  check(await page.eval(`(() => {
    const nav=document.querySelector('#bottom-navigation'), close=document.querySelector('#close-public-search'),
      sub=document.querySelector('#public-search button[type=submit]'), st=document.querySelector('#public-results > .vk-public-scope');
    return getComputedStyle(nav).display==='none' && close.getClientRects().length>0 &&
      sub.checkVisibility({visibilityProperty:true}) && sub.getBoundingClientRect().width>=48 && st.classList.contains('vk-ui-visually-hidden');
  })()`), '#1250 mobile open search hides bottom nav and the page count, shows Back and the submit icon');
  await page.capture('discovery-mobile-search-open', { boundary: 'real-public-api', scenario: 'r1-mobile-search' });
  await page.eval("document.querySelector('#public-query').dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true}))");
  await page.key('Escape');
  await page.eval("new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))");
  check(await page.eval("document.querySelector('#explore').dataset.search==='open'"), '#308 r1 Escape during IME composition keeps mobile search open');
  await page.eval("document.querySelector('#public-query').dispatchEvent(new CompositionEvent('compositionend',{bubbles:true}))");
  await page.key('Escape');
  await page.waitFor("document.querySelector('#explore').dataset.search==='closed' && document.activeElement?.id==='open-public-search' && getComputedStyle(document.querySelector('#bottom-navigation')).display!=='none'", '#308 r1 Escape closes mobile search, restores bottom nav and launcher focus');
  await page.click('#open-public-search');
  await page.waitFor("document.querySelector('#explore').dataset.search==='open'", 're-open mobile search');
  check(await page.eval("!document.querySelector('#open-tag-filters')"), '#717 browse filter is absent from Search DOM');
  const firstTag = await page.eval("fetch('/api/v1/tags').then(r=>r.json()).then(v=>v.tags[0].slug)");
  await page.eval(`(() => { const a=document.createElement('a'); a.href='/?search=all&tag='+encodeURIComponent(${JSON.stringify(firstTag)}); document.body.append(a); a.click(); a.remove(); })()`);
  await page.waitFor(`new URL(location.href).searchParams.get('tag') === ${JSON.stringify(firstTag)}`, 'tagged Search via in-app navigation');
  await page.waitFor("document.querySelector('#edit-search-tags')", 'tag editor ready');
  await page.click('#edit-search-tags');
  await page.waitFor("document.querySelector('#tag-picker')?.open", 'tag editor above mobile search');
  const overlayUrl = await page.eval('location.href');
  await page.eval('history.back()');
  await page.waitFor(`!document.querySelector('#tag-picker').open && document.querySelector('#explore').dataset.search==='open' && location.href===${JSON.stringify(overlayUrl)}`, '#308 r1 Back closes tag editor without navigating');
  await page.eval('history.back()');
  await page.waitFor("!new URL(location.href).searchParams.has('tag') && document.querySelector('#explore')?.dataset.search==='open'", '#717 next Back restores untagged Search');
  await page.eval('history.back()');
  await page.waitFor("document.querySelector('#explore')?.dataset.search==='closed' && document.activeElement?.id==='open-public-search'", '#308 Back from Search restores browse and launcher focus');

  const mobileBackSnapshot = async label => ({label, ...(await page.eval(`({url:location.href, dock:document.querySelector('#explore')?.dataset.search, focus:document.activeElement?.id, scroll:scrollY})`)), history: await page.send('Page.getNavigationHistory', {})});
  await page.click('#open-public-search');
  await page.waitFor("document.activeElement?.id==='public-query'", 'direct All search focused');
  await page.send('Input.insertText', {text:'mua'});
  await page.key('Enter');
  await page.waitFor("new URL(location.href).searchParams.get('q')==='mua'", 'direct All search submitted');
  const directBefore = await mobileBackSnapshot('direct-before');
  await page.eval('history.back()');
  await new Promise(resolve => setTimeout(resolve, 1200));
  const directAfter = await mobileBackSnapshot('direct-after');
  await page.goto(args.base + '/');
  await ready();
  await submit('mua');
  const switchedBefore = await mobileBackSnapshot('scope-switch-before');
  await page.eval('history.back()');
  await new Promise(resolve => setTimeout(resolve, 1200));
  const switchedAfter = await mobileBackSnapshot('scope-switch-after');
  console.log('#717 mobile Back trace ' + JSON.stringify({directBefore, directAfter, switchedBefore, switchedAfter}));
  check(directAfter.dock === 'closed' && directAfter.focus === 'open-public-search' && !new URL(directAfter.url).search,
    '#717 direct All submit first Back restores browse and launcher');
  await page.waitFor("document.querySelector('#explore')?.dataset.search==='closed' && document.activeElement?.id==='open-public-search' && !location.search", '#308 Back from a submitted mobile search returns to browse');
  await submit('mua');
  await page.click('#clear-public-search');
  await page.waitFor("document.querySelector('#explore')?.dataset.search==='open' && document.activeElement?.id==='public-query' && new URL(location.href).searchParams.get('search')==='works' && !new URL(location.href).searchParams.has('q') && !new URL(location.href).searchParams.has('cursor') && !document.querySelector('#public-query').value", '#308 clearing a submitted query keeps Works scope open for typing');
  await submit('mua');
  await page.waitFor("document.querySelector('.vk-public-row__title mark.vk-search-mark')", '#308 r1 highlights matched query terms in title/author');
  check(await page.eval(`(() => {
    const excerptMarks = document.querySelectorAll('.vk-public-row__excerpt mark');
    const st = document.querySelector('#public-results > .vk-public-scope');
    return excerptMarks.length === 0 && st.classList.contains('vk-ui-visually-hidden') && st.getAttribute('role') === 'status';
  })()`), '#308 r1 never highlights inside excerpt and keeps a screen reader status on mobile search');
  await page.eval(`(() => { const a=document.createElement('a'); a.href='/?search=works&q=mua&tag='+encodeURIComponent(${JSON.stringify(firstTag)}); document.body.append(a); a.click(); a.remove(); })()`);
  await page.waitFor(`new URL(location.href).searchParams.get('tag') === ${JSON.stringify(firstTag)}`, 'tagged query via in-app navigation');
  await page.waitFor("document.querySelector('#edit-search-tags')", 'editor for the applied query');
  await page.click('#edit-search-tags');
  await page.waitFor("document.querySelector('#tag-picker[open] #modal-tag-form a')", 'catalog choices are available');
  const choices = await page.eval(`[...document.querySelectorAll('#modal-tag-form fieldset')].map(group => {
    const link = group.querySelector('a');
    return {id: link.id, href: link.href, label: link.textContent.trim()};
  })`);
  check(choices.length === 2, '#603 live catalog offers form and theme destinations');
  const before = await page.eval('location.href');
  await page.key('Escape');
  await page.waitFor("!document.querySelector('#tag-picker').open && document.activeElement.id==='edit-search-tags'", 'Escape returns to trigger');
  await page.click('#edit-search-tags');
  await page.waitFor("document.querySelector('#tag-picker')?.open", 'tag editor is open before Back');
  await page.eval('history.back()');
  await new Promise(resolve => setTimeout(resolve, 1200));
  console.log('#717 tag Back trace ' + JSON.stringify({...(await page.eval(`({url:location.href, picker:document.querySelector('#tag-picker')?.open ?? null, focus:document.activeElement?.id, dock:document.querySelector('#explore')?.dataset.search})`)), history: await page.send('Page.getNavigationHistory', {})}));
  await page.waitFor("!document.querySelector('#tag-picker').open && document.activeElement.id==='edit-search-tags'", 'Back closes picker before navigating');
  check(await page.eval('location.href') === before, 'cancelling retains the query');
  await page.click('#edit-search-tags');
  await page.waitFor("document.querySelector('#tag-picker')?.open", 'picker is ready for outside dismissal');
  const outside = await page.eval(`(() => {
    const rect = document.querySelector('#tag-picker').getBoundingClientRect();
    return { x: innerWidth / 2, y: Math.max(0, rect.top / 2) };
  })()`);
  await page.send('Input.dispatchMouseEvent', { type: 'mousePressed', ...outside, button: 'left', clickCount: 1 });
  await page.send('Input.dispatchMouseEvent', { type: 'mouseReleased', ...outside, button: 'left', clickCount: 1 });
  await page.waitFor("!document.querySelector('#tag-picker').open && document.activeElement.id==='edit-search-tags'", 'outside click closes the picker');
  check(await page.eval('location.href') === before, 'outside dismissal preserves the applied query');
  for (const [index, choice] of choices.entries()) {
    const theme = index === 0 ? 'light' : 'dark';
    await page.eval(`document.documentElement.dataset.theme = ${JSON.stringify(theme)}`);
    await page.click('#edit-search-tags');
    await page.waitFor("document.querySelector('#tag-picker[open] #modal-tag-form a')", 'reopened catalog is ready for contrast and keyboard checks');
    await textContrast(page, theme, 'filter');
    await page.eval(`document.getElementById(${JSON.stringify(choice.id)}).focus()`);
    await page.key('Enter');
    // #738: the form and the theme branch are independent conditions. The first choice is the
    // applied form (one tag); a root without children then joins it and the sheet closes.
    const expected = index + 1;
    await page.waitFor(`location.href === ${JSON.stringify(choice.href)} && document.querySelectorAll('#applied-filters .vk-applied-tag').length === ${expected} &&
      [...document.querySelectorAll('#applied-filters .vk-applied-tag')].some(a => a.getAttribute('aria-label') === ${JSON.stringify('Bỏ lọc '+choice.label)}) &&
      !document.querySelector('#tag-picker')?.open && document.activeElement.id === 'community-stream'`, index ? '#738 a root without children keeps the form, closes picker and focuses results' : 'Enter applies one tag, closes picker and focuses results');
    const url = new URL(choice.href);
    check(url.searchParams.get('q') === 'mua' && url.searchParams.getAll('tag').length === expected && !url.searchParams.has('cursor'), 'choice retains query and the other facet, and resets cursor');
  }
  await checkHover(page, check, ['#applied-filters .vk-applied-tag']);
  const appliedLabels = "[...document.querySelectorAll('#applied-filters .vk-applied-tag')].map(a => a.getAttribute('aria-label'))";
  await page.eval('history.back()');
  await page.waitFor(`location.href === ${JSON.stringify(choices[0].href)} && JSON.stringify(${appliedLabels}) === ${JSON.stringify(JSON.stringify(['Bỏ lọc '+choices[0].label]))}`, 'Back restores first tag');
  await page.eval('history.forward()');
  await page.waitFor(`location.href === ${JSON.stringify(choices[1].href)} && ${appliedLabels}.includes(${JSON.stringify('Bỏ lọc '+choices[1].label)})`, 'Forward restores the added branch');
  check(await page.eval("!document.querySelector('#tag-picker').open"), 'Forward to the applied branch keeps its finished picker closed');
  check(await page.eval("document.querySelectorAll('#applied-filters .vk-applied-tag').length === 2 && !!document.querySelector('#clear-applied-tags')"), 'applied filters are visible and removable');
  await page.waitFor("document.querySelector('#edit-search-tags')", 'applied catalog');
  await page.click('#edit-search-tags');
  await page.waitFor("document.querySelector('#tag-picker').open", '#258 reopen unchanged picker for cancellation');
  await page.click('#close-tag-filters');
  await page.waitFor("!document.querySelector('#tag-picker').open && document.activeElement.id==='edit-search-tags'", '#308 Close restores the trigger');
  await page.click('#clear-applied-tags');
  await page.waitFor("!new URL(location.href).searchParams.has('tag') && new URL(location.href).searchParams.get('q')==='mua' && document.querySelector('.vk-public-row')", 'remove filter and keep the query');

  // IME composition is simulated through CDP (`Input.imeSetComposition`); it is not a named OS IME
  // session. Keys are trusted (`Input.dispatchKeyEvent`): unlike a dispatched DOM event they do
  // trigger the form's implicit submission, so a missing guard would navigate here.
  const old = await page.eval('location.href');
  await page.eval("(() => { const i=document.querySelector('#public-query'); i.focus(); i.select(); })()");
  await page.send('Input.imeSetComposition', { text: 'mư', selectionStart: 2, selectionEnd: 2 });
  await page.key('Enter');
  await new Promise((resolve) => setTimeout(resolve, 400));
  check(await page.eval('location.href') === old, 'a trusted Enter while composing does not commit a partial search');
  await page.send('Input.insertText', { text: 'mưa' });
  await page.key('Enter');
  await page.waitFor("new URL(location.href).searchParams.get('q') === 'mưa'", 'the committed text applies with Enter');
  check(true, 'after the commit the same Enter applies the search (the guard only holds composition)');

  await goto('/?q=mua');
  await page.waitFor("document.querySelector('.vk-public-row__link')", 'real title search');
  const returnPath = await page.eval('location.pathname + location.search');
  await page.click('.vk-public-row__link');
  await page.waitFor("document.querySelector('#reader-return') && document.querySelector('#reader-paper')", 'reader from search');
  check(await page.eval("document.querySelector('#reader-return').getAttribute('href').startsWith(" + JSON.stringify(returnPath) + ") && document.querySelector('#reader-return').textContent.includes('Về kết quả tìm kiếm')"), 'reader return preserves applied query and shows search return label');
  check(await page.eval("Math.abs(document.querySelector('#reader-header .vk-ui-avatar').getBoundingClientRect().width-44)<1"), 'reader avatar is exactly 44px');
  await page.capture('discovery-reader', { boundary: 'real-public-api', scenario: 'reader-return' });
  for (const width of [320, 390]) {
    await page.viewport(width, 480);
    const reader = await page.eval(`(async () => {
      document.documentElement.style.fontSize = '200%';
      await document.fonts.ready;
      const header = document.querySelector('#reader-header'), body = document.querySelector('.vk-document');
      return { gap: body.getBoundingClientRect().top - header.getBoundingClientRect().bottom,
        font: getComputedStyle(body).fontSize, context: !header.textContent.includes('Bản công khai')
          && header.firstElementChild.matches('h1') && header.lastElementChild.matches('.vk-reader__byline-row') && !!header.lastElementChild.querySelector('.vk-work-byline') };
    })()`);
    check(reader.gap > 0 && reader.gap <= 25 && reader.font === '34px' && reader.context,
      `${width}px / 200%: untagged Reader reaches the full-size text within the header spacing budget (${JSON.stringify(reader)})`);
  }
  await page.viewport(390);
  await page.eval("document.documentElement.style.fontSize='100%'");
  await page.click('#reader-return');
  await page.waitFor("document.activeElement?.matches('.vk-public-row__link')", 'reader return focuses the opened result');
  await page.click('#close-public-search');
  await page.waitFor("location.search==='' && document.querySelector('#explore').dataset.search==='closed' && document.activeElement?.id==='open-public-search' && getComputedStyle(document.querySelector('#bottom-navigation')).display!=='none'", '#308 r1 close-public-search returns to browse with focus on launcher');

  await tagRecovery(page, { args, check }, 'active');

  const catalog = await (await fetch(args.base + '/api/v1/tags')).json();
  const tag = catalog.tags.find(t => t.label === 'Ký ức');
  const route = '/tags/' + tag.tag_id + '/ky-uc';
  const response = await fetch(args.base + route);
  const html = await response.text();
  check(response.status === 200 && html.includes(tag.label) && html.includes(tag.description), 'tag detail SSR uses canonical catalog name and description');
  await goto(route);
  check(await page.eval("document.querySelector('#navigation-primary a[href=\"/\"]')?.getAttribute('aria-current')==='page'"), 'tag detail belongs to Explore');
  await goto(route+'?q=no-match-empty-258');
  await page.waitFor("document.querySelector('.vk-empty-state__art')?.complete && document.querySelector('.vk-empty-state__art')?.naturalWidth===512", '#258 tag empty artwork');
  check(await page.eval("document.querySelectorAll('#public-results [role=status]').length===1 && document.querySelectorAll('#community-stream h2').length===1 && document.querySelector('.vk-empty-state__message').textContent==='Thử một từ khóa khác.'"), '#258/#405 tag search miss keeps one result heading and status');
  await emptyMatrix('tag');
  await page.viewport(1440);
  await page.eval("document.documentElement.style.fontSize='100%'");

  const alias = await fetch(args.base + '/the/' + encodeURIComponent('hồi-ức'), { redirect:'manual' });
  check(alias.status === 301 && alias.headers.get('location')===route, 'alias tag route redirects using server canonical identity');
  for (const spelling of [tag.slug.toUpperCase(), tag.slug.normalize('NFD')]) {
    const normalized = await fetch(args.base+'/the/'+encodeURIComponent(spelling), {redirect:'manual'});
    check(normalized.status===301 && normalized.headers.get('location')===route, 'uppercase/NFD uses the provider canonical tag URL');
  }
  const unknown = await fetch(args.base + '/the/khong-ton-tai-100');
  const unknownHtml = await unknown.text();
  check(unknown.status === 404 && unknownHtml.includes('Không tìm thấy thẻ này') && !unknownHtml.includes('/pkg/empty/'), 'unknown tag has its own SSR 404 without absence artwork');
  await invalidCursorRecovery(page, args, check);

  // Native browser GET, with page JS disabled and WASM preloads blocked.
  // A decoded image from an earlier matrix must not bypass either failure fixture.
  await page.send('Network.setCacheDisabled', {cacheDisabled:true});
  await page.send('Network.clearBrowserCache');
  await page.send('Network.setBlockedURLs', { urls:[args.base+'/pkg/vink.js*',args.base+'/pkg/vink_bg.wasm*',args.base+'/pkg/empty/*'] });
  await page.send('Emulation.setScriptExecutionDisabled', { value:true });
  try {
    await page.goto(args.base + route);
    const tagEntry = await page.send('Page.getNavigationHistory');
    const query = 'nhịp tìm 623';
    await page.eval("document.querySelector('#public-query').focus()");
    await page.send('Input.insertText', { text: query });
    await page.key('Enter', 0, { settle: false });
    const submitted = `location.pathname === ${JSON.stringify(route)} &&
      new URL(location.href).searchParams.get('q') === ${JSON.stringify(query)} &&
      document.querySelector('#clear-public-search')?.getAttribute('href') === ${JSON.stringify(route)} &&
      document.querySelector('#clear-public-tags') &&
      new URL(document.querySelector('#clear-public-tags').href).searchParams.get('q') === ${JSON.stringify(query)}`;
    await page.waitFor(submitted, 'native tag form retains the tag and exposes distinct recoveries');
    check(await page.eval("document.documentElement.dataset.hydrated !== 'true' && !new URL(location.href).searchParams.has('cursor')"),
      '#623 Enter submits the dedicated tag GET with scripting disabled and no stale cursor');
    const resultEntry = await page.send('Page.getNavigationHistory');
    await page.send('Page.navigateToHistoryEntry', { entryId: tagEntry.entries[tagEntry.currentIndex].id });
    await page.waitFor(`location.pathname === ${JSON.stringify(route)} && !location.search`, 'Back restores the unfiltered tag');
    await page.send('Page.navigateToHistoryEntry', { entryId: resultEntry.entries[resultEntry.currentIndex].id });
    await page.waitFor(submitted, 'Forward restores the submitted tag and both recoveries');

    await page.goto(args.base + '/?q=mua');
    check(await page.eval("[...document.querySelectorAll('#dock-tag-form a')].length>0 && [...document.querySelectorAll('#dock-tag-form a')].every(a=>new URL(a.href).searchParams.getAll('tag').length===1 && new URL(a.href).searchParams.get('q')==='mua')"), '#603 SSR exposes one-tag destinations retaining q');
    check(await page.eval("document.querySelector('.vk-public-row__link').href.includes('?q=mua')"), 'no-JS SSR supplies contextual reader links');
    await page.eval("document.querySelector('#public-query').value='khong-co-ket-qua-100'");
    const point = await page.eval("(() => { const b=document.querySelector('#public-search button[type=submit]'); b.scrollIntoView(); const r=b.getBoundingClientRect(); return {x:r.x+r.width/2,y:r.y+r.height/2}; })()");
    for (const type of ['mousePressed','mouseReleased']) await page.send('Input.dispatchMouseEvent', {type,...point,button:'left',clickCount:1});
    await page.waitFor("new URL(location.href).searchParams.get('q')==='khong-co-ket-qua-100' && document.querySelector('[data-testid=public-no-results]')", 'native GET result');
    await page.waitFor("document.querySelector('.vk-empty-state__art')?.complete", '#258 blocked artwork finishes with failure');
    check(await page.eval("document.querySelector('.vk-empty-state__art').naturalWidth===0 && document.documentElement.dataset.hydrated!=='true' && document.querySelector('.vk-empty-state__message').textContent==='Thử một từ khóa khác.' && new URL(document.querySelector('#clear-public-search').href).searchParams.get('search')==='works' && !new URL(document.querySelector('#clear-public-search').href).searchParams.has('q') && !new URL(document.querySelector('#clear-public-search').href).searchParams.has('cursor') && document.querySelectorAll('#public-results [role=status]').length===1"), '#258/#405 blocked artwork before hydration leaves useful HTML and GET recovery');
    // page.click waits for animation frames; those callbacks do not run with page JS disabled.
    // Use the same native pointer path as the no-JS search above, without a JS click fallback.
    for (const selector of ['#tag-dock summary', '#dock-tag-form a']) {
      // Native details can finish opening after the mouse release. Wait for its
      // actual hit target without relying on page scripts or a synthetic click.
      const probe = `(() => {
        const el = document.querySelector(${JSON.stringify(selector)});
        if (!el?.getClientRects().length) return {hit:false};
        el.scrollIntoView({block:'center', behavior:'instant'});
        const r = el.getBoundingClientRect(), x = r.x + r.width/2, y = r.y + r.height/2;
        return {x, y, hit:el.contains(document.elementFromPoint(x,y))};
      })()`;
      await page.waitFor(`${probe}.hit`, '#225 native filter target ' + selector);
      const target = await page.eval(probe);
      check(target.hit, '#225 no-JS pointer hits the native filter target '+selector);
      for (const type of ['mousePressed','mouseReleased']) await page.send('Input.dispatchMouseEvent',{type,x:target.x,y:target.y,button:'left',clickCount:1});
    }
    await page.waitFor("new URL(location.href).searchParams.get('q')==='khong-co-ket-qua-100' && new URL(location.href).searchParams.getAll('tag').length===1 && !new URL(location.href).searchParams.has('cursor')", '#225 no-JS catalog link preserves q/tag through native GET and resets cursor');
    // A corrupt response before hydration must not own any state meaning or recovery.
    let corruptRequests=0;
    const corruptArt = ({sessionId,method,params}) => {
      if (sessionId===page.sessionId && method==='Fetch.requestPaused') {
        corruptRequests++;
        page.send('Fetch.fulfillRequest', {requestId:params.requestId,responseCode:200,
          responseHeaders:[{name:'Content-Type',value:'image/webp'},{name:'Cache-Control',value:'no-store'}],
          body:Buffer.from('invalid WebP fixture #258').toString('base64')}).catch(()=>{});
      }
    };
    page.cdp.listeners.push(corruptArt);
    await page.send('Network.setBlockedURLs', {urls:[args.base+'/pkg/vink.js*',args.base+'/pkg/vink_bg.wasm*']});
    await page.send('Fetch.enable', {patterns:[{urlPattern:args.base+'/pkg/empty/*',requestStage:'Request'}]});
    try {
      await page.goto(args.base+'/?q=corrupt-art-258');
      await page.waitFor("document.querySelector('.vk-empty-state__art')?.complete", '#258 corrupt image completes with failure');
      check(corruptRequests===1, '#258 exactly one corrupt artwork response was actually injected');
      check(await page.eval(`(() => {
        const art=document.querySelector('.vk-empty-state__art'), box=art.getBoundingClientRect();
        return art.naturalWidth===0 && box.width>0 && Math.abs(box.height/box.width-427/512)<0.01 &&
          document.querySelector('.vk-empty-state__message').textContent==='Thử một từ khóa khác.' &&
          new URL(document.querySelector('#clear-public-search').href).searchParams.get('search')==='works' &&
          !new URL(document.querySelector('#clear-public-search').href).searchParams.has('q') &&
          !new URL(document.querySelector('#clear-public-search').href).searchParams.has('cursor') &&
          document.querySelectorAll('#public-results [role=status]').length===1;
      })()`), '#258 corrupt image before hydration keeps reserved space, one HTML status and real recovery');
    } finally {
      await page.send('Fetch.disable');
      page.cdp.listeners=page.cdp.listeners.filter(listener=>listener!==corruptArt);
    }

  } finally {
    await page.send('Emulation.setScriptExecutionDisabled',{value:false});
    await page.send('Network.setBlockedURLs',{urls:[]});
    await page.send('Network.setCacheDisabled',{cacheDisabled:false});
  }
  await goto('/');
  await catalogRecovery(page, {args, check, goto});
  await goto('/?q=missing-return-258#work-00000000-0000-4000-8000-000000000258');
  await page.waitFor("document.activeElement?.id==='community-stream'", '#258 missing reader-return row focuses the named results landmark');
  check(await page.eval("document.activeElement.getAttribute('aria-label')==='Tác phẩm khám phá' && document.activeElement.getClientRects().length>0"), '#258 reader-return fallback is a visible, named target');
  for (const width of [390, 1440]) {
    await page.viewport(width);
    await goto('/');
    await submittedReadKeepsTyping(page, {args, check});
  }
  await goto('/');
}

// Both loopback servers read the same seeded catalog. The guest server has no dev principal.
export async function tagRecovery(page, { args, check }, standing) {
  const catalog = await (await fetch(args.base+'/api/v1/tags')).json();
  const poetry = '/tags/' + catalog.tags.find(t=>t.slug==='thơ').tag_id + '/tho';
  const goto = async path => {
    await page.goto(args.base + path);
    await page.waitFor("document.documentElement.dataset.hydrated === 'true' && document.querySelector('#public-query, #open-public-search')", 'tag discovery hydration');
  };
  await goto('/');
  await page.waitFor("document.querySelector('#open-tag-filters')", 'works mode exposes its catalog');
  const otherModes = await page.eval(`[...document.querySelectorAll('.vk-explore-modes a')]
    .filter(link => link.id !== 'explore-mode-works').map(link => link.id)`);
  for (const mode of otherModes) {
    await page.click('#' + mode);
    await page.waitFor(`document.getElementById(${JSON.stringify(mode)})?.getAttribute('aria-current') === 'page'`,
      'selected mode on its own URL');
    check(await page.eval("!document.querySelector('#open-tag-filters, #tag-dock, #tag-picker')"),
      'tag filter belongs only to All works: ' + standing + ' / ' + mode);
    await page.click('#explore-mode-works');
    await page.waitFor("document.querySelector('#open-tag-filters')", 'returning to works restores tag launcher');
  }
  await goto(poetry);
  const session = await page.eval("fetch('/api/v1/auth/session').then(response => response.json()).then(session => session.state)");
  check(session === standing, 'tag capture uses the requested local session: ' + standing);
  const response = await fetch(args.base + '/api/v1/works?tag=' + encodeURIComponent('thơ'));
  check(response.ok, 'c049 public works fixture responds: HTTP ' + response.status);
  const { works, filters, next_cursor } = await response.json();
  check(filters.tags.length === 1 && filters.tags[0].resolution === 'canonical' &&
    filters.tags[0].tag.slug === 'thơ' && works.length === 0 && next_cursor === null,
    'c049 requires an empty canonical Thơ tag for ' + standing + ': ' + works.length + ' works on page');
  await page.waitFor("document.querySelector('.vk-empty-state__art')?.naturalWidth === 512", 'c049 true empty tag retains artwork');
  for (const [width,height,scale,theme] of [[390,844,100,'light'],[390,844,100,'dark'],[320,540,150,'light'],[320,540,200,'dark'],[1440,900,100,'dark']]) {
    await page.viewport(width,height);
    await page.eval(`document.documentElement.dataset.theme=${JSON.stringify(theme)}; document.documentElement.style.fontSize='${scale}%'; document.fonts.ready`);
    check(await page.eval(`(() => {
      const a=document.querySelector('.vk-ui-back-link'), h=document.querySelector('#explore-heading h1'),
        input=document.querySelector('#public-query'), search=input.closest('form'), main=document.querySelector('#community-stream');
      return a.getAttribute('href')==='/' && a.textContent.trim()==='Về Khám phá' && a.firstElementChild.matches('[data-icon=arrow-back][aria-hidden=true]') &&
        h.textContent==='Thơ' && h.classList.contains('vk-ui-type-title') &&
        getComputedStyle(h).fontSize === (22 * ${scale} / 100) + 'px' && a.getBoundingClientRect().bottom<=h.getBoundingClientRect().top+1 &&
        search.getBoundingClientRect().top>=h.getBoundingClientRect().bottom-1 && input.labels[0].textContent==='Tìm trong thẻ' &&
        !document.querySelector('#open-tag-filters,.vk-explore-modes') && !main.querySelector('a[href="/"]') &&
        document.documentElement.scrollWidth<=innerWidth;
    })()`), 'c049 parent, separate heading, native search and sole recovery '+[width,scale,theme]);
    await page.capture('603-c049-'+[standing,width,scale,theme].join('-'), {scenario:'tag-empty',boundary:'Product SSR + hydrated Chrome · '+standing,requestedScene:{width,height,scale,theme}});
  }
  const up = await collectElementAccessibility(page, '.vk-ui-back-link');
  const search = await collectElementAccessibility(page, '#public-query');
  check(!up.ax.ignored && up.ax.role === 'link' && up.ax.name === 'Về Khám phá' &&
    !search.ax.ignored && search.ax.role === 'searchbox' && search.ax.name === 'Tìm trong thẻ',
    'tag navigation and search expose their native accessible names');
  await goto(poetry+'?q=muc-603');
  check(await page.eval(`new URL(document.querySelector('#clear-public-tags').href).searchParams.get('q')==='muc-603' &&
    document.querySelector('#clear-public-search').getAttribute('href')===${JSON.stringify(poetry)}`), 'tag page clear-filter retains q and clear-query retains tag');
}

async function catalogRecovery(page, {args, check, goto}) {
  const catalog = await (await fetch(args.base+'/api/v1/tags')).json();
  const tag = catalog.tags.find(tag=>tag.facet==='form');
  await goto('/?q=mua&tag='+encodeURIComponent(tag.slug));
  const requests = [];
  const gate = ({sessionId,method,params}) => {
    if (sessionId===page.sessionId && method==='Fetch.requestPaused') requests.push(params.requestId);
  };
  const answer = async (status, body) => {
    const deadline = Date.now()+10000;
    while (!requests.length && Date.now()<deadline) await new Promise(resolve=>setTimeout(resolve,25));
    check(requests.length===1, '#308 one catalog request awaits an answer');
    await page.send('Fetch.fulfillRequest', {requestId:requests.shift(), responseCode:status,
      responseHeaders:[{name:'Content-Type',value:'application/json'}],
      body:Buffer.from(JSON.stringify(body)).toString('base64')});
  };
  await page.viewport(390);
  // #738: the sheet and its catalog read belong to the Khám phá mode, not to each URL, so a new
  // query reuses the catalog; leaving the Works scope and coming back mounts a fresh read.
  await page.eval("document.querySelector('#public-query').value='mot-tu-khoa-moi'; document.querySelector('#public-search').requestSubmit()");
  await page.waitFor("new URL(location.href).searchParams.get('q')==='mot-tu-khoa-moi' && document.querySelector('#edit-search-tags')", '#738 a new query keeps the loaded catalog');
  await page.click('#search-scope-authors');
  await page.waitFor("!document.querySelector('#edit-search-tags') && document.querySelector('#author-search-results-heading')", 'Authors scope has no tag sheet');
  page.cdp.listeners.push(gate);
  await page.send('Fetch.enable', {patterns:[{urlPattern:args.base+'/api/v1/tags*',requestStage:'Request'}]});
  try {
    await page.click('#search-scope-works');
    await page.waitFor("document.querySelector('[data-testid=tag-catalog-loading]') && !document.querySelector('#edit-search-tags')", '#308 pending catalog announces loading');
    await answer(503, {error:{code:'dependency_unavailable'}});
    await page.waitFor("document.querySelector('#edit-search-tags')", '#308 failed catalog retains entry');
    await page.click('#edit-search-tags');
    await page.waitFor("document.querySelector('#tag-picker [role=alert]') && document.querySelector('#retry-tag-catalog')", '#308 catalog error offers retry');
    check(requests.length===0 && await page.eval("!!document.querySelector('#applied-filters a') && !document.querySelector('#modal-tag-form')"), '#308 opening does not refetch or replace applied tags');
    await page.click('#retry-tag-catalog');
    await page.waitFor("document.querySelector('#tag-picker [role=status]')?.textContent.includes('Đang tải')", '#308 loading on explicit retry');
    await answer(200, {tags:[],truncated:false});
    await page.waitFor("document.querySelector('#tag-picker [role=status]')?.textContent.includes('Chưa có thẻ')", '#308 empty successful result');
    await page.click('#close-tag-filters');
    await page.waitFor("document.activeElement?.id==='public-query'", '#308 close focuses search when the launcher has been removed');
    check(await page.eval("!document.querySelector('#edit-search-tags, #tag-dock, #modal-tag-form') && !!document.querySelector('#applied-filters a')"), '#308 empty catalog removes filter surfaces and keeps the active tag removal link');
    await page.click('#applied-filters a');
    await answer(200, {tags:[tag],truncated:false});
    await page.waitFor("document.querySelector('#edit-search-tags')", '#308 one-facet catalog');
    await page.click('#edit-search-tags');
    const renamed = { ...tag, label: 'Dạng bài đã đổi' };
    await answer(200, {tags:[renamed],truncated:false});
    await page.waitFor("document.querySelector('#modal-tag-form')?.textContent.includes('Dạng bài đã đổi')",
      '#740 reopening the mounted sheet uses the updated catalog response');
    check(await page.eval(`(() => {
      const url = new URL(location.href), groups = document.querySelectorAll('#modal-tag-form legend');
      return url.searchParams.get('q')==='mot-tu-khoa-moi' && !url.searchParams.has('tag') &&
        groups.length===1 && groups[0].textContent==='Dạng bài';
    })()`), '#308 removing an applied tag keeps q, and only available groups render');
    await page.key('Escape');
  } finally {
    await page.send('Fetch.disable');
    page.cdp.listeners = page.cdp.listeners.filter(listener=>listener!==gate);
  }
}

async function submittedReadKeepsTyping(page, {args, check}) {
  const query='pending-submit-258', draft='chữ đang gõ trong lúc tìm kiếm';
  const response=await (await fetch(args.base+'/api/v1/works?q='+query)).json();
  // R4.2 (#404): the search dock opens from its icon at every width; Enter submits.
  await page.click('#open-public-search');
  await page.waitFor("document.activeElement?.id==='public-query'", 'search dock input ready for typing');
  await page.click('#search-scope-works');
  await page.waitFor("document.querySelector('#search-scope-works')?.getAttribute('aria-current')==='page'", 'Works scope for delayed work result');
  const commit = async () => {
    await page.eval("document.querySelector('#public-query').focus()");
    await page.key('Enter');
  };
  const held=[];
  const gate=({sessionId,method,params})=>{
    if(sessionId!==page.sessionId || method!=='Fetch.requestPaused') return;
    if(new URL(params.request.url).searchParams.get('q')===query) held.push(params.requestId);
    else page.send('Fetch.continueRequest',{requestId:params.requestId}).catch(()=>{});
  };
  page.cdp.listeners.push(gate);
  await page.send('Fetch.enable',{patterns:[{urlPattern:args.base+'/api/v1/works*',requestStage:'Request'}]});
  try {
    await page.eval("document.querySelector('#public-query').focus(); document.querySelector('#public-query').select()");
    await page.send('Input.insertText',{text:query});
    await commit();
    const deadline=Date.now()+10000;
    while(!held.length && Date.now()<deadline) await new Promise(resolve=>setTimeout(resolve,25));
    check(held.length===1,'#258 submitted search response is actually held');
    await page.waitFor("new URL(location.href).searchParams.get('q')==='pending-submit-258' && document.querySelector('#public-query')",'#258 submitted scope mounts while its read is pending');
    await page.eval("window.__pending258Input=document.querySelector('#public-query'); window.__pending258Input.focus(); window.__pending258Input.select()");
    await page.send('Input.insertText',{text:draft});
    await page.send('Fetch.fulfillRequest',{requestId:held.shift(),responseCode:200,
      responseHeaders:[{name:'Content-Type',value:'application/json'}],body:Buffer.from(JSON.stringify(response)).toString('base64')});
    await page.waitFor("document.querySelector('[data-testid=public-no-results]')",'#258 submitted search resolves while a new query is being typed');
    await page.eval('new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)))');
    check(await page.eval(`document.activeElement===window.__pending258Input && document.querySelector('#public-query')===window.__pending258Input && window.__pending258Input.value===${JSON.stringify(draft)} && window.__pending258Input.selectionStart===${draft.length}`),
      '#258 a submitted read finishing cannot steal focus/caret from a newer unapplied query');
    await commit();
    await page.waitFor(`new URL(location.href).searchParams.get('q')===${JSON.stringify(draft)} && document.querySelector('#public-results') && document.activeElement?.id==='community-stream'`,'#258 the newer query commits with landmark focus');
    await commit();
    await page.waitFor("document.activeElement?.id==='community-stream'",'#258 repeating the same submitted query still focuses the landmark');
  } finally {
    for(const requestId of held) await page.send('Fetch.failRequest',{requestId,errorReason:'Aborted'}).catch(()=>{});
    await page.send('Fetch.disable');
    page.cdp.listeners=page.cdp.listeners.filter(listener=>listener!==gate);
    await page.eval('delete window.__pending258Input');
  }
}

// The dock opens below the tabs from the search icon or “/” and restores focus on Escape.
async function desktopSearchDock(page, {args, check, ready}) {
  await page.viewport(1440);
  await page.eval("document.documentElement.dataset.theme='light'; document.documentElement.style.fontSize='100%'; scrollTo(0,0)");
  await page.goto(args.base + '/');
  await ready();
  const url = await page.eval('location.href');
  await page.eval("const probe=document.createElement('input'); probe.id='dock-probe'; document.body.append(probe); probe.focus()");
  await page.key('/');
  check(await page.eval("document.querySelector('#explore').dataset.search==='closed' && document.activeElement.id==='dock-probe' && document.activeElement.value==='/'"),
    '#404 “/” typed in another field stays text and does not open the dock');
  await page.eval("document.querySelector('#dock-probe').remove(); document.activeElement?.blur()");
  await page.key('/');
  await page.waitFor("document.querySelector('#explore').dataset.search==='open' && document.activeElement?.id==='public-query'", '#404 “/” opens the dock and focuses its field');
  const dock = await page.eval(`(() => {
    const field=document.querySelector('#public-search .vk-ui-search__shell'), shell=field.getBoundingClientRect();
    return {url: location.href, height: shell.height, radius: getComputedStyle(field).borderTopLeftRadius,
      exclusive: !document.querySelector('#open-public-search, .vk-explore-modes, #open-tag-filters') && document.querySelectorAll('[role=search]').length === 1 && document.querySelectorAll('.vk-search-scopes').length === 1,
      close: document.querySelector('#close-public-search').getClientRects().length > 0,
      submits: [...document.querySelectorAll('#public-search button[type=submit]')].filter(button => button.checkVisibility({visibilityProperty: true})).length};
  })()`);
  check(new URL(dock.url).searchParams.get('search') === 'all' && Math.abs(dock.height - 56) < 1 && parseFloat(dock.radius) >= dock.height / 2 && dock.exclusive && dock.close && dock.submits === 1,
    '#717 Search replaces browse chrome with one dock and scope row ' + JSON.stringify(dock));
  await page.capture('discovery-r4-dock-1440-light', { boundary: 'real-public-api', scenario: 'r4-search-dock' });
  await page.send('Input.insertText', { text: 'chưa gửi' });
  await page.eval("document.querySelector('#public-query').dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true}))");
  await page.key('Escape');
  await page.eval("new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))");
  check(await page.eval("document.querySelector('#explore').dataset.search==='open'"), '#404 Escape during IME composition keeps the dock open');
  await page.eval("document.querySelector('#public-query').dispatchEvent(new CompositionEvent('compositionend',{bubbles:true}))");
  await page.key('Escape');
  await page.waitFor(`document.querySelector('#explore').dataset.search==='closed' && document.activeElement?.id==='open-public-search' && location.href===${JSON.stringify(url)}`,
    '#404 Escape closes the dock and returns focus to the search icon');
  await page.eval("document.querySelector('#open-public-search').click()");
  await page.waitFor("document.querySelector('#explore').dataset.search==='open' && document.activeElement?.id==='public-query'", '#404 the icon reopens the dock');
  check(await page.eval("document.querySelector('#public-query').value===''"), '#404 closing dropped the unsent text');
  await page.click('#close-public-search');
  await page.waitFor("document.querySelector('#explore').dataset.search==='closed' && document.activeElement?.id==='open-public-search'", '#404 ← closes the dock and returns focus');

  // R4.3 (#427 AC-03, R4-INV-06): SSR /?q=… opens the dock with q; closing via ← or Escape drops
  // q (and cursor), keeps applied tags, and never leaves a hidden active filter.
  const ssrQueryRes = await fetch(args.base + '/?q=mua');
  const ssrQueryHtml = await ssrQueryRes.text();
  check(ssrQueryRes.status === 200 &&
    /<div\b[^>]*\bid="explore"[^>]*\bdata-search="open"/.test(ssrQueryHtml) &&
    /<input\b[^>]*\bid="public-query"[^>]*\bvalue="mua"/.test(ssrQueryHtml),
    '#427 AC-03 SSR /?q=mua renders with the search dock open and value="mua" before hydration');

  await page.goto(args.base + '/?q=mua');
  await ready();
  check(await page.eval("document.querySelector('#explore').dataset.search==='open' && document.querySelector('#public-query').value==='mua' && document.querySelector('#public-query').getClientRects().length>0 && !document.querySelector('#open-public-search, .vk-explore-modes')"),
    '#404/#427 AC-03 desktop SSR /?q=mua opens the dock with q kept');
  await page.click('#close-public-search');
  await page.waitFor("location.search==='' && document.querySelector('#explore').dataset.search==='closed' && !document.querySelector('#public-query') && document.activeElement?.id==='open-public-search'",
    '#427 AC-03 closing desktop /?q=mua via #close-public-search drops q, closes dock and restores launcher focus');

  await page.goto(args.base + '/?q=mua');
  await ready();
  await page.eval("document.querySelector('#public-query').focus()");
  await page.key('Escape');
  await page.waitFor("location.search==='' && document.querySelector('#explore').dataset.search==='closed' && !document.querySelector('#public-query') && document.activeElement?.id==='open-public-search'",
    '#427 AC-03 closing desktop /?q=mua via Escape drops q, closes dock and restores launcher focus');

  const catalog = await (await fetch(args.base + '/api/v1/tags')).json();
  const keptTag = catalog.tags.find(tag => tag.label === 'Ký ức');
  check(Boolean(keptTag), '#427 AC-03 uses the seeded Ký ức tag');
  // A stale cursor still belongs to the incoming URL and must be removed when closing the dock.
  const taggedQuery = new URLSearchParams({q: 'mua', tag: keptTag.slug, cursor: 'stale-discovery'});
  for (const width of [1440,390]) {
    await page.viewport(width, 844);
    for (const via of ['button', 'Escape']) {
      await page.goto(args.base + '/?' + taggedQuery);
      await ready();
      const label = `${width}px / ${via}`;
      check(await page.eval(`(() => {
        const query = new URL(location.href).searchParams;
        return document.querySelector('#explore').dataset.search === 'open' &&
          document.querySelector('#public-query').value === 'mua' &&
          document.querySelector('#public-query').getClientRects().length > 0 &&
          query.get('tag') === ${JSON.stringify(keptTag.slug)} && query.has('cursor') &&
          (${width} > 759 || getComputedStyle(document.querySelector('#bottom-navigation')).display === 'none');
      })()`), `#427 AC-03 ${label}: direct q/tag/cursor URL opens the dock`);
      if (via === 'button') {
        await page.click('#close-public-search');
      } else {
        await page.eval("document.querySelector('#public-query').focus()");
        await page.key('Escape');
      }
      await page.waitFor(`(() => {
        const query = new URL(location.href).searchParams;
        return !query.has('q') && !query.has('cursor') &&
          query.get('tag') === ${JSON.stringify(keptTag.slug)} &&
          document.querySelector('#explore').dataset.search === 'closed' &&
          !document.querySelector('#public-query') &&
          document.activeElement?.id === 'open-public-search' &&
          (${width} > 759 || getComputedStyle(document.querySelector('#bottom-navigation')).display !== 'none');
      })()`, `#427 AC-03 ${label}: closing drops q/cursor, retains tag and restores launcher focus`);
    }
  }

  await page.viewport(1440);
  await page.goto(args.base + '/');
  await ready();
}

// #427 AC-02 / DQ-03: the same mode destinations are reachable at every width.
export async function checkExploreModesTabAndAx(page, {check, label, member = true}) {
  const destinations = expectedExploreModes(member);
  const stops = [];
  await page.eval("document.querySelector('#open-public-search').focus()");
  for (let step = 0; step <= destinations.length; step++) {
    await page.key('Tab');
    stops.push(await page.eval(`(() => {
      const active = document.activeElement;
      return active?.closest('.vk-explore-modes') ? active.id : null;
    })()`));
  }
  check(JSON.stringify(stops) === JSON.stringify([...destinations.map(([id]) => id), null]),
    `#427 AC-02 ${label}: Tab visits each mode once in order and leaves the navigation (${JSON.stringify(stops)})`);

  await page.send('Accessibility.enable');
  for (const [id, name] of destinations) {
    const {present, ax, dom} = await collectElementAccessibility(page, '#' + id);
    check(present && !ax.ignored && ax.role === 'link' && ax.name === name &&
      dom.ariaCurrent === (id === 'explore-mode-works' ? 'page' : null),
      `#427 AC-02 ${label}: #${id} has the expected AX link name and current state (${JSON.stringify(ax)})`);
  }
  const {nodes} = await page.send('Accessibility.getFullAXTree');
  const nav = nodes.filter(node => !node.ignored && node.role?.value === 'navigation' &&
    node.name?.value === 'Chế độ Khám phá');
  const byId = new Map(nodes.map(node => [node.nodeId, node]));
  const exposed = [];
  const queue = [...(nav[0]?.childIds ?? [])];
  while (queue.length) {
    const node = byId.get(queue.shift());
    if (!node) continue;
    if (!node.ignored && ['link', 'button', 'DisclosureTriangle'].includes(node.role?.value)) {
      exposed.push([node.role.value, node.name?.value]);
    }
    queue.push(...(node.childIds ?? []));
  }
  check(nav.length === 1 && JSON.stringify(exposed) === JSON.stringify(destinations.map(([, name]) => ['link', name])),
    `#427 AC-02 ${label}: AX navigation exposes one set of mode links (${JSON.stringify(exposed)})`);
  await page.eval("document.activeElement?.blur(); scrollTo(0,0)");
}

// Revalidation changes freshness text, not the identity of focused recovery controls.
async function emptyRefreshFocus(page, {args, check}) {
  const held = [];
  const gate = ({sessionId, method, params}) => {
    if (sessionId === page.sessionId && method === 'Fetch.requestPaused') held.push(params.requestId);
  };
  page.cdp.listeners.push(gate);
  await page.send('Fetch.enable', {patterns:[{urlPattern:args.base+'/api/v1/works*', requestStage:'Request'}]});
  try {
    await page.eval(`(() => {
      const recovery = document.querySelector('#clear-public-search');
      window.__empty258 = { recovery, now: performance.now.bind(performance) };
      recovery.focus();
      performance.now = () => window.__empty258.now() + 121000;
      window.dispatchEvent(new Event('focus'));
    })()`);
    const deadline = Date.now()+10000;
    while (!held.length && Date.now()<deadline) await new Promise(resolve=>setTimeout(resolve, 25));
    check(held.length===1, '#258 empty revalidation is actually held');
    await page.waitFor("document.querySelector('#public-collection').dataset.refreshing==='true'", '#258 retained empty refreshing');
    const stable = () => page.eval(`document.querySelector('#clear-public-search')===window.__empty258.recovery &&
      document.activeElement===window.__empty258.recovery && !document.querySelector('[data-testid=public-no-results]') &&
      document.querySelector('[data-testid=public-retained-empty]').textContent==='Bản đã tải chưa có tác phẩm.'  &&
      document.querySelectorAll('#public-results [role=status]').length===1`);
    check(await stable(), '#258 retained empty refresh preserves X focus and one qualified status');
    await page.send('Fetch.fulfillRequest', {requestId:held.shift(), responseCode:503,
      responseHeaders:[{name:'Content-Type',value:'application/json'},{name:'Retry-After',value:'30'}],
      body:Buffer.from(JSON.stringify({error:{code:'dependency_unavailable'}})).toString('base64')});
    await page.waitFor("document.querySelector('[data-testid=public-refresh-failed]') && document.querySelector('#public-collection').dataset.refreshing==='false'", '#258 retained empty refresh failure');
    check(await stable(), '#258 failed empty refresh preserves recovery focus and truthful absence qualifier');
  } finally {
    for (const requestId of held) await page.send('Fetch.failRequest', {requestId,errorReason:'Aborted'}).catch(()=>{});
    await page.send('Fetch.disable');
    page.cdp.listeners=page.cdp.listeners.filter(listener=>listener!==gate);
    await page.eval("if(window.__empty258){performance.now=window.__empty258.now; delete window.__empty258}");
  }
}

// Public App/PG for both sources; only the dropped response is a CDP transport fixture.
async function unifiedSearch(page, { args, check, textContrast }) {
  const base = args.base;
  const query = 'kiem thu';
  const qs = key => `new URL(location.href).searchParams.get('${key}')`;
  const ready = "document.documentElement.dataset.hydrated === 'true'";
  const workLink = '#search-scope-works';
  const authorLink = '#search-scope-authors';
  const allLink = '#search-scope-all';
  const noScripts = await fetch(base + '/?mode=authors');
  const legacyHtml = await noScripts.text();
  check(noScripts.status === 200 && legacyHtml.includes('Tác giả đề xuất') && legacyHtml.includes('name="search"'),
    '#677 legacy Authors URL serves its native GET scope');
  const both = await fetch(base + '/?q=' + encodeURIComponent(query) + '&search=all');
  const html = await both.text();
  check(both.status === 200 && html.includes('work-search-results-heading') && html.includes('author-search-results-heading')
    && html.includes('search-author-mau-kiem-thu-1') && html.includes('search-author-mau-kiem-thu-2')
    && html.indexOf('work-search-results-heading') < html.indexOf('author-search-results-heading'),
    '#677 SSR emits both groups in works-first order');
  check(!html.includes('Xem tất cả tác phẩm') && !html.includes('Xem tất cả tác giả')
    && html.includes('id="search-more-works"') && !html.includes('id="search-more-authors"')
    && html.includes('vk-public-scope vk-ui-visually-hidden'), '#713 mixed SSR has only the non-exhausted continuation and hides the work count');
  const missing = '713-no-such-match';
  const miss = await fetch(base + '/?search=all&q=' + missing);
  const missHtml = await miss.text();
  check(miss.status === 200 && (missHtml.match(/data-testid="search-all-no-results"/g) || []).length === 1
    && missHtml.includes('Không tìm thấy kết quả') && !missHtml.includes('id="author-search-empty"'),
    '#713 SSR confirms one global miss only when both sources are empty');
  // Arm before navigation: Chrome can acknowledge Fetch.enable before its
  // interception is active for the first request in the existing document.
  const heldAuthor = await holdAnswer(page, 'GET', '/api/v1/authors',
    url => url.searchParams.get('q') === query);
  await page.goto(base + '/');
  await page.waitFor(ready, 'Search SSR hydration');
  // This corpus runs with the loopback author. Hydration can precede session confirmation.
  await page.waitFor("document.querySelector('#explore-mode-following')", 'confirmed member gets Following');
  check(await page.eval("!document.querySelector('#explore-mode-authors,#explore-mode-ranking')"),
    '#677 member modes omit standalone authors and disabled rankings');

  const requests = [];
  const observe = ({ sessionId, method, params }) => {
    if (sessionId !== page.sessionId || method !== 'Network.requestWillBeSent') return;
    const url = new URL(params.request.url);
    if (['/api/v1/works', '/api/v1/authors'].includes(url.pathname) || url.pathname.startsWith('/api/v1/reputation/')) {
      requests.push({ path: url.pathname, q: url.searchParams.get('q'), at: params.timestamp });
    }
  };
  page.cdp.listeners.push(observe);
  try {
    await page.click('#open-public-search');
    await page.waitFor(`${qs('search')} === 'all' && document.activeElement?.id === 'public-query'`, 'Search opens at All and focuses q');
    check(requests.every(request => request.path !== '/api/v1/authors'), '#677 blank All does not read authors');
    await page.send('Input.imeSetComposition', { text: 'kiể', selectionStart: 3, selectionEnd: 3 });
    await page.eval("document.querySelector('#public-search').requestSubmit()");
    check(await page.eval(`${qs('q')} === null && document.activeElement?.id === 'public-query'`),
      '#677 browser composition keeps q unpublished');
    await page.send('Input.insertText', { text: query });
    await page.key('Enter');
    check(await heldAuthor.held() === 200, '#677 authors reaches the scratch provider');
    await page.waitFor("document.querySelector('#public-results .vk-public-row') && document.querySelector('#author-search-loading')",
      'Works renders while authors remains pending');
    await page.waitFor("document.querySelector('#author-search-loading [data-shown=true] .vk-ui-skeleton')",
      '#1250 AC-08 first All search keeps the gated author skeleton');
    await heldAuthor.finish(true, true);
    await page.waitFor("document.querySelector('#author-search-error') && document.querySelector('#public-results .vk-public-row')",
      'Author network failure leaves work results usable');
    const first = requests.filter(request => request.q === query);
    check(first.filter(request => request.path === '/api/v1/works').length === 1 &&
      first.filter(request => request.path === '/api/v1/authors').length === 1,
      '#677 All submitted one request per provider (' + JSON.stringify(first) + ')');
    await page.click('#author-search-error a');
    await page.waitFor("document.querySelector('#search-author-mau-kiem-thu-1') && document.querySelector('#search-author-mau-kiem-thu-2') && !document.querySelector('#author-search-error')",
      'Retry recovers both same-name authors without publications');
    check(requests.filter(request => request.path === '/api/v1/works' && request.q === query).length === 1,
      '#677 group retry does not reread works');
    const groupSize = await page.eval("document.querySelectorAll('#public-results .vk-public-row').length");
    await pagedWake(page, check, 'combined', '.vk-public-row__link', "document.querySelectorAll('#public-results .vk-public-row').length", groupSize, true);
    check(await page.eval("!!document.querySelector('#search-more-works') && !!document.querySelector('#search-author-mau-kiem-thu-1') && !document.querySelector('#public-next')"), 'combined refresh keeps separate result groups and no append');
    const beforeWorks = requests.length;
    await page.click(workLink);
    await page.waitFor(`${qs('search')} === 'works' && ${qs('q')} === '${query}' &&
      document.querySelector('#public-results') && !document.querySelector('#author-search-results-heading')`,
      'Works scope keeps q without mounting authors');
    check(requests.slice(beforeWorks).every(request => request.path !== '/api/v1/authors'),
      '#677 Works scope issues no author request');
    // Arm the miss before entering Authors; earlier query reads pass through.
    const heldMiss = await holdAnswer(page, 'GET', '/api/v1/authors',
      url => url.searchParams.get('q') === missing);
    const beforeAuthors = requests.length;
    await page.click(authorLink);
    await page.waitFor(`${qs('search')} === 'authors' && document.querySelector('#public-query').value === '${query}'
      && !document.querySelector('#community-stream') && !document.querySelector('#author-search-loading')`,
      'Authors scope keeps q without mounting works');
    check(requests.slice(beforeAuthors).every(request => request.path !== '/api/v1/works'),
      '#677 Authors scope issues no works request');
    await page.eval('history.back()');
    await page.waitFor(`${qs('search')} === 'works'`, 'Back returns to Works with q');
    await page.eval('history.forward()');
    await page.waitFor(`${qs('search')} === 'authors'`, 'Forward returns to Authors with q');
    await page.click(allLink);
    await page.waitFor(`${qs('search')} === 'all' && document.querySelector('#search-more-works')`,
      '#713 continuation remains available after scope history');
    check(await page.eval(`(() => {
      const more = document.querySelector('#search-more-works');
      const params = new URL(more.href).searchParams;
      const lastRow = document.querySelector('#public-results .vk-public-row:last-child');
      return document.querySelectorAll('#public-results .vk-public-row').length === 4 &&
        Boolean(more.compareDocumentPosition(document.querySelector('.vk-public-row:last-child')) & Node.DOCUMENT_POSITION_PRECEDING) &&
        more.getBoundingClientRect().top >= lastRow.getBoundingClientRect().bottom &&
        params.get('q') === 'kiem thu' && params.get('search') === 'works' && !params.has('cursor') &&
        !document.querySelector('#search-more-authors');
    })()`), '#713 grouped works continuation follows the four rows and enters the same query');
    await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'reduce' }] });
    for (const [width, height, theme, size] of [[320, 850, 'light', 200], [390, 850, 'dark', 200], [834, 850, 'dark', 100], [1440, 900, 'light', 100], [1440, 900, 'dark', 100]]) {
      await page.viewport(width, height);
      await page.eval(`document.documentElement.dataset.theme = '${theme}'; document.documentElement.style.fontSize = '${size}%'; document.fonts.ready`);
      // Measure the settled layout of this viewport and text size, not the resize frame.
      check(await page.eval(`(async () => {
        await document.fonts.ready;
        await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
        return document.documentElement.scrollWidth <= innerWidth + 1
          && document.querySelectorAll('.vk-search-scopes [aria-current=page]').length === 1;
      })()`), `#677 scope labels reflow at ${width}/${theme}/${size}`);
      // The scope click above can still be fading its chip; Chrome reports that colour as oklab.
      await page.waitFor(APPEARANCE_SETTLED, `scope chip colours settled at ${width}/${theme}/${size}`);
      await textContrast(page, theme, 'Search R1 scopes', [allLink, workLink, authorLink]);
      const inset = await page.eval(`(() => {
        const dock = document.querySelector('#discovery-search-dock');
        const shell = dock.querySelector('.vk-ui-search__shell').getBoundingClientRect();
        return {inset: shell.top - dock.getBoundingClientRect().top, shellTop: shell.top + scrollY};
      })()`);
      check(inset.inset >= 12 && inset.inset <= 17 && inset.shellTop >= 12,
        `#851 Search Dock keeps a 12–16px top inset at ${width}/${theme}/${size} ${JSON.stringify(inset)}`);
      if (width === 1440) {
        const geometry = await page.eval(`(() => {
          const dock = document.querySelector('#discovery-search-dock').getBoundingClientRect();
          const first = document.querySelector('#public-results .vk-public-row').getBoundingClientRect();
          return {dockTop: dock.top, dockBottom: dock.bottom, dockHeight: dock.height, firstResultTop: first.top, visibleResultArea: Math.max(0, innerHeight-first.top), viewport:[innerWidth,innerHeight]};
        })()`);
        check(geometry.firstResultTop < geometry.viewport[1] && geometry.dockHeight > 0, '#717 ' + theme + ' 1440x900 geometry ' + JSON.stringify(geometry));
      }
      await page.capture(`search-r1-${width}-${theme}-${size}`, { boundary: 'real App + scratch PostgreSQL', scenario: 'search-r1' });
    }
    await page.eval("document.querySelector('#public-query').focus(); document.querySelector('#public-query').select()");
    await page.send('Input.insertText', {text: missing});
    await page.key('Enter');
    check(await heldMiss.held() === 200, '#713 empty author response reaches the real provider');
    await page.waitFor("document.querySelector('#public-results') && !document.querySelector('.vk-public-row') && document.querySelector('[inert][aria-busy=true] #author-search-list li') && document.querySelector('#search-results > .vk-refresh-progress')",
      '#713 #1250 All switches Works independently while the old Authors stay inert');
    check(await page.eval("!document.querySelector('[data-testid=search-all-no-results]')"),
      '#713 works miss alone cannot announce a combined miss');
    await heldMiss.finish(true, true);
    await page.waitFor("document.querySelector('#author-search-error') && !document.querySelector('#author-search-list li, #search-results [inert]')", '#713 failed author response drops old rows and has recovery');
    check(await page.eval("!document.querySelector('[data-testid=search-all-no-results]')"),
      '#713 works miss plus author failure is still a failure');
    await page.click('#author-search-error a');
    await page.waitFor("document.querySelector('[data-testid=search-all-no-results]') && !document.querySelector('#author-search-error')",
      '#713 retry confirms both empty without changing q or scope');
    await page.capture('713-guest-all-no-results', {boundary: 'real App + scratch PostgreSQL', scenario: 'both-authoritative-empty'});
    await page.eval('history.back()');
    await page.waitFor("document.querySelector('#public-results .vk-public-row')", '#713 Back restores the mixed query');
    await page.click('#public-results .vk-public-row__link');
    await page.waitFor("document.querySelector('#reader-paper')", 'Enter real Reader from Search All');
    check(requests.every(request => !request.path.startsWith('/api/v1/reputation/')),
      '#677 search and Reader issue no Reputation reads');
  } finally {
    page.cdp.listeners = page.cdp.listeners.filter(listener => listener !== observe);
    await page.send('Emulation.setEmulatedMedia', { features: [] });
    await page.viewport(1440, 900);
  }
}

// #1250: every way to search uses the text now in the field, and the chosen scope reads without colour.
async function typedSearch(page, { args, check }) {
  const base = args.base;
  const input = "document.querySelector('#public-query')";
  const submit = '#public-search button[type=submit]';
  const chip = scope => '#search-scope-' + scope;
  const at = expected => `(() => { const url = new URL(location.href).searchParams;
    return url.get('search') === '${expected.search}' && url.get('q') === ${JSON.stringify(expected.q)}
      && url.getAll('tag').join() === ${JSON.stringify(expected.tag ?? '')} && !url.has('cursor')
      && document.querySelector('${chip(expected.search)}')?.getAttribute('aria-current') === 'page'
      && ${input}.value === ${JSON.stringify(expected.q ?? '')}; })()`;
  const open = async path => {
    await page.goto(base + path);
    await page.waitFor(`document.documentElement.dataset.hydrated === 'true' && ${input}`, 'Search hydrates at ' + path);
  };
  const type = async text => {
    await page.eval(`${input}.focus(); ${input}.select()`);
    if (text) await page.send('Input.insertText', { text });
    else await page.key('Backspace');
    await page.waitFor(`${input}.value === ${JSON.stringify(text)}`, 'typed ' + JSON.stringify(text));
  };
  const html = await (await fetch(base + '/?search=all&q=mua')).text();
  const field = html.match(/<input\b[^>]*\bid="public-query"[^>]*>/)?.[0] ?? '';
  check(field.includes('enterkeyhint="search"') && field.includes('spellcheck="false"') && field.includes('type="search"')
    && (html.match(/type="submit"[^>]*aria-label="Tìm kiếm"|aria-label="Tìm kiếm"[^>]*type="submit"/g) ?? []).length === 1,
    '#1250 AC-02/03 SSR has the input hints and one submit button ' + field);

  const tag = (await (await fetch(base + '/api/v1/tags')).json()).tags[0].slug;
  await page.viewport(1440, 900);
  for (const search of ['all', 'works', 'authors']) {
    await open('/?search=all&q=mua&tag=' + encodeURIComponent(tag));
    await type('manh');
    await page.click(chip(search));
    await page.waitFor(at({ search, q: 'manh', tag }), `#1250 AC-01 ${search} searches the typed text and keeps the tag`);
    await page.eval('history.back()');
    await page.waitFor(at({ search: 'all', q: 'mua', tag }), `#1250 AC-01 Back from ${search} restores the submitted text`);
    await page.eval('history.forward()');
    await page.waitFor(at({ search, q: 'manh', tag }), `#1250 AC-01 Forward returns to ${search} with the typed text`);
  }
  await page.waitFor("document.querySelector('#author-search-results-heading')?.textContent === 'Tác giả khớp “manh”'",
    '#1250 AC-01 the authors heading names the typed text');
  await type('');
  await page.click(chip('works'));
  await page.waitFor(at({ search: 'works', q: null, tag }), '#1250 AC-01 an emptied field searches nothing');

  // A blank field: the button keeps its place and the results stay.
  await open('/?search=works&q=mua');
  const place = () => page.eval(`(() => { const r = document.querySelector('${submit}').getBoundingClientRect(); return [r.left, r.top, r.width, r.height]; })()`);
  const filled = await place();
  await type('');
  await page.click(submit);
  const blank = await page.eval(`({ q: new URL(location.href).searchParams.get('q'), focus: document.activeElement?.id, rows: document.querySelectorAll('.vk-public-row').length })`);
  check(blank.q === 'mua' && blank.focus === 'public-query' && blank.rows > 0 && JSON.stringify(await place()) === JSON.stringify(filled),
    '#1250 AC-02 pressing the button on a blank field keeps the results and its place ' + JSON.stringify(blank));
  await page.key('Enter');
  await page.waitFor(at({ search: 'works', q: null }), 'Enter on the emptied field still clears the query');
  await type('mua');
  await page.click(submit);
  await page.waitFor(at({ search: 'works', q: 'mua' }) + " && document.activeElement?.id === 'community-stream'",
    '#1250 AC-02 the button searches and moves focus like Enter');

  // Native composition: a tap that leaves the field focused commits the word before searching.
  for (const [name, target] of [['chip', chip('authors')], ['button', submit]]) {
    await open('/?search=works&q=mua');
    await type('');
    await page.send('Input.imeSetComposition', { text: 'mưa', selectionStart: 3, selectionEnd: 3 });
    await page.eval(`document.querySelector('${target}').click()`);
    await page.waitFor(at({ search: name === 'chip' ? 'authors' : 'works', q: 'mưa' }), `#1250 a ${name} press commits the composed word`);
  }
  // A composition the input method never ends is neither searched nor lost.
  await open('/?search=works&q=mua');
  await type('đườ');
  await page.eval(`${input}.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true }))`);
  await page.eval(`document.querySelector('${chip('authors')}').click()`);
  await page.eval('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');
  check(await page.eval(`${input}.value === 'đườ' && new URL(location.href).searchParams.get('q') === 'mua' && new URL(location.href).searchParams.get('search') === 'works'`),
    '#1250 AC-01 an open composition is neither searched nor cut');
  await page.eval(`${input}.dispatchEvent(new CompositionEvent('compositionend', { bubbles: true }))`);
  await page.click(chip('authors'));
  await page.waitFor(at({ search: 'authors', q: 'đườ' }), '#1250 the chip works again after the composition');

  // Phone: from browse, chip, button and Enter all stay one history entry.
  await page.viewport(390, 844);
  for (const [name, act] of [['chip', () => page.click(chip('authors'))], ['button', () => page.click(submit)], ['Enter', () => page.key('Enter')]]) {
    await page.goto(base + '/');
    await page.waitFor("document.documentElement.dataset.hydrated === 'true' && document.querySelector('#open-public-search')", 'browse');
    await page.click('#open-public-search');
    await page.waitFor("document.activeElement?.id === 'public-query'", 'phone search opens');
    for (const q of ['manh', 'mua']) {
      await type(q);
      await act();
      await page.waitFor(at({ search: name === 'chip' ? 'authors' : 'all', q }), `phone ${name} searches ${q}`);
    }
    await page.eval('history.back()');
    await page.waitFor("location.search === '' && document.querySelector('#explore').dataset.search === 'closed'",
      `#1250 AC-01 phone Back after two ${name} searches returns to browse`);
  }

  await open('/?search=all&q=' + encodeURIComponent('kiem thu'));
  await page.waitFor("document.querySelector('#author-search-list li') && document.querySelector('#public-results .vk-public-row')", 'both groups');
  await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'reduce' }] });
  check(await page.eval("[...document.querySelectorAll('.vk-search-scopes a')].every(a => getComputedStyle(a).transitionDuration.split(',').every(d => parseFloat(d) === 0))"),
    '#1250 AC-04 reduced motion switches the scope chips at once');
  const settle = 'document.fonts.ready.then(() => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r))))';
  try {
    for (const [width, height] of [[320, 800], [390, 844], [760, 900], [1440, 900]]) {
      await page.viewport(width, height);
      for (const theme of ['light', 'dark']) for (const scale of [100, 200]) {
        await page.eval(`document.documentElement.dataset.theme = '${theme}'; document.documentElement.dataset.text = '${scale}'; ${settle}`);
        const facts = await page.eval(`(() => {
          const lum = value => { const c = value.match(/[\\d.]+/g).slice(0, 3).map(v => v / 255).map(v => v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4); return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]; };
          const ratio = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((m, n) => n - m); return (x + 0.05) / (y + 0.05); };
          const box = el => (typeof el === 'string' ? document.querySelector(el) : el).getBoundingClientRect();
          const [on, off] = ['${chip('all')}', '${chip('works')}'].map(s => getComputedStyle(document.querySelector(s)));
          const query = box('#public-query'), clear = box('#clear-public-search'), send = box('${submit}');
          const works = document.querySelector('#work-search-results-heading'), authors = document.querySelector('#author-search-results-heading');
          const more = document.querySelector('#search-more-works'), row = document.querySelector('#author-search-list li');
          return {
            overflow: document.documentElement.scrollWidth - innerWidth, query: query.width,
            order: query.right <= clear.left && clear.right <= send.left, targets: [clear, send].every(r => r.width >= 48 && r.height >= 48),
            chips: ratio(on.backgroundColor, off.backgroundColor), check: getComputedStyle(document.querySelector('${chip('all')}'), '::before').content,
            underline: on.textDecorationLine, between: box(authors).top - box(more).bottom,
            worksToRow: box('#public-results .vk-public-row').top - box(works).bottom,
            authorsToRow: box(row).top - box(authors).bottom,
            // A wrapped name makes the row taller than its centred avatar, so take whichever starts first.
            authorsToContent: Math.min(...['.vk-ui-avatar', '.vk-ui-byline__name'].map(s => box(row.querySelector(s)).top)) - box(authors).bottom,
            rem: parseFloat(getComputedStyle(document.documentElement).fontSize) / 16,
            avatar: box(row.querySelector('.vk-ui-avatar')).height, row: box(row).height,
          };
        })()`);
        const scene = [width, theme, scale].join('/');
        check(facts.overflow <= 1 && facts.order && facts.targets && facts.query >= 48, `#1250 AC-02 clear then search at the end ${scene} ${JSON.stringify(facts)}`);
        check(facts.chips >= 3 && facts.check.includes('✓') && facts.underline === 'none', `#1250 AC-04 the chosen scope stands out without an underline ${scene}`);
        check(Math.abs(facts.between - 24 * facts.rem) <= 1 && [facts.worksToRow, facts.authorsToRow, facts.authorsToContent].every(gap => gap >= 0 && gap < facts.between)
          && facts.avatar === 44 && facts.row >= 68, `#1250 AC-05 each heading sits with its own group ${scene} ${JSON.stringify(facts)}`);
        await page.capture(`search-1250-${width}-${theme}-${scale}`, { boundary: 'real App + scratch PostgreSQL', scenario: 'typed-search' });
      }
      await page.eval(`document.documentElement.dataset.theme = 'light'; document.documentElement.dataset.text = '100'; ${settle}`);
      const chips = () => page.eval(`[...document.querySelectorAll('.vk-search-scopes a')].map(a => { const r = a.getBoundingClientRect(); return [r.left, r.top, r.width, r.height].map(v => Math.round(v * 10) / 10); })`);
      const before = JSON.stringify(await chips());
      if (width >= 390) check(new Set(JSON.parse(before).map(([, top]) => top)).size === 1, `#1250 AC-04 the scopes share one line at ${width} ${before}`);
      for (const search of ['works', 'authors', 'all']) {
        await page.click(chip(search));
        await page.waitFor(`document.querySelector('${chip(search)}').getAttribute('aria-current') === 'page'`, search + ' chosen');
        await page.eval('scrollTo(0, 0)');
        check(JSON.stringify(await chips()) === before, `#1250 AC-04 choosing ${search} moves no chip at ${width}`);
      }
      await page.waitFor("document.querySelector('#author-search-list li') && document.querySelector('#search-more-works')", 'both groups again');
    }
    await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'forced-colors', value: 'active' }, { name: 'prefers-reduced-motion', value: 'reduce' }] });
    check(await page.eval(`(() => { const [on, off] = ['${chip('all')}', '${chip('works')}'].map(s => getComputedStyle(document.querySelector(s)));
      return on.backgroundColor !== off.backgroundColor && [on, off].every(s => s.borderTopStyle === 'solid' && parseFloat(s.borderTopWidth) >= 1); })()`),
      '#1250 AC-04 forced colors keep the borders and the chosen scope');
    await page.capture('search-1250-forced-colors', { boundary: 'real App + scratch PostgreSQL', scenario: 'typed-search' });
  } finally {
    await page.send('Emulation.setEmulatedMedia', { features: [] });
    await page.eval('delete document.documentElement.dataset.theme; delete document.documentElement.dataset.text');
    await page.viewport(1440, 900);
  }
}

// #738: the sheet narrows from a root to a child and back with minimal URLs and focus targets.
async function taxonomyBranches(page, { args, check }) {
  const catalog = await (await fetch(args.base + '/api/v1/tags')).json();
  const root = catalog.tags.find(t => t.label === 'Gia đình');
  const branch = await (await fetch(args.base + '/api/v1/tags?parent=' + encodeURIComponent(root.slug))).json();
  const child = branch.tags.find(t => t.label === 'Tình mẹ'), sibling = branch.tags.find(t => t.label === 'Tình cha');
  check(!!child && !!sibling && !catalog.tags.some(t => t.parent), '#738 seed has a real branch and the default catalog lists no child');
  const tags = "JSON.stringify(new URL(location.href).searchParams.getAll('tag'))";
  const open = "document.querySelector('#tag-picker')?.open";
  const html = await (await fetch(args.base + '/?q=mua&tag=' + encodeURIComponent(child.slug))).text();
  check(html.includes('id="dock-tag-branch"') && html.includes('Trong Gia đình') && html.includes('data-path="true"')
    && html.includes('tag=' + encodeURIComponent(sibling.slug)), '#738 SSR deep link to a child opens its branch with GET links (no JS)');
  await page.viewport(1440);
  await page.goto(args.base + '/');
  await page.waitFor("document.documentElement.dataset.hydrated==='true' && document.querySelector('#open-tag-filters')", 'Khám phá browse with the tag sheet');
  await page.click('#open-tag-filters');
  await page.waitFor(`${open} && document.querySelector('#modal-tag-${root.tag_id}')`, 'sheet lists the root');
  await page.click('#modal-tag-' + root.tag_id);
  await page.waitFor(`${tags} === ${JSON.stringify(JSON.stringify([root.slug]))} && ${open}
    && document.activeElement?.id === 'modal-tag-branch' && document.querySelector('#modal-tag-all[aria-current=true]')`, '#738 a root with children keeps the sheet open and focuses its branch');
  await page.send('Accessibility.enable');
  const group = await collectElementAccessibility(page, '#modal-tag-branch');
  const childLink = await collectElementAccessibility(page, '#modal-tag-' + child.tag_id);
  check(group.present && !group.ax.ignored && group.ax.role === 'group' && group.ax.name === 'Trong Gia đình'
    && childLink.present && !childLink.ax.ignored && childLink.ax.role === 'link' && childLink.ax.name === 'Tình mẹ',
    '#740 the Chrome AX tree exposes the named branch and its child link');
  await page.click('#modal-tag-' + child.tag_id);
  await page.waitFor(`${tags} === ${JSON.stringify(JSON.stringify([child.slug]))} && !${open} && document.activeElement?.id === 'community-stream'
    && document.querySelector('#applied-filters .vk-applied-tag')?.getAttribute('aria-label') === 'Bỏ lọc Tình mẹ, nhánh Gia đình'
    && document.querySelector('#applied-filters .vk-applied-tag__context')?.textContent === 'Gia đình ›'`, '#738 a child replaces its root, closes the sheet and focuses results');
  await page.click('#open-tag-filters');
  await page.waitFor(`${open} && document.querySelector('#modal-tag-${root.tag_id}[data-path=true]') && document.querySelector('#modal-tag-${child.tag_id}[aria-current=true]')`, '#738 reopening shows the path and the selected child');
  await page.click('#modal-tag-all');
  await page.waitFor(`${tags} === ${JSON.stringify(JSON.stringify([root.slug]))} && ${open} && document.activeElement?.id === 'modal-tag-all'`, '#738 “Tất cả” widens to the branch and keeps the sheet open');
  await page.click('#modal-tag-branch-clear');
  await page.waitFor(`${tags} === '[]' && !${open} && document.activeElement?.id === 'community-stream'`, '#738 “Bỏ lọc Gia đình” drops the branch and closes the sheet');
  await page.eval('history.back()');
  await page.waitFor(`${tags} === ${JSON.stringify(JSON.stringify([root.slug]))}
    && document.querySelector('#applied-filters .vk-applied-tag')
    && document.querySelector('#dock-tag-${sibling.tag_id}')`, '#738 Back returns to the branch URL and settles its read');
  // An unchanged URL must load the branch again on reopen; fail that one request
  // at the transport boundary, then let explicit Retry reach the real App.
  let attempts = 0;
  const branchRequest = ({sessionId, method, params}) => {
    if (sessionId !== page.sessionId || method !== 'Fetch.requestPaused') return;
    const requestId = params.requestId;
    if (++attempts === 1) {
      page.send('Fetch.fulfillRequest', {requestId, responseCode:503, body:''}).catch(() => {});
    } else {
      page.send('Fetch.continueRequest', {requestId}).catch(() => {});
    }
  };
  page.cdp.listeners.push(branchRequest);
  await page.send('Fetch.enable', {patterns:[{urlPattern:args.base+'/api/v1/tags?parent=*',requestStage:'Request'}]});
  try {
    await page.click('#open-tag-filters');
    await page.waitFor("document.querySelector('#modal-retry-tag-branch')", '#740 a reopened branch can offer Retry');
    check(attempts === 1 && await page.eval(`${tags} === ${JSON.stringify(JSON.stringify([root.slug]))}
      && !!document.querySelector('#applied-filters .vk-applied-tag')`), '#740 a sheet error preserves the applied filter');
    await page.click('#modal-retry-tag-branch');
    await page.waitFor(`document.querySelector('#modal-tag-${sibling.tag_id}')
      && !document.querySelector('#modal-retry-tag-branch')`, '#740 Retry recovers the live branch');
    check(attempts === 2, '#740 Retry performs one branch read');
  } finally {
    await page.send('Fetch.disable');
    page.cdp.listeners = page.cdp.listeners.filter(listener => listener !== branchRequest);
  }
}

// #1250 B. Hold actual App responses. No sleeps to guess when a provider is still in flight.
async function searchRefresh(page, { args, check }) {
  const ready = "document.documentElement.dataset.hydrated === 'true'";
  const link = "document.querySelector('.vk-public-row__link')";
  const progress = "document.querySelector('#search-results > .vk-refresh-progress .vk-ui-edge__track')";
  const submit = async (text, measure = false) => {
    await page.eval(`document.querySelector('#public-query').focus(); document.querySelector('#public-query').select()`);
    await page.send('Input.insertText', { text });
    if (measure) await page.eval(`window.searchStarted = performance.now(); window.searchPainted = null;
      const watch = new MutationObserver(() => {
        if (document.querySelector("#search-results > .vk-refresh-progress, #search-results [data-shown=true]")) {
          window.searchPainted = performance.now(); watch.disconnect();
        }
      }); watch.observe(document.body, { subtree: true, attributes: true, childList: true })`);
    await page.key('Enter');
  };
  await page.viewport(390, 844);
  await page.goto(args.base + '/?search=works&q=kiem%20thu');
  await page.waitFor(`${ready} && ${link} && document.querySelector('#public-query')`, 'Search refresh starts with rows');
  await page.eval(`document.documentElement.dataset.theme = 'light';
    document.documentElement.dataset.text = '100'; window.oldLink = ${link}`);
  const held = await holdAnswer(page, 'GET', '/api/v1/works', url => url.searchParams.get('q') === 'mua');
  try {
    await submit('mua', true);
    check(await held.held() === 200, '#1250 works search reached App');
    await page.waitFor(`${progress} || document.querySelector('[data-testid=discovery-loading] [data-shown=true]')`, 'Search loading gate');
    await page.capture('1250-works-wait-390-light', {boundary: 'App + scratch PostgreSQL, held response', scenario: 'search-refresh'});
    check(await page.eval(`window.oldLink.isConnected && window.oldLink.closest('[inert]')
      && window.oldLink.closest('[aria-busy=true]') && !document.querySelector('[data-testid=discovery-loading]')`),
      '#1250 AC-06/07 the previous work stays mounted, busy and inert');
    check(await page.eval(`window.searchPainted - window.searchStarted >= 300 &&
      CSSNumericValue.parse(getComputedStyle(document.documentElement)
        .getPropertyValue('--vk-duration-loading-delay').trim()).to('ms').value === 300
      && document.activeElement.id === 'search-results' && ${progress}.clientHeight === 3
      && document.querySelector('#public-query').getBoundingClientRect().top >= 0`),
      '#1250 AC-08 shared delay and focus outside the retained list');
    const point = await page.eval(`(() => {
      const a = window.oldLink; a.focus();
      const r = a.getBoundingClientRect(), x = r.left + r.width / 2, y = r.top + r.height / 2;
      return { x, y, blocked: y > 0 && y < innerHeight && !a.contains(document.elementFromPoint(x, y)) && document.activeElement !== a };
    })()`);
    check(point.blocked, '#1250 AC-07 the old link rejects hit testing and focus');
    for (const type of ['mousePressed', 'mouseReleased']) {
      await page.send('Input.dispatchMouseEvent', {type, button: 'left', clickCount: 1, x: point.x, y: point.y});
    }
    await page.eval("document.querySelector('#search-results').focus()");
    await page.key('Tab');
    check(await page.eval(`location.pathname === '/' && !document.activeElement.closest('[inert]') && window.oldLink.isConnected`),
      '#1250 AC-07 clicking and tabbing cannot enter stale Works');
    const reduce = {name: 'prefers-reduced-motion', value: 'reduce'};
    await page.send('Emulation.setEmulatedMedia', {features: [reduce]});
    for (const [width, height] of [[320, 800], [390, 844], [760, 900], [1440, 900]]) {
      await page.viewport(width, height);
      for (const theme of ['light', 'dark']) for (const scale of [100, 200]) {
        check(await page.eval(`(async () => {
          const root = document.documentElement;
          root.dataset.theme = '${theme}'; root.dataset.text = '${scale}'; scrollTo(0, 0);
          await document.fonts.ready;
          await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
          const track = ${progress}, rows = window.oldLink.closest('[inert]');
          return root.scrollWidth <= innerWidth + 1 && rows && Number(getComputedStyle(rows).opacity) < 1
            && track.clientWidth > 0 && track.clientHeight === 3
            && !track.getAnimations({subtree: true}).some(a => a.playState === 'running');
        })()`), `#1250 AC-06 retained Works at ${width}/${theme}/${scale}, reduced motion`);
      }
    }
    await page.send('Emulation.setEmulatedMedia', {features: [reduce, {name: 'forced-colors', value: 'active'}]});
    check(await page.eval(`matchMedia('(forced-colors:active)').matches && ${progress}.clientHeight === 3 &&
      getComputedStyle(${progress}.firstElementChild).backgroundColor !== getComputedStyle(${progress}).backgroundColor`),
      '#1250 AC-06 forced colours distinguish the bar and its track');
    await page.eval("document.querySelector('#public-query').focus(); document.querySelector('#public-query').select()");
    await page.send('Input.insertText', {text: 'gõ tiếp'});
  } finally {
    await held.finish(false, true);
    await page.send('Emulation.setEmulatedMedia', {features: []});
  }
  await page.waitFor(`!window.oldLink.isConnected && ${link} && !document.querySelector('#search-results [inert]') && !${progress}`, 'Works commits and unlocks');
  check(await page.eval(`document.activeElement.id === 'public-query' && document.activeElement.value === 'gõ tiếp'
    && new URL(location.href).searchParams.get('q') === 'mua'`), '#1250 new data leaves the unsent draft and focus in place');
  await page.eval("delete document.documentElement.dataset.text; delete document.documentElement.dataset.theme");
  // #1495 AC-03/04: same-scope out-of-order responses — A is held while B completes, then A arrives late.
  const rare = 'ben hiem sau trang dau';
  const expectedB = await (await fetch(args.base + '/api/v1/works?q=' + encodeURIComponent(rare))).json();
  const expectedBIds = expectedB.works.map(work => work.work_id);
  check(expectedBIds.length === 1 && !!expectedBIds[0], '#1495 unique work from the App corpus');
  const rowIds = "[...document.querySelectorAll('.vk-public-row')].map(row => row.dataset.workId)";
  const rareSettled = `new URL(location.href).searchParams.get('q') === ${JSON.stringify(rare)}
    && JSON.stringify(${rowIds}) === ${JSON.stringify(JSON.stringify(expectedBIds))}
    && document.querySelector('#search-results')?.getAttribute('aria-busy') === 'false'
    && !document.querySelector('#search-results [inert]')`;
  const outOfOrderA = await holdAnswer(page, 'GET', '/api/v1/works', url => url.searchParams.get('q') === 'kiem');
  let disposition;
  try {
    await submit('kiem');
    check(await outOfOrderA.held() === 200, '#1495 older same-scope keyword A reached App');
    await submit(rare);
    await page.waitFor(rareSettled, '#1495 newer keyword B shows the exact App row while A is held');
  } finally {
    disposition = await outOfOrderA.finish(false, true);
  }
  console.log('#1495 older search network disposition', disposition);
  const afterLateA = await page.eval(`({
    q: new URL(location.href).searchParams.get('q'),
    scope: new URL(location.href).searchParams.get('search'),
    ids: ${rowIds},
    inert: !!document.querySelector('#search-results [inert]'),
    busy: document.querySelector('#search-results')?.getAttribute('aria-busy'),
  })`);
  check(afterLateA.q === rare && afterLateA.scope === 'works'
    && JSON.stringify(afterLateA.ids) === JSON.stringify(expectedBIds) && !afterLateA.inert && afterLateA.busy === 'false',
    '#1495 late same-scope A cannot overwrite B rows, order or URL ' + JSON.stringify({ expectedBIds, afterLateA }));

  // A → B → A must mount a new read even when A can be served from the public cache.
  await page.eval(`window.firstRareLink = ${link}`);
  const middle = await holdAnswer(page, 'GET', '/api/v1/works', url => url.searchParams.get('q') === 'kiem thu 12');
  try {
    await submit('kiem thu 12');
    check(await middle.held() === 200, '#1495 intermediate keyword reached the App');
    await page.waitFor("window.firstRareLink.isConnected && window.firstRareLink.closest('[inert][aria-busy=true]')",
      '#1495 first read is retained while the intermediate keyword waits');
    await submit(rare);
    await page.waitFor(`!window.firstRareLink.isConnected && ${rareSettled}`,
      '#1495 revisiting the first keyword replaces its original view');
  } finally {
    await middle.finish(false, true);
    await page.eval('delete window.firstRareLink');
  }
  check(await page.eval(rareSettled), '#1495 intermediate answer cannot replace the remounted read');

  const failed = await holdAnswer(page, 'GET', '/api/v1/works', url => url.searchParams.get('q') === 'mưa');
  await submit('mưa');
  check(await failed.held() === 200, '#1250 Works error fixture starts from a real answer');
  await failed.finish(true, true);
  await page.waitFor(`document.querySelector('#retry-public') && !${link} && !document.querySelector('#search-results [inert]')`, 'Works error drops stale results');
  await page.click('#retry-public');
  await page.waitFor(`${link} && !document.querySelector('#retry-public') && new URL(location.href).searchParams.get('q') === 'mưa'`, 'Retry recovers the new keyword');
  const switched = await holdAnswer(page, 'GET', '/api/v1/authors', url => url.searchParams.get('q') === 'mưa');
  await page.click('#search-scope-authors');
  check(await switched.held() === 200, '#1250 switch reaches author search');
  await page.waitFor("document.querySelector('#author-search-loading [data-shown=true] .vk-ui-skeleton')", 'scope switch uses the Byline skeleton');
  check(await page.eval(`!${link} && !${progress} && !document.querySelector('#search-results [inert]')`), '#1250 AC-08 switch does not retain Works');
  await switched.finish(false, true);
}

export async function discoveryCorpus(page, { args, check, textContrast }) {
  await searchRefresh(page, {args, check});
  await unifiedSearch(page, { args, check, textContrast });
  await typedSearch(page, { args, check });
  for (const width of [390, 1440]) {
    await page.viewport(width, 900);
    await publicLoading(page, args, check);
  }
  await invalidCursorRecovery(page, args, check);
  await discoveryChipGeometry(page, { args, check });
  const load = async path => (await fetch(args.base+path)).json();
  const catalog = await load('/api/v1/tags');
  const form = catalog.tags.find(t=>t.label==='Thơ'), theme = catalog.tags.find(t=>t.label==='Ký ức');
  await appliedFiltersLoading(page, args, check, form.slug);
  await publicFilterRecovery(page, { args, check }, 'khong-co-the-nay', 'problem');
  const initial = await load('/api/v1/works');
  check(initial.works.length === 12 && initial.next_cursor, 'real corpus has a bounded first page and a real cursor');
  const found = await load('/api/v1/works?q=ben%20hiem%20sau%20trang%20dau');
  check(found.works.length===1 && !initial.works.some(w=>w.work_id===found.works[0].work_id), 'whole-library search finds a work beyond the first 12');
  const tags = '&tag='+encodeURIComponent(form.slug)+'&tag='+encodeURIComponent(theme.slug);
  await page.goto(args.base+'/?q=kiem%20thu'+tags);
  await page.waitFor("document.documentElement.dataset.hydrated==='true' && document.querySelector('#public-next')", 'real filtered page');
  check(await page.eval("document.querySelectorAll('.vk-public-row').length===12 && document.querySelector('#public-next').textContent.trim()==='Tải thêm tác phẩm' && !document.querySelector('#public-first')"),
    '#804 first filtered page renders 12 real rows with Tải thêm tác phẩm and no Về trang đầu');

  // Verify no-JS SSR GET fallback on page 2 returns valid rows without permanent Về trang đầu.
  const pageTwoHref = await page.eval("document.querySelector('#public-next').getAttribute('href')");
  const ssrPageTwo = await (await fetch(args.base + pageTwoHref)).text();
  check(ssrPageTwo.includes('class="vk-public-row') && !ssrPageTwo.includes('id="public-first"') && !ssrPageTwo.includes('Về trang đầu'),
    '#804 SSR GET page two preserves native cursor navigation without Về trang đầu');

  // Transient 503 on append keeps existing 12 rows, preserves filter, and retries cleanly.
  let failAppendOnce = true;
  const appendBlocker = ({ sessionId, method, params }) => {
    if (sessionId !== page.sessionId || method !== 'Fetch.requestPaused') return;
    if (failAppendOnce && new URL(params.request.url).searchParams.has('cursor')) {
      failAppendOnce = false;
      page.send('Fetch.fulfillRequest', {
        requestId: params.requestId,
        responseCode: 503,
        responseHeaders: [{ name: 'Content-Type', value: 'application/json' }],
        body: Buffer.from(JSON.stringify({ error: { code: 'dependency_unavailable' } })).toString('base64'),
      }).catch(() => {});
    } else {
      page.send('Fetch.continueRequest', { requestId: params.requestId }).catch(() => {});
    }
  };
  page.cdp.listeners.push(appendBlocker);
  await page.send('Fetch.enable', { patterns: [{ urlPattern: args.base + '/api/v1/works*', requestStage: 'Request' }] });
  try {
    await page.eval("document.querySelector('#public-next').focus()");
    await page.key('Enter');
    await page.waitFor("document.querySelector('.vk-public-pagination [role=alert]')?.textContent.includes('Chưa tải thêm được tác phẩm') && document.querySelector('#public-next')?.textContent.trim()==='Thử tải thêm'",
      '#804 transient append failure keeps rows and offers retry');
    check(await page.eval("document.querySelectorAll('.vk-public-row').length===12 && document.activeElement?.id==='public-next'"),
      '#804 failed append keeps 12 rows and focus on retry');
  } finally {
    await page.send('Fetch.disable');
    page.cdp.listeners = page.cdp.listeners.filter(listener => listener !== appendBlocker);
  }
  await page.key('Enter');
  await page.waitFor("document.querySelectorAll('.vk-public-row').length===14 && document.querySelector('#public-next')===null && document.activeElement?.matches('.vk-public-row__link')",
    '#804 retry appends page two in place to 14 rows and ends continuation honestly');
  check(await page.eval("!location.search.includes('cursor=') && !document.querySelector('#public-first') && !document.body.innerText.includes('Về trang đầu') && document.activeElement?.matches('.vk-public-row__link') && [...document.querySelectorAll('.vk-public-row__link')].every(a=>a.hasAttribute('href'))"),
    '#804 appended end removes Về trang đầu, focuses newly appended row, and keeps native links');
  await page.capture('discovery-real-second-page', {boundary:'real-api+SQL-publication-fixture',scenario:'query-tags-append-continuation'});

  // Clicking an appended row carries its page cursor into Reader and restores exact row on return.
  await page.eval("document.querySelectorAll('.vk-public-row__link')[12].click()");
  await page.waitFor("document.querySelector('#reader-paper')", 'real fixture reader from appended row');
  const expectedPageTwo = await page.eval(`(() => { const u = new URL(${JSON.stringify(args.base + pageTwoHref)}); return u.pathname + u.search; })()`);
  check(await page.eval("document.querySelector('#reader-return').getAttribute('href').startsWith("+JSON.stringify(expectedPageTwo)+")"),
    '#804 appended row Reader return preserves query, both tags and page-two cursor');
  check(await page.eval("document.querySelectorAll('.vk-reader-tags a').length===2"), 'reader links the public tags supplied by the snapshot');
  await page.click('#reader-return');
  await page.waitFor("new URL(location.href).searchParams.has('cursor') && document.querySelectorAll('.vk-public-row').length===2 && document.activeElement?.matches('.vk-public-row__link')",
    'second-page focus restoration without Về trang đầu');
  check(await page.eval("!document.querySelector('#public-first') && !document.body.innerText.includes('Về trang đầu')"),
    '#804 restored valid cursor page omits Về trang đầu');
  const context = await page.eval('location.pathname+location.search');
  await page.reload();
  check(await page.eval('location.pathname+location.search')===context && await page.eval("!document.querySelector('#public-first')"),
    'reload preserves filtered second-page URL without Về trang đầu');

  for (const [label, responseCode, payload] of [
    ['stale cursor', 422, { error: { code: 'validation_failed', field: 'cursor', message: 'invalid cursor' } }],
    ['empty later page', 200, { ...initial, works: [], next_cursor: null }],
  ]) {
    await page.goto(args.base+'/?q=kiem%20thu'+tags);
    await page.waitFor("document.documentElement.dataset.hydrated==='true' && document.querySelector('#public-next')", 'reload first page for ' + label);
    const interceptAppend = ({ sessionId, method, params }) => {
      if (sessionId !== page.sessionId || method !== 'Fetch.requestPaused') return;
      if (new URL(params.request.url).searchParams.has('cursor')) {
        page.send('Fetch.fulfillRequest', {
          requestId: params.requestId,
          responseCode,
          responseHeaders: [{ name: 'Content-Type', value: 'application/json' }],
          body: Buffer.from(JSON.stringify(payload)).toString('base64'),
        }).catch(() => {});
      } else {
        page.send('Fetch.continueRequest', { requestId: params.requestId }).catch(() => {});
      }
    };
    page.cdp.listeners.push(interceptAppend);
    await page.send('Fetch.enable', { patterns: [{ urlPattern: args.base + '/api/v1/works*', requestStage: 'Request' }] });
    try {
      await page.eval("document.querySelector('#public-next').focus()");
      await page.key('Enter');
      await page.waitFor("document.querySelector('.vk-public-pagination [role=alert]')?.textContent.includes('Danh sách đã thay đổi') && document.activeElement?.id==='public-first'",
        '#804 recovery link receives focus after ' + label);
      check(await page.eval("document.querySelectorAll('.vk-public-row').length===12 && !document.querySelector('#public-next') && new URL(document.querySelector('#public-first').href).searchParams.get('q')==='kiem thu' && new URL(document.querySelector('#public-first').href).searchParams.getAll('tag').length===2"),
        '#804 recovery preserves rows and filters after ' + label);
    } finally {
      await page.send('Fetch.disable');
      page.cdp.listeners = page.cdp.listeners.filter(listener => listener !== interceptAppend);
    }
  }
  await page.goto(args.base + context);
  await page.waitFor("document.documentElement.dataset.hydrated==='true' && document.querySelectorAll('.vk-public-row').length===2", 'restore page-two URL before history checks');
  await page.eval('history.back()');
  await page.waitFor("document.documentElement.dataset.hydrated==='true' && !new URL(location.href).searchParams.has('cursor') && document.querySelectorAll('.vk-public-row').length===12", '#225 Back restores filtered first page');
  await page.eval('history.forward()');
  await page.waitFor("document.documentElement.dataset.hydrated==='true' && location.pathname+location.search==="+JSON.stringify(context)+" && document.querySelectorAll('.vk-public-row').length===2", '#225 Forward restores q/tags/cursor and second-page results');
  await page.viewport(1440);
  const retainedTags = [form.slug, theme.slug].sort();
  const clearsOnlySearch = params => !params.has('q') && !params.has('cursor') &&
    JSON.stringify(params.getAll('tag').sort()) === JSON.stringify(retainedTags);
  const clearHref = await page.eval("document.querySelector('#clear-public-search').href");
  check(clearsOnlySearch(new URL(clearHref).searchParams), '#621 native X keeps both legacy tags and drops q/cursor');
  await page.click('#clear-public-search');
  await page.waitFor("!new URL(location.href).searchParams.has('q') && document.activeElement?.id === 'public-query'",
    '#621 clear after pagination restores input focus');
  check(clearsOnlySearch(new URL(await page.eval('location.href')).searchParams),
    '#621 hydrated clear preserves the same tag set as the native X');
  await page.eval('history.back()');
  await page.waitFor("location.pathname+location.search==="+JSON.stringify(context)+" && document.querySelectorAll('.vk-public-row').length===2",
    '#621 Back after clearing restores the same paginated results');
  // #717: legacy AND tags stay in the URL across scopes, but only filter works.
  const tagsIntact = `JSON.stringify(new URL(location.href).searchParams.getAll('tag').sort()) === ${JSON.stringify(JSON.stringify(retainedTags))}`;
  await page.click('#search-scope-all');
  await page.waitFor(`${tagsIntact} && !new URL(location.href).searchParams.has('cursor') && document.querySelectorAll('#applied-filters .vk-applied-tag').length === 2 && document.querySelector('#work-search-results-heading')`, '#717 All retains both work tags and clears cursor');
  const workRequests = [];
  const watchWorks = message => {
    if (message.sessionId === page.sessionId && message.method === 'Network.requestWillBeSent' && new URL(message.params.request.url).pathname === '/api/v1/works') workRequests.push(message.params.request.url);
  };
  page.cdp.listeners.push(watchWorks);
  await page.send('Network.enable');
  try {
    await page.click('#search-scope-authors');
    await page.waitFor(`${tagsIntact} && new URL(location.href).searchParams.get('search') === 'authors' && document.querySelector('#author-search-results-heading')`, '#717 Authors retains both tags in URL');
    check(await page.eval("!document.querySelector('#applied-filters, #edit-search-tags, #community-stream')") && workRequests.length === 0,
      '#717 Authors does not imply tag filtering or request works');
  } finally {
    page.cdp.listeners.splice(page.cdp.listeners.indexOf(watchWorks), 1);
  }
  await page.click('#search-scope-works');
  await page.waitFor(`${tagsIntact} && document.querySelectorAll('#applied-filters .vk-applied-tag').length === 2 && document.querySelector('#public-results')`, '#717 Works restores both visible applied tags');
  await page.goto(args.base + context);
  await page.waitFor("document.documentElement.dataset.hydrated==='true' && new URL(location.href).searchParams.has('cursor') && document.querySelectorAll('.vk-public-row').length===2", '#717 return to legacy paginated fixture');
  await page.waitFor("document.querySelector('#edit-search-tags')", '#308 filter entry on the second page');
  await page.click('#edit-search-tags');
  await page.waitFor("document.querySelector('#tag-picker')?.open && document.querySelector('#modal-tag-form a')", 'form + theme URL opens the picker');
  // #738: one form plus one root is the V2 shape: both are selected and independent.
  check(await page.eval("document.querySelectorAll('#applied-filters .vk-applied-tag').length===2 && document.querySelectorAll('#modal-tag-form [aria-current=true]').length===2 && !document.querySelector('.vk-discovery-legacy')"), '#738 form and root both read as selected, with no legacy notice');
  const otherForm = catalog.tags.find(t => t.facet === 'form' && t.slug !== form.slug);
  await page.click('#modal-tag-'+otherForm.tag_id);
  await page.waitFor(`!new URL(location.href).searchParams.has('cursor') && new URL(location.href).searchParams.get('q')==='kiem thu' && JSON.stringify(new URL(location.href).searchParams.getAll('tag').sort()) === ${JSON.stringify(JSON.stringify([otherForm.slug, theme.slug].sort()))} && document.querySelector('#public-results')`, '#738 another form resets the cursor and keeps q plus the theme');

  // Verify real non-zero browse scroll restoration on 390px across open -> close search.
  await page.goto(args.base + '/');
  await page.waitFor("document.documentElement.dataset.hydrated==='true' && document.querySelectorAll('.vk-public-row').length>=6", 'multi-card real browse page');
  await page.viewport(390);
  await page.eval('scrollTo(0, 360)');
  await page.waitFor('Math.abs(scrollY - 360) <= 2', 'scrolled browse feed');
  // R4.2 (#404): the phone header scrolls with the page (no sticky band); opening search from it
  // still remembers and restores the browse position.
  check(await page.eval(`(() => {
    const r = document.querySelector('#open-public-search').getBoundingClientRect();
    return r.bottom <= 0 && getComputedStyle(document.querySelector('.vk-explore__top')).position === 'static' && Math.abs(scrollY - 360) <= 2;
  })()`), '#404 phone header is not sticky while scrolled');
  await page.eval("document.querySelector('#open-public-search').click()");
  await page.waitFor("document.querySelector('#explore').dataset.search==='open' && scrollY === 0 && document.activeElement?.id==='public-query'", '#308 r1 mobile search scrolls to top on open');
  await page.click('#close-public-search');
  await page.waitFor("document.querySelector('#explore').dataset.search==='closed' && Math.abs(scrollY - 360) <= 2 && document.activeElement?.id==='open-public-search'", '#308 r1 closing mobile search restores browse scrollY and trigger focus');

  const tagContext='/the/'+encodeURIComponent(form.slug)+'?q=kiem%20thu&tag='+encodeURIComponent(theme.slug);
  const tagDocument = '/tags/' + form.tag_id + '/tho?q=kiem+thu&tag=' + encodeURIComponent(theme.slug);
  await page.goto(args.base + tagContext, args.base + tagDocument);
  await page.waitFor("document.documentElement.dataset.hydrated==='true' && document.querySelector('.vk-public-row__link')", 'real tag page');
  await page.viewport(1440);
  await page.click('#public-next');
  await page.waitFor("document.querySelectorAll('.vk-public-row').length===14", 'tag continuation');
  await pagedWake(page, check, 'tag', '.vk-public-row:nth-child(13) .vk-public-row__link', "document.querySelectorAll('.vk-public-row').length", 14, true);
  await page.eval("window.scrollTo(0,0)");
  await page.capture('discovery-real-tag-desktop', {boundary:'real-api+SQL-publication-fixture',scenario:'tag-detail-with-results'});
  await page.click('.vk-public-row__link');
  await page.waitFor("document.querySelector('#reader-return')", 'reader from tag page');
  check(await page.eval("document.querySelector('#reader-return').getAttribute('href').startsWith("+JSON.stringify(tagContext)+")"), 'reader returns to the same tag page and extra filters');
  await page.click('#reader-return');
  await page.waitFor("document.activeElement?.matches('.vk-public-row__link')", 'tag-page focus restored');

  // Orchestrated transport race: A is held while B completes. No persistence claim.
  const held=[];
  const gate = ({sessionId,method,params}) => {
    if(sessionId!==page.sessionId || method!=='Fetch.requestPaused') return;
    if((new URL(params.request.url).searchParams.get('q')==='race-100-a' && !new URL(params.request.url).searchParams.has('tag')) || new URL(params.request.url).searchParams.get('q')==='race-100-c') held.push(params.requestId);
    else page.send('Fetch.continueRequest',{requestId:params.requestId}).catch(()=>{});
  };
  page.cdp.listeners.push(gate);
  await page.send('Fetch.enable',{patterns:[{urlPattern:args.base+'/api/v1/works*',requestStage:'Request'}]});
  const navigate = async href => page.eval("(() => {const a=document.createElement('a');a.href="+JSON.stringify(href)+";document.body.append(a);a.click();a.remove();})()");
  try {
    await navigate('/?q=race-100-a');
    await page.waitFor("location.search==='?q=race-100-a'",'A navigation');
    const deadline=Date.now()+10000;
    while(!held.length && Date.now()<deadline) await new Promise(r=>setTimeout(r,50));
    check(held.length===1,'older query request is held deterministically');
    check(await page.eval("!document.querySelector('.vk-empty-state__art')"), '#258 unresolved read never mounts absence artwork');
    await page.waitFor("document.querySelector('#edit-search-tags')", 'filter entry available while A is pending');
    await page.click('#edit-search-tags');
    await page.waitFor("document.querySelector('#tag-picker')?.open && document.querySelector('#modal-tag-form a')", 'filter controls available while A is pending');
    await page.click('#modal-tag-form .vk-discovery-option');
    await page.waitFor("new URL(location.href).searchParams.has('tag') && document.querySelector('[data-testid=public-no-results]')",'B filter completes while A remains held');
    const body={...found,filters:{q:'race-100-a',tags:[]},works:[{...found.works[0],title:'STALE RACE RESULT #100'}]};
    await page.send('Fetch.fulfillRequest',{requestId:held.shift(),responseCode:200,responseHeaders:[{name:'Content-Type',value:'application/json'},{name:'Cache-Control',value:'no-store'}],body:Buffer.from(JSON.stringify(body)).toString('base64')});
    await page.eval('new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)))');
    check(await page.eval("new URL(location.href).searchParams.has('tag') && !document.querySelector('#public-results').textContent.includes('STALE RACE RESULT')"),'late A cannot overwrite B or acquire B filter labels');
    await navigate('/?q=race-100-c');
    const until=Date.now()+10000;
    while(!held.length && Date.now()<until) await new Promise(r=>setTimeout(r,50));
    check(held.length===1,'C is held before entering a new draft query');
    await page.eval("document.querySelector('#public-query').focus(); document.querySelector('#public-query').select()");
    await page.send('Input.insertText',{text:'chữ đang gõ chưa áp dụng'});
    await page.send('Fetch.fulfillRequest',{requestId:held.shift(),responseCode:200,responseHeaders:[{name:'Content-Type',value:'application/json'},{name:'Cache-Control',value:'no-store'}],body:Buffer.from(JSON.stringify({works:[],filters:{q:'race-100-c',tags:[]},next_cursor:null})).toString('base64')});
    await page.waitFor("document.querySelector('[data-testid=public-no-results]')", 'C result ready');
    check(await page.eval("document.querySelector('#public-query').value==='chữ đang gõ chưa áp dụng' && document.activeElement?.id==='public-query' && document.querySelector('#public-query').selectionStart==='chữ đang gõ chưa áp dụng'.length && new URL(location.href).searchParams.get('q')==='race-100-c'"),'a result arriving during typing preserves the unapplied query buffer');
  } finally {
    for(const requestId of held) await page.send('Fetch.failRequest',{requestId,errorReason:'Aborted'}).catch(()=>{});
    await page.send('Fetch.disable');
    page.cdp.listeners.splice(page.cdp.listeners.indexOf(gate),1);
  }
  await taxonomyBranches(page, { args, check });
  await taxonomyRequestLedger(page, { args, check });
}

// #621 · Guest Product search through actual SSR reads and Chrome hydration.
export async function searchR5(page, {base, check, textContrast}) {
  const query = 'không có tác phẩm này #100';
  const destination = '/?q=' + encodeURIComponent(query);
  const ready = "document.querySelector('#explore')?.dataset.enhanced === 'true'";
  const {identifier} = await page.send('Page.addScriptToEvaluateOnNewDocument', {source: `
    window.followingModeExposed = false;
    new MutationObserver(records => {
      window.followingModeExposed ||= records.some(record => [...record.addedNodes].some(node =>
        node.nodeType === Node.ELEMENT_NODE &&
        (node.id === 'explore-mode-following' || node.querySelector('#explore-mode-following'))));
    }).observe(document, {subtree: true, childList: true});
  `});
  try {
    await page.goto(base + '/');
    await page.waitFor(ready, 'plain guest Discovery hydrates');
    await checkExploreModesTabAndAx(page, {check, label: 'R5 guest after hydration', member: false});
    check(await page.eval("!document.querySelector('#explore-mode-authors,#explore-mode-ranking')"),
      '#677 guest modes omit standalone authors and disabled rankings');
    check(await page.eval("window.followingModeExposed === false && !document.querySelector('#explore-mode-following')"),
      '#621 no Following link mounts during guest hydration');
  } finally {
    await page.send('Page.removeScriptToEvaluateOnNewDocument', {identifier});
  }

  await page.send('Emulation.setScriptExecutionDisabled', {value: true});
  try {
    await page.goto(base + destination);
    check(await page.eval(`(() => {
      const clear = document.querySelector('#clear-public-search');
      return new URL(clear.href).searchParams.get('search') === 'works' && clear.getClientRects().length === 1 &&
        document.querySelectorAll('[aria-label="Xóa tìm kiếm"]').length === 1 &&
        !document.querySelector('[data-testid=public-no-results] a') &&
        new URL(document.querySelector('#search-scope-authors').href).searchParams.get('q') === ${JSON.stringify(query)};
    })()`), '#621 native SSR keeps one visible clear link and the Authors scope chip');
    await page.eval("document.querySelector('#clear-public-search').focus()");
    await page.key('Enter', 0, {settle: false});
    await page.waitFor("new URL(location.href).searchParams.get('search') === 'works' && !new URL(location.href).searchParams.has('q') && document.querySelector('#explore')?.dataset.enhanced === 'false'",
      '#621 keyboard clear follows its native href without JavaScript');
  } finally {
    await page.send('Emulation.setScriptExecutionDisabled', {value: false});
  }

  await page.goto(base + destination);
  await page.waitFor(ready + " && document.querySelector('[data-testid=public-no-results]')", 'applied guest query hydrates');
  for (const [width, height] of [[320, 800], [390, 844], [834, 900], [1440, 900]]) {
    await page.viewport(width, height);
    for (const theme of ['light', 'dark']) for (const scale of [100, 125, 200]) {
      const scene = [width + 'x' + height, theme, scale].join('-');
      const facts = await page.eval(`(async () => {
        const root = document.documentElement;
        root.dataset.theme = '${theme}';
        root.dataset.text = '${scale}';
        await document.fonts.ready;
        await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
        await Promise.allSettled(document.getAnimations()
          .filter(animation => animation instanceof CSSTransition).map(animation => animation.finished));
        scrollTo(0, 0);
        const box = selector => document.querySelector(selector).getBoundingClientRect();
        const mid = rect => (rect.top + rect.bottom) / 2;
        const bar = box('#public-search .vk-ui-search__shell');
        const field = box('#public-query');
        const icons = ['#close-public-search', '#public-search button[type=submit]', '#clear-public-search'].map(selector => ({
          button: box(selector), icon: box(selector + ' svg'),
        }));
        const barStyle = getComputedStyle(document.querySelector('#public-search .vk-ui-search__shell'));
        const inputStyle = getComputedStyle(document.querySelector('#public-query'));
        const result = document.querySelector('[data-testid="public-no-results"]');
        return {
          overflow: root.scrollWidth - root.clientWidth,
          barHeight: bar.height, radius: parseFloat(barStyle.borderTopLeftRadius),
          border: barStyle.borderWidth, fieldWidth: field.width,
          inputSize: inputStyle.fontSize, inputWeight: inputStyle.fontWeight,
          uiFont: inputStyle.fontFamily.startsWith('"Be Vietnam Pro"'),
          targets: icons.map(({button,icon}) => [button.width, button.height, icon.width, mid(icon) - mid(bar)]),
          inset: [icons[0].button.left - bar.left, bar.right - icons[1].button.right],
          resultActions: result.querySelectorAll('.vk-empty-state__actions a').length,
          copy: result.querySelector('.vk-empty-state__title')?.textContent === 'Không tìm thấy tác phẩm' &&
            result.querySelector('.vk-empty-state__message')?.textContent === 'Thử một từ khóa khác.' &&
            new URL(location.href).searchParams.get('q') === ${JSON.stringify(query)} &&
            !result.textContent.includes(${JSON.stringify(query)}),
        };
      })()`);
      check(facts.overflow <= 1 && facts.barHeight >= 56 && facts.radius >= facts.barHeight / 2 &&
        facts.border === '0px' && facts.fieldWidth > 0 && facts.uiFont && facts.inputWeight === '400' &&
        facts.inputSize === (16 * scale / 100) + 'px' && Math.abs(facts.inset[0] - facts.inset[1]) <= 1 &&
        facts.targets.every(([w, h, glyph, center]) => w >= 48 && h >= 48 && glyph >= 24 && Math.abs(center) <= 1) &&
        facts.targets.every(([,, glyph]) => glyph === facts.targets[0][2]) && facts.copy && facts.resultActions === 0,
        '#621 Search R5 geometry and recovery ' + scene + ' ' + JSON.stringify(facts));
      if (width === 834 && scale === 100) {
        await textContrast(page, theme, 'search-r5', ['#public-query', '#search-scope-authors',
          '.vk-discovery-query-miss .vk-empty-state__message']);
      }
      await page.capture('search-r5-' + scene, {
        requiredTargets: ['#close-public-search', '#public-query', '#clear-public-search', '#public-search button[type=submit]', '#search-scope-authors'],
        boundary: 'Product SSR + Chrome hydration + App PostgreSQL scratch',
        scenario: 'guest-search-query-miss',
      });
    }
  }

  await page.viewport(320, 800);
  await page.eval(`(async () => {
    document.documentElement.dataset.text = '200';
    await document.fonts.ready;
    document.querySelector('#search-scope-authors').scrollIntoView({block: 'center'});
  })()`);
  check(await page.eval(`(() => {
    const a = document.querySelector('#search-scope-authors');
    const r = a.getBoundingClientRect();
    return r.top >= 0 && r.bottom <= innerHeight &&
      a.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2));
  })()`), '#621 at 320px and 200%, scrolling reaches the full Authors scope target');
  await page.capture('search-r5-320x800-dark-200-recovery', {
    requiredTargets: ['#search-scope-authors'],
    boundary: 'Product SSR + Chrome hydration + App PostgreSQL scratch',
    scenario: 'guest-search-query-miss-authors-scope-target',
  });

  await page.viewport(834, 900);
  await page.eval(`(async () => {
    const root = document.documentElement;
    root.dataset.theme = 'light';
    delete root.dataset.text;
    root.style.fontSize = '200%';
    await document.fonts.ready;
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    await Promise.allSettled(document.getAnimations()
      .filter(animation => animation instanceof CSSTransition).map(animation => animation.finished));
    scrollTo(0, 0);
  })()`);
  await page.capture('search-r5-834x900-light-200-reference-replay', {
    requiredTargets: ['#public-query', '#clear-public-search', '#search-scope-authors'],
    boundary: 'Product SSR + Chrome hydration + App PostgreSQL scratch',
    scenario: 'guest-search-query-miss-historical-scale-method',
    textScaleLane: 'dom-override-geometry-only',
  });
  await page.eval("document.documentElement.style.fontSize=''; document.documentElement.dataset.text='100'");
  try {
    await page.send('Emulation.setEmulatedMedia', {features: [
      {name: 'forced-colors', value: 'active'}, {name: 'prefers-reduced-motion', value: 'reduce'},
    ]});
    await page.eval("document.querySelector('#close-public-search').focus()");
    for (const selector of ['#public-query', '#clear-public-search', '#public-search button[type=submit]']) {
      await page.key('Tab');
      check(await page.eval(`(() => {
        const shell = document.querySelector('#public-search .vk-ui-search__shell');
        const field = document.querySelector('#public-query');
        const active = document.querySelector('${selector}');
        const outline = el => getComputedStyle(el).outlineStyle === 'solid' &&
          parseFloat(getComputedStyle(el).outlineWidth) > 0;
        return active === document.activeElement && active.matches(':focus-visible') &&
          getComputedStyle(shell).borderWidth === '1px' &&
          (active === field ? outline(shell) && !outline(field) : outline(active) && !outline(shell));
      })()`), '#621 forced colors keep a visible keyboard perimeter on ' + selector);
    }
  } finally {
    await page.send('Emulation.setEmulatedMedia', {features: []});
  }

  await page.eval("document.querySelector('#public-query').focus(); document.querySelector('#public-query').select()");
  await page.key('Backspace');
  await page.waitFor("document.querySelector('#public-query').value === '' && document.querySelector('#clear-public-search')",
    '#621 editing the draft to blank keeps the applied query recoverable');
  await page.key('Tab');
  await page.key('Enter');
  await page.waitFor("!new URL(location.href).searchParams.has('q') && document.activeElement?.id === 'public-query'",
    '#621 keyboard clear resets applied q and restores input focus');
  await page.key('Escape');
  await page.waitFor("document.activeElement?.id === 'open-public-search'", '#621 Escape focuses the search launcher');

  const started = Date.now();
  let reads = 0;
  const observe = ({sessionId, method, params}) => {
    if (sessionId === page.sessionId && method === 'Network.requestWillBeSent' &&
        new URL(params.request.url).pathname === '/api/v1/works') reads++;
  };
  page.cdp.listeners.push(observe);
  try {
    for (let cycle = 0; cycle < 30; cycle++) {
      await page.key('Enter');
      await page.waitFor("document.activeElement?.id === 'public-query'", 'R5 open cycle ' + cycle);
      await page.eval("window.originalSearchInput = document.querySelector('#public-query')");
      await page.send('Input.insertText', {text: 'Tiếng Việt chưa gửi'});
      await page.key('Tab');
      await page.key('Enter');
      await page.waitFor("document.activeElement === originalSearchInput && originalSearchInput.value === ''",
        'R5 clear cycle ' + cycle);
      await page.key('Escape');
      await page.waitFor("document.activeElement?.id === 'open-public-search'", 'R5 close cycle ' + cycle);
    }
    check(reads === 0, '#621 30 open/type/clear/close cycles in ' + (Date.now() - started) + ' ms, 0 work reads');
  } finally {
    page.cdp.listeners = page.cdp.listeners.filter(listener => listener !== observe);
  }
}
