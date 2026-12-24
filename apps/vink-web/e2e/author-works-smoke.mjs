import { checkHover } from '../../../packages/ui-system/leptos/e2e/pointer-feedback.mjs';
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
  const card=(i,publication=state,views=countedViews(1234,'2026-12-01T01:00:00Z'))=>({work_id:`88888888-8888-4888-8888-${String(i).padStart(12,'0')}`,title:i===0?title:`[214] Tác phẩm ${i}`,draft_version:3,updated_at:'2026-11-15T12:00:00Z',publication,views});
  const privatePub={...state,audience:'private',current_public:null,intent_revision_id:null,intent_moderation:null,latest_revision_id:null,latest_moderation:null,has_review_context:false,generation:1};
  const withdrawnPub={...state,audience:'public',current_public:null,review_withdrawn:true,intent_revision_id:null,intent_moderation:null,latest_moderation:'rejected'};
  const works=[
    card(0,state,countedViews(1234,'2026-12-01T01:00:00Z')),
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
        histWithdrawn.querySelector('[data-testid=author-work-views]')?.textContent.includes('Tính từ 21/11/2026') &&
        compact('${works[3].work_id}', 'not_started', '0', '0 lượt xem, chưa bắt đầu thống kê') &&
        compact('${works[4].work_id}', 'unavailable', '—', 'Lượt xem: chưa tải được');
    })()`), '#514 all 4 view states (counted + since, zero, not_started, never_public, unavailable) and OQ-1=A historical views render distinctly');
    check(await page.eval(`(() => {
      const row=document.querySelector('#draft-row-${works[1].work_id}');
      const title=row.querySelector('.vk-draft-row__title'), time=row.querySelector('time');
      return title.textContent==='Bản nháp mới' && getComputedStyle(title).fontStyle==='italic' &&
        time.dateTime==='2026-11-15T12:00:00Z' && time.title.includes(new Intl.DateTimeFormat('vi-VN',{day:'2-digit',month:'2-digit',year:'numeric'}).format(new Date(time.dateTime))) && !/GMT|UTC/.test(time.textContent);
    })()`), '#410 untitled works use an italic placeholder and retain the authoritative timestamp');
    check(await page.eval(`document.querySelector('#draft-row-${works[5].work_id} .vk-author-work__status').querySelector('[title="Chỉ mình tôi"]') && document.querySelector('#draft-row-${works[5].work_id}').textContent.includes('Không có bản nháp để sửa') && !document.querySelector('#draft-row-${works[5].work_id} a')`), 'a private work without a draft has truthful status and no fabricated editor target');
    check(await page.eval(`document.querySelector('#draft-row-${works[0].work_id}').textContent.includes('Đã đăng · Có bản sửa') && document.querySelector('#draft-row-${works[2].work_id}').textContent.includes('không được duyệt') && document.querySelector('#draft-row-${works[6].work_id}').textContent.includes('Đã ẩn')`), 'public pointer coexists with pending/rejected newer revisions and withdrawn status');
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
      const buttons = row.querySelectorAll('button');
      const review = buttons[0];
      const viewOk = expected[workId] === null ? !main : main?.getAttribute('href') === expected[workId];
      const editOk = workId === '${works[5].work_id}' ? !edit : edit?.getAttribute('href') === '/desk/' + workId && edit.textContent.trim() === 'Sửa';
      const flat = links.every(a => !a.querySelector('a, button')) && !row.querySelector('.vk-author-work__reader') && !links.some(a => a.textContent.trim() === 'Đọc');
      if (!viewOk || !editOk || !flat) return false;
      if (workId === '${works[1].work_id}') return buttons.length === 0;
      return buttons.length === 1 && review.id === 'desk-review-trigger-' + workId &&
        review.classList.contains('vk-ui-button--text') &&
        Boolean(review.querySelector('svg[data-icon=verified-user-outline][aria-hidden=true]')) &&
        review.getAttribute('aria-haspopup') === 'dialog' && review.textContent.trim() === 'Xem kiểm duyệt';
    })`), '#1153 card controls are the read link, a sibling Sửa and conditional review, without disclosure, delete or Read');
    await page.eval(`document.querySelector('#draft-row-${works[0].work_id} button').focus()`);
    // VDR-DESK-TABS@r1: a pending edit of a published work adds the foot strip's way on.
    check(await page.eval(`(() => {
      const row = document.querySelector('#draft-row-${works[0].work_id}');
      const card = row.querySelector('.vk-author-work'), note = row.querySelector('[data-testid=author-work-note]');
      const shield = row.querySelector('button');
      return card.dataset.review === 'waiting' && note?.dataset.tone === 'waiting' &&
        note.textContent.startsWith('Bản sửa đang chờ duyệt — người đọc vẫn thấy bản đang đăng.') &&
        note.querySelector('a')?.getAttribute('href') === '/desk?review=${works[0].work_id}' &&
        !row.querySelector('.vk-author-work__status').textContent.includes('Bản mới chờ duyệt') &&
        !shield.hasAttribute('title') && document.getElementById(shield.id + '-tooltip')?.textContent === 'Xem kiểm duyệt: có bản đang chờ' &&
        shield.getAttribute('aria-label').endsWith(': có bản đang chờ') && shield.getBoundingClientRect().width >= 48;
    })()`), 'VDR-DESK-TABS Q1: the pending edit reads in the strip and on the shield, not as a badge');
    await checkHover(page, check, ['#draft-row-' + works[0].work_id + ' .vk-author-work__note-link']);
    await page.key('Tab');
    check(await page.eval(`document.activeElement?.matches('#draft-row-${works[0].work_id} .vk-author-work__note-link')`),
      'VDR-DESK-TABS Tab moves from the shield to the strip link');
    await page.key('Tab');
    check(await page.eval(`document.activeElement?.matches('#draft-row-${works[1].work_id} .vk-draft-row__link')`),
      '#810 Tab then moves to the next read link');
    await page.key('Tab');
    check(await page.eval(`document.activeElement?.matches('#draft-row-${works[1].work_id} [data-testid=author-work-edit]')`),
      '#1153 Sửa follows its read link');
    await page.key('Tab');
    check(await page.eval(`document.activeElement?.matches('#draft-row-${works[2].work_id} .vk-draft-row__link')`),
      '#810 row without review has no further tab stop');
    check(await page.eval(`(() => {
      const row=document.querySelector('#draft-row-${works[0].work_id}');
      const title=row.querySelector('.vk-draft-row__title'), metadata=row.querySelector('.vk-author-work__status');
      const editor=row.querySelector('.vk-draft-row__link');
      return editor.contains(title) && editor.contains(metadata) && !row.querySelector('.vk-author-work__reader') &&
        editor.getAttribute('href')==='/w/${works[0].work_id}';
    })()`), '#1153 the read link covers status, title and metrics with no sibling Read link');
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
      return parseFloat(shape.borderRadius) === 20 && shape.backgroundColor !== 'rgba(0, 0, 0, 0)' &&
        shape.backgroundColor !== getComputedStyle(list.closest('.vk-main')).backgroundColor &&
        shape.borderTopWidth === '0px' && shape.boxShadow === 'none' &&
        getComputedStyle(list).rowGap === '8px' && space >= 16 && space <= 24 &&
        getComputedStyle(tham).fontVariantNumeric==='tabular-nums' &&
        getComputedStyle(views).fontVariantNumeric==='tabular-nums' &&
        tham.title==='0 Thấm' && comments.title==='123.456.789 nhận xét' &&
        views.title==='1.234 lượt xem, tính từ 01/12/2026' &&
        zeroViews.title==='0 lượt xem' && !zeroViews.textContent.includes('Tính từ') &&
        rT.left < rC.left && rC.left < rV.left &&
        tham.querySelector('[data-icon=pen-flight]').getBoundingClientRect().width===22 &&
        comments.querySelector('[data-icon=chat-bubble-outline]').getBoundingClientRect().width===20 &&
        views.querySelector('[data-icon=visibility-outline]').getBoundingClientRect().width===20 &&
        // VDR-DESK-TABS@r1: the waiting revision of a published work is the note strip, not a third
        // label; the “Đã đăng” tab already names a live work, so its status is words for AT only.
        labels.length===1 && labels[0].dataset.tone==='quiet' &&
        first.querySelector('.vk-author-work__eyebrow > .vk-ui-visually-hidden[data-tone=ok]')?.textContent==='Đã đăng';
    })()`), '#614 Desk rows: quiet surface, 20px radius, 8px gap (#1011), 16–24px after controls, tabular Vietnamese grouping, D-01 horizontal order, 22/20/20 icons, no visible “Đã đăng” chip');

    // #1011: measure the same seven representative rows at the same viewport and font.
    // The temporary baseline restores only the pre-R8 spacing in the live DOM; it
    // does not replace a separate run against the original source for visual evidence.
    await page.viewport(1440,900);
    await page.eval(`document.documentElement.dataset.theme='light';document.documentElement.style.fontSize='100%';document.activeElement?.blur();scrollTo(0,0)`);
    await page.eval(`document.fonts.ready.then(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r))))`);
    const density = await page.eval(`(() => {
      const rows = [...document.querySelectorAll('#draft-results > [data-testid=draft-row]')];
      const measure = () => {
        const rects = rows.map(row => row.getBoundingClientRect());
        return {count:rects.filter(r=>r.top>=0 && r.bottom<=innerHeight+1).length,
          heights:rects.map(r=>Math.round(r.height)), firstTop:Math.round(rects[0].top)};
      };
      const after = measure(), restore = [];
      const set = (selector, styles) => {
        for (const el of document.querySelectorAll(selector)) {
          restore.push([el,el.getAttribute('style')]);
          for (const [name,value] of Object.entries(styles)) el.style.setProperty(name,value);
        }
      };
      let before;
      try {
        set('#draft-results',{'row-gap':'var(--vk-space-3)'});
        set('.vk-author-work > .vk-draft-row__link, .vk-author-work > .vk-draft-row__text',{'padding-block':'var(--vk-space-4)'});
        set('.vk-author-work .vk-draft-row__text',{'gap':'var(--vk-space-2)'});
        set('.vk-author-work__status',{'row-gap':'var(--vk-space-2)'});
        set('.vk-author-work__metrics',{'margin-top':'var(--vk-space-1)'});
        before=measure();
      } finally {
        for (const [el,style] of restore.reverse()) {
          if (style===null) el.removeAttribute('style'); else el.setAttribute('style',style);
        }
      }
      return {before,after,restored:measure()};
    })()`);
    console.log('#1011 same-DOM spacing comparison 1440x900 light 100%:', JSON.stringify(density));
    check(density.after.count >= density.before.count &&
      density.after.heights.length > 0 &&
      density.after.heights.every((height, index) => height < density.before.heights[index]) &&
      JSON.stringify(density.after)===JSON.stringify(density.restored),
      '#1011 denser cards save vertical height and the candidate layout is restored');
    await page.capture('author-works-density-1440-light-100',{boundary:'fabricated-author-summary-real-hydration',scenario:'#1011-desk-card-density'});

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
    check(ax.nodes.some(node => !node.ignored && node.role?.value === 'button' &&
      node.name?.value?.normalize('NFC') === 'Xem kiểm duyệt của ' + title.normalize('NFC') + ': có bản đang chờ'),
      '#810 review retains an accessible name with the work title and its waiting revision');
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
        const wide = [...document.querySelectorAll('.vk-author-work, .vk-author-work .vk-draft-row__text, .vk-author-work__status, .vk-author-work__metrics')]
          .filter(e => e.scrollWidth > e.clientWidth + 1 || e.getBoundingClientRect().right > innerWidth + 1)
          .map(e => ({ block: e.classList[0], scroll: e.scrollWidth, width: e.clientWidth }));
        if (document.documentElement.scrollWidth > innerWidth) wide.push({ block: 'document' });
        return wide;
      })()`);
      check(overflow.length === 0, `author rows reflow ${width}/${theme}/text${scale} ${JSON.stringify(overflow)}`);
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
    await page.eval(`[...document.querySelectorAll('#draft-results .vk-desk-review-action button')].at(-1).focus();[...document.querySelectorAll('#draft-results .vk-desk-review-action button')].at(-1).scrollIntoView({block:'center'})`);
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
