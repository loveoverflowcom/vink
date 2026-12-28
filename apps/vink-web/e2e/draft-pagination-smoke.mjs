import { pagedWake } from './paged-wake.mjs';
import { wakeDesk } from './desk-lifecycle.mjs';
// #201. Draft pagination uses real HTTP/PostgreSQL. DraftGate supplies published-tab
// summaries and delayed/error responses. No private text is persisted by the UI.
// VDR-DESK-TABS@r2: the never-public corpus pages under “Bản nháp”, newest first by default.
// Search and the status filter belong to “Đã đăng”: their browser query
// scopes run there on a transport fixture of the same summaries.
export async function draftPagination(page, { args, check, DraftGate, sleep }) {
  console.log('private draft pagination: real corpus, bounded pages, search and delayed intents:');
  const corpus = [];
  for (let i = 0; i < 250; i++) {
    const created = await fetch(args.base + '/api/v1/drafts', { method: 'POST', headers: { Origin: args.base, 'Content-Type': 'application/json' }, body: JSON.stringify({work_id: crypto.randomUUID(), document: {format: 'markdown', source: 'Mưa'}}) });
    if (created.status !== 201) throw new Error('paging corpus create: ' + created.status);
    const draft = await created.json();
    const title = i === 0 ? '[Paging201] ĐƯỜNG   VỀ xa' : `[Paging201] Trang ${String(i).padStart(3, '0')}`;
    const saved = await fetch(args.base + '/api/v1/drafts/' + draft.work_id, {
      method: 'PUT', headers: { Origin: args.base, 'Content-Type': 'application/json' },
      body: JSON.stringify({ expected_version: draft.version, document: { format: 'markdown', source: '# ' + title + '\n\nPRIVATE-201-BODY' } }),
    });
    if (saved.status !== 200) throw new Error('paging corpus save: ' + saved.status);
    corpus.push({ work_id: draft.work_id, title });
  }
  const legacy = await (await fetch(args.base + '/api/v1/drafts')).json();
  check(legacy.drafts.length === 100 && !legacy.drafts.some(d => d.work_id === corpus[0].work_id), 'real oldest draft lies outside the legacy 100');
  const realQuery = await fetch(args.base + '/api/v1/drafts?q=duong%20ve%20xa&sort=title&limit=24');
  const found = await realQuery.json();
  check(found.drafts.length === 1 && found.drafts[0].work_id === corpus[0].work_id && realQuery.headers.get('cache-control') === 'no-store' && !JSON.stringify(found).includes('PRIVATE-201-BODY'), 'real provider searches the full corpus and returns only private/no-store summaries');

  const rows = () => page.eval(`[...document.querySelectorAll('.vk-draft-row__link')].map(a => a.getAttribute('href').split('/').at(-2))`);
  const settled = () => page.waitFor(`document.querySelector('[data-testid=draft-content]')?.getAttribute('aria-busy') === 'false'`, 'paging read settles');
  const type = async q => {
    await page.eval(`document.querySelector('#draft-search').focus(); document.querySelector('#draft-search').select()`);
    await page.send('Input.insertText', { text: q });
  };
  const search = async q => { await type(q); await page.key('Enter'); await settled(); };
  // The status filter is a single-choice menu; picking returns focus to its trigger.
  const pickStatus = async value => {
    await page.click('#draft-status-trigger');
    await page.waitFor(`document.querySelector('#draft-status [data-key="${value}"]')?.checkVisibility()`, 'status menu opens');
    await page.click(`#draft-status [data-key="${value}"]`);
  };
  const totals = async () => (await (await fetch(args.base + '/api/v1/author/works?tab=drafts&limit=1')).json()).tab_counts;
  const { drafts: total } = await totals();
  check(total >= 250, 'the “Bản nháp” count includes the whole real corpus');
  await page.goto(args.base + '/desk?tab=drafts');
  await page.waitFor(`document.querySelectorAll('[data-testid=draft-row]').length === 24`, 'first real page is bounded');
  await settled();
  check(await page.eval(`document.querySelector('#desk-tab-drafts')?.getAttribute('aria-selected')==='true' &&
    !document.querySelector('#draft-tools, #draft-sort-trigger, #draft-search, #draft-status-trigger')`),
    '“Bản nháp” has no toolbar, search, status or sort control');
  for (const width of [390,1440]) for (const scale of [100,200]) {
    await page.viewport(width);
    await page.eval(`document.documentElement.style.fontSize='${scale}%'; document.querySelector('#load-more-drafts').scrollIntoView({block:'center'})`);
    check(await page.eval(`(() => { const b=document.querySelector('#load-more-drafts').getBoundingClientRect(); return document.documentElement.scrollWidth<=innerWidth && b.left>=0 && b.right<=innerWidth && b.width>=48 && b.height>=48; })()`), `load-more target fits ${width}px at text ${scale}%`);
    await page.capture(`desk-more-${width}-${scale}`, { boundary: 'real-corpus-real-api', scenario: '#201-continuation' });
  }
  await page.viewport(1440); await page.eval(`document.documentElement.style.fontSize=''`);
  const traverse = async (sort, expectedTotal) => {
    const seen = new Set();
    for (let i = 1; i <= 10; i++) {
      const ids = await rows();
      check(ids.length === i * 24, `${sort}: append ${i} retains exactly its accepted pages`);
      ids.forEach(id => seen.add(id));
      if (i < 10) { await page.click('#load-more-drafts'); await settled(); }
    }
    check(await page.eval(`document.querySelector('#load-more-drafts').textContent.includes('Xem phần tiếp theo')`), 'ten pages offer an explicit next part');
    await page.click('#load-more-drafts'); await settled();
    let tail = await rows();
    check(tail.length === Math.min(24, expectedTotal - 240) && tail.every(id => !seen.has(id)), 'next part releases the old 240 summaries and retains only its own rows');
    while (await page.eval(`!!document.querySelector('#load-more-drafts')`)) { await page.click('#load-more-drafts'); await settled(); tail = await rows(); }
    tail.forEach(id => seen.add(id));
    check(seen.size === expectedTotal && corpus.every(d => seen.has(d.work_id)), `${sort}: static traversal has no missing/duplicate IDs`);
    check(await page.eval(`!!document.querySelector('#draft-end') && !document.querySelector('#load-more-drafts')`), 'exhaustion is distinct from unavailable');
  };
  await traverse('recent', total);
  check(await page.eval(`!document.querySelector('#resume') && !document.querySelector('#draft-results').textContent.includes('Phiên bản')`), 'Draft traversal retains the compact list contract');

  await page.click('#first-draft-page'); await settled();
  const gate = new DraftGate(page); gate.holdWhen = url => new URL(url).searchParams.get('limit') === '24';
  // A transport/geometry fixture of the same summaries, now shown under “Đã đăng”.
  const fixture = { body: { drafts: corpus.map(d => ({ work_id: d.work_id, title: d.title, version: 2,
    updated_at: '2026-11-01T08:30:00Z', status: 'private' })) } };
  await gate.enable();
  try {
    // Real tabs: the corpus fills more than one page of “Bản nháp”.
    await page.click('#desk-tab-published'); await settled();
    // LIST-WAIT: a tab without rows of its own waits with flat work rows, after the shared 300 ms delay.
    await page.eval(`(() => {
      window.__listWait = {};
      window.__listWaitObserver = new MutationObserver(() => {
        const rows = document.querySelector('[data-testid=draft-scope-loading] .vk-pending-list__rows');
        if (!rows) return;
        __listWait.mounted ??= performance.now();
        if (rows.dataset.shown === 'true') __listWait.shown ??= performance.now();
      });
      __listWaitObserver.observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ['data-shown'] });
    })()`);
    gate.holdGets = true;
    await page.click('#desk-tab-drafts');
    const tabRead = await gate.next('gets');
    await page.waitFor('window.__listWait.shown', 'the new tab shows its waiting rows');
    const waiting = await page.eval(`(() => {
      __listWaitObserver.disconnect();
      const card = document.querySelector('[data-testid=draft-scope-loading] .vk-ui-skeleton--work-row').getBoundingClientRect();
      return { delay: __listWait.shown - __listWait.mounted, box: [card.x, card.y, card.width],
        cards: document.querySelectorAll('[data-testid=draft-scope-loading] .vk-ui-skeleton--work-row').length,
        bar: !!document.querySelector('[data-testid=draft-content] .vk-ui-edge'), rows: document.querySelectorAll('[data-testid=draft-row]').length };
    })()`);
    check(waiting.delay >= 250 && waiting.cards === 3 && !waiting.bar && waiting.rows === 0,
      'a new tab waits with three flat row placeholders and no thin bar ' + JSON.stringify(waiting));
    gate.holdGets = false;
    await gate.answerGet(tabRead);
    await settled();
    const landed = await page.eval(`(() => { const {x, y, width} = document.querySelector('[data-testid=draft-row]').getBoundingClientRect(); return [x, y, width]; })()`);
    check(waiting.box.every((value, i) => Math.abs(value - landed[i]) <= 1), 'the first work lands on its placeholder ' + JSON.stringify({ waiting: waiting.box, landed }));
    gate.list = fixture;
    await page.click('#desk-tab-published'); await settled();
    await page.waitFor(`location.search === '' && document.querySelectorAll('[data-testid=draft-row]').length === 24 &&
      document.querySelector('#draft-search')`, '“Đã đăng” brings back search and the status filter');
    await page.click('#draft-sort-trigger');
    await page.waitFor(`document.querySelector('#draft-sort [data-key="title"]')?.checkVisibility()`, 'sort menu opens');
    await page.click('#draft-sort [data-key="title"]');
    await settled();
    gate.list = { raw: true, body: { works: [], next_cursor: null, tab_counts: { published: corpus.length, drafts: 0 } } };
    await page.click('#desk-tab-drafts'); await settled();
    check(await page.eval(`document.querySelector('[data-testid=desk-tab-empty] #desk-tab-elsewhere')?.checkVisibility() &&
      !document.querySelector('#draft-tools, #draft-sort-trigger')`), 'empty drafts link back to published without tools');
    gate.list = fixture;
    await page.click('#desk-tab-elsewhere'); await settled();
    gate.list = null;
    await page.click('#desk-tab-drafts'); await settled();
    const draftParams = new URL(gate.requests.at(-1)).searchParams;
    const recent = await (await fetch(args.base + '/api/v1/author/works?tab=drafts&sort=recent&limit=24')).json();
    check(draftParams.get('tab') === 'drafts' && draftParams.get('sort') === 'recent' && !draftParams.get('q') &&
      !draftParams.has('status') && JSON.stringify(await rows()) === JSON.stringify(recent.works.map(work => work.work_id)),
      'drafts always use the real recent order after sorting published works by title');
    gate.list = fixture;
    await page.click('#desk-tab-published'); await settled();
    check(await page.eval(`document.querySelector('#draft-sort-trigger')?.dataset.value==='title'`),
      'returning to published restores its own sort');
    await traverse('title', corpus.length);
    await page.click('#first-draft-page'); await settled();
    // A status-only miss must leave the filter usable, even before a title search.
    await pickStatus('hidden');
    await page.waitFor(`document.querySelector('[data-testid=draft-no-results]')`, 'no hidden works in the fixture');
    check(await page.eval(`document.activeElement.id==='draft-status-trigger' &&
      !document.querySelector('[data-testid=draft-empty]') && document.querySelector('#draft-status-trigger').checkVisibility()`),
      '#1080 a status miss is not an empty library and keeps keyboard focus');
    await page.click('#clear-draft-search');
    await page.waitFor(`document.querySelector('#draft-status-trigger').dataset.value==='all' &&
      document.querySelectorAll('[data-testid=draft-row]').length===24`, 'show all clears the status');
    await search('  Đường  về xa  '.normalize('NFD'));
    check(JSON.stringify(await rows()) === JSON.stringify([corpus[0].work_id]), 'browser finds the old work without loading intermediate pages');
    check(await page.eval(`!document.querySelector('#resume') && !!document.querySelector('#create-draft')`), 'filtered result keeps create available with no resume');
    await search('[Paging201]');
    // Switch status while the filtered append is pending, then deliver it last.
    await type('Chữ chưa gửi');
    gate.holdGets = true;
    await pickStatus('private');
    const head = await gate.next('gets');
    const params = id => new URL(gate.getURLs.get(id)).searchParams;
    check(params(head).get('status') === 'private' && params(head).get('sort') === 'title' &&
      params(head).get('q') === '[Paging201]' && !params(head).has('cursor'),
      '#1080 filter combines with submitted title and sort on the first page');
    await gate.answerGet(head); await settled();
    await page.click('#load-more-drafts');
    const oldPage = await gate.next('gets');
    check(params(oldPage).get('status') === 'private' && params(oldPage).has('cursor'),
      '#1080 append retains status');
    await pickStatus('hidden');
    const miss = await gate.next('gets');
    check(!params(miss).has('cursor') && params(miss).get('status') === 'hidden',
      '#1080 changing status discards cursor');
    gate.holdGets = false;
    await gate.answerGet(miss); await settled();
    await gate.answerGet(oldPage).catch(() => {});
    await sleep(150);
    check((await rows()).length === 0 && await page.eval(`!!document.querySelector('[data-testid=draft-no-results]') &&
      document.querySelector('#draft-search').value==='Chữ chưa gửi' && !document.querySelector('#draft-page-error')`),
      '#1080 late private page cannot replace a hidden miss or unsubmitted text');
    await pickStatus('all'); await settled();
    check((await rows()).length === 24, '#1080 clearing only status restores the applied title results');

    // The refresh below submits the input. Restore the applied title after the buffer check.
    await type('[Paging201]');

    // Failed append leaves the exact cursor and cards available for explicit retry.
    const initial = await rows(); gate.holdGets = true;
    await page.click('#load-more-drafts');
    const failed = await gate.next('gets'), cursor = new URL(gate.getURLs.get(failed)).searchParams.get('cursor');
    await gate.fulfill(failed, 503, { error: { code: 'dependency_unavailable' } });
    await settled();
    check(JSON.stringify(await rows()) === JSON.stringify(initial) && await page.eval(`!!document.querySelector('#draft-page-error') && !document.querySelector('#draft-end')`), 'append outage retains data and is not end-of-list');
    await page.click('#load-more-drafts');
    const retry = await gate.next('gets');
    check(new URL(gate.getURLs.get(retry)).searchParams.get('cursor') === cursor, 'retry submits the unadvanced cursor');
    gate.holdGets = false; await gate.answerGet(retry); await settled();
    check((await rows()).length === 48, 'retry appends the next page once');

    await pagedWake(page, check, 'desk-fresh', '[data-testid=draft-row]:nth-child(27) .vk-draft-row__link', "document.querySelectorAll('[data-testid=draft-row]').length", 48);
    // A persisted hint on a still-mounted scope must bypass freshness.
    // The full pagehide/session fence is exercised separately below.
    gate.holdGets = true;
    await page.eval(`window.dispatchEvent(new PageTransitionEvent('pageshow', {persisted:true}))`);
    const restore = await gate.next('gets');
    check(!new URL(gate.getURLs.get(restore)).searchParams.has('cursor'), 'simulated Desk restore checks the head before the ordinary deadline');
    await page.eval("document.querySelector('#load-more-drafts')?.click()");
    await sleep(100);
    check(!gate.gets.length, 'Desk never appends to a pending refresh');
    gate.holdGets = false;
    await gate.answerGet(restore); await settled();
    check((await rows()).length === 24 && await page.eval("!!document.querySelector('[data-testid=draft-chain-restarted]') && !document.querySelector('#desk').hidden"), 'persisted check replaces the entire previous chain and announces restart');
    await page.click('#load-more-drafts'); await settled();

    // A refresh supersedes an in-flight append in the same query scope.
    gate.holdGets = true; await page.click('#load-more-drafts');
    const lateAppend = await gate.next('gets');
    await wakeDesk(page);
    check(gate.gets.length === 0, 'visibility wake coalesces with an in-flight append');
    await page.click('.vk-draft-search button[type=submit]');
    const freshHead = await gate.next('gets');
    check(!new URL(gate.getURLs.get(freshHead)).searchParams.has('cursor'), 'refresh starts at the head while append is delayed');
    gate.holdGets = false; await gate.answerGet(freshHead); await settled();
    const newHead = await rows();
    await gate.fulfill(lateAppend, 200, { drafts: [{ work_id: '99999999-9999-4999-8999-999999999998', title: 'OBSOLETE TAIL', version: 1, updated_at: '2026-01-01T00:00:00Z' }], next_cursor: 'obsolete-tail' }).catch(() => {});
    await sleep(150);
    check(newHead.length === 24 && JSON.stringify(await rows()) === JSON.stringify(newHead), 'late append cannot splice an obsolete tail onto refreshed head');
    await page.click('#load-more-drafts'); await settled();

    // A successful head read discards old tails, even while input has an unsubmitted edit.
    await type('Chữ chưa gửi ỹ ỷ');
    await page.eval(`window.__deskInput=document.querySelector('#draft-search'); window.__deskInput.setSelectionRange(3,7); window.__deskInput.dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true}));`);
    const requestsBefore = gate.requests.length;
    await wakeDesk(page);
    await page.eval(`window.dispatchEvent(new Event('online')); window.dispatchEvent(new Event('focus'))`);
    await page.waitFor(`document.querySelectorAll('[data-testid=draft-row]').length===24`, 'reconnect replaces the whole visible chain'); await settled();
    check(gate.requests.slice(requestsBefore).filter(u => new URL(u).searchParams.get('limit') === '24').length === 1, 'reconnect/focus burst coalesces one head request');
    check(await page.eval(`document.querySelector('#draft-search')===window.__deskInput && window.__deskInput.value==='Chữ chưa gửi ỹ ỷ' && window.__deskInput.selectionStart===3 && window.__deskInput.selectionEnd===7`), 'reconnect preserves input node, unsubmitted text and selection during simulated composition');
    await page.eval(`window.__deskInput.dispatchEvent(new CompositionEvent('compositionend',{bubbles:true}));`);
    check(await page.eval("!!document.querySelector('[data-testid=draft-chain-restarted]')"), 'due refresh announces the discarded continuation');
    check(gate.postCount === 0, 'read lifecycle never replays a create mutation');

    // Query A -> B -> A: the old A response must not overwrite the newer A generation.
    gate.holdGets = true;
    await type('duong ve xa'); await page.key('Enter');
    const oldA = await gate.next('gets');
    gate.holdGets = false; await search('Trang 249');
    check(JSON.stringify(await rows()) === JSON.stringify([corpus[249].work_id]), 'B settles while A is delayed');
    await search('duong ve xa');
    check(JSON.stringify(await rows()) === JSON.stringify([corpus[0].work_id]), 'new A settles independently');
    await gate.fulfill(oldA, 200, { drafts: [{ work_id: '99999999-9999-4999-8999-999999999999', title: 'OBSOLETE A', version: 1, updated_at: '2026-01-01T00:00:00Z' }] }).catch(() => {});
    await sleep(150);
    check(JSON.stringify(await rows()) === JSON.stringify([corpus[0].work_id]), 'late A cannot overwrite the newer A scope generation');

    await search('[Paging201]');
    // Cursor validation failure is a restart action, without advancing or discarding the data.
    gate.holdGets = true;
    await page.eval(`document.querySelector('#load-more-drafts').focus()`);
    await page.key('Enter');
    const invalid = await gate.next('gets');
    await gate.fulfill(invalid, 422, { error: { code: 'validation', field: 'cursor' } }); await settled();
    check(await page.eval(`!!document.querySelector('#restart-drafts') && document.querySelectorAll('[data-testid=draft-row]').length===24`), 'invalid cursor retains cards and offers restart');
    await page.waitFor(`document.activeElement?.id==='restart-drafts'`, 'removed load-more transfers keyboard focus to restart');
    for (const width of [1440,390]) for (const scale of [100,200]) {
      await page.viewport(width);
      await page.eval(`document.documentElement.style.fontSize='${scale}%'; document.querySelector('#restart-drafts').blur(); document.querySelector('#restart-drafts').focus()`);
      check(await page.eval(`document.documentElement.scrollWidth<=innerWidth`), `paging recovery fits ${width}px at text ${scale}%`);
      check(await page.eval(`(() => {
        const button=document.querySelector('#restart-drafts'), r=button.getBoundingClientRect();
        const bar=document.querySelector('.vk-ui-bottom-nav'), bottom=bar.getClientRects().length ? bar.getBoundingClientRect().top : innerHeight;
        return r.top>=0 && r.bottom<=bottom && r.height>=44 && r.left>=0 && r.right<=innerWidth && button.scrollWidth<=button.clientWidth && button.scrollHeight<=button.clientHeight;
      })()`), `focused restart is fully reachable above navigation at ${width}px/text ${scale}%`);
      await page.capture(`desk-paging-${width}-${scale}`, { boundary: 'real-corpus-delayed-transport', scenario: '#201-cursor-restart' });
    }
    gate.holdGets = false;
    await page.key('Enter'); await settled();
    check(await page.eval(`!document.querySelector('#draft-page-error') && document.activeElement.id==='draft-search'`), 'keyboard restart at 390px/text 200% recovers and focuses search');
    // The next part can become empty after concurrent changes; loaded length is not corpus size.
    gate.list={body:{drafts:Array.from({length:241},(_,i)=>({work_id:`99999999-9999-4999-8999-${String(i).padStart(12,'0')}`,title:'[EmptyPart213] '+String(i).padStart(3,'0'),version:1,updated_at:'2026-11-01T08:30:00Z'}))}};
    await search('');
    for (let i=1;i<10;i++) {await page.click('#load-more-drafts'); await settled();}
    check((await rows()).length===240, 'empty-part fixture reaches the actual part boundary');
    gate.holdGets=true; await page.click('#load-more-drafts');
    const emptyPart=await gate.next('gets');
    await gate.fulfill(emptyPart,200,{drafts:[]}); await settled();
    check(await page.eval(`!document.querySelector('[data-testid=draft-empty], [data-testid=draft-no-results]') && !!document.querySelector('#draft-end') && !!document.querySelector('#create-draft')`), 'empty next part is terminal, never first-use or a filtered miss');
    gate.list = null;
    const { published } = await totals();
    await page.eval(`window.dispatchEvent(new PageTransitionEvent('pagehide', {persisted:true}))`);
    await page.waitFor("!document.querySelector('[data-testid=draft-row], #draft-search')", 'full simulated pagehide fences the previous private projection');
    await page.eval(`window.dispatchEvent(new PageTransitionEvent('pageshow', {persisted:true}))`);
    const current = await gate.next('gets');
    const requested = new URL(gate.getURLs.get(current)).searchParams;
    check(!requested.has('cursor') && requested.get('sort') === 'recent', 'new Desk session starts from a clean head');
    gate.holdGets = false;
    await gate.answerGet(current); await settled();
    check((await rows()).length===Math.min(24, published) && gate.postCount===0, 'newly authorized Desk uses fresh server results without a write');
  } finally {
    await gate.disable();
    await page.viewport(1440);
    await page.eval(`document.documentElement.style.fontSize=''`);
  }
}

// #1153 AC-06: reading a work and coming back keeps the author's place in the list. The rows and
// their drafts are real; only the “Đã đăng” summaries come from the transport fixture.
export async function deskReturn(page, { args, check, DraftGate }) {
  console.log('#1153 AC-06 return to Bàn viết: filter, sort, name and scroll position:');
  const { drafts } = await (await fetch(args.base + '/api/v1/drafts')).json();
  const corpus = drafts.slice(0, 40);
  if (corpus.length < 40) throw new Error('desk return needs 40 real drafts, got ' + corpus.length);
  const settled = () => page.waitFor(`location.pathname === '/desk' && document.querySelectorAll('[data-testid=draft-row]').length >= 24 &&
    document.querySelector('[data-testid=draft-content]')?.getAttribute('aria-busy') === 'false'`, 'the list settles');
  const frames = () => page.eval('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');
  const scene = () => page.eval(`({ y: Math.round(scrollY), search: location.search,
    rows: document.querySelectorAll('[data-testid=draft-row]').length,
    status: document.querySelector('#draft-status-trigger')?.dataset.value,
    sort: document.querySelector('#draft-sort-trigger')?.dataset.value,
    name: document.querySelector('#draft-search')?.value })`);
  // Open the row nearest the middle of the screen, as a reader who has scrolled would.
  const read = async () => {
    const row = await page.eval(`(async () => {
      const middle = innerHeight / 2;
      const row = [...document.querySelectorAll('[data-testid=draft-row]')].find(el => el.getBoundingClientRect().bottom > middle);
      // page.click centers its target, so take the position the press will really have.
      row.querySelector('.vk-draft-row__link').scrollIntoView({ block: 'center', behavior: 'instant' });
      await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
      return { id: row.id, top: Math.round(row.getBoundingClientRect().top), href: row.querySelector('.vk-draft-row__link').getAttribute('href') };
    })()`);
    const before = await scene();
    await page.click(`#${row.id} .vk-draft-row__link`);
    await page.waitFor(`location.pathname === ${JSON.stringify(row.href)} && document.querySelector('#draft-read-content')`, 'the row opens its draft to read');
    return { before, row };
  };
  const top = id => page.eval(`Math.round(document.querySelector('#${id}')?.getBoundingClientRect().top ?? NaN)`);
  const near = (a, b) => Math.abs(a - b) <= 2;
  const checkReturn = async (label, before, row) => {
    await settled();
    await frames();
    const after = await scene(), at = await top(row.id);
    check(JSON.stringify([after.search, after.status, after.sort, after.name]) === JSON.stringify([before.search, before.status, before.sort, before.name]),
      `#1153 AC-06 ${label}: tab, filter, sort and name are kept ${JSON.stringify({ before, after })}`);
    check(near(after.y, before.y) && near(at, row.top),
      `#1153 AC-06 ${label}: the same row is at the same place ${JSON.stringify({ before: before.y, after: after.y, top: row.top, at })}`);
    check(await page.eval(`document.activeElement?.matches('#${row.id} .vk-draft-row__link')`), `#1153 AC-06 ${label}: focus is on the title that was opened`);
  };
  const scrollDown = async () => {
    await page.eval(`document.querySelectorAll('[data-testid=draft-row]')[14].scrollIntoView({ block: 'center' })`);
    await frames();
    check(await page.eval('scrollY > innerHeight'), 'the author has scrolled past the first screen');
  };

  for (const [width, height] of [[1440, 900], [390, 844]]) {
    await page.viewport(width, height);
    await page.goto(args.base + '/desk?tab=drafts');
    await settled();
    for (const [how, back] of [['browser Back', () => page.eval('history.back()')], ['the Bàn viết link', () => page.click('#draft-read-back')]]) {
      await scrollDown();
      const { before, row } = await read();
      await back();
      await checkReturn(`${width}px “Bản nháp”, ${how}`, before, row);
    }
  }

  // A row from an appended page needs that page again before it can be found.
  await page.goto(args.base + '/desk?tab=drafts');
  await settled();
  await page.click('#load-more-drafts');
  await page.waitFor(`document.querySelectorAll('[data-testid=draft-row]').length > 24`, 'the second page appends');
  await settled();
  await page.eval(`document.querySelectorAll('[data-testid=draft-row]')[30].scrollIntoView({ block: 'center' })`);
  await frames();
  const { before: deep, row: deepRow } = await read();
  await page.eval('history.back()');
  await page.waitFor(`document.querySelector('#${deepRow.id}')`, 'the appended page loads again');
  await checkReturn('390px “Bản nháp”, a row of the second page', deep, deepRow);

  await page.viewport(1440, 900);
  const gate = new DraftGate(page);
  gate.list = { body: { drafts: corpus.map(d => ({ work_id: d.work_id, title: '[Return1153] ' + (d.title || d.label || 'Mưa'), version: d.version,
    updated_at: d.updated_at, status: 'private' })) } };
  // CDP reads “?” in the gate's pattern as any character, so /drafts/{id} pauses too: let the App answer it.
  const answerList = gate.answerGet.bind(gate);
  gate.answerGet = id => new URL(gate.getURLs.get(id)).pathname.startsWith('/api/v1/drafts/')
    ? page.send('Fetch.continueRequest', { requestId: id }) : answerList(id);
  await gate.enable();
  try {
    await page.goto(args.base + '/desk');
    await settled();
    await page.click('#draft-sort-trigger');
    await page.waitFor(`document.querySelector('#draft-sort [data-key="title"]')?.checkVisibility()`, 'sort menu opens');
    await page.click('#draft-sort [data-key="title"]');
    await settled();
    await page.click('#draft-status-trigger');
    await page.waitFor(`document.querySelector('#draft-status [data-key="private"]')?.checkVisibility()`, 'status menu opens');
    await page.click('#draft-status [data-key="private"]');
    await settled();
    await page.eval(`document.querySelector('#draft-search').focus()`);
    await page.send('Input.insertText', { text: '[Return1153]' });
    await page.key('Enter');
    await page.waitFor(`document.querySelector('#draft-filter')`, 'the name applies');
    await settled();
    await scrollDown();
    const { before, row } = await read();
    check(before.status === 'private' && before.sort === 'title' && before.name === '[Return1153]', 'the author narrowed “Đã đăng”');
    const reads = gate.requests.length;
    await page.eval('history.back()');
    await checkReturn('1440px “Đã đăng”, browser Back', before, row);
    const asked = gate.requests.slice(reads).map(url => new URL(url).searchParams).find(p => p.get('limit') === '24');
    check(asked?.get('status') === 'private' && asked.get('sort') === 'title' && asked.get('q') === '[Return1153]',
      '#1153 AC-06 the returned list asks the server for the same narrowed page');
    // The list can fail just as the author returns: “Thử lại” still leads to the same place.
    const narrowed = gate.list;
    const { before: left, row: leftRow } = await read();
    gate.list = { status: 503, body: { error: { code: 'dependency_unavailable', message: 'test fixture' } } };
    await page.eval('history.back()');
    await page.waitFor(`document.querySelector('#retry-drafts')`, 'the returned list fails');
    gate.list = narrowed;
    await page.click('#retry-drafts');
    await checkReturn('1440px “Đã đăng”, Back then “Thử lại”', left, leftRow);
    // The memory belongs to this page, as the tab does: a reload starts over.
    await page.reload();
    await settled();
    const fresh = await scene();
    check(fresh.status === 'all' && fresh.sort === 'recent' && fresh.name === '', '#1153 AC-06 a reload opens the unfiltered list');
    // The review note's link opens a dialog over the list. The row was not left, so a later
    // return from elsewhere must not jump to it or take focus.
    const pending = { audience: 'public', lifecycle: 'active', generation: 3, intent_revision_id: 'r2', intent_moderation: 'pending',
      latest_revision_id: 'r2', latest_moderation: 'pending', review_withdrawn: false, has_review_context: true, has_draft_changes: true,
      current_public: { revision_id: 'r1', title: 'Bản đang đăng', tham: 0, comments: 0 } };
    const noted = narrowed.body.drafts[0].work_id;
    gate.list = { body: { drafts: narrowed.body.drafts.map(d => d.work_id === noted ? { ...d, publication: pending } : d) } };
    await page.goto(args.base + '/desk');
    await settled();
    await page.click(`#desk-review-note-${noted}`);
    await page.waitFor(`document.querySelector('#desk-review')?.open`, 'the note strip opens the review dialog');
    await page.key('Escape');
    await page.waitFor(`!document.querySelector('#desk-review')?.open && !location.search && document.activeElement?.id === 'desk-review-note-${noted}'`, 'the review dialog closes and restores focus to the strip');
    await page.click('#navigation-primary a[href="/"]');
    await page.waitFor(`location.pathname === '/' && !document.querySelector('#desk')`, 'the author goes elsewhere');
    await page.eval('history.back()');
    await settled();
    await frames();
    check(await page.eval(`!document.activeElement?.closest('[data-testid=draft-row]')`),
      '#1153 AC-06 a row whose review was only looked at is not returned to');
  } finally {
    await gate.disable();
  }
}
