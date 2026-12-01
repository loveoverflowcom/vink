// Real author session, provider-only mock. The browser, App, Identity, worker, relay
// and receiver use the same scratch deployment throughout this journey.
import assert from 'node:assert/strict';
import { spawn, execFileSync } from 'node:child_process';
import { once } from 'node:events';
import { openSync, closeSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { enter, newDraft, pickFormTag } from './publication-author-smoke.mjs';
import { holdAnswer } from './auth-browser-network.mjs';

async function get(page, path) {
  return page.eval(`fetch(${JSON.stringify(path)}).then(async r => ({status:r.status, cache:r.headers.get('cache-control'), body:await r.json()}))`);
}

async function eventually(read, label) {
  const deadline = Date.now() + 45000;
  do {
    const value = await read();
    if (value) return value;
    await delay(250);
  } while (Date.now() < deadline);
  throw new Error(`timed out waiting for ${label}`);
}

function sql(connection, query) {
  const url = new URL(connection);
  const env = { PATH: process.env.PATH, PGHOST:url.hostname, PGPORT:url.port,
    PGDATABASE:url.pathname.slice(1), PGUSER:decodeURIComponent(url.username), PGPASSWORD:decodeURIComponent(url.password) };
  return execFileSync('psql', ['-XAt', '-v', 'ON_ERROR_STOP=1', '-c', query], { env, encoding:'utf8' }).trim();
}

function uuid(value) {
  assert.match(value, /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/);
  return value;
}

async function stop(child) {
  if (!child || child.exitCode !== null || child.signalCode !== null) return;
  const end = once(child, 'exit');
  child.kill('SIGTERM');
  const timer = setTimeout(() => child.kill('SIGKILL'), 8000);
  try { await end; } finally { clearTimeout(timer); }
}

async function reviewHeadings(page, exact) {
  const tags = await page.eval(`(() => ({title:document.querySelector('#desk-review-content article > .vk-ui-heading')?.tagName, message:document.querySelector('.vk-review-message > .vk-ui-heading')?.tagName}))()`);
  const {nodes} = await page.send('Accessibility.getFullAXTree');
  const heading = nodes.find(node => !node.ignored && node.role?.value === 'heading' && node.name?.value === 'Lời nhắn kiểm duyệt');
  const level = heading?.properties?.find(property => property.name === 'level')?.value?.value;
  console.log(`  heading outline ${exact ? 'exact' : 'Desk'}: ${JSON.stringify({tags, level})}`);
  assert.deepEqual(tags, exact ? {title:'H1', message:'H2'} : {title:'H3', message:'H4'});
  assert.equal(level, exact ? 2 : 4, 'message heading level reaches Chrome accessibility tree');
  if (exact) {
    const typography = await page.eval(`(() => {
      const current=document.querySelector('.vk-review-message > .vk-ui-heading');
      const original=document.createElement('h4'); original.className=current.className; original.textContent=current.textContent;
      current.parentElement.append(original);
      const style=element => { const s=getComputedStyle(element); return [s.fontFamily,s.fontSize,s.fontWeight,s.lineHeight]; };
      const result={current:style(current),original:style(original)}; original.remove(); return result;
    })()`);
    assert.deepEqual(typography.current, typography.original, 'exact h2 retains the previous h4 typography');
  }
}

async function reviewRecovery(page, base, path, reviewPath, message, label) {
  const held = await holdAnswer(page, 'GET', reviewPath);
  await page.goto(`${base}${path}`);
  assert.equal(await held.held(), 200, `${label}: authoritative review response was held`);
  await page.waitFor(`document.querySelector('#desk-review-content')?.innerText.includes('Đang tải chi tiết kiểm duyệt')`, `${label}: loading`);
  assert.equal(await page.eval(`Boolean(document.querySelector('#desk-review-content details'))`), false);
  assert.ok(!(await page.eval(`document.querySelector('#desk-review-content').innerText`)).includes('chưa có bản gửi'));
  await held.finish(true, true);
  await page.waitFor(`document.querySelector('#desk-review-content [role=alert]') && document.querySelector('#desk-review-retry')`, `${label}: recoverable error`);
  assert.equal(await page.eval(`Boolean(document.querySelector('#desk-review-content details'))`), false);
  assert.ok(!(await page.eval(`document.querySelector('#desk-review-content').innerText`)).includes('chưa có bản gửi'));
  await page.click('#desk-review-retry');
  await page.waitFor(`document.querySelector('#desk-review-content')?.innerText.includes(${JSON.stringify(message)})`, `${label}: retry restores the decision`);
  console.log(`  #706 ${label}: loading and error are not empty history; retry restores the decision`);
}

async function reflow(page, message, title, surface) {
  for (const theme of ['light','dark']) for (const width of [320,390,834,1440]) for (const scale of [100,150,200]) {
    await page.viewport(width, 900);
    await page.send('Emulation.setEmulatedMedia', {features:[{name:'prefers-color-scheme', value:theme}]});
    await page.eval(`document.documentElement.dataset.theme='${theme}'; document.documentElement.style.fontSize='${scale}%'`);
    const geometry = await page.eval(`new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(() => {
      const text = document.querySelector('.vk-notif-decision__reason p');
      const sheet = document.querySelector('#desk-review-content');
      const heading = sheet?.querySelector('article > .vk-ui-heading');
      const range = document.createRange(); range.selectNodeContents(heading);
      const lines = new Set([...range.getClientRects()].map(rect => Math.round(rect.top))).size;
      const painted = innerWidth === ${width} && matchMedia('(prefers-color-scheme: ${theme})').matches
        && Math.round(parseFloat(getComputedStyle(document.documentElement).fontSize) / 16 * 100) === ${scale};
      resolve({ painted, message:text?.innerText, clipped:text?.scrollWidth > text?.clientWidth+1,
        overflow:sheet?.scrollWidth > sheet?.clientWidth+1, title:heading?.textContent,
        titleClipped:heading?.scrollHeight > heading?.clientHeight+1, lines });
    })))`);
    if (geometry.overflow) {
      console.error(await page.eval(`[...document.querySelectorAll('#desk-review-content *')].filter(el =>
        el.getBoundingClientRect().right > document.querySelector('#desk-review-content').getBoundingClientRect().right + 1)
        .map(el => [el.tagName, el.className, Math.round(el.getBoundingClientRect().width)])`));
    }
    assert.deepEqual({...geometry, lines:undefined}, {painted:true, message, clipped:false, overflow:false, title, titleClipped:false, lines:undefined}, `${surface} ${width}/${theme}/${scale}`);
    if (width === 1440 && scale === 100) assert.ok(geometry.lines <= 2, `${surface} standard title wraps to at most two lines`);
  }
  await page.send('Emulation.setEmulatedMedia', {features:[]});
  await page.send('Emulation.clearDeviceMetricsOverride');
  await page.eval("delete document.documentElement.dataset.theme; document.documentElement.style.fontSize=''");
}

export async function evaluatorMessage(page, args, openPage) {
  const {base, state} = args;
  const ctx = {args, base, seen:new Set()};
  const appDb = process.env.DATABASE_URL;
  const receiverDb = process.env.VINK_E2E_RECEIVER_DB;
  const sockets = process.env.VINK_E2E_SOCKET_DIR;
  const uid = String(process.getuid());
  const ingest = join(sockets, 'ingest.sock');
  const common = { PATH:process.env.PATH, VINK_LOG_FORMAT:'text', VINK_PROFILE:'local' };
  const start = (bin, argv, env, label) => {
    const fd = openSync(join(dirname(state), label+'.log'), 'a', 0o600);
    try {
      const child = spawn(bin, argv, {env:{...common,...env}, stdio:['ignore',fd,fd]});
      console.log(`  ${label} pid=${child.pid}`);
      return child;
    } finally { closeSync(fd); }
  };
  const startReceiver = () => start(process.env.VINK_E2E_RECEIVER_BIN, ['serve'], {
    VINK_NOTIFICATIONS_DATABASE_URL:receiverDb, VINK_NOTIFICATIONS_INGEST_SOCKET:ingest,
    VINK_NOTIFICATIONS_INBOX_SOCKET:join(sockets,'inbox.sock'), VINK_NOTIFICATIONS_RELAY_UID:uid,
    VINK_NOTIFICATIONS_GATEWAY_UID:uid }, 'receiver');
  const startWorker = scenario => start(process.env.VINK_E2E_WORKER_BIN, [], {
    DATABASE_URL:appDb, VINK_NOTIFICATIONS_INGEST_SOCKET:ingest, VINK_NOTIFICATIONS_SERVER_UID:uid,
    ...(scenario ? {VINK_EVALUATOR:'mock', VINK_MOCK_EVALUATION_SCENARIO:scenario} : {}) }, 'worker');
  let receiver = startReceiver();
  let worker;
  try {
    await enter(page, ctx, `evaluator-${Date.now()}@vi-du.vn`, 'Tác giả thử nghiệm');
    const context = await page.cdp.send('Target.createBrowserContext', {disposeOnDetach:true});
    const other = await openPage(context.browserContextId);
    await enter(other, ctx, `autre-${Date.now()}@vi-du.vn`, 'Bạn đọc thử nghiệm');
    await page.send('Page.bringToFront');
    // A new author's Desk has no notification target until a decision actually exists.
    const emptyTitle = '[Mẫu] Chưa từng gửi kiểm duyệt';
    const emptyBody = 'Nội dung riêng của bản chưa gửi.';
    const emptyWork = uuid(await newDraft(page, base, emptyTitle, emptyBody));
    await pickFormTag(page);
    await page.click('#save');
    await page.waitStatus('saved');
    const emptyDraftPath = `/api/v1/drafts/${emptyWork}`;
    const emptyDraft = await eventually(async () => {
      const result = await get(page, emptyDraftPath);
      return result.status === 200 && result.body.title === emptyTitle && result.body.document?.source?.includes(emptyBody) && result.body;
    }, 'new draft saved');
    const emptyTags = await get(page, `${emptyDraftPath}/tags`);
    assert.equal(emptyTags.status, 200);
    const emptyReview = await get(page, `/api/v1/works/${emptyWork}/publication/review`);
    assert.equal(emptyReview.status, 200);
    assert.equal(emptyReview.body.state.revisions.length, 0);
    assert.equal(emptyReview.body.decisions.length, 0);
    const assertEmptyHistory = async label => {
      assert.equal(await page.eval(`Boolean(document.querySelector('#desk-review-content details, #desk-review-content .vk-review-history'))`), false, `${label}: no history DOM`);
      const {nodes} = await page.send('Accessibility.getFullAXTree');
      assert.ok(!nodes.some(n => !n.ignored && n.name?.value?.includes('Lịch sử kiểm duyệt')), `${label}: no history AX node`);
      console.log(`  #706 ${label}: no history DOM or AX node`);
    };
    await page.goto(`${base}/ban-viet?review=${emptyWork}`);
    await page.waitFor(`document.querySelector('#desk-review-content')?.innerText.includes('Tác phẩm này chưa có bản gửi để xem.')`, '#706 Desk with no revision');
    await assertEmptyHistory('no revision');
    const unsubmittedSnapshot = await page.eval(`fetch(${JSON.stringify(`/api/v1/works/${emptyWork}/snapshots`)}, {method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({command_key:crypto.randomUUID(),expected_draft_version:${emptyDraft.version},expected_metadata_version:${emptyTags.body.version}})}).then(async r => ({status:r.status, body:await r.json()}))`);
    assert.equal(unsubmittedSnapshot.status, 201);
    const onlyUnsubmitted = uuid(unsubmittedSnapshot.body.revision_id);
    const unsentReview = await get(page, `/api/v1/works/${emptyWork}/publication/review`);
    assert.equal(unsentReview.body.state.revisions.length, 1);
    assert.equal(unsentReview.body.state.revisions[0].revision_id, onlyUnsubmitted);
    assert.equal(unsentReview.body.state.revisions[0].moderation, 'unsubmitted');
    assert.equal(unsentReview.body.decisions.length, 0);
    await page.goto(`${base}/ban-viet?review=${emptyWork}`);
    await page.waitFor(`document.querySelector('#desk-review-content article')`, '#706 Desk with only an unsubmitted snapshot');
    await assertEmptyHistory('unsubmitted only');
    // A real uncertain worker result hands this revision to a human; it is not a verdict.
    const humanWork = uuid(await newDraft(page, base, '[Mẫu] Chờ người duyệt', 'Nội dung riêng chờ người duyệt.'));
    await pickFormTag(page);
    await page.waitFor("document.querySelector('#publication')?.dataset.phase === 'ready'", 'human review draft ready');
    await page.click('label:has(#audience-public)');
    await page.waitFor("document.querySelector('#publication-primary') && !document.querySelector('#publication-primary').disabled", 'human review submission available');
    await page.click('#publication-primary');
    await page.waitFor("document.querySelector('#publication')?.dataset.phase === 'reconciled'", 'human review submitted', 30000);
    worker = startWorker('needs_admin');
    const humanState = await eventually(async () => {
      const res = await get(page, `/api/v1/works/${humanWork}/publication/state`);
      return res.body.revisions?.[0]?.moderation === 'needs_admin' && res.body;
    }, 'worker routes uncertain result to human review');
    assert.ok(!humanState.pointer, 'needs_admin is not a public pointer');
    await stop(worker); worker = undefined;
    await page.goto(`${base}/ban-viet?review=${humanWork}`);
    await page.waitFor("document.querySelector('#desk-review-content')?.innerText.includes('Đã chuyển cho người duyệt')", '#706 needs_admin rendered in Desk');
    assert.equal(await page.eval("document.querySelector('#desk-review-content .vk-review-status')?.dataset.tone"), 'attention', 'needs_admin uses attention tone');
    assert.equal(await page.eval("Boolean(document.querySelector('#desk-review-content [id^=file-appeal]'))"), false, 'no appeal action for needs_admin');
    assert.ok(!(await page.eval("document.querySelector('#desk-review-content').innerText")).includes('uncertain'), 'no internal reason code shown');
    await page.capture('evaluator-needs-admin-desk');
    console.log('  #706 real uncertain worker: needs_admin, no public pointer or appeal action');
    for (const rejected of [false, true]) {
      const outcome = rejected ? 'rejected' : 'approved';
      const title = `[Mẫu] Quyết định ${outcome} – Hành trình trở về qua những miền ký ức của một người viết`;
      const body = `Nội dung riêng của bản gửi ${outcome}.`;
      const work = uuid(await newDraft(page, base, title, body));
      await pickFormTag(page);
      await page.waitFor("document.querySelector('#publication')?.dataset.phase === 'ready'", 'private draft state');
      await page.click('label:has(#audience-public)');
      await page.waitFor("document.querySelector('#publication-primary') && !document.querySelector('#publication-primary').disabled", 'submit available');
      await page.click('#publication-primary');
      await page.waitFor("document.querySelector('#publication')?.dataset.phase === 'reconciled'", 'submitted in Chrome', 30000);
      const statePath = `/api/v1/works/${work}/publication/state`;
      const pending = (await get(page, statePath)).body;
      const revision = uuid(pending.intent.revision_id);
      assert.equal(pending.revisions[0].moderation,'pending');
      assert.ok(!pending.pointer);
      await page.capture(`evaluator-${outcome}-before`);
      await page.goto(`${base}/ban-viet?review=${work}`);
      await page.waitFor("document.querySelector('#desk-review-content')?.innerText.includes('Đang chờ kiểm duyệt')", 'pending review in Desk');
      assert.equal(await page.eval("document.querySelector('#desk-review-content .vk-review-status')?.dataset.tone"), 'attention', 'pending uses attention tone');
      assert.equal(await page.eval("Boolean(document.querySelector('#desk-review-content [id^=file-appeal]'))"), false, 'pending has no appeal action');
      worker = startWorker(rejected ? 'reject' : null);
      const current = await eventually(async () => {
        const res = await get(page, statePath);
        return res.body.revisions?.[0]?.moderation === outcome && res.body;
      }, outcome);
      const row = current.revisions[0];
      const version = row.decision_version;
      assert.ok(Number.isSafeInteger(version) && version > 0);
      const message = sql(appDb, `SELECT h.evaluator_message FROM work_revision_decision_history h
        JOIN work_evaluation_jobs j ON j.id=h.evaluation_id AND j.revision_id=h.revision_id AND j.work_id=h.work_id
        WHERE h.work_id='${work}' AND h.revision_id='${revision}' AND h.decision_version=${version} AND j.state='applied'`);
      assert.equal(message, rejected
        ? 'Yêu cầu công khai đã bị từ chối theo kịch bản thử nghiệm. Kết quả này không đánh giá nội dung tác phẩm.'
        : 'Tác phẩm được duyệt tự động trong chế độ thử nghiệm.');
      assert.equal(row.reason_message, message);
      assert.equal(row.decision_reason, message);
      assert.equal(row.reason_code ?? null, rejected ? 'safety_policy' : null);
      assert.equal(current.pointer?.revision_id ?? null, rejected ? null : revision);
      const event = uuid(await eventually(() => sql(appDb, `SELECT e.id FROM notification_events e
        JOIN notification_deliveries d ON d.event_id=e.id WHERE e.event_type='work.moderation.decided'
        AND e.envelope::jsonb->'target'->>'revision_id'='${revision}' AND d.state='succeeded'`), 'relay acknowledgement'));
      const envelope = sql(appDb, `SELECT envelope FROM notification_events WHERE id='${event}'`);
      assert.ok(!envelope.includes(message) && !envelope.includes(body));
      const receipt = () => sql(receiverDb, `SELECT count(*) FROM ingestion_receipts WHERE event_id='${event}' AND effect='signal'`);
      assert.equal(receipt(),'1');
      const detailPath = `/api/v1/me/notifications/decisions/works/${work}/revisions/${revision}/${version}`;
      for (const path of [statePath, detailPath, `/api/v1/works/${work}/publication/review`]) {
        const hidden = await get(other,path);
        assert.equal(hidden.status,404);
        assert.equal(hidden.cache,'no-store');
        assert.ok(!JSON.stringify(hidden.body).includes(message));
      }
      const exact = await get(page, detailPath);
      assert.equal(exact.cache,'no-store');
      assert.equal(exact.body.reason.message,message);
      assert.equal(exact.body.reason.code,row.reason_code ?? null);
      const desk = (await get(page, `/api/v1/works/${work}/publication/review`)).body;
      assert.equal(desk.decisions.find(d => d.revision_id===revision && d.decision_version===version)?.reason_message,message);
      // Capture a newer immutable snapshot without submitting it for moderation.
      const draftPath = `/api/v1/drafts/${work}`;
      const draft = await get(page, draftPath);
      const tags = await get(page, `${draftPath}/tags`);
      assert.equal(draft.status, 200);
      assert.equal(tags.status, 200);
      const saved = await page.eval(`fetch(${JSON.stringify(draftPath)}, {method:'PUT',headers:{'Content-Type':'application/json'},body:JSON.stringify(${JSON.stringify({expected_version: draft.body.version, title: title + ' — bản chưa gửi', document: draft.body.document})})}).then(async r => ({status:r.status, body:await r.json()}))`);
      assert.equal(saved.status, 200, 'the author saves a distinct later draft');
      const snapshot = await page.eval(`fetch(${JSON.stringify(`/api/v1/works/${work}/snapshots`)}, {method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({command_key:crypto.randomUUID(),expected_draft_version:${saved.body.version},expected_metadata_version:${tags.body.version}})}).then(async r => ({status:r.status, body:await r.json()}))`);
      assert.equal(snapshot.status, 201, 'the author captures a later snapshot without submitting it');
      const unsent = uuid(snapshot.body.revision_id);
      const reviewAfterCapture = await get(page, `/api/v1/works/${work}/publication/review`);
      assert.equal(reviewAfterCapture.status, 200);
      assert.equal(reviewAfterCapture.body.state.revisions.find(item => item.revision_id === unsent)?.moderation, 'unsubmitted');
      assert.equal(reviewAfterCapture.body.decisions.some(item => item.revision_id === unsent), false);
      assert.ok(reviewAfterCapture.body.decisions.some(item => item.revision_id === revision && item.decision_version === version && item.reason_message === message));
      console.log('  #706 real newer unsubmitted snapshot has no decision and preserves the exact recorded decision');
      await page.goto(`${base}/ban-viet`);
      const trigger = `#desk-review-trigger-${work}`;
      await page.waitFor(`document.querySelector('${trigger}')`, 'work card in Desk');
      assert.ok(!(await page.eval('document.querySelector("main").innerText')).includes(message));
      await page.eval(`document.querySelector('${trigger}').focus()`);
      await page.key('Enter');
      await page.waitFor(`document.querySelector('#desk-review-content')?.innerText.includes(${JSON.stringify(message)})`, 'private Desk message');
      const keyboardFocus = await page.eval(`(() => { const dlg=document.querySelector('#desk-review'), title=document.querySelector('#desk-review-title'), style=getComputedStyle(title); return {modality:dlg.dataset.openModality, focused:document.activeElement===title, outline:style.outlineStyle, width:parseFloat(style.outlineWidth)}; })()`);
      assert.equal(keyboardFocus.modality, 'keyboard');
      assert.equal(keyboardFocus.focused, true);
      assert.equal(keyboardFocus.outline, 'solid');
      assert.ok(keyboardFocus.width >= 2, 'keyboard-opened title keeps a visible focus ring');
      await reviewHeadings(page, false);
      assert.equal(await page.eval("document.querySelector('#desk-review-content .vk-review-status')?.dataset.tone"), rejected ? 'error' : 'success');
      assert.ok(!(await page.eval("document.querySelector('#desk-review-content').innerText")).includes('safety_policy'), 'Desk hides internal reason code');
      assert.equal(await page.eval(`Boolean(document.querySelector('#desk-review-content details'))`), false, 'one decision has no empty history disclosure');
      let historyAX = await page.send('Accessibility.getFullAXTree');
      assert.ok(!historyAX.nodes.some(n => !n.ignored && n.name?.value?.includes('Lịch sử kiểm duyệt')), 'Desk exposes no empty history node to AX');
      assert.ok((await page.eval(`document.querySelector('#desk-review-content').innerText`)).includes('Quyết định lúc'), 'decision timestamp is labelled truthfully');
      await page.capture(`evaluator-${outcome}-desk`);
      await reflow(page,message,title,'Desk');
      await page.key('Escape');
      await page.waitFor(`location.search === '' && document.activeElement?.matches('${trigger}')`, 'Escape restores work card focus');
      await page.click(trigger);
      await page.waitFor(`document.querySelector('#desk-review[open] #desk-review-content')?.innerText.includes(${JSON.stringify(message)})`, 'pointer opens the same revision');
      const pointerFocus = await page.eval(`(() => { const dlg=document.querySelector('#desk-review'); const title=document.querySelector('#desk-review-title'); return {modality:dlg.dataset.openModality, outline:getComputedStyle(title).outlineStyle}; })()`);
      assert.deepEqual(pointerFocus, {modality:'pointer', outline:'none'}, 'pointer-opened title has no input-like ring');
      await page.capture(`evaluator-${outcome}-desk-pointer`);
      await page.viewport(1280, 900);
      await page.send('Input.dispatchMouseEvent', {type:'mousePressed',button:'left',clickCount:1,x:1,y:1});
      await page.send('Input.dispatchMouseEvent', {type:'mouseReleased',button:'left',clickCount:1,x:1,y:1});
      assert.ok(await page.eval(`document.querySelector('#desk-review')?.open && document.querySelector('#desk-review').dataset.dismiss === 'escape'`), 'outside click respects the dialog Escape-only dismissal policy');
      await page.eval(`(() => { const host=document.createElement('div'); host.id='test-hidden-focusables'; host.innerHTML='<button hidden tabindex="0">hidden fixture</button><button style="visibility:hidden" tabindex="0">invisible fixture</button><span inert><button tabindex="0">inert fixture</button></span><button disabled tabindex="0">disabled fixture</button>'; document.querySelector('#desk-review .vk-ui-dialog__content').append(host); })()`);
      await page.eval(`document.querySelector('#desk-review-title').focus()`);
      await page.key('Tab', 8);
      assert.ok(await page.eval(`document.querySelector('#desk-review').contains(document.activeElement) && !document.querySelector('#test-hidden-focusables').contains(document.activeElement)`), 'reverse Tab wraps to a visible, enabled, non-inert action');
      await page.key('Tab');
      assert.equal(await page.eval(`document.activeElement?.id`), 'desk-review-close', 'Tab wraps from the last available action to the close button');
      await page.eval(`document.querySelector('#test-hidden-focusables').remove()`);
      if (!rejected) {
        await page.eval(`document.querySelectorAll('#desk-review .vk-ui-dialog__header-action, #desk-review .vk-ui-dialog__content, #desk-review .vk-ui-dialog__actions').forEach(element => element.setAttribute('inert', '')); document.querySelector('#desk-review-title').focus()`);
        await page.key('Tab');
        assert.equal(await page.eval(`document.activeElement?.id`), 'desk-review-title', 'a modal with no available actions keeps focus at its title');
        await page.eval(`document.querySelectorAll('#desk-review .vk-ui-dialog__header-action, #desk-review .vk-ui-dialog__content, #desk-review .vk-ui-dialog__actions').forEach(element => element.removeAttribute('inert'))`);
      }
      await page.key('Escape');
      await page.waitFor(`location.search === '' && document.activeElement?.matches('${trigger}')`, 'pointer-opened dialog restores work card focus');
      await page.click(trigger);
      await page.waitFor(`document.querySelector('#desk-review[open] #desk-review-content')?.innerText.includes(${JSON.stringify(message)})`, 'Desk review reopens for history Back');
      await page.eval('history.back()');
      await page.waitFor(`location.search === '' && document.activeElement?.matches('${trigger}')`, 'browser Back closes review and restores row focus');
      if (rejected) {
        const focusedTitle = () => page.eval(`(() => {
          const dialog = document.querySelector('#desk-review');
          const title = document.querySelector('#desk-review-title');
          return {modality:dialog.dataset.openModality, focused:document.activeElement === title,
            outline:getComputedStyle(title).outlineStyle};
        })()`);
        await page.eval('history.forward()');
        await page.waitFor("document.querySelector('#desk-review')?.open", 'Forward reopens the review route without a pointer activation');
        assert.deepEqual(await focusedTitle(), {modality:'keyboard', focused:true, outline:'solid'}, 'Forward does not inherit the earlier pointer activation');
        await page.eval('history.back()');
        await page.waitFor(`location.search === '' && document.activeElement?.matches('${trigger}')`, 'Back restores the row again');
        await page.eval(`(() => {
          const button = document.querySelector('${trigger}');
          for (const type of ['pointerdown', 'pointercancel']) {
            button.dispatchEvent(new PointerEvent(type, {pointerType:'touch', bubbles:true}));
          }
          button.click();
        })()`);
        await page.waitFor("document.querySelector('#desk-review')?.open", 'DOM activation opens the review after an abandoned pointer gesture');
        assert.deepEqual(await focusedTitle(), {modality:'keyboard', focused:true, outline:'solid'}, 'DOM activation does not inherit an abandoned pointer gesture');
        await page.key('Escape');
        await page.waitFor(`location.search === '' && document.activeElement?.matches('${trigger}')`, 'Escape returns focus after DOM activation');
        await page.key('Enter');
        await page.waitFor("document.querySelector('#desk-review')?.open", 'keyboard reopens the review after Back and Escape');
        assert.deepEqual(await focusedTitle(), {modality:'keyboard', focused:true, outline:'solid'}, 'Enter keeps title focus and its visible cue');
      }
      await page.goto(`${base}/thong-bao`);
      const link = `main .vk-notif-row__link[href*="review=${work}"][href*="revision=${revision}"][href*="decision=${version}"]`;
      await page.waitFor(`document.querySelector(${JSON.stringify(link)})`, 'real receiver row in inbox');
      assert.ok(!(await page.eval('document.querySelector("main").innerText')).includes(message));
      await page.eval(`document.querySelector(${JSON.stringify(link)}).focus()`);
      await page.key('Enter');
      await page.waitFor(`document.querySelector('.vk-notif-decision__reason p')?.innerText === ${JSON.stringify(message)}`, 'exact decision message');
      await reviewHeadings(page, true);
      assert.equal(await page.eval("document.querySelector('#desk-review-content .vk-review-status')?.dataset.tone"), rejected ? 'error' : 'success');
      assert.ok(!(await page.eval("document.querySelector('#desk-review-content').innerText")).includes('safety_policy'), 'exact hides internal reason code');
      assert.equal(await page.eval(`Boolean(document.querySelector('#desk-review-content details'))`), false, 'exact decision has no history for an unsubmitted snapshot');
      historyAX = await page.send('Accessibility.getFullAXTree');
      assert.ok(!historyAX.nodes.some(n => !n.ignored && n.name?.value?.includes('Lịch sử kiểm duyệt')), 'exact decision exposes no empty history node to AX');
      await page.capture(`evaluator-${outcome}-detail`);
      const {nodes} = await page.send('Accessibility.getFullAXTree');
      assert.ok(nodes.some(n => !n.ignored && n.name?.value === message), 'message in Chrome accessibility tree');
      await reflow(page,message,title,'exact');
      if (rejected) {
        const reviewPath = `/api/v1/works/${work}/publication/review`;
        await reviewRecovery(page, base, `/ban-viet?review=${work}`, reviewPath, message, 'Desk');
        await reviewRecovery(page, base, `/ban-viet?review=${work}&revision=${revision}&decision=${version}`, reviewPath, message, 'exact decision');
      }
      const pub = await fetch(`${base}/api/v1/works/${work}/publication`);
      assert.equal(pub.status,rejected ? 404 : 200);
      if (!rejected) {
        assert.equal((await pub.json()).revision_id,revision);
        await page.goto(`${base}/tac-pham/${work}`);
        await page.waitFor(`document.querySelector('main')?.innerText.includes(${JSON.stringify(body)})`, 'public Reader reads approved text');
        assert.ok(!(await page.eval('document.body.innerText')).includes(message));
      }
      await stop(worker); worker = undefined;
      await stop(receiver); receiver = startReceiver();
      await eventually(async () => (await get(page, '/api/v1/me/notifications?limit=20')).body.items?.some(i => i.target?.revision_id === revision), 'inbox after receiver restart');
      assert.equal((await get(page, detailPath)).body.reason.message,message);
      assert.equal(receipt(),'1');
      assert.equal(sql(receiverDb,`SELECT count(*) FROM notification_groups WHERE work_id='${work}'`),'1');
      console.log(JSON.stringify({work, revision, version, outcome, event, message, receiptCount:1, groups:1, matrix:24}));
      if (!rejected) {
        // Submit the previously captured snapshot normally; a rejected newer revision must
        // not displace the already-public approved revision or inherit its decision.
        const beforeResubmit = (await get(page, statePath)).body;
        const submitNew = await page.eval(`fetch(${JSON.stringify(`/api/v1/works/${work}/publication/request-public`)}, {method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({command_key:crypto.randomUUID(),revision_id:${JSON.stringify(unsent)},expected_generation:${beforeResubmit.generation}})}).then(async r => ({status:r.status, body:await r.json()}))`);
        assert.equal(submitNew.status, 200);
        worker = startWorker('reject');
        const newer = await eventually(async () => {
          const res = await get(page, statePath);
          return res.body.revisions?.find(item => item.revision_id === unsent)?.moderation === 'rejected' && res.body;
        }, 'newer revision rejected');
        const newerRow = newer.revisions.find(item => item.revision_id === unsent);
        assert.equal(newer.pointer?.revision_id, revision, 'R1 remains public when R2 is rejected');
        assert.equal(newerRow.reason_message, 'Yêu cầu công khai đã bị từ chối theo kịch bản thử nghiệm. Kết quả này không đánh giá nội dung tác phẩm.');
        await page.goto(`${base}/ban-viet?review=${work}`);
        await page.waitFor(`document.querySelector('#desk-review-content details summary')`, 'R1 review with newer decision in history');
        const deskText = await page.eval("document.querySelector('#desk-review-content').innerText");
        assert.ok(deskText.includes(newerRow.reason_message), 'Desk shows the persisted R2 rejection message');
        assert.ok(deskText.includes('Một phiên bản khác của tác phẩm vẫn đang công khai.'), 'Desk distinguishes R1 public from R2 rejected');
        assert.equal(await page.eval("document.querySelector('#desk-review-content .vk-review-status')?.dataset.tone"), 'error');
        assert.ok(await page.eval("Boolean(document.querySelector('#desk-review-content [id^=file-appeal]'))"));
        await page.click('#desk-review-content details summary');
        assert.ok((await page.eval("document.querySelector('#desk-review-content details').innerText")).includes('Đang công khai.'), 'history identifies R1 as public');
        const newerDetail = `/api/v1/me/notifications/decisions/works/${work}/revisions/${unsent}/${newerRow.decision_version}`;
        await eventually(async () => (await get(page, newerDetail)).status === 200, 'exact rejected decision is available');
        await eventually(async () => (await get(page, '/api/v1/me/notifications?limit=20')).body.items?.some(i => i.target?.revision_id === unsent), 'newer rejected notification delivered');
        await page.goto(`${base}/thong-bao`);
        const newerLink = `main .vk-notif-row__link[href*="review=${work}"][href*="revision=${unsent}"][href*="decision=${newerRow.decision_version}"]`;
        await page.waitFor(`document.querySelector(${JSON.stringify(newerLink)})`, 'newer rejected notification row');
        await page.click(newerLink);
        await page.waitFor(`document.querySelector('#desk-review-content')?.innerText.includes(${JSON.stringify(newerRow.reason_message)})`, 'exact newer rejected revision');
        assert.ok((await page.eval("document.querySelector('#desk-review-content').innerText")).includes('Một phiên bản khác của tác phẩm vẫn đang công khai.'));
        assert.equal(await page.eval("document.querySelector('#desk-review-content .vk-review-status')?.dataset.tone"), 'error');
        assert.ok(await page.eval("Boolean(document.querySelector('#desk-review-content [id^=file-appeal]'))"));
        await page.capture('evaluator-r1-public-r2-rejected-exact');
        await stop(worker); worker = undefined;
        console.log('  #706 R1 remains public after real R2 rejection; Desk and exact preserve R2 decision');
      }
    }
  } finally {
    await stop(worker);
    await stop(receiver);
  }
}
