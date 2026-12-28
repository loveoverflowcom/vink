import { checkTabs } from './visual-evidence.mjs';
import { checkHover } from '../../../packages/ui-system/leptos/e2e/pointer-feedback.mjs';
import { holdAnswer } from './auth-browser-network.mjs';
import { wakeDesk } from './desk-lifecycle.mjs';

// #214 & #514 (Work Views Design r3). Real provider/Reader anchor check, then explicitly fabricated state/race/geometry/explainer cases.
export async function authorWorks(page, {args,check,DraftGate,sleep}) {
  console.log('Author works #214 / #514 (Work Views r3): current-public facts, D-01/D-02, views states, explainer and reflow:');
  const reviewReads = [];
  const recordReview = ({sessionId, method, params}) => {
    if (sessionId === page.sessionId && method === 'Network.requestWillBeSent') {
      const path = new URL(params.request.url).pathname;
      if (path.endsWith('/publication/review')) reviewReads.push(path);
    }
  };
  page.cdp.listeners.push(recordReview);
  await page.goto(args.base+'/desk');
  await page.waitFor(`document.querySelector('[data-testid=draft-content]')?.getAttribute('aria-busy')==='false'`, 'real author list');
  const drafts = await holdAnswer(page, 'GET', '/api/v1/author/works', url => url.searchParams.get('tab') === 'drafts');
  await checkTabs(page, check, '#desk-tabs', [
    ['desk-tab-published', 'desk-panel'], ['desk-tab-drafts', 'desk-panel'],
  ]);
  await page.waitFor("document.querySelector('[data-testid=draft-content]')?.ariaBusy === 'false'", 'published works reload');
  check(await drafts.held() === 200, 'the App answered the earlier Drafts read');
  const publishedRows = `[...document.querySelectorAll('[data-testid=draft-row]')].map(row => row.id).join('|')`;
  const before = await page.eval(publishedRows);
  await drafts.finish(false, true);
  check(before && await page.eval(publishedRows) === before &&
    await page.eval("document.activeElement.id === 'desk-tab-published' && !!document.querySelector('#draft-search')"),
    'late Drafts data cannot replace the published rows or move focus');
  const real=await page.eval(`fetch('/api/v1/author/works?limit=24').then(async r=>({status:r.status,cache:r.headers.get('cache-control'),body:await r.json()}))`);
  check(real.status===200 && real.cache==='no-store' && !JSON.stringify(real.body).includes('document'), 'real author API is no-store and contains no manuscript');
  const published=real.body.works.find(w=>w.publication?.current_public);
  check(await page.eval(`fetch('/desk').then(r => r.text()).then(html => {
    const ssr = new DOMParser().parseFromString(html, 'text/html');
    return !ssr.querySelector('#delete-work-dialog, [id^=desk-delete-work-], #draft-results details');
  })`), '#810 server-rendered Desk has no deletion entry or confirmation');
  const {nodes} = await page.send('Accessibility.getFullAXTree');
  const region = nodes.find(node => node.role?.value === 'region' && node.name?.value === 'Tác phẩm của bạn');
  check(region?.description?.value.includes('Bản nháp và số liệu chỉ mình bạn xem được.'),
    '#614 the private works landmark exposes its description in the accessibility tree');
  check(reviewReads.length === 0, '#614 mounting the real list sends no review detail requests');
  if (published) {
    const trigger = '#desk-review-trigger-' + published.work_id;
    check(published.publication.has_review_context === true, '#614 owner API confirms review context for the published work');
    await page.eval(`document.querySelector('#draft-row-${published.work_id} .vk-draft-row__link').focus()`);
    await page.key('Tab');
    await page.waitFor(`document.activeElement?.matches('#draft-row-${published.work_id} [data-testid=author-work-edit]')`, '#1153 Tab from the read link reaches Sửa');
    await page.key('Tab');
    await page.waitFor(`document.activeElement?.matches(${JSON.stringify(trigger)})`, '#810 Tab from Sửa reaches review');
    await page.key('Enter');
    await page.waitFor("document.querySelector('#desk-review[open] #desk-review-content article')", '#614 real owner review detail loads');
    check(reviewReads.length === 1 && reviewReads[0].endsWith('/' + published.work_id + '/publication/review'),
      '#614 opening the sheet reads exactly one matching work');
    await page.key('Escape');
    await page.waitFor("!document.querySelector('#desk-review[open]') && document.activeElement?.id === " + JSON.stringify(trigger.slice(1)),
      '#614 Escape restores focus to the initiating row');
    const reader=await page.eval(`fetch('/api/v1/works/${published.work_id}/reader').then(r=>r.json())`);
    check(reader.revision_id===published.publication.current_public.revision_id, 'real Reader and Desk share the current public revision');
    const endorsements=await page.eval(`fetch('/api/v1/works/${published.work_id}/endorsements').then(r=>r.json())`);
    check(endorsements.work.count===published.publication.current_public.tham, 'real Reader and Desk share the revision-scoped Thấm count');
    check(await page.eval(`(() => {
      const row=document.querySelector('#draft-row-${published.work_id}');
      const metrics=row?.querySelector('[data-testid=author-work-metrics]');
      const icons=[...metrics.querySelectorAll('[data-icon]')].map(el=>el.dataset.icon);
      return Boolean(metrics) && metrics.textContent.includes('Thấm') &&
        !row.querySelector('.vk-author-work__reader') &&
        icons[0]==='pen-flight' && icons[1]==='chat-bubble-outline' && icons[2]==='visibility-outline';
    })()`), 'real public row renders Thấm -> Nhận xét -> Lượt xem and has no Desk Read button (D-01/D-02)');
    check(await page.eval(`(() => {
      const row=document.querySelector('#draft-row-${published.work_id}'), link=row.querySelector('.vk-draft-row__link'), edit=row.querySelector('[data-testid=author-work-edit]');
      return link.getAttribute('href')==='/w/${published.work_id}' && edit?.getAttribute('href')==='/desk/${published.work_id}' && !link.contains(edit) && !link.querySelector('a, button');
    })()`), '#1153 a public row reads in the Reader first and keeps Sửa as a sibling link');
    await page.click('#draft-sort-trigger');
    await page.waitFor(`document.querySelector('#draft-sort [data-key="title"]')?.checkVisibility()`, 'sort menu opens');
    await page.click('#draft-sort [data-key="title"]');
    await page.waitFor(`document.querySelector('#draft-sort-trigger')?.dataset.value==='title' && document.querySelector('[data-testid=draft-content]')?.getAttribute('aria-busy')==='false' && document.querySelector('#draft-row-${published.work_id}')`, 'the author sorts by title');
    await page.click(`#draft-row-${published.work_id} .vk-draft-row__link`);
    await page.waitFor(`location.pathname==='/w/${published.work_id}' && document.querySelector('#reader-paper')?.dataset.revision===${JSON.stringify(published.publication.current_public.revision_id)}`, '#1153 selecting a public work opens its current public revision in the Reader');
    await page.waitFor(`document.querySelector('#reader-author-menu-trigger')?.getAttribute('aria-haspopup')==='menu' && document.querySelector('#reader-author-menu [data-key="edit"]')?.textContent?.trim()==='Sửa bài viết' && document.activeElement?.id!=='reader-author-menu-trigger'`, '#1153 the owner sees the Reader author menu with Sửa bài viết without it taking focus');
    check(await page.eval(`!document.querySelector('#reader-owner, #reader-owner-desk, #reader-edit, #discussion-mode-toggle')`), '#1153 removed legacy #reader-owner and #discussion-mode-toggle from Reader');
    await page.click('#reader-author-menu-trigger');
    await page.waitFor(`document.querySelector('#reader-author-menu-trigger')?.getAttribute('aria-expanded')==='true' && document.querySelector('#reader-author-menu')?.hasAttribute('data-placed')`, '#1153 Reader author menu opens');
    await page.click('#reader-author-menu [data-key="edit"]');
    await page.waitFor(`location.pathname==='/desk/${published.work_id}'`, '#1153 choosing Sửa bài viết navigates to the draft editor');
    await page.eval('history.back()');
    await page.waitFor(`location.pathname==='/w/${published.work_id}' && document.querySelector('#reader-paper')`, '#1153 Back from editor returns to the Reader');
    check(await page.eval(`!document.querySelector('.cm-editor, [contenteditable=true]')`), '#1153 reading opens no editor surface');
    await page.eval('history.back()');
    await page.waitFor(`location.pathname==='/desk' && document.querySelector('#draft-row-${published.work_id} .vk-draft-row__link') && document.querySelector('[data-testid=draft-content]')?.getAttribute('aria-busy')==='false'`, '#514 browser Back restores the Desk');
    await page.waitFor(`document.activeElement?.matches('#draft-row-${published.work_id} .vk-draft-row__link')`, '#1153 AC-06 Back from the Reader focuses the work that was opened');
    check(await page.eval(`document.querySelector('#draft-sort-trigger')?.dataset.value==='title'`), '#1153 AC-06 Back from the Reader keeps the chosen order');
  }
  page.cdp.listeners = page.cdp.listeners.filter(listener => listener !== recordReview);
  const title='Những ngày mưa ở khuỷu đường cũ, nơi người trở về vẫn nhớ tiếng Việt và những khổ thơ chưa kịp đặt tên'.normalize('NFD');
  const state={audience:'public',lifecycle:'active',generation:3,intent_revision_id:'r2',intent_moderation:'pending',latest_revision_id:'r2',latest_moderation:'pending',review_withdrawn:false,has_review_context:true,has_draft_changes:true,current_public:{revision_id:'r1',title:'Tên của bản đang công khai',tham:0,comments:123456789}};
  const countedViews=(count,counted_since=null)=>({state:'counted',count,counted_since});
  const card=(i,publication=state,views=countedViews(1234,'2026-12-01T01:00:00Z'))=>({work_id:`88888888-8888-4888-8888-${String(i).padStart(12,'0')}`,title:i===0?title:`[214] Tác phẩm ${i}`,draft_version:3,updated_at:'2026-11-15T12:00:00Z',created_at:'2026-11-01T12:00:00Z',
    ...((publication?.current_public || publication === withdrawnPub) && {first_published_at:'2026-11-02T12:00:00Z'}),publication,views});
  const privatePub={...state,audience:'private',current_public:null,intent_revision_id:null,intent_moderation:null,latest_revision_id:null,latest_moderation:null,has_review_context:false,generation:1};
  const withdrawnPub={...state,audience:'public',current_public:null,review_withdrawn:true,intent_revision_id:null,intent_moderation:null,latest_moderation:'rejected'};
  const works=[
    {...card(0),excerpt:'Sân ga cũ còn chiếc ghế đá\ntàu đi rồi gió vẫn chưa đi…'},
    card(1,privatePub,{state:'never_public',count:null,counted_since:null}),
    card(2,{...state,current_public:{revision_id:'r1',title:'[214] Tác phẩm 2',tham:12,comments:3},intent_moderation:'rejected',latest_moderation:'rejected'},countedViews(0,null)),
    card(3,{...state,audience:'future',current_public:null,has_review_context:undefined},{state:'not_started',count:null,counted_since:null}),
    card(4,{...state,current_public:{...state.current_public,tham:null,comments:null}},{state:'unavailable',count:null,counted_since:null}),
    {...card(5,{...privatePub,latest_revision_id:'unsent',has_review_context:true},countedViews(3,null)),draft_version:null},
    card(6,withdrawnPub,countedViews(5,'2026-11-21T00:00:00Z')),
  ];
  works[1].title = "";
  const gate=new DraftGate(page); gate.list={raw:true,body:{works,next_cursor:null}};await gate.enable();
  const settled=()=>page.waitFor(`document.querySelector('[data-testid=draft-content]')?.getAttribute('aria-busy')==='false'`,'author summary settles');
  // #1371 AC-03: the strip opens the same dialog as the shield and focus always comes back to it.
  const reviewStrip = async () => {
    const id = 'desk-review-note-' + works[0].work_id, strip = `#${id}`;
    const shield = '#desk-review-trigger-' + works[0].work_id;
    const closed = "!document.querySelector('#desk-review')?.open && !location.search";
    const opened = `document.querySelector('#desk-review')?.open && location.search === '?review=${works[0].work_id}'`;
    const back = label => page.waitFor(`${closed} && document.activeElement?.id === '${id}'`, `#1371 AC-03 ${label} returns focus to the way in`);
    check(await page.eval(`new Set([...document.querySelectorAll('[id]')].map(el => el.id)).size === document.querySelectorAll('[id]').length`), '#1371 the strip and the shield never repeat an id');
    await page.click(strip);
    await page.waitFor(`${opened} && document.querySelector('#desk-review').dataset.openModality === 'pointer'`, '#1371 AC-03 a click on the strip opens the review');
    const entries = await page.eval('history.length');
    await page.click('#desk-review-close');
    await back('the close button');
    await page.key('Enter');
    await page.waitFor(`${opened} && document.querySelector('#desk-review').dataset.openModality === 'keyboard'`, '#1371 AC-03 Enter on the strip opens the review');
    await page.key('Escape');
    await back('Escape');
    await page.key('Enter');
    await page.waitFor(opened, 'the strip opens again');
    await page.eval('history.back()');
    await back('browser Back');
    check(await page.eval('history.length') === entries, '#1371 each opening reuses one history entry');
    // A modified click stays an ordinary link: this tab keeps its list.
    check(await page.eval(`(() => {
      const strip = document.querySelector('${strip}'); let kept = 0;
      const stop = event => { kept += event.defaultPrevented ? 0 : 1; event.preventDefault(); };
      window.addEventListener('click', stop);
      for (const key of ['ctrlKey', 'metaKey', 'shiftKey']) strip.dispatchEvent(new MouseEvent('click', {bubbles:true, cancelable:true, [key]:true}));
      window.removeEventListener('click', stop);
      return kept === 3 && !document.querySelector('#desk-review')?.open && !location.search;
    })()`), '#1371 a modified click on the strip stays an ordinary link');

    const all = gate.list, first = publication => ({raw:true, body:{works:[{...works[0], publication}, ...works.slice(1)], next_cursor:null}});
    const reload = async publication => { gate.list = first(publication); await wakeDesk(page); await settled(); await page.eval('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))'); };
    const approved = {...state, intent_moderation:'approved', latest_moderation:'approved', current_public:{...state.current_public, title}};
    await page.eval(`document.querySelector('${strip}').focus(); window.__strip = document.activeElement`);
    await reload({...state, current_public:{...state.current_public, comments:7}});
    check(await page.eval(`document.querySelector('#draft-row-${works[0].work_id} [title="7 nhận xét"]') && document.activeElement === window.__strip && window.__strip.isConnected`), '#1371 new counts keep the focused strip in place');
    await reload(approved);
    check(await page.eval(`document.activeElement?.matches('${shield}') && document.activeElement.tagName === 'BUTTON'`), '#1371 a strip that gives way to the shield hands it the focus');
    await reload(state);
    check(await page.eval(`document.activeElement?.matches('${strip}')`), '#1371 a shield that gives way to the strip hands it the focus');
    await reload(approved);
    await reload({...approved, has_review_context:false});
    check(await page.eval(`document.activeElement?.id === 'draft-list-title'`), '#1371 when both ways in are gone, focus goes to the list heading, never to the body');
    await reload(state);
    await page.eval(`document.querySelector('${strip}').focus()`);
    for (const [publication, target, label] of [[approved, shield, 'the shield that replaced the strip'],
      [state, strip, 'the strip that replaced the shield'], [{...approved, has_review_context:false}, '#desk-title', 'the page heading when both are gone']]) {
      await page.key('Enter');
      await page.waitFor(opened, 'the review opens before the list changes');
      await reload(publication);
      check(await page.eval(opened), '#1371 a fresh list leaves the open review alone');
      await page.key('Escape');
      await page.waitFor(`${closed} && document.activeElement?.matches('${target}')`, `#1371 AC-03 closing focuses ${label}`);
    }
    gate.list = all; await wakeDesk(page); await settled();
    await page.eval('document.activeElement.blur()');
  };
  try {
    await wakeDesk(page);await settled();
    check(await page.eval(`(() => {
      const rows=document.querySelectorAll('[data-testid=draft-row]').length;
      const metrics=document.querySelectorAll('[data-testid=author-work-metrics]').length;
      const neverRow=document.querySelector('#draft-row-${works[1].work_id}');
      const histPriv=document.querySelector('#draft-row-${works[5].work_id}');
      const histWithdrawn=document.querySelector('#draft-row-${works[6].work_id}');
      const compact = (index, state, value, reason) => {
        const metric = document.querySelector('#draft-row-' + index + ' [data-testid=author-work-views]');
        const hidden = metric.querySelector('.vk-ui-visually-hidden');
        return metric.dataset.viewsState === state && !metric.title &&
          metric.querySelector('svg[data-icon=visibility-outline][aria-hidden=true]') &&
          [...metric.children].filter(child => child !== hidden).map(child => child.textContent).join('') === value &&
          hidden?.textContent === reason && getComputedStyle(hidden).clipPath === 'inset(50%)';
      };
      return rows===7 && metrics===6 &&
        !neverRow.querySelector('[data-testid=author-work-metrics]') &&
        Boolean(neverRow.querySelector('[data-testid=author-work-views-never-public]')) &&
        histPriv.querySelector('[data-testid=author-work-views]')?.dataset.viewsState==='counted' &&
        histPriv.querySelector('[data-testid=author-work-views]')?.classList.contains('vk-author-work__views--historical') &&
        !histPriv.querySelector('[data-icon=pen-flight], [data-icon=chat-bubble-outline]') &&
        histWithdrawn.querySelector('[data-testid=author-work-views]')?.textContent.includes('tính từ 21/11/2026') &&
        !histWithdrawn.querySelector('.vk-author-work__views-since') &&
        compact('${works[3].work_id}', 'not_started', '0', '0 lượt xem, chưa bắt đầu thống kê') &&
        compact('${works[4].work_id}', 'unavailable', '—', 'Lượt xem: chưa tải được');
    })()`), '#514 all 4 view states (counted + since, zero, not_started, never_public, unavailable) and OQ-1=A historical views render distinctly');
    check(await page.eval(`(() => {
      const row=document.querySelector('#draft-row-${works[1].work_id}');
      const title=row.querySelector('.vk-draft-row__title'), time=row.querySelector('.vk-author-work__time-edit time');
      return title.textContent==='Bản nháp mới' && getComputedStyle(title).fontStyle==='italic' &&
        time.dateTime==='2026-11-15T12:00:00Z' && time.title.includes(new Intl.DateTimeFormat('vi-VN',{day:'2-digit',month:'2-digit',year:'numeric'}).format(new Date(time.dateTime))) && !/GMT|UTC/.test(time.textContent);
    })()`), '#410 untitled works use an italic placeholder and retain the authoritative timestamp');
    const lines = await page.eval(`(() => ['${works[0].work_id}','${works[1].work_id}','${works[5].work_id}','${works[6].work_id}'].map(id => {
      const line = document.querySelector('#draft-row-' + id + ' .vk-author-work__time');
      const times = [...line.querySelectorAll('time')];
      const paint = el => el && getComputedStyle(el).color;
      return { said: times.map(t => t.textContent.split(' ')[0]).join('+'), instants: times.map(t => t.dateTime.slice(5, 10)).join('+'),
        lead: paint(line.querySelector('.vk-author-work__time-lead time')), edit: paint(line.querySelector('.vk-author-work__time-edit time')),
        title: paint(line.closest('article, li, [data-testid=draft-row]').querySelector('.vk-draft-row__title')) };
    }))()`);
    check(lines.map(l => `${l.said} ${l.instants}`).join('|') === 'Đăng+Sửa 11-02+11-15|Tạo+Sửa 11-01+11-15|Tạo 11-01|Đăng+Sửa 11-02+11-15' &&
      lines.every(l => l.lead === lines[0].title && l.edit !== l.lead),
      '#1421 the row leads with publication, else creation, and keeps a later edit secondary ' + JSON.stringify(lines));
    check(await page.eval(`document.querySelector('#draft-row-${works[5].work_id} .vk-author-work__status').querySelector('[title="Chỉ mình tôi"]') && document.querySelector('#draft-row-${works[5].work_id}').textContent.includes('Không có bản nháp để sửa') && !document.querySelector('#draft-row-${works[5].work_id} a')`), 'a private work without a draft has truthful status and no fabricated editor target');
    check(await page.eval(`!document.querySelector('#draft-results').textContent.includes('Có bản sửa') && document.querySelector('#draft-row-${works[2].work_id}').textContent.includes('Không được duyệt') && document.querySelector('#draft-row-${works[6].work_id}').textContent.includes('Đã ẩn')`), 'rejected edit and withdrawn status stay readable without an edit label, even with draft changes');
    check(await page.eval(`document.querySelector('#draft-row-${works[4].work_id}').querySelector('[title="Chưa tải được số Thấm"]') && document.querySelector('#draft-row-${works[4].work_id} .vk-draft-row__link')?.getAttribute('href')==='/w/${works[4].work_id}' && document.querySelector('#draft-row-${works[4].work_id} [data-testid=author-work-edit]')?.getAttribute('href')==='/desk/${works[4].work_id}'`), 'unavailable metrics keep the read link and Sửa usable');
    check(await page.eval(`(() => {
      const list = document.querySelector('#draft-results');
      const interactive = 'a, button, input, select, textarea, [role=button], [role=link]';
      const metrics = [...list.querySelectorAll('[data-testid=author-work-metrics]')];
      return metrics.every(group => !group.matches(interactive) && !group.querySelector(interactive)) &&
        [...list.querySelectorAll(interactive)].every(target => !target.querySelector(interactive));
    })()`), 'readonly counters offer no endorsement mutation or nested targets');
    // #1153: public → Reader, unpublished with a draft → its private read, no draft and no
    // submitted revision → no link. Sửa is a sibling only with a draft; never nested.
    const expectedView = {
      [works[0].work_id]: '/w/' + works[0].work_id, [works[1].work_id]: '/desk/' + works[1].work_id + '/read',
      [works[2].work_id]: '/w/' + works[2].work_id, [works[3].work_id]: '/desk/' + works[3].work_id + '/read',
      [works[4].work_id]: '/w/' + works[4].work_id, [works[5].work_id]: null,
      [works[6].work_id]: '/desk/' + works[6].work_id + '/read',
    };
    check(await page.eval(`[...document.querySelectorAll('#draft-results [data-testid=draft-row]')].every(row => {
      const expected = ${JSON.stringify(expectedView)};
      const workId = row.id.slice('draft-row-'.length);
      if (row.querySelector('details, summary, [tabindex], [role=button]') || row.textContent.includes('Tùy chọn')) return false;
      const main = row.querySelector('.vk-draft-row__link'), edit = row.querySelector('[data-testid=author-work-edit]');
      const links = [...row.querySelectorAll('a')];
      const buttons = row.querySelectorAll('button'), strip = row.querySelector('a.vk-author-work__note');
      const review = buttons[0];
      const viewOk = expected[workId] === null ? !main : main?.getAttribute('href') === expected[workId];
      const editOk = workId === '${works[5].work_id}' ? !edit : edit?.getAttribute('href') === '/desk/' + workId && edit.textContent.trim() === 'Sửa';
      const flat = links.every(a => !a.querySelector('a, button')) && !row.querySelector('.vk-author-work__reader') && !links.some(a => a.textContent.trim() === 'Đọc');
      if (!viewOk || !editOk || !flat) return false;
      if (workId === '${works[1].work_id}') return buttons.length === 0 && !strip;
      // VDR-DESK-TABS@r2: a strip that opens the review replaces the shield and has its own id.
      if (${JSON.stringify([0, 2, 4, 6].map(i => works[i].work_id))}.includes(workId)) return buttons.length === 0 &&
        strip?.id === 'desk-review-note-' + workId && strip.getAttribute('href') === '/desk?review=' + workId;
      return !strip && buttons.length === 1 && review.id === 'desk-review-trigger-' + workId &&
        review.classList.contains('vk-ui-button--text') &&
        Boolean(review.querySelector('svg[data-icon=verified-user-outline][aria-hidden=true]')) &&
        review.getAttribute('aria-haspopup') === 'dialog' && review.textContent.trim() === 'Xem kiểm duyệt';
    })`), '#1153/#1371 row controls are the read link, a sibling Sửa and one way into the review: the strip or the shield');
    // VDR-DESK-TABS@r2: one visible sentence; assistive technology also hears why and where to.
    check(await page.eval(`(() => {
      const strip = index => document.querySelector('#draft-row-' + index + ' [data-testid=author-work-note]');
      const seen = el => { const copy = el.cloneNode(true); copy.querySelectorAll('.vk-ui-visually-hidden').forEach(node => node.remove()); return copy.textContent.trim(); };
      const reads = (index, tone, visible, spoken) => {
        const el = strip(index);
        return el?.dataset.tone === tone && seen(el) === visible && el.textContent.trim() === visible + spoken &&
          el.closest('.vk-author-work').querySelectorAll('[data-testid=author-work-note]').length === 1;
      };
      return reads('${works[0].work_id}', 'waiting', 'Bản sửa đang chờ duyệt · đang đăng “Tên của bản đang công khai”', '. Người đọc vẫn thấy bản đang đăng. Xem kiểm duyệt') &&
        reads('${works[2].work_id}', 'rejected', 'Không được duyệt', '. Người đọc vẫn thấy bản đang đăng. Xem lý do') &&
        reads('${works[6].work_id}', 'hidden', 'Đang ẩn khỏi Khám phá và hồ sơ', '. Chỉ bạn thấy. Xem kiểm duyệt') &&
        document.querySelector('#draft-row-${works[0].work_id} .vk-author-work').dataset.review === 'waiting' &&
        !document.querySelector('#draft-row-${works[0].work_id} .vk-author-work__status').textContent.includes('Bản mới chờ duyệt');
    })()`), '#1371 AC-04 each strip shows one sentence and speaks its explanation');
    await checkHover(page, check, ['#draft-row-' + works[0].work_id + ' a.vk-author-work__note']);
    await page.eval(`document.querySelector('#draft-row-${works[0].work_id} .vk-draft-row__link').focus()`);
    for (const [index, control, label] of [
      [0, 'a.vk-author-work__note', 'title → strip'], [0, '[data-testid=author-work-edit]', 'strip → Sửa'],
      [1, '.vk-draft-row__link', 'Sửa → next title'], [1, '[data-testid=author-work-edit]', 'title → Sửa'],
      [2, '.vk-draft-row__link', 'a row without review has no further stop'], [2, 'a.vk-author-work__note', 'title → strip'],
      [2, '[data-testid=author-work-edit]', 'strip → Sửa'], [3, '.vk-draft-row__link', 'next title'],
      [3, '[data-testid=author-work-edit]', 'title → Sửa'], [3, '.vk-desk-review-action button', 'Sửa → shield'],
    ]) {
      await page.key('Tab');
      check(await page.eval(`document.activeElement?.matches('#draft-row-${works[index].work_id} ${control}')`), `#1371 AC-07 Tab row ${index}: ${label}`);
    }
    // #1421 AC-03: the focus ring hugs the shield's circle, also in forced colors.
    const focusRing = () => page.eval(`(() => {
      const button = document.activeElement, style = getComputedStyle(button), icon = button.querySelector('svg');
      return {visible:button.matches(':focus-visible'), style:style.outlineStyle, width:style.outlineWidth,
        offset:style.outlineOffset, icon:icon.getBoundingClientRect().width, ink:getComputedStyle(icon).color,
        page:getComputedStyle(document.body).backgroundColor};
    })()`);
    const ringed = ring => ring.visible && ring.style === 'solid' && parseFloat(ring.width) >= 2 &&
      ring.offset === '0px' && ring.icon === 20 && ring.ink !== ring.page;
    for (const theme of ['light', 'dark']) {
      await page.eval(`document.documentElement.dataset.theme='${theme}'`);
      const ring = await focusRing();
      check(ringed(ring), `#1421 AC-03 ${theme}: focused shield ${JSON.stringify(ring)}`);
      await page.capture(`desk-shield-focus-${theme}`, {boundary:'fabricated-author-summary-real-hydration', scenario:'#1421-shield-focus'});
    }
    await page.eval(`delete document.documentElement.dataset.theme`);
    await page.send('Emulation.setEmulatedMedia', {features:[{name:'prefers-color-scheme', value:'light'}, {name:'forced-colors', value:'active'}]});
    try {
      const ring = await focusRing();
      check(ringed(ring), `#1421 AC-03 forced colors keep the icon and the ring ${JSON.stringify(ring)}`);
      await page.capture('desk-shield-focus-forced-colors', {boundary:'fabricated-author-summary-real-hydration', scenario:'#1421-shield-focus'});
    } finally {
      await page.send('Emulation.setEmulatedMedia', {features:[{name:'prefers-color-scheme', value:'light'}]});
    }
    await checkHover(page, check, ['#draft-row-' + works[3].work_id + ' .vk-desk-review-action button'], {press:true});
    check(await page.eval(`[...document.querySelectorAll('#draft-results .vk-draft-row__link')].every(link =>
      link.getAttribute('aria-label') === link.querySelector('.vk-draft-row__title')?.textContent && !link.querySelector('svg') &&
      !link.closest('.vk-author-work__foot'))`), '#1371 AC-07 the title alone names the main link');
    // The title link covers the row; strip, Sửa, shield and metrics stay on top of it.
    await page.eval('document.activeElement.blur()');
    for (const index of [0, 3]) {
      const reach = await page.eval(`(() => {
      const row = document.querySelector('#draft-row-${works[index].work_id}'); row.scrollIntoView({block:'center', behavior:'instant'});
      const link = row.querySelector('.vk-draft-row__link'), box = row.getBoundingClientRect();
      const center = el => { const r = el.getBoundingClientRect(); return document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2); };
      const covered = [center(row.querySelector('.vk-author-work__status')), ...[[box.left + 6, box.top + 6],
        [box.right - 6, box.top + 6], [box.left + 6, box.bottom - 6], [box.right - 6, box.bottom - 6]].map(([x, y]) => document.elementFromPoint(x, y))];
      const above = [...row.querySelectorAll('a.vk-author-work__note, [data-testid=author-work-edit], .vk-desk-review-action button, .vk-author-work__count')];
      return { covered: covered.map(el => el === link), above: above.map(el => el.contains(center(el))) };
      })()`);
      check(reach.covered.every(Boolean) && reach.above.length >= (index ? 2 : 5) && reach.above.every(Boolean),
        `#1371 row ${index}: the title link covers the row and leaves the strip, actions and metric tooltips reachable ${JSON.stringify(reach)}`);
    }
    // Text selection must start on the excerpt, not on a stretched link's transparent box.
    const line = await page.eval(`(() => {
      const excerpt = document.querySelector('[data-testid=author-work-excerpt]');
      excerpt.scrollIntoView({block:'center',behavior:'instant'});
      const range = document.createRange();
      range.selectNodeContents(excerpt);
      const {left,top,width,height} = range.getClientRects()[0];
      const hit = document.elementFromPoint(left + 2, top + height / 2);
      const link = excerpt.closest('.vk-author-work').querySelector('.vk-draft-row__link');
      const style = getComputedStyle(link.querySelector('.vk-draft-row__title'));
      return {left, width, y:top+height/2, selectable:excerpt.contains(hit), linked:link.contains(hit),
        font:style.fontFamily, size:style.fontSize, weight:style.fontWeight};
    })()`);
    for (const [type, fraction] of [['mousePressed',0],['mouseMoved',0.25],['mouseMoved',0.9],['mouseReleased',0.9]]) {
      await page.send('Input.dispatchMouseEvent', {type, x:line.left+2+fraction*line.width, y:line.y,
        button:'left', buttons:type==='mouseReleased'?0:1, clickCount:1});
    }
    const selected = await page.eval('getSelection().toString()');
    check(line.font.includes('Literata') && line.size === '21px' && line.weight === '600',
      'AC-01 title uses Literata 21/600 ' + JSON.stringify(line));
    check(line.selectable && line.linked && selected.includes('ga cũ') && await page.eval("location.pathname==='/desk'"),
      'AC-07 dragging across the linked excerpt selects its text without opening the work');
    await page.eval('getSelection().removeAllRanges()');
    await reviewStrip();
    // Compare the resting row independently of the prior pointer position.
    await page.send('Input.dispatchMouseEvent',{type:'mouseMoved',x:0,y:0});
    await page.eval(`Promise.all(document.getAnimations().filter(a=>Number.isFinite(a.effect.getComputedTiming().endTime)).map(a=>a.finished.catch(()=>{})))`);
    check(await page.eval(`(() => {
      const cards=[...document.querySelectorAll('.vk-author-work')], first=cards[0];
      const [tham,comments,views]=first.querySelectorAll('.vk-author-work__count');
      const shape=getComputedStyle(first);
      const rT=tham.getBoundingClientRect(), rC=comments.getBoundingClientRect(), rV=views.getBoundingClientRect();
      const labels=[...first.querySelectorAll('.vk-author-work__label')];
      const zeroViews=document.querySelector('#draft-row-${works[2].work_id} [data-testid=author-work-views]');
      const list = document.querySelector('#draft-results');
      const controls = document.querySelector('.vk-draft-controls');
      const space = list.getBoundingClientRect().top - controls.getBoundingClientRect().bottom;
      const rem = parseFloat(getComputedStyle(document.documentElement).fontSize);
      const flat = cards.every((card, index) => {
        const style = getComputedStyle(card);
        return style.backgroundColor === 'rgba(0, 0, 0, 0)' && style.boxShadow === 'none' && style.borderTopLeftRadius === '0px' &&
          ['Right','Bottom','Left'].every(side => style['border' + side + 'Width'] === '0px') &&
          style.borderTopWidth === (index ? '1px' : '0px') &&
          parseFloat(style.paddingTop) === (index ? 1.25 : 0.5) * rem && parseFloat(style.paddingBottom) === 0.75 * rem;
      });
      const edit = first.querySelector('[data-testid=author-work-edit]'), title = first.querySelector('.vk-draft-row__title').getBoundingClientRect();
      const strip = getComputedStyle(first.querySelector('a.vk-author-work__note')), stats = first.querySelector('.vk-author-work__metrics');
      return flat && getComputedStyle(list).rowGap === '0px' && space >= 16 && space <= 24 &&
        Math.abs(edit.querySelector('svg').getBoundingClientRect().left - title.left) <= 1 && cards.every(card => !card.querySelector('[data-testid=author-work-edit]') || card.querySelector('[data-testid=author-work-edit]').getBoundingClientRect().height === 48) &&
        Math.abs(rV.right - first.getBoundingClientRect().right) <= 1 && Math.abs((rV.top + rV.bottom) / 2 - (edit.getBoundingClientRect().top + edit.getBoundingClientRect().bottom) / 2) <= 1 &&
        getComputedStyle(stats).fontSize === '14px' && getComputedStyle(stats).fontWeight === '400' && getComputedStyle(tham).columnGap === '5px' && getComputedStyle(stats).columnGap === '14px' &&
        strip.borderTopLeftRadius === '12px' && parseFloat(strip.minHeight) === 48 && strip.fontSize === '14px' &&
        getComputedStyle(tham).fontVariantNumeric==='tabular-nums' &&
        getComputedStyle(views).fontVariantNumeric==='tabular-nums' &&
        tham.title==='0 Thấm' && comments.title==='123.456.789 nhận xét' &&
        views.title==='1.234 lượt xem, tính từ 01/12/2026' &&
        zeroViews.title==='0 lượt xem' && !zeroViews.textContent.includes('Tính từ') &&
        rT.left < rC.left && rC.left < rV.left &&
        tham.querySelector('[data-icon=pen-flight]').getBoundingClientRect().width===20 &&
        comments.querySelector('[data-icon=chat-bubble-outline]').getBoundingClientRect().width===20 &&
        views.querySelector('[data-icon=visibility-outline]').getBoundingClientRect().width===20 &&
        // VDR-DESK-TABS@r1: the waiting revision of a published work is the note strip, not a third
        // label; the “Đã đăng” tab already names a live work, so its status is words for AT only.
        // #1421 / #1430 replaced “Có bản sửa” with the edit date after the first
        // publication. Check the restored row too, after all three review refreshes.
        labels.length===0 && !first.textContent.includes('Có bản sửa') &&
        first.querySelector('.vk-author-work__time-lead time')?.dateTime.startsWith('2026-11-02') &&
        first.querySelector('.vk-author-work__time-edit time')?.dateTime.startsWith('2026-11-15') &&
        first.querySelector('.vk-author-work__eyebrow > .vk-ui-visually-hidden[data-tone=ok]')?.textContent==='Đã đăng';
    })()`), '#1371 AC-01/AC-02 Desk rows: text on the page, 1px hairlines, Sửa under the title edge, right-aligned 14px metrics with 20px icons in D-01 order, no visible “Đã đăng” chip');

    await page.viewport(1440,900);
    await page.eval(`document.documentElement.dataset.theme='light';document.documentElement.style.fontSize='100%';document.activeElement?.blur();scrollTo(0,0)`);
    await page.eval(`document.fonts.ready.then(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r))))`);
    await page.capture('author-works-density-1440-light-100',{boundary:'fabricated-author-summary-real-hydration',scenario:'#1371-desk-flat-rows'});

    // #706: one shared, nonvisual description; no control or empty overlay.
    await page.viewport(1440);
    await page.eval(`document.documentElement.dataset.theme='light';document.documentElement.style.fontSize='100%';document.querySelector('#drafts').scrollIntoView({block:'start'})`);
    check(await page.eval(`(() => {
      const region = document.querySelector('#drafts');
      const description = document.querySelector('#draft-privacy-description');
      return !document.querySelector('#views-explainer-trigger, #views-explainer') &&
        ['#create-draft','#draft-sort-trigger'].every(selector => document.querySelector(selector)?.checkVisibility()) &&
        region?.getAttribute('aria-describedby') === description?.id &&
        description.textContent.includes('Lượt xem cho biết') &&
        !['5 giây','24 giờ'].some(term => description.textContent.includes(term)) &&
        !description.checkVisibility();
    })()`), '#706 shared semantics replaces the visible explainer without an extra control');
    const ax = await page.send('Accessibility.getFullAXTree');
    const named = (role, name) => ax.nodes.some(node => !node.ignored && node.role?.value === role && node.name?.value?.normalize('NFC').replaceAll(' . ', '. ') === name.normalize('NFC'));
    check(named('button', 'Xem kiểm duyệt của ' + works[3].title) && named('link', title) &&
      named('link', 'Bản sửa đang chờ duyệt · đang đăng “Tên của bản đang công khai”. Người đọc vẫn thấy bản đang đăng. Xem kiểm duyệt'),
      '#810/#1371 the shield names its work, the main link is the title and the strip says what it opens');
    check(!ax.nodes.some(node => !node.ignored && /^(Tùy chọn|Xóa tác phẩm)/.test(node.name?.value ?? '')),
      '#810 accessibility tree has no list disclosure or delete action');
    const worksRegion = ax.nodes.find(node => node.role?.value === 'region' && node.name?.value === 'Tác phẩm của bạn');
    check(worksRegion?.description?.value.includes('Lượt xem cho biết') &&
      !['5 giây','24 giờ'].some(term => worksRegion.description.value.includes(term)),
      '#706 views semantics reaches the region accessibility description');
    const axById = new Map(ax.nodes.map(node => [node.nodeId, node]));
    const {root: domRoot} = await page.send('DOM.getDocument');
    for (const [index, expected] of [[0, ['1.234', 'lượt xem']], [2, ['0', 'lượt xem']], [3, ['0 lượt xem', 'chưa bắt đầu thống kê']], [4, ['Lượt xem: chưa tải được']]]) {
      const selector = `#draft-row-${works[index].work_id} [data-testid=author-work-views]`;
      const {nodeId} = await page.send('DOM.querySelector', {nodeId:domRoot.nodeId, selector});
      const {node} = await page.send('DOM.describeNode', {nodeId});
      const root = ax.nodes.find(item => item.backendDOMNodeId === node.backendNodeId);
      const names = [];
      const visit = item => { if (!item) return; if (!item.ignored && item.name?.value) names.push(item.name.value); for (const child of item.childIds || []) visit(axById.get(child)); };
      visit(root);
      const text = names.join(' ');
      check(root && expected.every(term => text.includes(term)), `#706 views metric ${index} exposes its count or state in Chrome AX: ${text}`);
    }
    await page.capture('author-works-semantics-1440-light-100',{boundary:'fabricated-author-summary-real-hydration',scenario:'#706-views-semantics'});
    await page.viewport(390);
    await page.eval(`document.documentElement.dataset.theme='dark';document.documentElement.style.fontSize='100%'`);
    await page.capture('author-works-semantics-390-dark-100',{boundary:'fabricated-author-summary-real-hydration',scenario:'#706-views-semantics'});

    // Search remains usable without an explainer overlay.
    await page.click('#draft-search');
    await page.waitFor(`document.activeElement.id === 'draft-search'`, 'search focused in the list tools');

    for (const width of [320,390,834,1024,1280,1440]) for (const theme of ['light','dark']) for (const scale of [100,150,200]) {
      await page.viewport(width, width === 834 ? 1112 : 900);
      await page.send('Input.dispatchMouseEvent',{type:'mouseMoved',x:0,y:0});
      await page.eval(`document.documentElement.dataset.theme='${theme}';document.documentElement.style.fontSize='${scale}%';document.querySelector('#drafts').scrollIntoView({block:'start'})`);
      await page.eval(`document.fonts.ready.then(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r))))`);
      await page.eval(`Promise.all(document.getAnimations().filter(a=>Number.isFinite(a.effect.getComputedTiming().endTime)).map(a=>a.finished.catch(()=>{})))`);
      const overflow = await page.eval(`(() => {
        const wide = [...document.querySelectorAll('.vk-author-work, .vk-draft-row__title, .vk-author-work__note, .vk-author-work__foot, .vk-author-work__status, .vk-author-work__metrics, #draft-tools, .vk-draft-tools__pair, .vk-draft-tools__pair .vk-ui-menu__trigger')]
          .filter(e => e.scrollWidth > e.clientWidth + 1 || e.getBoundingClientRect().right > innerWidth + 1)
          .map(e => ({ block: e.classList[0], scroll: e.scrollWidth, width: e.clientWidth }));
        for (const edit of document.querySelectorAll('[data-testid=author-work-edit]')) {
          const label = edit.querySelector('.vk-ui-button__label');
          const range = document.createRange();
          range.selectNodeContents(label);
          const box = edit.getBoundingClientRect(), text = range.getBoundingClientRect();
          if (range.getClientRects().length !== 1 || box.height < 48 || text.left < box.left - 1 ||
              text.right > box.right + 1 || box.left < 0 || box.right > innerWidth) {
            wide.push({ block: 'Sửa', id: edit.closest('li').id, lines: range.getClientRects().length });
          }
        }
        if (document.documentElement.scrollWidth > innerWidth) wide.push({ block: 'document' });
        return wide;
      })()`);
      const layout = await page.eval(`(() => {
        const box = selector => document.querySelector(selector).getBoundingClientRect();
        const list = box('#draft-results'), search = box('#desk-search-form'), status = box('#draft-status-trigger'), sort = box('#draft-sort-trigger');
        const right = [...document.querySelectorAll('.vk-author-work')].every(row => {
          const last = [...row.querySelectorAll('.vk-author-work__count')].at(-1);
          return !last || Math.abs(last.getBoundingClientRect().right - row.getBoundingClientRect().right) <= 1;
        });
        const apart = [...document.querySelectorAll('.vk-author-work__foot')].every(foot => {
          const actions = foot.querySelector('.vk-author-work__actions').getBoundingClientRect(), stats = foot.querySelector('.vk-author-work__metrics')?.getBoundingClientRect();
          return !stats || !actions.width || stats.left >= actions.right || stats.top >= actions.bottom - 1;
        });
        const fill = el => getComputedStyle(document.querySelector(el)).backgroundColor;
        return { right, apart, stacked: list.width > 480 || (status.top >= search.bottom && Math.abs(search.width - list.width) <= 1 &&
            (status.top !== sort.top ? sort.top >= status.bottom : Math.abs(status.width - sort.width) <= 1 && sort.left - status.right === 2)),
          fills: fill('#draft-status-trigger') === fill('#draft-sort-trigger') && fill('.vk-draft-search .vk-ui-search__shell') !== fill('#draft-sort-trigger') };
      })()`);
      check(layout.right && layout.apart && layout.stacked && layout.fills, `#1371 AC-02/AC-05 ${width}/${theme}/text${scale}: metrics end at the right edge, search and the pair keep their places ${JSON.stringify(layout)}`);
      check(overflow.length === 0, `author rows reflow ${width}/${theme}/text${scale} ${JSON.stringify(overflow)}`);
      // #1421: works[3] pairs “Sửa” with the shield, works[5] has the shield alone.
      const shields = await page.eval(`(() => {
        const read = (id, review) => {
          const row = document.querySelector('#draft-row-' + id), work = row.querySelector('.vk-author-work');
          const button = row.querySelector('.vk-desk-review-action button'), icon = button.querySelector('svg');
          const edit = row.querySelector('[data-testid=author-work-edit]');
          const was = work.dataset.review;
          work.dataset.review = review;
          const style = getComputedStyle(button), b = button.getBoundingClientRect(), i = icon.getBoundingClientRect();
          const out = {
            bare: style.backgroundColor === 'rgba(0, 0, 0, 0)' && style.borderTopColor === 'rgba(0, 0, 0, 0)' &&
              getComputedStyle(button, '::after').opacity === '0',
            target: [b.width, b.height], icon: [i.width, i.height],
            off: [i.x + i.width / 2 - b.x - b.width / 2, i.y + i.height / 2 - b.y - b.height / 2],
          };
          if (edit) {
            const e = edit.getBoundingClientRect();
            out.ink = style.color === getComputedStyle(edit).color;
            out.gap = Math.abs(e.top - b.top) < 1 ? b.left - e.right : null;
          } else {
            out.edge = i.left - row.querySelector('.vk-draft-row__title').getBoundingClientRect().left;
          }
          work.dataset.review = was;
          return out;
        };
        return ['quiet', 'waiting', 'rejected'].flatMap(review =>
          [read('${works[3].work_id}', review), read('${works[5].work_id}', review)]);
      })()`);
      check(shields.every(s => s.bare && s.target.every(v => Math.abs(v - 48) < 0.5) && s.icon.every(v => Math.abs(v - 20) < 0.5) &&
          s.off.every(v => Math.abs(v) <= 1) &&
          ('edge' in s ? Math.abs(s.edge) <= 1 : s.ink && (s.gap === null || Math.abs(s.gap) < 0.5))),
        `#1421 AC-01/AC-02 ${width}/${theme}/text${scale}: bare centred shield beside Sửa or on the title edge ${JSON.stringify(shields)}`);
      if (width <= 390) {
        check(await page.eval(`(() => {
          const title=document.querySelector('#draft-row-${works[0].work_id} .vk-draft-row__title');
          const style=getComputedStyle(title);
          return title.textContent===${JSON.stringify(title)} && style.overflow==='visible' && style.webkitLineClamp==='none';
        })()`), `#1011 full NFD title at rest ${width}/${theme}/text${scale}`);
      }
      await page.capture(`author-works-${width}-${theme}-${scale}`,{boundary:'fabricated-author-summary-real-hydration',scenario:'#514-work-views-r3-reflow'});
    }
    await page.viewport(390);await page.eval(`document.documentElement.dataset.theme='dark';document.documentElement.style.fontSize='200%';document.querySelector('#draft-row-${works[5].work_id}').scrollIntoView({block:'center'})`);
    await page.capture('author-works-no-draft-390-dark-200',{boundary:'fabricated-author-summary-real-hydration',scenario:'#514-private-historical-without-draft'});
    await page.eval(`document.querySelector('[data-testid=author-work-metrics]').scrollIntoView({block:'center'})`);
    await page.capture('author-works-metrics-390-dark-200',{boundary:'fabricated-author-summary-real-hydration',scenario:'#514-readable-public-metrics'});
    await page.eval(`(() => { const last = [...document.querySelectorAll('#draft-results a.vk-author-work__note, #draft-results .vk-desk-review-action button')].at(-1); last.focus(); last.scrollIntoView({block:'center'}); })()`);
    check(await page.eval(`(()=>{const r=document.activeElement.getBoundingClientRect(),bar=document.querySelector('.vk-ui-bottom-nav');return r.height>=44&&r.top>=0&&r.bottom<=(bar?.getClientRects().length?bar.getBoundingClientRect().top:innerHeight)&&r.right<=innerWidth;})()`),'last row review target is reachable above bottom navigation at 390/text200');
    await page.viewport(390);await page.eval(`document.documentElement.style.fontSize='100%';document.querySelector('#draft-search').focus();document.querySelector('#draft-search').setSelectionRange(0,0);window.__authorInput=document.querySelector('#draft-search');window.__authorEditor=document.querySelector('.vk-draft-row__link')`);
    gate.list={raw:true,body:{works:[{...works[0],publication:{...state,current_public:{revision_id:'r2',title:'Bản mới công khai',tham:8,comments:2},has_draft_changes:false,intent_revision_id:'r2',intent_moderation:'approved'},views:countedViews(1235,'2026-12-01T01:00:00Z')}],next_cursor:null}};
    await wakeDesk(page);await settled();
    check(await page.eval(`[...document.querySelectorAll('[data-testid=author-work-metrics] .vk-author-work__count')].map(c=>c.title).join('|')==='8 Thấm|2 nhận xét|1.235 lượt xem, tính từ 01/12/2026' && !document.querySelector('#draft-results').textContent.includes('Có bản sửa') && document.querySelector('#draft-search')===window.__authorInput && document.activeElement===window.__authorInput && document.querySelector('.vk-draft-row__link')===window.__authorEditor`), 'refresh replaces pointer+counts+views together without remounting input or stealing focus');
    gate.holdGets=true;await wakeDesk(page);const held=await gate.next('gets');await gate.fulfill(held,503,{error:{code:'dependency_unavailable'}});await settled();
    check(await page.eval(`!!document.querySelector('[data-testid=author-work-stale]') && !!document.querySelector('.vk-draft-row__link')`),'read outage retains same-account snapshot with an explicit stale label');
    await wakeDesk(page);
    const malformed = await gate.next('gets');
    await gate.fulfill(malformed, 200, {works:[{...works[0], views:{state:'counted', count:'0'}}], next_cursor:null});
    await settled();
    check(await page.eval(`document.querySelector('#draft-row-${works[0].work_id} [data-views-state=unavailable] span[aria-hidden=true]')?.textContent === '—'
      && document.querySelector('#draft-row-${works[0].work_id} .vk-draft-row__link')
      && !document.querySelector('[data-testid=author-work-stale]')`),
      '#894 malformed view facts clear the prior count and keep the same work usable');
    await wakeDesk(page);const denied=await gate.next('gets');await gate.fulfill(denied,403,{error:{code:'forbidden'}});
    await page.waitFor(`document.querySelector('[data-testid=desk-access]')`,'#308 scoped access refusal');
    check(await page.eval(`!document.querySelector('#draft-search, #retry-drafts, [data-testid=draft-row]')`),'authority refusal clears summaries, metrics and private controls immediately');
    check(gate.postCount===0,'all summary refreshes remain read-only');
  } finally {
    await gate.disable();await page.eval(`document.documentElement.style.fontSize=''`);
  }
}
