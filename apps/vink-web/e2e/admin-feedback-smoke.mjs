// Real-stack Chromium verification for Issue #881 (Vink Admin Phản hồi: Staff feedback lane and
// Moderator-escalated content reports) against live `vink-app`, `vink-identity`, the loopback
// `admin-host` and a dedicated scratch PostgreSQL (`vink_admin_feedback_scratch_web`).
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { Wire, call, post, enter, enterAdmin } from './publication-author-smoke.mjs';
import { setInput, staffSignInFull, submitPublicWork } from './admin-moderation-smoke.mjs';

const frame = (page) => page.eval('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');

async function checkNoOverflow(page, label, check) {
  for (const width of [390, 1440]) {
    await page.viewport(width, 844);
    await frame(page);
    const fits = await page.eval(`innerWidth === ${width} && document.documentElement.scrollWidth <= innerWidth`);
    check(fits, `#881 ${label} fits without horizontal overflow at ${width}px`);
  }
  await page.viewport(1440, 900);
}

const summaryReady = (tab) =>
  `document.querySelector('#fb-tab-${tab}')?.getAttribute('aria-selected') === 'true' && ` +
  "/^(Không có|Đã tải)/.test(document.querySelector('#fb-summary')?.textContent.trim() ?? '')";

async function openDialog(page, button) {
  await page.click(button);
  await page.waitFor("Boolean(document.querySelector('#fb-resolve-dialog')?.open)", `${button} opens the resolve dialog`);
  await frame(page);
}

async function report(page, body) {
  const res = await post(page, '/api/v1/reports', body);
  assert.equal(res.status, 200, `report submission ${JSON.stringify(res.body)}`);
  return res.body.report_id;
}

export async function adminFeedbackPhase(page, { args, check, openPage }) {
  if (!args.outbox) throw new Error('phase admin-feedback needs --outbox');
  if (!process.env.VINK_E2E_APP_BIN) throw new Error('phase admin-feedback needs VINK_E2E_APP_BIN');
  const base = args.base;
  const origin = process.env.VINK_STAFF_ORIGIN;
  const app = process.env.VINK_E2E_APP_BIN;
  const ctx = { args, base, seen: new Set() };
  const stamp = Date.now().toString(36);
  const author = page;
  console.log('Vink Admin Phản hồi (#881, real API + PostgreSQL):');

  const context = async () => (await page.cdp.send('Target.createBrowserContext', { disposeOnDetach: false })).browserContextId;
  const [admin1Ctx, admin2Ctx, modCtx, reporterCtx] = [await context(), await context(), await context(), await context()];
  const admin1Product = await openPage(admin1Ctx);
  const staff = await openPage(admin1Ctx);
  const admin2Product = await openPage(admin2Ctx);
  const staff2 = await openPage(admin2Ctx);
  const mod = await openPage(modCtx);
  const reporter = await openPage(reporterCtx);

  const principalAuthor = await enter(author, ctx, `tac-gia-881-${stamp}@vi-du.vn`, 'Tác giả 881 [Mẫu]');
  const { principal: principalAdmin1, staff: admin1Account } = await enterAdmin(admin1Product, ctx, `quan-tri-mot-881-${stamp}@vi-du.vn`, 'Quản trị Một 881 [Mẫu]');
  const { principal: principalAdmin2, staff: admin2Account } = await enterAdmin(admin2Product, ctx, `quan-tri-hai-881-${stamp}@vi-du.vn`, 'Quản trị Hai 881 [Mẫu]');
  const principalMod = await enter(mod, ctx, `nguoi-duyet-881-${stamp}@vi-du.vn`, 'Người duyệt 881 [Mẫu]');
  const principalReporter = await enter(reporter, ctx, `nguoi-bao-881-${stamp}@vi-du.vn`, 'Người báo 881 [Mẫu]');
  assert.equal(new Set([principalAuthor, principalAdmin1, principalAdmin2, principalMod, principalReporter]).size, 5, 'five isolated principals');

  execFileSync(app, ['admin', 'add', principalAdmin1, 'verify web #881 admin 1'], { env: process.env, stdio: 'pipe' });
  execFileSync(app, ['admin', 'add', principalAdmin2, 'verify web #881 admin 2'], { env: process.env, stdio: 'pipe' });
  execFileSync(app, ['moderator', 'appoint', principalMod, 'never', 'verify web #881 moderator'], { env: process.env, stdio: 'pipe' });

  await staff.viewport(1440, 900);
  await staff.goto(origin + '/phan-hoi');
  await staffSignInFull(staff, admin1Account, ctx, 'staff1');
  await staff2.viewport(1440, 900);
  await staff2.goto(origin + '/phan-hoi');
  await staffSignInFull(staff2, admin2Account, ctx, 'staff2');

  // ---- AC-04 (part): empty lane, failed read with retry ------------------------------------
  await staff.goto(origin + '/phan-hoi');
  await staff.waitFor(summaryReady('feedback'), 'feedback lane loaded');
  check(
    await staff.eval("document.querySelector('#fb-results')?.textContent.includes('Hộp phản hồi đang trống')"),
    '#881 AC-04: an empty feedback lane shows its empty state',
  );

  // ---- Seed: two private feedback items, one from Admin Một, one escalated work report -------
  const secret = `Email cũ của tôi bị lộ ở trang hồ sơ ${stamp}`;
  const f1 = await report(reporter, { kind: 'account_privacy_tech', target_id: null, reason: 'privacy', details: secret, command_key: `f1-${stamp}` });
  const f2 = await report(reporter, { kind: 'account_privacy_tech', target_id: null, reason: 'technical', details: 'Trang Bàn viết tải chậm.', command_key: `f2-${stamp}` });
  const f3 = await report(admin1Product, { kind: 'account_privacy_tech', target_id: null, reason: 'account', details: 'Admin Một tự gửi phản hồi.', command_key: `f3-${stamp}` });

  const auto = await call(staff, '/api/v1/staff/moderation/automation');
  if (auto.body.mode !== 'paused') {
    const paused = await post(staff, '/api/v1/staff/moderation/automation/mode', { expected_version: auto.body.version, mode: 'paused', reason: 'verify #881 pause automation' });
    assert.equal(paused.status, 200);
  }
  const { workId, revisionId } = await submitPublicWork(author, base, `[Mẫu] Phản hồi #881 ${stamp}`, 'Khổ thơ bị báo cáo #881.\n\nCó dấu ỹ ỷ ữ.');
  const workQueue = await call(mod, '/api/v1/moderation/works/queue');
  const workCase = workQueue.body.find((c) => c.work_id === workId && c.revision_id === revisionId);
  const claimed = await post(mod, `/api/v1/moderation/works/cases/${workCase.id}/claim`, { expected_version: workCase.version });
  const approved = await post(mod, `/api/v1/moderation/works/cases/${workCase.id}/conclude`, { expected_version: claimed.body.version, verdict: 'approved', reason: 'Duyệt để kiểm thử báo cáo #881.' });
  assert.equal(approved.status, 200, 'moderator approves the reported work');
  const workReport = await report(reporter, { kind: 'content_work', target_id: workId, reason: 'spam', details: 'Bài này lặp lại quảng cáo.', command_key: `w-${stamp}` });
  const productQueue = await call(mod, '/api/v1/moderation/reports');
  const productItem = productQueue.body.items.find((r) => r.report_id === workReport);
  assert.ok(productItem, 'moderator sees the content report');
  const escalated = await post(mod, `/api/v1/moderation/reports/${workReport}/resolve`, {
    expected_version: productItem.version, disposition: 'escalated', reason: 'Cần Admin xem thêm #881', related_decision_version: null,
  });
  assert.equal(escalated.status, 200, `moderator escalates ${JSON.stringify(escalated.body)}`);

  // Retry after a failed first read keeps the lane and loads it.
  const listWire = new Wire(staff);
  await listWire.enable(['*/api/v1/staff/feedback*']);
  listWire.failBefore = { method: 'GET', suffix: '/api/v1/staff/feedback' };
  await staff.click('#fb-reload');
  await staff.waitFor("document.querySelector('#fb-summary')?.textContent.includes('Chưa tải được')", 'failed lane read');
  const retried = await staff.eval(`(() => { const b = [...document.querySelectorAll('#fb-results button')].find(b => b.textContent.includes('Thử lại')); b?.click(); return Boolean(b); })()`);
  check(retried, '#881 AC-04: a failed lane read offers Thử lại');
  await staff.waitFor(`Boolean(document.getElementById('fb-item-${f1}')) && Boolean(document.getElementById('fb-item-${f2}'))`, 'retry loads the feedback lane');
  check(
    listWire.responses.some((r) => r.path === '/api/v1/staff/feedback' && r.contentType === 'application/protobuf' && r.cache === 'no-store'),
    '#881 AC-01: the feedback lane negotiates application/protobuf with no-store',
  );
  await listWire.close();

  // ---- AC-01: two lanes, privacy in the list, Back keeps tab/row/focus ------------------------
  const listText = await staff.eval("document.querySelector('#fb-list')?.textContent ?? ''");
  check(!listText.includes(secret) && !listText.includes(principalReporter), '#881 AC-01: the inbox shows neither the reporter nor their words');
  check(
    !(await staff.eval(`Boolean(document.getElementById('fb-item-${workReport}'))`)),
    '#881 AC-01: the feedback lane does not list escalated content reports',
  );
  await checkNoOverflow(staff, '/phan-hoi', check);
  await staff.click('#fb-tab-escalated');
  await staff.waitFor(summaryReady('escalated'), 'escalated lane loaded');
  check(
    await staff.eval(`Boolean(document.getElementById('fb-item-${workReport}')) && !document.getElementById('fb-item-${f1}')`),
    '#881 AC-01: the escalated lane lists only the escalated content report',
  );
  await staff.click('#fb-status-actioned');
  await staff.waitFor(`!document.getElementById('fb-item-${workReport}') && document.querySelector('#fb-summary')?.textContent.includes('lọc trong trang đã tải')`, 'status filter is scoped to loaded rows');
  await staff.click('#fb-status-all');
  await staff.waitFor(`Boolean(document.getElementById('fb-item-${workReport}'))`, 'status filter cleared');

  await staff.click(`#fb-item-${workReport}`);
  await staff.waitFor(
    `location.pathname === '/phan-hoi/bao-cao/${workReport}' && document.querySelector('#fb-escalation')?.textContent.includes('Cần Admin xem thêm #881')`,
    'escalated report detail shows the Moderator reason',
  );
  check(
    await staff.eval(`document.querySelector('#fb-escalation')?.textContent.includes('grant=') && document.querySelector('#fb-details-body')?.textContent.includes('lặp lại quảng cáo')`),
    '#881 AC-02: escalation shows the Moderator grant and the reporter details',
  );
  await checkNoOverflow(staff, '/phan-hoi/bao-cao/:report_id', check);
  await staff.eval('history.back()');
  await staff.waitFor(
    `location.pathname === '/phan-hoi' && document.querySelector('#fb-tab-escalated')?.getAttribute('aria-selected') === 'true' && document.activeElement?.id === 'fb-item-${workReport}'`,
    'Back restores the escalated tab and focuses the opened row',
  );
  check(true, '#881 AC-01: Back keeps lane, page and focus');

  // ---- AC-02: related decision must be a recorded action; mismatch keeps the dialog open -----
  await staff.click(`#fb-item-${workReport}`);
  await staff.waitFor("document.querySelector('#fb-candidates')?.dataset.count === '0'", 'no recorded decision yet');
  await openDialog(staff, '#fb-action-actioned');
  await setInput(staff, '#fb-resolve-reason', 'Đã gỡ bản công khai vi phạm.');
  await setInput(staff, '#fb-resolve-related', '99');
  await staff.click('#fb-resolve-confirm');
  await staff.waitFor(
    "Boolean(document.querySelector('#fb-resolve-dialog')?.open) && document.querySelector('#fb-resolve-error')?.textContent.includes('không khớp')",
    'report_decision_mismatch keeps the dialog open with the reason',
  );
  check(true, '#881 AC-03: report_decision_mismatch lets the Admin pick another decision');
  await staff.click('#fb-resolve-cancel');

  const postReview = await call(staff, `/api/v1/staff/moderation/works/${workId}/post-review`);
  assert.equal(postReview.status, 200, 'post-review readable');
  const unpublished = await post(staff, `/api/v1/staff/moderation/works/${workId}/unpublish`, {
    expected_revision_id: postReview.body.expected_revision_id,
    expected_decision_version: postReview.body.expected_decision_version,
    reason: 'Hậu kiểm rút bản công khai sau báo cáo #881.',
  });
  assert.equal(unpublished.status, 200, `unpublish ${JSON.stringify(unpublished.body)}`);
  const decisionVersion = unpublished.body.decision_version ?? postReview.body.expected_decision_version + 1;

  await staff.click('#fb-reload-detail');
  await staff.waitFor("document.querySelector('#fb-candidates')?.dataset.count === '1'", 'the withdrawal is offered as the related decision');
  await openDialog(staff, '#fb-action-actioned');
  check(
    await staff.eval(`document.querySelector('#fb-resolve-related')?.value === '${decisionVersion}'`),
    '#881 AC-02: the recorded withdrawal is preselected as the related decision',
  );
  await setInput(staff, '#fb-resolve-reason', 'Đã gỡ bản công khai vi phạm.');
  await staff.click('#fb-resolve-confirm');
  await staff.waitFor(
    `document.querySelector('#fb-status')?.dataset.fbStatus === 'actioned' && document.querySelector('#fb-resolution')?.textContent.includes('v${decisionVersion}')`,
    'escalated report actioned with the related decision',
  );
  const settledWork = await call(staff, `/api/v1/staff/moderation/reports/${workReport}`);
  const lastWork = settledWork.body.staff.history.at(-1);
  check(
    lastWork.disposition === 'actioned' && lastWork.related_decision_version === decisionVersion && lastWork.actor_id === principalAdmin1,
    '#881 AC-02: the server records the resolution bound to the exact decision',
  );

  // ---- AC-02: self-recusal on own feedback ---------------------------------------------------
  await staff.goto(origin + `/phan-hoi/tai-khoan/${f3}`);
  await staff.waitFor("Boolean(document.querySelector('#fb-recused')) && !document.querySelector('#fb-action-actioned')", 'own feedback is recused');
  check(true, '#881 AC-02: an Admin cannot resolve feedback they filed');

  // ---- AC-03: two sessions on one report record one resolution -------------------------------
  await staff.goto(origin + `/phan-hoi/tai-khoan/${f2}`);
  await staff2.goto(origin + `/phan-hoi/tai-khoan/${f2}`);
  await staff.waitFor("Boolean(document.querySelector('#fb-action-dismissed'))", 'staff1 sees f2 open');
  await staff2.waitFor("Boolean(document.querySelector('#fb-action-dismissed'))", 'staff2 sees f2 open');
  await openDialog(staff2, '#fb-action-dismissed');
  await setInput(staff2, '#fb-resolve-reason', 'Đã chuyển nhóm kỹ thuật.');
  await staff2.click('#fb-resolve-confirm');
  await staff2.waitFor("document.querySelector('#fb-status')?.dataset.fbStatus === 'dismissed'", 'staff2 dismisses f2');
  await openDialog(staff, '#fb-action-actioned');
  await setInput(staff, '#fb-resolve-reason', 'Đã sửa lỗi tải trang.');
  await staff.click('#fb-resolve-confirm');
  await staff.waitFor(
    `document.querySelector('#fb-notice')?.textContent.includes('chưa được ghi') && document.querySelector('#fb-status')?.dataset.fbStatus === 'dismissed' && document.querySelector('#fb-resolution')?.textContent.includes('${principalAdmin2}')`,
    'staff1 gets report_version_stale and the refreshed record shows Admin Hai',
  );
  const f2Detail = await call(staff, `/api/v1/staff/feedback/${f2}`);
  check(
    f2Detail.body.staff.history.length === 1 && f2Detail.body.staff.history[0].actor_id === principalAdmin2,
    '#881 AC-03: two sessions on one report record exactly one resolution',
  );

  // ---- AC-04: lost acknowledgement after resolve is read back from the record ---------------
  await staff.goto(origin + `/phan-hoi/tai-khoan/${f1}`);
  await staff.waitFor(`document.querySelector('#fb-details-body')?.textContent.includes(${JSON.stringify(secret)})`, 'f1 detail shows private words in the Staff session');
  const resolveWire = new Wire(staff);
  const resolvePath = `/api/v1/staff/feedback/${f1}/resolve`;
  await resolveWire.enable(['*' + resolvePath]);
  resolveWire.drop = { method: 'POST', suffix: resolvePath };
  await openDialog(staff, '#fb-action-actioned');
  await setInput(staff, '#fb-resolve-reason', 'Đã ẩn email khỏi hồ sơ công khai.');
  await staff.click('#fb-resolve-confirm');
  await staff.waitFor("document.querySelector('#fb-notice')?.textContent.includes('Chưa rõ')", 'lost answer is reported as unknown');
  check(
    await staff.eval("document.querySelector('#fb-action-actioned')?.getAttribute('aria-disabled') === 'true' && document.querySelector('#fb-action-dismissed')?.getAttribute('aria-disabled') === 'true'"),
    '#877 AC-04: lost acknowledgement locks resolution buttons until read-back',
  );
  check(resolveWire.dropped === 1 && resolveWire.count('POST', resolvePath) === 1, '#881 AC-04: one confirmation sent one resolve request');
  await resolveWire.close();
  await staff.eval("[...document.querySelectorAll('#fb-notice button')].find(b => b.textContent.includes('Đọc lại'))?.click()");
  await staff.waitFor(
    "document.querySelector('#fb-notice')?.textContent.includes('kết luận của bạn đã được ghi') && document.querySelector('#fb-status')?.dataset.fbStatus === 'actioned'",
    'reading again proves the lost resolution was recorded',
  );
  check(true, '#881 AC-04: a lost acknowledgement is settled from the server record');

  // ---- AC-03: 404 and lost seat remove data the session may no longer read -------------------
  await staff.goto(origin + `/phan-hoi/tai-khoan/${workReport}`);
  await staff.waitFor("Boolean(document.querySelector('#fb-read-error')) && !document.querySelector('#fb-facts')", 'wrong lane is a 404');
  check(true, '#881 AC-03: a report read through the wrong lane is 404 and shows no data');

  await staff2.goto(origin + `/phan-hoi/tai-khoan/${f1}`);
  await staff2.waitFor(`document.querySelector('#fb-details-body')?.textContent.includes(${JSON.stringify(secret)})`, 'staff2 reads f1');
  execFileSync(app, ['admin', 'remove', principalAdmin2, 'verify web #881 seat loss'], { env: process.env, stdio: 'pipe' });
  await staff2.click('#fb-reload-detail');
  await staff2.waitFor(
    `document.querySelector('#admin-session')?.dataset.state === 'ineligible' && !document.body.textContent.includes(${JSON.stringify(secret)})`,
    'seat loss ends the Staff view and drops the private words',
  );
  check(true, '#881 AC-03: losing the Admin seat removes report data from the screen');
}
