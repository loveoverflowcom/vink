import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { layoutShifts, measureLayout, observeLayoutShifts } from './reader-layout.mjs';
// #328: real Chrome, App, email-code Identity and scratch PostgreSQL. The runner seeds a
// public root and a closed publication; the session failure is a Chrome transport fault.
import { richDiscussion, delayedCommentImport, commentFormatState } from './comment-rich-smoke.mjs';
import { commentBudget } from './comment-budget.mjs';
import { account, fill, HYDRATED, mailedCode, q } from './auth-smoke.mjs';
import { captureRequest, holdAnswer } from './auth-browser-network.mjs';
import { checkAuthR31, checkModeSwitches, snapshotAuthAction } from './auth-r3-smoke.mjs';
import { matchesAXButton } from './visual-evidence.mjs';
import { recordTransport } from './web-request-ledger.mjs';

const WORK = '33333333-3333-4333-8333-333333333333';
const ROOT = '3ac70000-0000-4000-8000-000000000002';
const CLOSED = '3ac70000-0000-4000-8000-000000000003';
const HERE = `/w/${WORK}/mau-mua-tren-pho-cu`;
const DISCUSSION = `/api/v1/works/${WORK}/discussion`;
const DIALOG = '#reader-auth';
const ROOT_EDITOR = '#root-composer';
const REPLY_EDITOR = `#reply-composer-${ROOT}`;
const WHITESPACE = '\n  ';
const ROOT_TEXT = 'Nháp nhận xét: Mưa vừa tạnh bên hiên.\nCó những chiều chỉ muốn ngồi yên.';
const REPLY_TEXT = 'Phản hồi ở đúng nhánh: chữ ữ, ợ và dòng sau.\nĐừng gửi trước khi tôi bấm.';
const active = (id) => `document.activeElement?.id === ${JSON.stringify(id)}`;
const standing = (state) => `${q(DIALOG)}?.dataset.standing === ${JSON.stringify(state)}`;
const ROOT_SEND = ROOT_EDITOR + '-send';
const REPLY_SEND = REPLY_EDITOR + '-send';
const enabled = (selector) => '(' + q(selector) + "?.dataset.state === 'enabled')";
const isOpen = `${q(DIALOG)}?.open === true`;

async function snapshot(page, editor, key) {
  return page.eval(`(() => {
    const e = ${q(editor)};
    e.setSelectionRange(3, 12, 'backward');
    window[${JSON.stringify(key)}] = { e, reader: ${q('#reader-paper')}, y: scrollY, top: e.getBoundingClientRect().top };
    return { y: scrollY, maxY: document.scrollingElement.scrollHeight - innerHeight };
  })()`);
}

function preserved(editor, key, text, includeScroll = true) {
  return `(() => {
    const e = ${q(editor)}, before = window[${JSON.stringify(key)}];
    return e === before.e && ${q('#reader-paper')} === before.reader && e.value === ${JSON.stringify(text)} &&
      e.selectionStart === 3 && e.selectionEnd === 12 && e.selectionDirection === 'backward' &&
      ${includeScroll ? 'Math.abs(scrollY - before.y) <= 2' : 'true'};
  })()`;
}

export async function readerAuthClosed(page, { args, check }) {
  await page.goto(args.base + HERE);
  await page.waitFor(`${HYDRATED} && ${standing('anonymous')} && ${q(ROOT_EDITOR)}`, 'guest on disabled sign-in deployment');
  const comments = captureRequest(page, 'POST', DISCUSSION + '/comments');
  const writes = [
    comments,
    captureRequest(page, 'PUT', `/api/v1/works/${WORK}/endorsement/me`),
    captureRequest(page, 'PUT', `${DISCUSSION}/comments/${ROOT}/endorsement/me`),
    captureRequest(page, 'PUT', '/api/v1/me/saved-works/' + WORK),
  ];
  const quiet = `!${isOpen} && !document.body.innerText.includes('Vink chưa mở đăng nhập') &&
    !document.body.innerText.includes('Cần đăng nhập để')`;
  async function closedIntent(selector) {
    await page.waitFor(`${enabled(selector)} && ${quiet}`, selector + ' available before intent');
    await page.eval(`${q(selector)}.focus()`);
    await page.key('Enter');
    await page.waitFor(`${isOpen} && ${q('#reader-auth #sign-in-closed')} && !${q('#password-login')}`, 'explicit intent explains closed gate');
    if (selector === ROOT_SEND) await page.capture('809-closed-send', {target:'#reader-auth', boundary:'real-app-closed-guest'});
    await page.key('Escape');
    await page.waitFor(`${quiet} && ${active(selector.slice(1))}`, 'dismiss restores the trigger');
    check(writes.every(request => request.count() === 0), selector + ' sends no writes');
  }
  for (const [width, height, theme] of [[390,844,'dark'], [834,1112,'dark'], [1440,900,'light']]) {
    await page.viewport(width, height);
    await page.eval(`document.documentElement.dataset.theme='${theme}'; document.documentElement.style.fontSize='100%'; window.scrollTo(0,0)`);
    await page.waitFor(`${quiet} && ${enabled('#endorse-work')} && ${enabled('#save-work')} && ${enabled(ROOT_SEND)}`, 'Reader actions ready');
    const nav = width < 600 ? '#bottom-navigation' : '#navigation';
    check(await page.eval(`!!document.querySelector('${nav} [data-destination=explore][aria-current=page] svg[data-icon=explore-outline]') &&
      !!document.querySelector('${nav} [data-destination=desk]:not([aria-current]) svg[data-icon=edit-outline]')`),
      'current and inactive destinations stay outlined at ' + width);
    await page.capture(`809-reader-${width}-${theme}`, {boundary:'real-app-closed-guest', requestedScene:{width,height,theme,scale:100}});
  }
  for (const selector of ['#endorse-work', '#save-work', '#endorse-comment-' + ROOT, ROOT_SEND]) {
    await closedIntent(selector);
  }
  async function checkClosedComposer(editor, text) {
    await page.typeAtEnd(editor, text);
    check(await page.eval(`${quiet} && !!${q(editor+'-send svg[data-icon=send]')}`), 'typing keeps Send and the public Reader');
    await page.eval(`${q(editor+'-send')}.focus()`);
    await snapshot(page, editor, 'closedDraft');
    await closedIntent(editor + '-send');
    check(await page.eval(preserved(editor, 'closedDraft', text)), 'closed gate preserves draft, selection and scroll');
  }
  await checkClosedComposer(ROOT_EDITOR, ROOT_TEXT);
  await page.click('#reply-to-' + ROOT);
  await page.waitFor(`${q(REPLY_EDITOR)} && ${active(REPLY_EDITOR.slice(1))}`, 'guest reply opens without authentication');
  await checkClosedComposer(REPLY_EDITOR, REPLY_TEXT);
  for (const request of writes) request.close();
  await commentFormatState(page, {args, check});
  await commentBudget(page, {args, check});
  await delayedCommentImport(page,{args,check,workId:WORK});
}

// Each intent starts in a fresh browser context and completes real email authentication.
async function endorsementAuthSuccess(owner, { args, check, openPage, seen }) {
  for (const kind of ['work', 'comment']) {
    const { browserContextId } = await owner.cdp.send('Target.createBrowserContext');
    try {
      const page = await openPage(browserContextId);
      const selector = kind === 'work' ? '#endorse-work' : '#endorse-comment-' + ROOT;
      const path = kind === 'work' ? `/api/v1/works/${WORK}/endorsement/me` :
        `${DISCUSSION}/comments/${ROOT}/endorsement/me`;
      const writes = captureRequest(page, 'PUT', path);
      await page.goto(args.base + HERE);
      await page.waitFor(`${HYDRATED} && ${standing('anonymous')} && ${q(ROOT_EDITOR)} && ${q(selector)}?.dataset.state === 'enabled'`, `${kind} guest ready`);
      await fill(page, ROOT_EDITOR, ROOT_TEXT);
      await page.eval(`(() => { const e = ${q(ROOT_EDITOR)}; e.setSelectionRange(3, 12, 'backward');
        window.vkEndorseDraft = e; ${q(selector)}.scrollIntoView({block:'center'}); ${q(selector)}.focus();
        window.vkEndorseAuthY = scrollY; })()`);
      await page.key('Enter');
      await page.waitFor(isOpen, `${kind} intent opens authentication`);
      check(writes.count() === 0, `#722 ${kind} sends no guest mutation`);
      await page.click('#use-email-code');
      const address = `reader-${kind}-${Date.now().toString(36)}@vi-du.vn`;
      await fill(page, '#sign-in-address', address);
      await page.click('#sign-in-send');
      await page.waitFor(q('#sign-in-digits'), `${kind} email challenge`);
      await fill(page, '#sign-in-digits', await mailedCode(args.outbox, address, seen));
      await page.click('#sign-in-complete');
      await page.waitFor(`${q('#pen-name-form')}`, `${kind} requires real principal`);
      await fill(page, '#pen-name', kind === 'work' ? 'Mây bên hiên' : 'Mây cuối phố');
      await page.click('#pen-name-save');
      await page.waitFor(`!${isOpen} && ${standing('active')}`, `${kind} authentication completed`);
      await page.eval('new Promise(resolve => setTimeout(resolve, 500))');
      const facts = await page.eval(`(() => { const e = ${q(ROOT_EDITOR)}; return {
        focus: document.activeElement?.id, y: scrollY, beforeY: window.vkEndorseAuthY,
        sameDraft: e === window.vkEndorseDraft && e.value === ${JSON.stringify(ROOT_TEXT)},
        selection: [e.selectionStart, e.selectionEnd, e.selectionDirection] }; })()`);
      check(writes.count() === 0 && facts.focus === selector.slice(1) &&
        Math.abs(facts.y - facts.beforeY) <= 2 && facts.sameDraft,
        `#722 ${kind} real login does not replay, restores focus/scroll and retains draft (${JSON.stringify(facts)})`);
      writes.close();
    } finally {
      await owner.cdp.send('Target.disposeBrowserContext', { browserContextId });
    }
  }
}


const SAMPLE = '33333333-3333-4333-8333-333333333333';
const URL = '/w/' + SAMPLE + '/mau-mua-tren-pho-cu';
const HEAD = '/api/v1/works/' + SAMPLE + '/discussion/public';
const PAGED_ROOT = '86000000-0000-4000-8000-000000000001';
const TAIL = '86000000-0000-4000-8000-000000000104';
const COLLECTION = '86000000-0000-4000-8000-000000000010';
const CONTEXT = '/api/v1/works/' + SAMPLE + '/collections/' + COLLECTION + '/context';
const EDITOR = '#reply-composer-' + PAGED_ROOT;
const DRAFT = 'Nháp trên trang phản hồi tiếp theo 👩‍💻';
const CONTEXT_NODE = '[data-testid=collection-reader-context]';
const READY = "document.documentElement.dataset.hydrated === 'true'";
const twoFrames = 'new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))';
const wait = ms => new Promise(resolve => setTimeout(resolve, ms));

function scratchSql(sql) {
  const { E2E_860_PSQL: psql, E2E_860_PGPORT: port, E2E_860_PGPASSWORD: password } = process.env;
  if (psql !== '/opt/homebrew/opt/postgresql@17/bin/psql' || !/^\d{2,5}$/.test(port ?? '') || !password) {
    throw new Error('#860 fixture requires its disposable loopback cluster');
  }
  return execFileSync(psql,
    ['-X', '-w', '-qAt', '-v', 'ON_ERROR_STOP=1', '-h', '127.0.0.1', '-p', port, '-U', 'vink_860_scratch', '-d', 'vink_verify_web'],
    { input: sql, encoding: 'utf8', env: { ...process.env, PGPASSWORD: password } }).trim();
}

async function pagedReply(page, base, check) {
  await page.goto(base + URL);
  const thread = '#thread-' + PAGED_ROOT;
  const row = '#comment-' + TAIL;
  const anchors = { heading:'#feedback-heading', list:'#root-list', thread, row, editor:EDITOR };
  const path = HEAD + '/roots/' + PAGED_ROOT + '/replies';
  const append = captureRequest(page, 'GET', path);
  await page.waitFor(READY + " && document.querySelector('" + thread + "')", 'paged Discussion fixture ready');
  await page.eval(`[...document.querySelectorAll(${JSON.stringify(thread + ' button')})].find(button => button.innerText === 'Xem thêm phản hồi').click()`);
  await page.waitFor(`document.querySelector(${JSON.stringify(row)})`, 'real continuation shows a row after the preview');
  check(append.count() === 1, 'one real reply continuation');
  append.close();
  await page.click('#reply-to-' + TAIL);
  await page.typeAtEnd(EDITOR, DRAFT);
  await page.eval(`(() => {
    const nodes = Object.fromEntries(Object.entries(${JSON.stringify(anchors)}).map(([id, selector]) => [id, document.querySelector(selector)]));
    nodes.editor.setSelectionRange(3, 11, 'backward');
    window.vink860Paged = nodes;
  })()`);
  const snapshot = async () => ({
    ...(await measureLayout(page, anchors)),
    ...await page.eval(`(() => {
      const old = window.vink860Paged;
      const editor = document.querySelector(${JSON.stringify(EDITOR)});
      return { nodes: Object.fromEntries(Object.entries(old).map(([key,node]) => [key,node.isConnected])),
        tailPresent: !!document.querySelector(${JSON.stringify(row)}), focus:document.activeElement?.id,
        selection:editor && [editor.selectionStart,editor.selectionEnd,editor.selectionDirection],
        draft:editor?.value ?? null, recovery:document.body.innerText.includes('Bản trả lời được giữ lại') };
    })()`),
  });
  await observeLayoutShifts(page);
  const head = captureRequest(page, 'GET', HEAD);
  const continuations = captureRequest(page, 'GET', path);
  try {
    const before = await snapshot();
    await page.eval("(() => { const now=performance.now.bind(performance); performance.now=()=>now()+121000; window.dispatchEvent(new Event('focus')); })()");
    await wait(500);
    const passive = await snapshot();
    const passiveHeadReads = head.count();
    const held = await holdAnswer(page, 'GET', HEAD, url => !url.search);
    await page.eval("(() => { const channel=new BroadcastChannel('vink-profile-changes'); channel.postMessage(null); channel.close(); })()");
    const status = await held.held();
    const pending = await snapshot();
    await held.finish(false, true);
    await page.waitFor("document.querySelector('#comments-mode')?.getAttribute('aria-busy') === 'false'", 'profile refresh completes');
    await page.eval(twoFrames);
    const after = await snapshot();
    const profileHeadReads = head.count() - passiveHeadReads;
    console.log('#860 coverage paged-profile ' + JSON.stringify({status, passiveHeadReads, profileHeadReads,
      profileContinuationReads:continuations.count(), before, passive, pending, after, shifts:await layoutShifts(page)}));
    check(passiveHeadReads === 0 && passive.tailPresent && passive.nodes.editor && status === 200, 'paged reply survives a stale passive wake');
    check(profileHeadReads === 1 && continuations.count() === 1 &&
      [passive, pending, after].every(value => value.tailPresent && Object.values(value.nodes).every(Boolean) &&
        value.draft === DRAFT && value.focus === EDITOR.slice(1) && value.selection.join(',') === '3,11,backward' &&
        value.scroll.join(',') === before.scroll.join(',') &&
        Object.keys(before.rects).every(name => value.rects[name]?.every(
          (coordinate, index) => Math.abs(coordinate - before.rects[name][index]) <= 1))),
      'profile invalidation revalidates the loaded head and reply page once, preserving the active draft and geometry');
  } finally {
    head.close();
    continuations.close();
    await page.eval('delete performance.now');
  }
}

async function collections(page, base, check) {
  const url = base + URL + '?bo-suu-tap=' + COLLECTION;
  const state = (body) => body.includes('Bài 1 / 2');
  const ssr = await fetch(url);
  const html = await ssr.text();
  const serverContext = await fetch(base + CONTEXT);
  const data = await serverContext.json();
  const ssrContext = html.includes('collection-reader-context');
  console.log('#860 coverage collections-seed ' + JSON.stringify({ ssrStatus:ssr.status, ssrContext,
    expectedText:state(html), contextStatus:serverContext.status, position:data?.position ?? null,
    readableCount:data?.readable_count ?? null,
    byDatabase:scratchSql(`SELECT work_id || ':' || count(*) OVER () FROM readable_collection_works
      WHERE work_id IN ('${SAMPLE}', '3ac70000-0000-4000-8000-000000000003') ORDER BY work_id;`) }));
  check(ssr.status === 200 && ssrContext && data?.readable_count === 2, 'SSR establishes authorized Collection context');
  const contextReady = READY + " && document.querySelector('" + CONTEXT_NODE + "')?.innerText.includes('Bài 1 / 2')";
  await page.goto(url);
  await page.waitFor(contextReady, 'real SSR Reader hydrates the populated Collection');
  await page.goto(base + URL);
  const detailLink = 'a[href="/collections/' + COLLECTION + '/mau-860-hai-tac-pham"]';
  await page.waitFor(READY + ' && document.querySelector(' + JSON.stringify(detailLink) + ')', 'Reader links to its eligible Collection');
  const documentStart = await page.eval('performance.timeOrigin');
  await page.click(detailLink);
  const memberLink = 'a[href="' + URL + '?collection=' + COLLECTION + '"]';
  await page.waitFor('document.querySelector(' + JSON.stringify(memberLink) + ')', 'Collection links to the contextual Reader');
  await page.click(memberLink);
  await page.waitFor(contextReady, 'real client navigation renders the same Collection context');
  const clientRender = await page.eval('performance.timeOrigin') === documentStart;
  check(clientRender, 'Reader → Collection → Reader stays in the same browser document');
  const viewport = await page.eval('({width:innerWidth,height:innerHeight,theme:document.documentElement.dataset.theme ?? ""})');
  for (const [width, height, theme, scale] of [[1440,900,'light',100],[834,920,'dark',100],[320,800,'dark',200]]) {
    await page.viewport(width, height);
    await page.eval(`(() => {
      document.documentElement.dataset.theme = ${JSON.stringify(theme)};
      document.documentElement.style.fontSize = ${JSON.stringify(scale + '%')};
      document.querySelector(${JSON.stringify(CONTEXT_NODE)}).scrollIntoView({block:'center', behavior:'instant'});
    })()`);
    await page.eval(twoFrames);
    check(await page.eval('document.documentElement.scrollWidth <= innerWidth + 1'), 'populated Collection fits its Reader viewport');
    await page.capture('860-collections-' + width + '-' + theme + '-' + scale,
      {target:CONTEXT_NODE, boundary:'native App and Chrome client navigation with authorized seeded collection',
        requestedScene:{width,height,theme,scale}});
  }
  await page.viewport(viewport.width, viewport.height);
  await page.eval(`document.documentElement.dataset.theme = ${JSON.stringify(viewport.theme)}; document.documentElement.style.removeProperty('font-size');`);
  await page.typeAtEnd('#root-composer', DRAFT);
  const anchors = { paper:'#reader-paper', heading:'#feedback-heading', editor:'#root-composer', collections:CONTEXT_NODE };
  const snapshot = async () => ({
    ...(await measureLayout(page, anchors)),
    ...await page.eval(`(() => {
      const old = window.vink860Collections;
      const editor = document.querySelector('#root-composer');
      const context = document.querySelector(${JSON.stringify(CONTEXT_NODE)});
      return { nodes:Object.fromEntries(Object.entries(old).map(([key,node]) => [key,node.isConnected])),
        context:context?.innerText ?? null, focus:document.activeElement?.id,
        selection:editor && [editor.selectionStart,editor.selectionEnd,editor.selectionDirection], draft:editor?.value ?? null };
    })()`),
  });
  await page.eval(`(() => {
    const nodes = Object.fromEntries(Object.entries(${JSON.stringify(anchors)}).map(([name,selector]) => [name,document.querySelector(selector)]));
    nodes.editor.setSelectionRange(3, 11, 'backward');
    window.vink860Collections = nodes;
  })()`);
  const before = await snapshot();
  await observeLayoutShifts(page);
  const reads = captureRequest(page, 'GET', CONTEXT);
  try {
    const sameContext = await holdAnswer(page, 'GET', CONTEXT);
    await page.eval("window.dispatchEvent(new Event('focus'))");
    const sameStatus = await sameContext.held();
    const pending = await snapshot();
    await sameContext.finish(false, true);
    await page.waitFor("document.querySelector('" + CONTEXT_NODE + "')?.innerText.includes('Bài 1 / 2')", 'same authorized Collection settles');
    const settled = await snapshot();
    const freshReads = reads.count();
    const stableContext = [pending, settled].every(value =>
      Object.values(value.nodes).every(Boolean) && value.context === before.context &&
      value.focus === before.focus && value.draft === before.draft &&
      value.selection.join(',') === before.selection.join(',') && value.scroll.join(',') === before.scroll.join(',') &&
      Object.keys(before.rects).every(name => value.rects[name]?.every(
        (coordinate, index) => Math.abs(coordinate - before.rects[name][index]) <= 1)));

    const unavailable = await holdAnswer(page, 'GET', CONTEXT);
    await page.eval("window.dispatchEvent(new Event('focus'))");
    const droppedStatus = await unavailable.held();
    await unavailable.finish(true);
    await page.waitFor("document.querySelector('#reader-collections-refresh-error button')", 'transient Collection failure offers a retry');
    const transient = await snapshot();
    await page.click('#reader-collections-refresh-error button');
    await page.waitFor("!document.querySelector('#reader-collections-refresh-error') && document.activeElement?.id === 'feedback-heading'",
      'Collection retry restores focus to the adjacent heading');
    const recovered = await snapshot();
    const beforeRevocationReads = reads.count();
    await page.eval(`(() => {
      const editor = document.querySelector('#root-composer');
      editor.focus({preventScroll:true});
      editor.setSelectionRange(3, 11, 'backward');
      window.scrollTo(...${JSON.stringify(before.scroll)});
    })()`);

    const changed = scratchSql(`UPDATE personal_collections
      SET audience='private', review_status='idle', evaluation_id=NULL, metadata_digest=NULL, policy_version=NULL
      WHERE id='${COLLECTION}' AND name='[Mẫu #860] Hai tác phẩm' AND audience='public'
      RETURNING 1;`);
    check(changed === '1', 'only the synthetic Collection was revoked in scratch PostgreSQL');
    const revoked = await holdAnswer(page, 'GET', CONTEXT);
    await page.eval("window.dispatchEvent(new Event('focus'))");
    const revokedStatus = await revoked.held();
    const pendingRevocation = await snapshot();
    await revoked.finish(false, true);
    await page.waitFor("!document.querySelector('" + CONTEXT_NODE + "')", 'revoked context leaves active Reader');
    await page.eval(twoFrames);
    const afterRevocation = await snapshot();
    const detail = await fetch(base + '/api/v1/collections/' + COLLECTION);
    const removedSSR = await fetch(url);
    const afterHtml = await removedSSR.text();
    console.log('#860 coverage collections ' + JSON.stringify({ sameStatus, revokedStatus, freshReads, recoveryReads:beforeRevocationReads-freshReads, revokedReads:reads.count()-beforeRevocationReads, droppedStatus, transient, recovered,
      detailStatus:detail.status, clientRender, revokedSSR:!afterHtml.includes('collection-reader-context'), stableContext,
      before, pending, settled, pendingRevocation, afterRevocation,
      shifts:await layoutShifts(page) }));
    check(stableContext && freshReads === 1, 'unchanged Collection refresh retains its section, editor, scroll and geometry');
    check(droppedStatus === 200 && beforeRevocationReads - freshReads === 2 &&
      transient.nodes.collections && transient.context === before.context && transient.nodes.editor &&
      transient.draft === before.draft && recovered.nodes.collections && recovered.nodes.editor &&
      recovered.context === before.context,
      'Collection transport failure keeps the valid context, with one deliberate recovery read');
    check(pendingRevocation.nodes.collections && detail.status === 404 && !afterHtml.includes('collection-reader-context') && !afterRevocation.context
      && afterRevocation.nodes.paper && afterRevocation.nodes.editor && afterRevocation.draft === DRAFT
      && afterRevocation.focus === 'root-composer' && afterRevocation.selection.join(',') === '3,11,backward',
      'revocation removes public context and retains Reader, draft, focus and selection');
  } finally {
    reads.close();
  }
}

async function qualifyPagedAndCollections(page, { args, check }) {
  scratchSql(readFileSync(process.env.E2E_860_PROBE_SQL, 'utf8'));
  const failures = [];
  for (const [name, probe] of [['paged-profile', pagedReply], ['collections', collections]]) {
    try {
      await probe(page, args.base, check);
    } catch (error) {
      failures.push(name + ': ' + error.message);
      console.log('#860 coverage probe-fail ' + JSON.stringify({name, message:error.message}));
    }
  }
  return failures;
}

async function qualifyLinkedRetry(page, { args, check }) {
  const linkedTarget = 'comment-' + ROOT;
  const linkedPath = DISCUSSION + '/public/comments/' + ROOT;
  const linkedUrl = args.base + HERE + '?nhan-xet=' + ROOT + '#' + linkedTarget;
  const wire = captureRequest(page, 'GET', linkedPath);
  try {
    const initial = await holdAnswer(page, 'GET', linkedPath);
    await page.goto(linkedUrl);
    const initialStatus = await initial.held();
    await initial.finish(true);
    await page.waitFor(q('#discussion-load-retry') + '?.dataset.state === "enabled"', 'linked retry control after dropped read');
    await page.eval(`(() => {
      const region = document.querySelector('#feedback-region');
      const heading = document.querySelector('#feedback-heading');
      const button = document.querySelector('#discussion-load-retry');
      button.focus();
      window.vinkLinkedRetry = {region, heading, button};
    })()`);
    const read = () => page.eval(`(() => {
      const old = window.vinkLinkedRetry;
      const rect = (node) => {
        const r = node?.getBoundingClientRect();
        return r ? [r.x + scrollX, r.y + scrollY, r.width, r.height] : null;
      };
      return { region: old.region === document.querySelector('#feedback-region'),
        heading: old.heading === document.querySelector('#feedback-heading'),
        button: old.button === document.querySelector('#discussion-load-retry'),
        focus: document.activeElement?.id, scroll: scrollY,
        headingRect: rect(old.heading), regionRect: rect(old.region), retryRect: old.button.isConnected ? rect(old.button) : null,
        pending: document.body.innerText.includes('Đang mở nhận xét…') };
    })()`);
    const before = await read();
    const retry = await holdAnswer(page, 'GET', linkedPath);
    await page.key('Enter');
    const retryStatus = await retry.held();
    const pending = await read();
    await retry.finish(false, true);
    await page.waitFor(active(linkedTarget), 'linked retry success focuses public target');
    const after = await read();
    console.log('#860 coverage linked ' + JSON.stringify({ initialStatus, retryStatus, gets:wire.count(), before, pending, after }));
    check(initialStatus === 200 && retryStatus === 200 && wire.count() === 2 &&
      before.region && pending.region && pending.heading && pending.button &&
      pending.focus === 'discussion-load-retry' && pending.scroll === before.scroll &&
      pending.headingRect.join(',') === before.headingRect.join(',') &&
      pending.regionRect.join(',') === before.regionRect.join(',') && after.region,
      'linked retry retains Reader, heading, focus and button while pending and then focuses the public target');
  } finally {
    wire.close();
  }
}

async function qualifyHistoryEventSeam(page, check) {
  const row = '#comment-' + ROOT;
  const byline = row + ' .vk-discussion-byline .vk-ui-byline__name';
  await page.waitFor(q(byline), 'existing public attribution for the event seam');
  const prior = await page.eval(`(() => {
    const name = ${q(byline)};
    window.vinkEventSeamRow = ${q(row)};
    return {name:name.textContent, href:name.closest('a')?.getAttribute('href') ?? null};
  })()`);
  const wire = captureRequest(page, 'GET', DISCUSSION + '/public');
  const refresh = await holdAnswer(page, 'GET', DISCUSSION + '/public');
  try {
    await page.eval("window.dispatchEvent(new PageTransitionEvent('pageshow',{persisted:true}))");
    const code = await refresh.held();
    const pending = await page.eval(`(() => {
      const name = ${q(byline)};
      return {name:name?.textContent ?? '', href:name?.closest('a')?.getAttribute('href') ?? null,
        sameRow:window.vinkEventSeamRow === ${q(row)}};
    })()`);
    await refresh.finish(false, true);
    await page.waitFor(q(byline) + '?.textContent === ' + JSON.stringify(prior.name), 'attribution is restored by the real response');
    const after = await page.eval(`(() => {
      const name = ${q(byline)};
      return {name:name.textContent, href:name.closest('a')?.getAttribute('href') ?? null,
        sameRow:window.vinkEventSeamRow === ${q(row)}};
    })()`);
    console.log('#860 coverage simulated-history-event ' + JSON.stringify({code, reads:wire.count(), prior,pending,after}));
    check(code === 200 && wire.count() === 1 && pending.sameRow && pending.href === null &&
      pending.name !== prior.name && after.sameRow && after.href === prior.href,
      'synthetic history hint drops old public attribution, then one real GET restores it');
  } finally {
    wire.close();
  }
}

async function qualifyGuestHistory(page, { args, check }) {
  await page.goto(args.base + HERE);
  await page.waitFor(`${HYDRATED} && ${standing('anonymous')} && ${q(ROOT_EDITOR)}`, 'guest Reader ready for natural history');
  await page.typeAtEnd(ROOT_EDITOR, ROOT_TEXT);
  const first = await page.eval(`(() => {
    const editor = document.querySelector('#root-composer');
    editor.setSelectionRange(3, 12, 'backward');
    const heading = document.querySelector('#feedback-heading');
    window.vinkNaturalHistory = {editor, heading, y:scrollY, visits:[]};
    window.addEventListener('pageshow', event => window.vinkNaturalHistory.visits.push({isTrusted:event.isTrusted, persisted:event.persisted}));
    return performance.timeOrigin;
  })()`);
  const refused = [];
  const listener = (event) => {
    if (event.sessionId === page.sessionId && event.method === 'Page.backForwardCacheNotUsed') {
      refused.push(event.params.notRestoredExplanations?.map(({reason,type}) => ({reason,type})) ?? []);
    }
  };
  page.cdp.listeners.push(listener);
  const historyWire = captureRequest(page, 'GET', DISCUSSION + '/public');
  const away = new globalThis.URL(args.base);
  away.hostname = 'localhost';
  await page.goto(away.href);
  await page.eval('history.back()');
  await page.waitFor(`location.pathname === ${JSON.stringify(HERE)} && ${HYDRATED} && ${q(ROOT_EDITOR)}`, 'natural Reader return');
  await wait(450);
  const back = await page.eval(`(() => {
    const old = window.vinkNaturalHistory;
    const input = document.querySelector('#root-composer');
    return { timeOrigin:performance.timeOrigin, hits:old?.visits ?? [], sameEditor:old?.editor === input,
      sameHeading:old?.heading === document.querySelector('#feedback-heading'), focus:document.activeElement?.id,
      selected:[input.selectionStart,input.selectionEnd,input.selectionDirection], value:input.value === ${JSON.stringify(ROOT_TEXT)},
      scroll:scrollY, originalScroll:old?.y };
  })()`);
  historyWire.close();
  page.cdp.listeners = page.cdp.listeners.filter(item => item !== listener);
  const persisted = back.timeOrigin === first && back.hits.some(event => event.isTrusted && event.persisted);
  console.log('#860 coverage bfcache ' + JSON.stringify({ persisted, publicHeads:historyWire.count(), refused, ...back }));

  if (process.env.E2E_860_AUTH_BACK === '1') await qualifyHistoryEventSeam(page, check);
  if (process.env.E2E_860_GUEST_IDLE !== '1') return;
  const ledger = recordTransport(page, args.base, () => 'guest-idle');
  const at = await page.eval(`(() => {
    window.vinkGuestWentHidden = document.hidden;
    document.addEventListener('visibilitychange', () => { window.vinkGuestWentHidden ||= document.hidden; });
    return performance.now();
  })()`);
  try {
    await wait(300_000);
    const idle = await page.eval(`({ elapsedMs: Math.round(performance.now() - ${at}),
      stayedVisible: !document.hidden && !window.vinkGuestWentHidden,
      anonymous: document.querySelector('#reader-auth')?.dataset.standing === 'anonymous' })`);
    const reads = ledger.rows.filter(row => row.method === 'GET' &&
      ['public-discussion','own-discussion','actor-discussion'].includes(row.kind));
    console.log('#860 coverage guest-idle ' + JSON.stringify({ ...idle, reads:reads.length }));
    check(idle.stayedVisible && idle.anonymous && reads.length === 0 && idle.elapsedMs >= 300_000,
      'five visible minutes as anonymous guest make zero Discussion reads');
  } finally {
    ledger.stop();
  }
}

export async function contextualReaderAuth(owner, { args, check, openPage, seen }) {
  await endorsementAuthSuccess(owner, { args, check, openPage, seen });
  console.log('Reader Auth R3: local sheet/dialog with owned draft, real Identity and explicit send.');
  const { browserContextId } = await owner.cdp.send('Target.createBrowserContext');
  try {
    const page = await openPage(browserContextId);
    const coverageFailures = [];
    if (process.env.E2E_860_PAGED_COLLECTIONS === '1') {
      try {
        coverageFailures.push(...await qualifyPagedAndCollections(page, { args, check }));
      } catch (error) {
        coverageFailures.push(error.message);
        console.log('#860 coverage seed-fail ' + JSON.stringify({message:error.message}));
      }
    }
    if (process.env.E2E_860_READER_COVERAGE === '1') {
      for (const [name, probe] of [['linked-retry', qualifyLinkedRetry], ['history-idle', qualifyGuestHistory]]) {
        try {
          await probe(page, { args, check });
        } catch (error) {
          coverageFailures.push(error.message);
          console.log('#860 coverage probe-fail ' + JSON.stringify({name, message:error.message}));
        }
      }
    }
    check(coverageFailures.length === 0, 'all enabled scoped probes executed: ' + coverageFailures.join('; '));
    const comments = captureRequest(page, 'POST', DISCUSSION + '/comments');
    const confirmations = captureRequest(page, 'POST', '/api/v1/auth/sign-in/complete');
    // A cold SSR entry must hydrate the linked discussion and land on the real public target.
    const linkedTarget = 'comment-' + ROOT;
    await page.goto(args.base + HERE + '?nhan-xet=' + ROOT + '#' + linkedTarget);
    await page.waitFor(
      HYDRATED + ' && ' + active(linkedTarget) + ' && ' + q('#feedback-region #' + linkedTarget),
      'direct linked comment hydrates and focuses its public target',
    );
    check(await page.eval(
      q('#' + linkedTarget) + '.textContent.includes("Một chiều rất khẽ.") && !' + q(ROOT_EDITOR) +
      ' && document.querySelectorAll("#feedback-heading").length === 1',
    ), 'linked discussion has the expected public comment, one heading and no composer');
    await page.click('#feedback-region a[href$="#feedback-heading"]');
    await page.waitFor('!location.search && location.hash === "#feedback-heading" && ' + q(ROOT_EDITOR),
      'linked discussion returns to the full discussion at its heading');

    await page.goto(args.base + '/w/' + CLOSED + '/mau-mua-tren-pho-cu');
    await page.waitFor(`${HYDRATED} && ${standing('anonymous')} && ${q('#comments-mode[data-mode-kind=author-closed]')}`, 'closed Reader, guest confirmed');
    const closed = await page.eval(`fetch('/api/v1/works/${CLOSED}/discussion/public').then(r => r.json())`);
    check(closed.settings.comments_open === false && await page.eval(`!${q(ROOT_EDITOR+'-auth')} && !${q(ROOT_SEND)}
      && !${q(ROOT_EDITOR)} && !!${q('#comments-mode[data-mode-kind=author-closed] :is([role=status])')}`),
      '#722 a closed discussion has no composer, sign-in or Send');

    check(await page.eval(`(async () => {
      const ssr = new DOMParser().parseFromString(await (await fetch(location.pathname)).text(), 'text/html');
      return [ssr, document].every(doc =>
        doc.querySelector('.vk-comment-markdown strong')?.textContent === 'Khổ đầu' &&
        doc.querySelector('.vk-comment-markdown em')?.textContent === 'Khổ sau' &&
        !doc.querySelector('.vk-comment-markdown h1') &&
        doc.querySelector('#comment-3ac70000-0000-4000-8000-000000000008 .vk-discussion-body')?.textContent === '**Giữ dấu**'
      ) && !performance.getEntriesByType('resource').some(e => e.name.endsWith('/vink-editor.js'));
    })()`), 'SSR and hydrated closed Reader render public Markdown root and reply and literal plain, zero editor');

    // Both levels stay eligible for endorsement even when comment creation is closed.
    for (const id of ['3ac70000-0000-4000-8000-000000000006', '3ac70000-0000-4000-8000-000000000007']) {
      const selector = '#endorse-comment-' + id;
      const writes = captureRequest(page, 'PUT', `/api/v1/works/${CLOSED}/discussion/comments/${id}/endorsement/me`);
      await page.waitFor(`${q(selector)} && ${q(selector)}.dataset.state === 'enabled'`, 'guest comment endorsement intent');
      await page.eval(`${q(selector)}.scrollIntoView({block:'center'}); ${q(selector)}.focus(); window.vkEndorseScroll = scrollY`);
      await page.key('Enter');
      await page.waitFor(`${isOpen} && ${active('reader-auth-close')}`, 'comment endorsement opens auth');
      check(await page.eval(`${q('#reader-auth-title')}.textContent === 'Đăng nhập để Ưng'`), '#722 Ưng uses the existing contextual host');
      await page.capture(`722-ung-auth-${id.slice(-1)}`, {boundary:'real-auth-reader-guest-closed'});
      await page.key('Escape');
      await page.waitFor(`!${isOpen} && ${active(selector.slice(1))}`, 'endorsement auth cancellation returns focus');
      check(writes.count() === 0 && await page.eval(`Math.abs(scrollY - window.vkEndorseScroll) <= 2 && !document.body.textContent.includes('Cần đăng nhập để Ưng.')`), '#722 guest Ưng sends no write and preserves context on cancel');
      writes.close();
    }

    // Full Web runs Discovery first, so its newer publications may fill the first page.
    // Use an actual search result for the seeded Reader rather than assuming feed order.
    await page.goto(args.base + '/?q=' + encodeURIComponent('Mưa trên phố cũ'));
    const result = `.vk-public-row__link[href^="${HERE}?"]`;
    await page.waitFor(`${HYDRATED} && ${q(result)}`, 'seeded Reader in filtered Discovery results');
    await page.click(result);
    await page.waitFor(`location.pathname === '${HERE}' && ${q(ROOT_SEND)}`, 'guest Reader SPA route');
    await page.waitFor(`${standing('anonymous')} && ${q('.vk-discussion-root')}`, 'populated discussion with a real guest session');
    check(await page.eval(`(async () => {
      const response = await fetch('${HERE}');
      const rendered = new DOMParser().parseFromString(await response.text(), 'text/html');
      return rendered.querySelector('#comments-mode')?.dataset.modeKind === 'open' &&
        rendered.querySelector('#comments-mode')?.hasAttribute('hidden') &&
        rendered.querySelector('#root-list')?.dataset.order === 'oldest-first' &&
        rendered.querySelector('#root-list')?.dataset.hasMore === 'false' &&
        !!rendered.querySelector('#root-composer-send') &&
        !rendered.querySelector('#reader-author-menu-trigger, #reader-owner, #discussion-mode-toggle, .vk-discussion-guest-banner, #root-composer-auth');
    })()`), '#328 initial SSR and hydrated guest share public policy and pagination facts');
    async function checkQuietOpen(send, viewer) {
      const facts = await page.eval(`(() => {
        const mode = ${q('#comments-mode')};
        const list = ${q('#root-list')};
        return {
          open: mode.dataset.modeKind === 'open',
          noRow: mode.getClientRects().length === 0,
          noAnnouncement: [...mode.querySelectorAll('[role=status]')].every(status => !status.textContent.trim()),
          quiet: !document.querySelector('.vk-discussion-guest-banner, .vk-discussion-mode__dot, .vk-discussion-order, .vk-discussion-tools-note, #feedback-region .vk-ui-list-end'),
          noToggle: !document.querySelector('#discussion-mode-toggle, #reader-owner, #reader-author-menu-trigger, #reader-author-menu [data-key="comments-mode"]'),
          order: list.dataset.order === 'oldest-first',
          complete: list.dataset.hasMore === 'false',
        };
      })()`);
      facts.axSend = await matchesAXButton(page, send, { name: 'Gửi' });
      check(Object.values(facts).every(Boolean), `#328 ${viewer} has quiet open, correct public mode/cursor and named Send (${JSON.stringify(facts)})`);
    }
    await checkQuietOpen(ROOT_SEND, 'guest');
    for (const theme of ['light', 'dark']) {
      for (const [width, height, scale] of [[1440, 900, 100], [390, 844, 100], [320, 800, 200]]) {
        await page.viewport(width, height);
        await page.eval(`document.documentElement.dataset.theme='${theme}'; document.documentElement.style.fontSize='${scale}%';
          document.querySelector('#feedback-heading').scrollIntoView()`);
        if (width === 390 && theme === 'light' && scale === 100) {
          const box = await page.eval(`(() => {
            const field = document.querySelector('#root-composer');
            const control = field.closest('.vk-ui-field__control');
            const style = getComputedStyle(field), shell = getComputedStyle(control);
            return {controlHeight: control.getBoundingClientRect().height, fieldHeight: field.getBoundingClientRect().height,
              minHeight: style.minHeight, height: style.height, lineHeight: style.lineHeight,
              padding: [style.paddingTop, style.paddingBottom], shellRows: shell.gridTemplateRows,
              fieldSizing: style.fieldSizing, boxSizing: style.boxSizing,
              fieldWidth: field.clientWidth, scrollWidth: field.scrollWidth, overflowX: style.overflowX};
          })()`);
          console.log('#722 compact box model ' + JSON.stringify(box));
          check(box.controlHeight === 64 && box.fieldHeight === 64,
            `#1157 empty root composer is 64 CSS px at 390/text100 (${JSON.stringify(box)})`);
          check(box.scrollWidth <= box.fieldWidth + 1 || box.overflowX === 'hidden',
            '#860 collapsed placeholder never produces a horizontal scrollbar');
          await fill(page, ROOT_EDITOR, 'Dòng một\nDòng hai\nDòng ba');
          const grown = await page.eval(`${q(ROOT_EDITOR)}.closest('.vk-ui-field__control').getBoundingClientRect().height`);
          await fill(page, ROOT_EDITOR, Array.from({length: 20}, (_, i) => 'Dòng ' + (i + 1)).join('\n'));
          const stress = await page.eval(`(() => { const e = ${q(ROOT_EDITOR)}, s = getComputedStyle(e); return {
            field: e.getBoundingClientRect().height, max: parseFloat(s.maxHeight), scroll: e.scrollHeight,
            text: e.value, overflow: document.documentElement.scrollWidth > innerWidth + 1 }; })()`);
          check(grown > box.controlHeight && stress.field <= stress.max + 1 && stress.scroll > stress.field &&
            stress.text.split('\n').length === 20 && !stress.overflow,
            `#722 composer grows, caps and retains multiline text (${JSON.stringify({grown, stress})})`);
          await fill(page, ROOT_EDITOR, '');
          await page.eval(`${q(ROOT_EDITOR)}.blur()`);
        }
        check(await page.eval("!document.querySelector('meta[name=vink-local-discussion-fixture], #discussion-refresh, #own-comments') && document.documentElement.scrollWidth <= innerWidth + 1"),
          `#328 guest discussion fits ${width} × ${height} in ${theme} at ${scale}%`);
        if (scale === 200) {
          check(await page.eval(`(() => {
            const field = ${q(ROOT_EDITOR)};
            const send = document.querySelector(${JSON.stringify(ROOT_SEND)});
            // #976: an idle composer clips Send; when shown it sits below the field.
            const sent = send.getBoundingClientRect();
            return getComputedStyle(field).overflowX !== 'hidden' && field.scrollWidth <= field.clientWidth + 1 &&
              (sent.width <= 1 || field.getBoundingClientRect().bottom <= sent.top + 1);
          })()`), '#860 enlarged placeholder wraps above the actions at the narrow measure');
        }
        await page.capture(`328-discussion-guest-${width}-${theme}-${scale}`, {
          boundary: 'real-app-postgres-guest-no-local-principal',
          requestedScene: { width, height, theme, scale }, skipSceneValidation: true,
        });
      }
    }
    await page.eval("delete document.documentElement.dataset.theme; document.documentElement.style.fontSize = ''");
    await page.viewport(1280, 844);
    await page.send('Page.bringToFront');

    const workWrite = captureRequest(page, 'PUT', `/api/v1/works/${WORK}/endorsement/me`);
    await page.waitFor(`${q('#endorse-work')}?.dataset.state === 'enabled'`, 'guest work endorsement intent');
    await page.click('#endorse-work');
    await page.waitFor(`${isOpen} && ${active('reader-auth-close')}`, 'work endorsement opens auth');
    check(await page.eval(`${q('#reader-auth-title')}.textContent === 'Đăng nhập để Thấm' && !document.body.textContent.includes('Cần đăng nhập để Thấm.')`), '#722 Thấm uses contextual auth without a permanent reminder');
    await page.capture('722-tham-auth-1280', {boundary:'real-auth-reader-guest'});
    await page.key('Escape');
    await page.waitFor(`!${isOpen} && ${active('endorse-work')}`, 'work endorsement returns focus');
    check(workWrite.count() === 0, '#722 guest Thấm never sends a write');
    workWrite.close();

    const saveWrite = captureRequest(page, 'PUT', '/api/v1/me/saved-works/' + WORK);
    await page.waitFor(`${q('#save-work')}?.getAttribute('aria-disabled') !== 'true' && ${q('#save-work')}`, 'guest can open Auth from Lưu');
    await page.click('#save-work');
    await page.waitFor(`${isOpen} && ${active('reader-auth-close')}`, 'Lưu opens the R3 login dialog');
    check((await snapshotAuthAction(page, '#password-login-submit')).icon === undefined &&
      await matchesAXButton(page, '#password-login-submit', { name: 'Đăng nhập' }),
      'R3.3 Reader save opens the shared login; its primary button carries no icon');
    check(await page.eval(`
      ${q('#reader-auth-title')}.textContent === 'Đăng nhập để lưu bài' &&
      ${q('#reader-auth-lead')}.textContent === 'Bạn có thể tìm lại bài trong mục Đã lưu của Tài khoản.' &&
      ${q(DIALOG)}.getAttribute('aria-describedby') === 'reader-auth-lead'
    `), '#559 Reader save keeps its contextual title and lead');
    const saveR3 = await checkAuthR31(page, check, 'Reader save desktop');
    await page.capture('reader-auth-save-1280-light-100', { boundary: 'real-reader-save-guest-r3', loginR3: saveR3 });
    await page.key('Escape');
    await page.waitFor(`!${isOpen} && ${active('save-work')}`, 'Escape returns focus to Lưu');
    await page.viewport(390, 844);
    await page.click('#save-work');
    await page.waitFor(`${isOpen} && ${active('reader-auth-close')}`, 'Lưu opens the mobile Auth sheet');
    check(await page.eval("!document.querySelector('#reader-auth #forgot-password, #reader-auth #password-recovery')"),
      '#329 default Reader deployment keeps recovery closed');
    const saveSheet = await checkAuthR31(page, check, 'Reader save 390/light/100');
    await page.capture('reader-auth-save-390-light-100', { boundary: 'real-reader-save-guest-r5', loginR3: saveSheet });
    await page.click('#reader-auth-close');
    await page.waitFor(`!${isOpen} && ${active('save-work')}`, 'Close returns focus to Lưu');
    await page.viewport(1280, 844);
    check(saveWrite.count() === 0, '#559 opening and dismissing Auth from Lưu does not save');
    saveWrite.close();

    // #976: a pointer reaches Gửi after focusing the idle field; pressing it keeps the editor's focus.
    await page.click(ROOT_EDITOR);
    await page.click(ROOT_SEND);
    await page.waitFor(isOpen, 'empty guest Send opens Auth');
    await page.key('Escape');
    await page.waitFor(`!${isOpen} && document.activeElement && document.activeElement !== document.body`, 'empty intent closes Auth');
    const focusOwner = await page.eval('document.activeElement.id || document.activeElement.className');
    console.log('#976 empty guest intent returned focus to:', focusOwner);
    check([ROOT_EDITOR.slice(1), ROOT_SEND.slice(1)].includes(focusOwner), '#976 empty intent returns focus to the composer (editor or Gửi)');
    await page.eval(`${q(ROOT_EDITOR)}.focus()`);
    await page.key('Enter');
    await page.typeAtEnd(ROOT_EDITOR, '  ');
    check(await page.eval(`!${isOpen} && ${enabled(ROOT_SEND)} && ${q(ROOT_EDITOR)}.value === ${JSON.stringify(WHITESPACE)} &&
      ${q(ROOT_SEND)}.classList.contains('vk-ui-button--tonal')`) && comments.count() === 0,
      '#809 only explicit Send opens Auth; focus, newline and whitespace send nothing');
    await fill(page, ROOT_EDITOR, ROOT_TEXT);
    // #1168: only an explicit Send commits the last syllable and opens guest Auth.
    await page.eval(`(() => {
      const field = ${q(ROOT_EDITOR)};
      field.setSelectionRange(field.value.length, field.value.length);
      field.addEventListener('compositionstart', () => { field.imePhase = 'composing'; }, {once:true});
      field.addEventListener('compositionend', () => {
        field.imePhase = (${isOpen}) ? 'auth-before-commit' : 'committed';
      }, {once:true});
    })()`);
    await page.send('Input.imeSetComposition', { text: 'đ', selectionStart: 1, selectionEnd: 1 });
    const intact = `${q(ROOT_EDITOR)}.value === ${JSON.stringify(ROOT_TEXT + 'đ')}`;
    check(await page.eval(`${q(ROOT_EDITOR)}.imePhase === 'composing' && ${intact} &&
      !(${isOpen}) && ${enabled(ROOT_SEND)}`) && comments.count() === 0,
      '#328 in-progress IME alone does not open Auth or send');
    await page.click(ROOT_SEND);
    await page.waitFor(`${isOpen} && ${active('reader-auth-close')}`, 'explicit Send opens guest Auth');
    check(await page.eval(`${q(ROOT_EDITOR)}.imePhase === 'committed' && ${intact}`) && comments.count() === 0,
      '#1168 Send commits Vietnamese before Auth and posts no guest comment');
    await page.key('Escape');
    await page.waitFor(`!(${isOpen}) && ${intact}`, 'closing Auth preserves the committed syllable');
    await fill(page, ROOT_EDITOR, ROOT_TEXT);
    await page.waitFor(enabled(ROOT_SEND), 'committed guest text enables Send');
    check(await page.eval(`!${isOpen} && ${q(ROOT_SEND)}.classList.contains('vk-ui-button--filled')`), '#328 typing valid text leaves the dialog closed until Send');
    await page.eval(`${q(ROOT_SEND)}.focus()`);
    await snapshot(page, ROOT_EDITOR, 'readerAuthRoot');
    await page.key('Enter');
    await page.waitFor(`${isOpen} && ${active('reader-auth-close')}`, 'open desktop dialog, initial focus is Close');
    const desktop = await page.eval(`(() => {
      const d = ${q(DIALOG)}, r = d.getBoundingClientRect();
      return { modal: d.matches(':modal'), center: (r.left+r.right)/2, viewport: innerWidth/2,
        heading: document.getElementById(d.getAttribute('aria-labelledby')).textContent.trim() };
    })()`);
    check(desktop.modal && Math.abs(desktop.center - desktop.viewport) <= 2 && desktop.heading === 'Đăng nhập để nhận xét', '#328 native desktop dialog, centered, same shared contextual form and name');
    const desktopR3 = await checkAuthR31(page, check, 'Reader comment desktop');
    await page.capture('reader-auth-1280-light-100', { boundary: 'real-auth-reader-guest-desktop', loginR3: desktopR3 });
    await page.key('Tab', 8); // Shift+Tab from the first stop wraps to the last action.
    check(await page.eval(active('use-registration')), '#328 Shift+Tab stays in modal on the last R3 action');
    await page.key('Tab');
    check(await page.eval(active('reader-auth-close')), '#328 Tab from the last action wraps to Close');
    await checkModeSwitches(page, check, 'Reader comment');
    // Reach terminal session recovery through the real Product dialog and shared lane.
    // An initially unresolved session can block Send before the dialog can be opened.
    const connection = { latency: 0, downloadThroughput: -1, uploadThroughput: -1 };
    await fill(page, '#password-login-username', 'reader.recheck');
    await fill(page, '#password-login-password', 'local browser fixture only');
    await page.send('Network.emulateNetworkConditions', { ...connection, offline: true });
    try {
      await page.click('#password-login-submit');
      await page.waitFor(`${q('#auth-session-retry')} && ${isOpen} &&
        ${q(DIALOG)}.innerText.includes('Chưa kiểm tra được phiên đăng nhập.')`,
        '#848 failed Reader session readback settles with retry in the dialog');
    } finally {
      await page.send('Network.emulateNetworkConditions', { ...connection, offline: false });
    }
    await page.click('#auth-session-retry');
    await page.waitFor(`!${q('#auth-session-retry')} && ${isOpen} && ${standing('anonymous')}`,
      '#848 Reader retry reads the session and keeps the dialog open for the guest');
    check(comments.count() === 0, '#848 Reader session recovery never submits the composer');
    await page.key('Escape');
    await page.waitFor(`!${isOpen} && ${active(ROOT_SEND.slice(1))}`, 'Escape returns to root trigger');
    check(await page.eval(preserved(ROOT_EDITOR, 'readerAuthRoot', ROOT_TEXT)), '#328 Escape preserves Reader, textarea identity, text, selection and window scroll');

    await page.key('Enter');
    await page.waitFor(isOpen, 'open before Back');
    await page.eval('history.back()');
    await page.waitFor(`!${isOpen} && ${active(ROOT_SEND.slice(1))}`, 'Back dismisses in-page overlay');
    await page.eval('new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
    const historyFacts = await page.eval(`(() => {
      const e = ${q(ROOT_EDITOR)}, previous = window.readerAuthRoot;
      return { path: location.pathname, y: scrollY, before: previous.y, same: e === previous.e,
        selection: [e.selectionStart, e.selectionEnd, e.selectionDirection] };
    })()`);
    check(await page.eval(`location.pathname === '${HERE}' && ${preserved(ROOT_EDITOR, 'readerAuthRoot', ROOT_TEXT)}`), `#328 Back keeps the same route, mounted draft, selection and scroll (${JSON.stringify(historyFacts)})`);

    await page.key('Enter');
    await page.waitFor(isOpen, 'open before trigger fallback');
    // DOM-only focus fixture: a trigger that cannot take focus after the dialog closes.
    await page.eval(`${q(ROOT_SEND)}.style.visibility = 'hidden'`);
    await page.key('Escape');
    await page.waitFor(`!${isOpen} && ${active(ROOT_EDITOR.slice(1))}`, 'unavailable Send returns focus to the native editor');
    await page.eval(`${q(ROOT_SEND)}.style.visibility = ''; ${q(ROOT_SEND)}.focus({preventScroll:true})`);

    // Reflow the actual native modal across both themes. Keep only representative PNGs.
    await page.key('Enter');
    await page.waitFor(`${isOpen} && ${active('reader-auth-close')}`, 'open Reader for the R3 reflow matrix');
    for (const [width, height] of [[320, 800], [390, 844], [834, 1112], [1440, 900]]) {
      await page.viewport(width, height);
      for (const theme of ['light', 'dark']) for (const scale of [100, 125, 200]) {
        await page.eval(`(async () => {
          document.documentElement.dataset.theme = '${theme}';
          document.documentElement.dataset.text = '${scale === 125 ? 125 : 100}';
          document.documentElement.style.fontSize = '${scale === 200 ? '200%' : ''}';
          await document.fonts.ready;
          await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
          const modal = document.querySelector('#reader-auth');
          const transitions = modal.getAnimations({ subtree: true }).filter(animation => animation instanceof CSSTransition);
          await Promise.all(transitions.map(transition => transition.finished.catch(() => {})));
        })()`);
        const loginR3 = await checkAuthR31(page, check, `Reader comment ${width}/${theme}/${scale}`);
        const capture = (width === 390 || width === 1440) && scale === 100 || width === 320 && theme === 'dark' && scale === 200;
        const scene = `${width}-${theme}-${scale}`;
        const captureMode = async (mode, facts) => {
          if (!capture || (!mode && width === 390 && theme === 'dark')) return;
          await page.eval("document.querySelector('#reader-auth').scrollTop = 0");
          await page.capture(`reader-auth-${mode}${scene}`, {
            boundary: 'real-auth-reader-guest-r31', textScale: scale, actionsR31: facts,
          });
        };
        await captureMode('', loginR3);
        await page.click('#use-registration');
        await page.waitFor(active('registration-address'), 'Reader registration mode');
        await captureMode('registration-', await checkAuthR31(page, check, `Reader comment ${scene}`, 'registration'));
        await page.click('#use-password');
        await page.waitFor(active('password-login-username'), 'Reader returns from registration');
        await page.click('#use-email-code');
        await page.waitFor(active('sign-in-address'), 'Reader email mode');
        await captureMode('email-', await checkAuthR31(page, check, `Reader comment ${scene}`, 'email'));
        await page.click('#use-password');
        await page.waitFor(active('password-login-username'), 'Reader returns from email');
      }
    }
    await page.eval("delete document.documentElement.dataset.text");
    await page.key('Escape');

    await page.viewport(390, 844);
    await page.eval(`document.documentElement.style.fontSize = ''; document.documentElement.dataset.theme = 'dark'; ${q(ROOT_SEND)}.focus();`);
    await page.key('Enter');
    await page.waitFor(isOpen, 'mobile sheet at reference viewport');
    check(await page.eval(`(() => {
      const r = ${q(DIALOG)}.getBoundingClientRect();
      return Math.abs(r.bottom-innerHeight) <= 1 && r.left === 0 && r.right === innerWidth;
    })()`), '#328 mobile sheet is pinned to the bottom edge at the approved 390×844 viewport');
    const mobileR3 = await checkAuthR31(page, check, 'Reader comment 390/dark/100');
    await page.capture('reader-auth-390-dark-100', { boundary: 'real-auth-reader-guest-reference-viewport', loginR3: mobileR3 });

    await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'forced-colors', value: 'active' }] });
    await page.key('Tab');
    const forcedPaint = await page.eval(`(() => {
      const user = document.querySelector('#password-login-username'), password = document.querySelector('#password-login-password');
      const paint = input => {
        const s = getComputedStyle(input);
        return { line: s.borderBottomWidth, style: s.borderBottomStyle, top: s.borderTopWidth,
          outline: s.outlineWidth, outlineStyle: s.outlineStyle };
      };
      return { active: document.activeElement === user, user: paint(user), password: paint(password) };
    })()`);
    check(forcedPaint.active && forcedPaint.user.line === '2px' && forcedPaint.user.outline === '2px' &&
      forcedPaint.user.outlineStyle === 'solid' && forcedPaint.password.line === '1px' && forcedPaint.password.outline === '0px' &&
      [forcedPaint.user, forcedPaint.password].every(p => p.style === 'solid' && p.top === '0px'),
      `#952 Reader forced colors keeps a bottom edge and distinct input focus (${JSON.stringify(forcedPaint)})`);
    await page.key('Tab');
    await page.key('Tab');
    check(await page.eval(`(() => {
      const reveal = document.querySelector('#password-login-password-reveal');
      const input = getComputedStyle(document.querySelector('#password-login-password'));
      return document.activeElement === reveal && getComputedStyle(reveal).outlineWidth === '2px' &&
        input.borderBottomWidth === '1px' && input.outlineWidth === '0px';
    })()`), '#559 password reveal owns its own focus perimeter in forced colors');
    await page.send('Emulation.setEmulatedMedia', { features: [] });
    await page.click('#reader-auth-close');

    await page.viewport(320, 800);
    await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'reduce' }] });
    await page.eval(`document.documentElement.style.fontSize='200%'; ${q(ROOT_SEND)}.focus();`);
    await page.key('Enter');
    await page.waitFor(`${isOpen} && ${active('reader-auth-close')}`, '320px/200% sheet starts at Close without scrolling past its title');
    const geometry = await page.eval(`(() => {
      const d = ${q(DIALOG)}, r = d.getBoundingClientRect(), title = ${q('#reader-auth-title')}.getBoundingClientRect();
      return d.scrollTop === 0 && d.scrollWidth <= d.clientWidth + 1 && getComputedStyle(d).overflowY === "auto" &&
        title.top >= r.top && title.bottom <= r.bottom && Math.abs(r.bottom - innerHeight) <= 1 &&
        matchMedia('(prefers-reduced-motion: reduce)').matches;
    })()`);
    check(geometry, '#328 320px/200%: heading first, scrollable vertically, no horizontal clipping, reduced motion');
    await page.capture('reader-auth-320-dark-200', { boundary: 'real-auth-reader-guest-narrow-200' });
    // Also shrink the height to exercise actual scrolling, not only the overflow style.
    await page.viewport(320, 500);
    check(await page.eval(`${q(DIALOG)}.scrollHeight > ${q(DIALOG)}.clientHeight`), '#328 short 200% viewport needs actual modal scrolling');
    const tabs = [];
    for (let i = 0; i < 8; i++) {
      await page.key('Tab');
      tabs.push(await page.eval('document.activeElement?.id'));
      if (tabs.at(-1) === 'use-registration') break;
    }
    const hit = await page.eval(`(() => {
      const el = ${q('#use-registration')}, r = el.getBoundingClientRect();
      return el.contains(document.elementFromPoint(r.x + r.width/2, r.y + r.height/2));
    })()`);
    check(hit && ['password-login-username', 'password-login-password', 'password-login-submit', 'use-email-code', 'use-registration'].every(id => tabs.includes(id)),
      `#328 320px/200%: form fields, primary and both alternatives reachable by Tab (${tabs.join(', ')})`);
    await page.capture('reader-auth-320-dark-200-end', { boundary: 'real-auth-reader-last-action-focused' });
    await page.key('Escape');

    await page.viewport(1280, 844);
    await page.eval("document.documentElement.style.fontSize = ''");
    await page.eval('new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
    await page.click('#reply-to-' + ROOT);
    await page.waitFor(`${q(REPLY_EDITOR)} && ${active(REPLY_EDITOR.slice(1))}`, 'root-specific reply composer has its initial focus');
    const replyHeight = await page.eval(`${q(REPLY_EDITOR)}.getBoundingClientRect().height`);
    check(replyHeight === 48, `#1157 empty reply field is 48 CSS px at default text size (got ${replyHeight})`);
    await page.typeAtEnd(REPLY_EDITOR, REPLY_TEXT);
    // Use the same pointer placement as click() before recording the viewport.
    await page.eval(`${q(REPLY_SEND)}.scrollIntoView({block:'center',behavior:'instant'})`);
    await page.eval('new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
    check(await page.eval(`!${isOpen} && ${enabled(REPLY_SEND)} && !${q(REPLY_EDITOR+'-auth')}`)
      && await matchesAXButton(page, REPLY_SEND, { name: 'Gửi' }) && comments.count() === 0,
      '#328 opening a reply and typing reaches the shared named Send without Auth or POST');
    const before = await snapshot(page, REPLY_EDITOR, 'readerAuthReply');
    const context = await page.eval(`(() => {
      const editor = ${q(REPLY_EDITOR)};
      const target = document.getElementById(editor.getAttribute('aria-describedby'));
      const byline = document.getElementById('comment-' + ${JSON.stringify(ROOT)}).querySelector('.vk-ui-byline__name');
      return {
        id: target?.id,
        label: target?.textContent.trim(),
        byline: byline.textContent.trim(),
        target: target?.closest('.vk-discussion-reply-target')?.dataset.target,
      };
    })()`);
    check(before.y > 0 && context.target === 'root' && context.label === 'Trả lời ' + context.byline,
      '#328 starting from a nonzero scroll position with the selected public root as reply target');
    await page.click(REPLY_SEND);
    await page.waitFor(isOpen, 'reply opens the shared Auth entry');
    await page.key('Escape');
    await page.waitFor(`!${isOpen} && ${active(REPLY_SEND.slice(1))}`, 'Escape returns to reply Send');
    check(await page.eval(preserved(REPLY_EDITOR, 'readerAuthReply', REPLY_TEXT)) && comments.count() === 0,
      '#328 reply Escape preserves scope, text and focus without posting');
    await page.key('Enter');
    await page.waitFor(isOpen, 'the same reply Send opens Auth again');
    const openScroll = await page.eval('({y:scrollY,maxY:document.scrollingElement.scrollHeight-innerHeight})');
    await page.click('#use-email-code');
    const address = `reader-context-${Date.now().toString(36)}@vi-du.vn`;
    await fill(page, '#sign-in-address', address);
    await page.click('#sign-in-send');
    await page.waitFor(`${q('#sign-in-digits')} && ${active('sign-in-digits')}`, 'F-11 real email challenge focuses the next field in the Reader overlay');
    const right = await mailedCode(args.outbox, address, seen);
    const wrong = String((Number(right) + 1) % 1000000).padStart(6, '0');
    await fill(page, '#sign-in-digits', wrong);
    await page.click('#sign-in-complete');
    await page.waitFor(`${q(DIALOG)}.textContent.includes('Mã chưa đúng')`, 'real wrong-code recovery');
    await page.eval('new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
    const afterError = await page.eval(`(() => {
      const e = ${q(REPLY_EDITOR)}, before = window.readerAuthReply, d = ${q(DIALOG)};
      return { same: e === before.e, sameReader: ${q('#reader-paper')} === before.reader,
        textSame: e.value === ${JSON.stringify(REPLY_TEXT)}, selection: [e.selectionStart, e.selectionEnd, e.selectionDirection],
        y: scrollY, beforeY: before.y, maxY: document.scrollingElement.scrollHeight-innerHeight,
        fixed: getComputedStyle(d).position, open: d.open };
    })()`);
    check(await page.eval(`${isOpen} && ${preserved(REPLY_EDITOR, 'readerAuthReply', REPLY_TEXT)}`) && comments.count() === 0,
      `#328 rejected Auth leaves the same mounted reply and its selection intact (scroll: ${JSON.stringify({ before, openScroll, afterError })})`);

    await fill(page, '#sign-in-digits', right);
    const late = await holdAnswer(page, 'POST', '/api/v1/auth/sign-in/complete');
    await page.click('#sign-in-complete');
    check(await late.held() === 200, '#328 holds the real successful email verification before browser delivery');
    check(await page.eval(`(() => {
      const button = ${q('#sign-in-complete')};
      const note = document.getElementById(button.getAttribute('aria-describedby'));
      return button.getAttribute('aria-busy') === 'true' && !!button.querySelector('.vk-ui-arc') &&
        note?.textContent.includes('Đang xác minh mã') && getComputedStyle(note).clipPath !== 'none';
    })()`), 'F-18 Reader uses the shared pending spinner with a visually hidden description');
    await page.click('#reader-auth-close');
    await page.waitFor(`!${isOpen} && ${active(REPLY_SEND.slice(1))}`, 'dismiss the live request; focus returns to the reply trigger');
    // Native dialog may restore focus synchronously, before the host restores scroll.
    // Let dismissal settle, then choose a stable focus target before delivering the ACK.
    await page.eval('new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
    check(await page.eval(preserved(REPLY_EDITOR, 'readerAuthReply', REPLY_TEXT)), '#328 close during Auth restores reply scroll, text, and selection');
    await page.eval(`${q(REPLY_EDITOR)}.focus({preventScroll:true})`);
    await late.finish(false, true);
    await page.waitFor(`${standing('needs_principal')} && ${enabled(REPLY_SEND)} && ${q(REPLY_SEND)}.textContent.trim() === 'Gửi'`, 'reconciled unbound session from a late real answer');
    const lateFacts = await page.eval(`({
      open: ${isOpen}, form: !!${q('#sign-in-digits')}, focus: document.activeElement?.id,
      private: !!${q('#own-comments')}, scroll: scrollY, preserved: ${preserved(REPLY_EDITOR, 'readerAuthReply', REPLY_TEXT)},
      beforeScroll: window.readerAuthReply.y, same: ${q(REPLY_EDITOR)} === window.readerAuthReply.e,
      selection: [${q(REPLY_EDITOR)}.selectionStart, ${q(REPLY_EDITOR)}.selectionEnd, ${q(REPLY_EDITOR)}.selectionDirection],
      textMatches: ${q(REPLY_EDITOR)}.value === ${JSON.stringify(REPLY_TEXT)}
    })`);
    check(confirmations.count() === 2 && comments.count() === 0 && !lateFacts.open && !lateFacts.form &&
      lateFacts.focus === REPLY_EDITOR.slice(1) && !lateFacts.private && lateFacts.preserved,
      `#328 late success neither reopens nor steals focus, sends nothing, and leaves the reply intact; unbound session cannot write (${JSON.stringify(lateFacts)})`);

    await page.eval(`${q(REPLY_SEND)}.focus({preventScroll:true})`);
    await page.key('Enter');
    await page.waitFor(`${isOpen} && ${q('#pen-name-form')}`, 'shared server-required pen-name form in the same dialog');
    const penName = 'Mây bên hiên';
    await fill(page, '#pen-name', penName);
    const penRequests = captureRequest(page, 'POST', '/api/v1/auth/principal');
    const bind = await holdAnswer(page, 'POST', '/api/v1/auth/principal');
    await page.click('#pen-name-save');
    check([200, 201].includes(await bind.held()) && await page.eval(isOpen) && comments.count() === 0,
      '#328 actual principal write alone does not close the overlay or send the comment');
    await bind.finish(false, true);
    await page.waitFor(`!${isOpen} && ${active(REPLY_EDITOR.slice(1))} && ${q(REPLY_EDITOR+'-send')}?.getAttribute('aria-disabled') !== 'true'`, 'confirmed owner returns to the original reply editor');
    const current = await account(page);
    const returned = await page.eval(`(() => {
      const e = ${q(REPLY_EDITOR)}, before = window.readerAuthReply;
      const sameRoot = ${q(ROOT_EDITOR)} === window.readerAuthRoot.e && ${q(ROOT_EDITOR)}.value === ${JSON.stringify(ROOT_TEXT)};
      const sameReply = ${preserved(REPLY_EDITOR, 'readerAuthReply', REPLY_TEXT, false)};
      const target = document.getElementById(e.getAttribute('aria-describedby'));
      const sameContext = target?.id === ${JSON.stringify(context.id)} &&
        target.textContent.trim() === ${JSON.stringify(context.label)} &&
        target.closest('.vk-discussion-reply-target')?.dataset.target === 'root';
      return { active: ${standing('active')}, sameRoot, sameReply, sameContext, beforeTop: before.top,
        top: e.getBoundingClientRect().top, scroll: scrollY, focus: document.activeElement?.id };
    })()`);
    check(current.status === 200 && current.body.display_name === penName && penRequests.count() === 1 &&
      comments.count() === 0 && returned.active && returned.sameRoot && returned.sameReply && returned.sameContext &&
      returned.focus === REPLY_EDITOR.slice(1) && Math.abs(returned.top - returned.beforeTop) <= 3,
      `#328 confirmed principal preserves both mounted editors, reply context, text, selection, focus and viewport anchor with zero comment POSTs (${JSON.stringify(returned)})`);
    await checkQuietOpen(REPLY_SEND, 'confirmed member');
    const posted = await holdAnswer(page, 'POST', DISCUSSION + '/comments');
    await page.click(REPLY_EDITOR+'-send');
    check(await posted.held() === 201 && comments.count() === 1, '#328 exactly one real comment POST only after explicitly pressing Gửi');
    await posted.finish(false, true);
    await page.waitFor(`${q('#own-comments')}?.textContent.includes(${JSON.stringify(REPLY_TEXT)})`, 'the explicit reply is visible only in own pending comments');
    check(await page.eval(`(() => {
      const stored = JSON.stringify([Object.entries(localStorage), Object.entries(sessionStorage), history.state, location.href]);
      return !stored.includes(${JSON.stringify(ROOT_TEXT.split('\n')[0])}) && !stored.includes(${JSON.stringify(REPLY_TEXT.split('\n')[0])});
    })()`) && page.errors.length === 0, '#328 no draft in browser storage or history and no console exceptions');
    await richDiscussion(page,{args,check,rootId:ROOT,workId:WORK,browserContextId});
    penRequests.close();
    confirmations.close();
    comments.close();
  } finally {
    await owner.cdp.send('Target.disposeBrowserContext', { browserContextId });
  }
}
