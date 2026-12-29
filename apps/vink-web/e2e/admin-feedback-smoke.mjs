// Real-stack Chromium verification for Issue #881 (Vink Admin Phản hồi: Staff feedback lane and
// Moderator-escalated content reports) against live `vink-app`, `vink-identity`, the loopback
// `admin-host` and a dedicated scratch PostgreSQL (`vink_admin_feedback_scratch_web`).
import { copyIdentity, longEmail } from './admin-identity.mjs';
import { checkTabs } from './visual-evidence.mjs';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { Wire, call, post, enter, enterAdmin } from './publication-author-smoke.mjs';
import { setInput, staffSignInFull, submitPublicWork } from './admin-moderation-smoke.mjs';

const frame = (page) => page.eval('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');

const feedbackPath = '/api/v1/staff/feedback';
const escalatedPath = '/api/v1/staff/moderation/reports';
const listIds = (page) => page.eval("[...document.querySelectorAll('#fb-list [data-fb-item]')].map(row => row.dataset.fbItem)");
const findRetry = "[...document.querySelectorAll('#fb-results button')].find(button => button.textContent.includes('Thử lại'))";

async function captureFeedback(page, scene, check, target = '#admin-page-title') {
  try {
    for (const width of [320, 390, 834, 1440]) {
      await page.viewport(width, 900);
      for (const scale of [100, 200]) {
        await page.eval("document.documentElement.style.fontSize = '" + scale + "%'");
        await frame(page);
        const geometry = await page.eval(`(() => {
          const root = document.documentElement;
          const main = document.getElementById('main');
          return innerWidth === ${width} && parseFloat(getComputedStyle(root).fontSize) === ${16 * scale / 100}
            && root.scrollWidth <= root.clientWidth + 1 && main.scrollWidth <= main.clientWidth + 1;
        })()`);
        check(geometry, '#928 ' + scene + ': no horizontal overflow at ' + width + 'px/' + scale + '% root text');
      }
      await page.eval("document.documentElement.style.removeProperty('font-size')");
      if (![390, 1440].includes(width)) continue;
      for (const theme of ['light', 'dark']) {
        await page.send('Emulation.setEmulatedMedia', {
          features: [{ name: 'prefers-color-scheme', value: theme }, { name: 'prefers-reduced-motion', value: 'reduce' }],
        });
        if (target === '#admin-page-title') {
          await page.eval('window.scrollTo(0, 0)');
        } else {
          await page.eval('document.querySelector(' + JSON.stringify(target) + ")?.scrollIntoView({block:'center'})");
        }
        await frame(page);
        check(await page.eval("matchMedia('(prefers-reduced-motion: reduce)').matches && getComputedStyle(document.documentElement).getPropertyValue('--vk-duration-short').trim() === '0ms'"),
          '#928 ' + scene + ': browser applies the reduced-motion duration at ' + width + 'px');
        const context = await page.capture('admin-feedback-' + scene + '-' + width + 'x900-' + theme, {
          scenario: '#928-admin-feedback',
          state: scene,
          requestedScene: { width, height: 900, scale: 100, theme: 'system' },
          emulatedColorScheme: theme,
          target,
          boundary: 'Admin CSR · App + Identity + PostgreSQL scratch',
        });
        check(context.effectiveTheme === theme, '#928 ' + scene + ': ' + theme + ' at ' + width + 'px');
      }
    }
  } finally {
    await page.eval("document.documentElement.style.removeProperty('font-size')");
    await page.send('Emulation.setEmulatedMedia', { features: [] });
    await page.viewport(1440, 900);
    await page.eval('window.scrollTo(0, 0)');
    await frame(page);
  }
}

// Seed only pagination volume. The report opened and resolved by this flow came through
// real Product intake and Moderator escalation; both Staff pages are fetched from the App.
function seedPagination(workReport) {
  const db = new URL(process.env.DATABASE_URL);
  assert.equal(db.pathname, '/vink_admin_feedback_scratch_web');
  assert.ok(['127.0.0.1', 'localhost', '[::1]'].includes(db.hostname));
  const sql = `
BEGIN;
INSERT INTO principals (id, display_name)
SELECT ('aaaaaaaa-0000-4000-8000-' || lpad(n::text, 12, '0'))::uuid, 'Người gửi mẫu ' || n
FROM generate_series(1, 25) AS n;

INSERT INTO user_reports (id, reporter_id, kind, reason, details)
SELECT ('bbbbbbbb-0000-4000-8000-' || lpad(n::text, 12, '0'))::uuid,
       ('aaaaaaaa-0000-4000-8000-' || lpad(n::text, 12, '0'))::uuid,
       'account_privacy_tech', 'technical', 'Chi tiết riêng của phản hồi mẫu ' || n
FROM generate_series(1, 25) AS n;

WITH seed AS (
  INSERT INTO user_reports (
    id, reporter_id, kind, work_id, revision_id, observed_version,
    reason, details, status, version, escalated_at
  )
  SELECT ('cccccccc-0000-4000-8000-' || lpad(n::text, 12, '0'))::uuid,
         ('aaaaaaaa-0000-4000-8000-' || lpad(n::text, 12, '0'))::uuid,
         r.kind, r.work_id, r.revision_id, r.observed_version,
         r.reason, 'Chi tiết riêng của báo cáo mẫu ' || n, r.status, r.version, r.escalated_at
  FROM user_reports AS r CROSS JOIN generate_series(1, 25) AS n
  WHERE r.id = :'report_id'::uuid
  RETURNING id
)
INSERT INTO user_report_events (report_id, version, disposition, actor_id, moderator_grant_id, reason)
SELECT seed.id, e.version, e.disposition, e.actor_id, e.moderator_grant_id, e.reason
FROM seed CROSS JOIN user_report_events AS e
WHERE e.report_id = :'report_id'::uuid AND e.disposition = 'escalated';
COMMIT;
`;
  execFileSync('psql', ['-XAtq', '-v', 'ON_ERROR_STOP=1', '-v', 'report_id=' + workReport], {
    env: {
      ...process.env,
      PGDATABASE: db.pathname.slice(1),
      PGHOST: db.hostname.replace(/^\[(.*)\]$/, '$1'),
      PGPORT: db.port,
      PGUSER: decodeURIComponent(db.username),
      PGPASSWORD: decodeURIComponent(db.password),
    },
    input: sql,
    stdio: ['pipe', 'pipe', 'pipe'],
  });
}

async function paginateAcrossTabs(page, check) {
  const wire = new Wire(page);
  const requests = [];
  const observe = (message) => {
    if (message.sessionId !== page.sessionId || message.method !== 'Network.requestWillBeSent') return;
    const url = new URL(message.params.request.url);
    if (message.params.request.method === 'GET' && [feedbackPath, escalatedPath].includes(url.pathname)) {
      requests.push(url);
    }
  };
  page.cdp.listeners.push(observe);
  await wire.enable(['*' + feedbackPath + '?*', '*' + escalatedPath + '?*']);
  try {
    const firstFeedback = await listIds(page);
    assert.equal(firstFeedback.length, 25, 'first feedback page');
    wire.hold = { method: 'GET', suffix: feedbackPath };
    await page.click('#fb-more-btn');
    const held = await wire.heldRequest();
    await page.click('#fb-tab-escalated');
    await page.waitFor(summaryReady('escalated'), 'escalated lane loaded while feedback next page is pending');
    const firstEscalated = await listIds(page);
    assert.equal(firstEscalated.length, 25, 'first escalated page');
    wire.hold = null;
    wire.held = null;
    await page.send('Fetch.failRequest', { requestId: held, errorReason: 'ConnectionRefused' });

    await page.click('#fb-more-btn');
    await page.waitFor("document.querySelectorAll('#fb-list [data-fb-item]').length === 26", 'escalated appends its own second page');
    assert.deepEqual((await listIds(page)).slice(0, 25), firstEscalated, 'escalated retains its first page');
    await page.click('#fb-tab-feedback');
    await page.waitFor('Boolean(' + findRetry + ')', 'feedback shows the failed next-page retry');
    assert.deepEqual(await listIds(page), firstFeedback, 'feedback retains its first page on append failure');
    await page.eval('(' + findRetry + ').click()');
    await page.waitFor("document.querySelectorAll('#fb-list [data-fb-item]').length > 25", 'feedback retry appends its second page');
    assert.deepEqual((await listIds(page)).slice(0, 25), firstFeedback, 'feedback retains its first page after retry');
    const cursorsFor = (path) => requests.filter(url => url.pathname === path && url.searchParams.has('cursor'));
    const feedback = cursorsFor(feedbackPath);
    const escalated = cursorsFor(escalatedPath);
    check(feedback.length === 2 && feedback[0].search === feedback[1].search
      && escalated.length === 1 && escalated[0].searchParams.get('cursor') !== feedback[0].searchParams.get('cursor'),
    '#928 AC-01: failed append retries the identical feedback cursor across a tab switch; escalated uses its own cursor');
  } finally {
    page.cdp.listeners = page.cdp.listeners.filter(listener => listener !== observe);
    await wire.close();
  }
}

const summaryReady = (tab) =>
  `document.querySelector('#fb-tab-${tab}')?.getAttribute('aria-selected') === 'true' && ` +
  "/^(Không có|Đã tải)/.test(document.querySelector('#fb-summary')?.textContent.trim() ?? '')";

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
  const principalReporter = await enter(reporter, ctx, longEmail, 'Người báo 881 [Mẫu]');
  assert.equal(new Set([principalAuthor, principalAdmin1, principalAdmin2, principalMod, principalReporter]).size, 5, 'five isolated principals');

  execFileSync(app, ['admin', 'add', principalAdmin1, 'verify web #881 admin 1'], { env: process.env, stdio: 'pipe' });
  execFileSync(app, ['admin', 'add', principalAdmin2, 'verify web #881 admin 2'], { env: process.env, stdio: 'pipe' });
  execFileSync(app, ['moderator', 'appoint', principalMod, 'never', 'verify web #881 moderator'], { env: process.env, stdio: 'pipe' });

  await staff.viewport(1440, 900);
  await staff.goto(origin + '/feedback');
  await staffSignInFull(staff, admin1Account, ctx, 'staff1');
  await staff2.viewport(1440, 900);
  await staff2.goto(origin + '/feedback');
  await staffSignInFull(staff2, admin2Account, ctx, 'staff2');

  // ---- AC-04 (part): empty lane, failed read with retry ------------------------------------
  await staff.goto(origin + '/feedback');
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
  const publicWork = await fetch(base + '/api/v1/works/' + workId + '/publication');
  assert.equal(publicWork.status, 200);
  assert.ok(!(await publicWork.text()).includes(longEmail));
  const productQueue = await call(mod, '/api/v1/moderation/reports');
  const productItem = productQueue.body.items.find((r) => r.report_id === workReport);
  assert.ok(productItem, 'moderator sees the content report');
  const detail = await call(mod, '/api/v1/moderation/reports/' + workReport);
  assert.equal(detail.status, 200);
  assert.equal(detail.body.staff, undefined);
  assert.ok(!JSON.stringify([productQueue.body, detail.body]).includes(longEmail));
  assert.ok(!await mod.eval("document.body.innerText.includes(" + JSON.stringify(longEmail) + ")"));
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

  seedPagination(workReport);
  await staff.click('#fb-reload');
  await staff.waitFor(summaryReady('feedback'), 'feedback pagination fixtures loaded');
  await paginateAcrossTabs(staff, check);

  // ---- AC-01: two lanes, privacy in the list, Back keeps tab/page/scroll/focus ------------------------
  const listText = await staff.eval("document.querySelector('#fb-list')?.textContent ?? ''");
  check(!listText.includes(secret) && !listText.includes(principalReporter) && !listText.includes('Chi tiết riêng'), '#881 AC-01: the inbox shows neither the reporter nor their words');
  check(
    !(await staff.eval(`Boolean(document.getElementById('fb-item-${workReport}'))`)),
    '#881 AC-01: the feedback lane does not list escalated content reports',
  );
  await checkTabs(staff, check, '#fb-tabs', [
    ['fb-tab-feedback', 'fb-panel'], ['fb-tab-escalated', 'fb-panel'],
  ]);
  await staff.key('ArrowRight');
  check(await staff.eval("document.activeElement?.id === 'fb-tab-escalated' && document.activeElement?.getAttribute('aria-selected') === 'true' && document.querySelector('#fb-tab-feedback').tabIndex === -1"),
    '#928 AC-05: arrow key moves focus and selection within the tablist');
  await staff.key('Tab');
  check(await staff.eval("document.activeElement?.id === 'fb-reload'"), '#928 AC-05: Tab leaves the tablist from its selected tab');
  await staff.waitFor(summaryReady('escalated'), 'escalated lane loaded');
  check(
    await staff.eval(`Boolean(document.getElementById('fb-item-${workReport}')) && !document.getElementById('fb-item-${f1}')`),
    '#881 AC-01: the escalated lane lists only the escalated content report',
  );
  check(!(await staff.eval("document.getElementById('fb-list')?.textContent.includes('Chi tiết riêng')")),
    '#928 AC-02: escalated inbox excludes reporter details');
  await captureFeedback(staff, '07-inbox', check);
  await staff.click('#fb-status-actioned');
  await staff.waitFor(`!document.getElementById('fb-item-${workReport}') && document.querySelector('#fb-summary')?.textContent.includes('lọc trong trang đã tải')`, 'status filter is scoped to loaded rows');
  await staff.click('#fb-status-all');
  check(await staff.eval("document.getElementById('fb-filter-scope')?.textContent.includes('chỉ áp dụng cho các mục đã tải')"),
    '#928 AC-01: status filter explains its loaded-items scope');
  await staff.waitFor(`Boolean(document.getElementById('fb-item-${workReport}'))`, 'status filter cleared');

  const openedRow = '#fb-item-' + workReport;
  await staff.eval("document.querySelector(" + JSON.stringify(openedRow) + ").scrollIntoView({block:'center'})");
  await frame(staff);
  const beforeBack = await staff.eval('scrollY');
  assert.ok(beforeBack > 0, 'the second-page row requires scrolling');
  const escalatedIds = await listIds(staff);
  await staff.click(openedRow);
  await staff.waitFor(
    `location.pathname === '/feedback/escalated/${workReport}' && document.querySelector('#fb-escalation')?.textContent.includes('Cần Admin xem thêm #881')`,
    'escalated report detail shows the Moderator reason',
  );
  check(
    await staff.eval(`document.querySelector('#fb-escalation')?.textContent.includes('grant=') && document.querySelector('#fb-details-body')?.textContent.includes('lặp lại quảng cáo')`),
    '#881 AC-02: escalation shows the Moderator grant and the reporter details',
  );
  await captureFeedback(staff, '08-open', check);
  await captureFeedback(staff, '08-conclusion', check, '#fb-actions-title');
  await staff.eval('history.back()');
  await staff.waitFor(
    `location.pathname === '/feedback' && document.querySelector('#fb-tab-escalated')?.getAttribute('aria-selected') === 'true' && document.activeElement?.id === 'fb-item-${workReport}'`,
    'Back restores the escalated tab and focuses the opened row',
  );
  assert.deepEqual(await listIds(staff), escalatedIds, 'Back restores the appended page');
  check(Math.abs(await staff.eval('scrollY') - beforeBack) <= 2, '#928 AC-01: Back restores lane, pages, scroll and focus');

  const coldStaff = await openPage(admin1Ctx);
  await coldStaff.goto(origin + '/feedback/escalated/' + workReport);
  await coldStaff.waitFor("Boolean(document.querySelector('#fb-escalation'))", 'cold escalated deep link reads its detail');
  await copyIdentity(coldStaff, 'report', '#fb-reporter-email', '#fb-copy-reporter-email', '#fb-reference', '#fb-copy-report-id', workReport, check);
  await coldStaff.click('#fb-back');
  await coldStaff.waitFor("location.pathname === '/feedback' && " + summaryReady('escalated'),
    'explicit Back from a cold deep link opens its source lane');

  // ---- AC-02: related decision must be a recorded action; mismatch keeps the inline form editable -----
  await staff.click(`#fb-item-${workReport}`);
  await staff.waitFor("document.querySelector('#fb-candidates')?.dataset.count === '0'", 'no recorded decision yet');
  const workResolvePath = escalatedPath + '/' + workReport + '/resolve';
  const workWire = new Wire(staff);
  await workWire.enable(['*' + workResolvePath]);
  for (const action of ['actioned', 'dismissed']) {
    await staff.click('#fb-action-' + action);
    await staff.waitFor("document.querySelector('#fb-resolve-reason')?.getAttribute('aria-invalid') === 'true' && document.activeElement?.id === 'fb-resolve-reason'",
      'missing reason is announced and focused for ' + action);
  }
  check(workWire.count('POST', workResolvePath) === 0, '#928 AC-03: both dispositions require a reason before sending');
  await setInput(staff, '#fb-resolve-reason', 'Đã gỡ bản công khai vi phạm.');
  await setInput(staff, '#fb-resolve-related', '99');
  await staff.click('#fb-action-actioned');
  await staff.waitFor(
    "document.querySelector('#fb-resolve-related')?.getAttribute('aria-invalid') === 'true' && document.activeElement?.id === 'fb-resolve-related' && document.querySelector('#fb-resolve-reason')?.value === 'Đã gỡ bản công khai vi phạm.'",
    'report_decision_mismatch keeps the inline form editable with the reason',
  );
  check(true, '#881 AC-03: report_decision_mismatch lets the Admin pick another decision');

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
  await staff.eval(`(() => {
    const select = document.getElementById('fb-resolve-candidate');
    select.value = ${JSON.stringify(String(decisionVersion))};
    select.dispatchEvent(new Event('change', { bubbles: true }));
  })()`);
  check(await staff.eval("document.getElementById('fb-resolve-reason')?.value === 'Đã gỡ bản công khai vi phạm.'"),
    '#928 AC-03: selecting the valid decision preserves the existing reason');

  // The form prevents invalid requests locally. Deliver the checked-in provider error as a
  // synthetic transport fixture to verify the component's reaction to HTTP 422.
  workWire.hold = { method: 'POST', suffix: workResolvePath };
  await staff.click('#fb-action-actioned');
  const rejected = await workWire.heldRequest();
  const validationFixture = new URL('../../../services/vink-app/contracts/http/v1/fixtures/error.validation_failed.pb', import.meta.url);
  workWire.hold = null;
  workWire.held = null;
  await staff.send('Fetch.fulfillRequest', {
    requestId: rejected, responseCode: 422,
    responseHeaders: [{ name: 'content-type', value: 'application/protobuf' }],
    body: readFileSync(validationFixture).toString('base64'),
  });
  await staff.waitFor("Boolean(document.querySelector('#fb-resolve-error')) && document.activeElement?.id === 'fb-resolve-error' && document.querySelector('#fb-resolve-reason')?.value === 'Đã gỡ bản công khai vi phạm.'",
    'synthetic HTTP 422 leaves the reason intact and focuses the inline error');
  workWire.hold = { method: 'POST', suffix: workResolvePath };
  await staff.click('#fb-action-actioned');
  await workWire.heldRequest();
  await staff.waitFor("document.querySelector('#fb-action-actioned')?.getAttribute('aria-disabled') === 'true' && document.querySelector('#fb-action-dismissed')?.getAttribute('aria-disabled') === 'true'",
    'in-flight request locks both dispositions');
  await staff.eval("document.getElementById('fb-action-actioned').click(); document.getElementById('fb-action-dismissed').click()");
  await frame(staff);
  check(workWire.count('POST', workResolvePath) === 3, '#928 AC-03: repeat activation sends only one request after the two refusal cases');
  await workWire.release();
  await staff.waitFor(
    `document.querySelector('#fb-status')?.dataset.fbStatus === 'actioned' && document.querySelector('#fb-resolution')?.textContent.includes('v${decisionVersion}')`,
    'escalated report actioned with the related decision',
  );
  await workWire.close();
  const settledWork = await call(staff2, `/api/v1/staff/moderation/reports/${workReport}`);
  const lastWork = settledWork.body.staff.history.at(-1);
  check(
    lastWork.disposition === 'actioned' && lastWork.related_decision_version === decisionVersion && lastWork.actor_id === principalAdmin1,
    '#881 AC-02: the server records the resolution bound to the exact decision',
  );

  await staff.goto(origin + '/feedback/accounts/' + f1);
  await staff.waitFor("Boolean(document.querySelector('#fb-copy-reporter-email'))", 'verified email on private feedback');
  await copyIdentity(staff, 'feedback', '#fb-reporter-email', '#fb-copy-reporter-email', '#fb-reference', '#fb-copy-report-id', f1, check);

  // ---- AC-02: self-recusal on own feedback ---------------------------------------------------
  await staff.goto(origin + `/feedback/accounts/${f3}`);
  await staff.waitFor("Boolean(document.querySelector('#fb-recused')) && !document.querySelector('#fb-action-actioned')", 'own feedback is recused');
  check(true, '#881 AC-02: an Admin cannot resolve feedback they filed');

  // ---- AC-03 & #928 AC-04: two sessions on one report lock on 409, read back, and keep unsent draft ----
  const escalatedConflictId = 'cccccccc-0000-4000-8000-000000000002';
  const escalatedConflictUrl = origin + '/feedback/escalated/' + escalatedConflictId;
  await staff.goto(escalatedConflictUrl);
  await staff2.goto(escalatedConflictUrl);
  await staff.waitFor("document.querySelector('#fb-resolve-related')?.value === " + JSON.stringify(String(decisionVersion)),
    'a cold read prefills the related decision from the exact object history');
  await staff2.waitFor("Boolean(document.querySelector('#fb-action-dismissed'))", 'second Staff sees the escalated report open');
  await setInput(staff2, '#fb-resolve-reason', 'Đã chuyển nhóm kỹ thuật.');
  await staff2.click('#fb-action-dismissed');
  await staff2.waitFor("document.querySelector('#fb-status')?.dataset.fbStatus === 'dismissed'", 'staff2 dismisses f2');
  const conflictPath = escalatedPath + '/' + escalatedConflictId;
  const conflictWire = new Wire(staff);
  await conflictWire.enable(['*' + conflictPath + '*']);
  await setInput(staff, '#fb-resolve-reason', 'Đã sửa lỗi tải trang.');
  await staff.click('#fb-action-dismissed');
  await staff.waitFor(
    "Boolean(document.querySelector('#fb-stale-reload')) && document.querySelector('#fb-action-actioned')?.getAttribute('aria-disabled') === 'true' && document.querySelector('#fb-action-dismissed')?.getAttribute('aria-disabled') === 'true'",
    'staff1 gets 409 stale lock with explicit Đọc lại báo cáo before readback',
  );
  check(conflictWire.count('GET', conflictPath) === 0, '#928 AC-04: definite 409 locks before an explicit GET');
  await captureFeedback(staff, '09-conflict', check, '#fb-stale-notice');
  conflictWire.failBefore = { method: 'GET', suffix: conflictPath };
  await staff.click('#fb-stale-reload');
  await staff.waitFor("document.querySelectorAll('#fb-stale-notice .vk-admin-conflict-banner__desc').length === 2 && document.querySelector('#fb-action-actioned')?.getAttribute('aria-disabled') === 'true'",
    'failed readback keeps the lock and explains the failure');
  await staff.click('#fb-stale-reload');
  await staff.waitFor(
    `document.querySelector('#fb-status')?.dataset.fbStatus === 'dismissed' && document.querySelector('#fb-resolution')?.textContent.includes('…${principalAdmin2.slice(-8)}') && document.querySelector('#fb-reference')?.textContent.includes('${principalAdmin2}') && document.querySelector('#fb-draft-note')?.textContent.includes('Đã sửa lỗi tải trang.')`,
    'staff1 reads back Admin Hai conclusion and preserves unsent draft separately',
  );
  check(conflictWire.count('GET', conflictPath) === 2 && conflictWire.count('POST', conflictPath + '/resolve') === 1,
    '#928 AC-04: readback retries the same lane/ID without resending the conclusion');
  await conflictWire.close();
  check(await staff.eval("Boolean(document.querySelector('#fb-resolution time[datetime]'))")
    && await staff.eval("!document.querySelector('#fb-resolution')?.textContent.includes('Đã sửa lỗi tải trang.')"),
  '#928 AC-04: server conclusion shows its timestamp; the local reason lives in a separate draft');
  await captureFeedback(staff, '09-readback', check, '#fb-resolution');

  // Simulate a browser refusing clipboard permission while preserving the native selection API.
  await staff.eval("Object.defineProperty(navigator.clipboard, 'writeText', { configurable: true, value: () => Promise.reject(new DOMException('Denied', 'NotAllowedError')) })");
  try {
    await staff.click('#fb-copy-draft');
    await staff.waitFor("getSelection()?.toString() === 'Đã sửa lỗi tải trang.' && document.activeElement?.id === 'fb-draft-note'",
      'clipboard denial selects and focuses the unsent draft');
  } finally {
    await staff.eval("delete navigator.clipboard.writeText");
  }
  const closed = await call(staff, conflictPath);
  check(
    closed.body.staff.history.length === 2 && closed.body.staff.history.at(-1).actor_id === principalAdmin2,
    '#881 AC-03: two sessions on one report record exactly one resolution',
  );

  // ---- AC-04: lost acknowledgement after resolve is read back from the record ---------------
  await staff.goto(origin + `/feedback/accounts/${f1}`);
  await staff.waitFor(`document.querySelector('#fb-details-body')?.textContent.includes(${JSON.stringify(secret)})`, 'f1 detail shows private words in the Staff session');
  const resolveWire = new Wire(staff);
  const resolvePath = `/api/v1/staff/feedback/${f1}/resolve`;
  await resolveWire.enable(['*' + resolvePath]);
  resolveWire.failBefore = { method: 'POST', suffix: resolvePath };
  await setInput(staff, '#fb-resolve-reason', 'Đã ẩn email khỏi hồ sơ công khai.');
  await staff.click('#fb-action-actioned');
  await staff.waitFor("Boolean(document.querySelector('#fb-stale-reload'))", 'unknown result before delivery');
  await staff.click('#fb-stale-reload');
  await staff.waitFor("document.querySelector('#fb-notice')?.textContent.includes('chưa được ghi') && document.querySelector('#fb-resolve-reason')?.value === 'Đã ẩn email khỏi hồ sơ công khai.' && document.querySelector('#fb-action-actioned')?.getAttribute('aria-disabled') !== 'true' && !document.querySelector('#fb-unsent-draft')",
    'unchanged App state reopens the form with the same reason');
  check(resolveWire.count('POST', resolvePath) === 1, '#928 AC-04: the NotWritten readback does not resend automatically');
  resolveWire.drop = { method: 'POST', suffix: resolvePath };
  await staff.click('#fb-action-actioned');
  await staff.waitFor("document.querySelector('#fb-stale-notice')?.textContent.includes('Chưa rõ')", 'lost answer is reported as unknown');
  check(
    await staff.eval("document.querySelector('#fb-action-actioned')?.getAttribute('aria-disabled') === 'true' && document.querySelector('#fb-action-dismissed')?.getAttribute('aria-disabled') === 'true'"),
    '#877 AC-04: lost acknowledgement locks resolution buttons until read-back',
  );
  check(resolveWire.dropped === 1 && resolveWire.count('POST', resolvePath) === 2, '#881 AC-04: each explicit confirmation sends one resolve request');
  await captureFeedback(staff, '14-unknown-ack', check, '#fb-stale-notice');
  await resolveWire.close();
  await staff.click('#fb-stale-reload');
  await staff.waitFor(
    "document.querySelector('#fb-notice')?.textContent.includes('kết luận của bạn đã được ghi') && document.querySelector('#fb-status')?.dataset.fbStatus === 'actioned' && !document.querySelector('#fb-unsent-draft')",
    'reading again proves the lost resolution was recorded',
  );
  const persisted = await call(staff2, feedbackPath + '/' + f1);
  check(persisted.status === 200 && persisted.body.staff.history.length === 1
    && persisted.body.staff.history[0].actor_id === principalAdmin1,
  '#928 AC-04: a second Staff session confirms the lost acknowledgement corresponds to exactly one stored conclusion');

  // Lose the response to a stale write after the second Staff session has already committed.
  const concurrentId = 'bbbbbbbb-0000-4000-8000-000000000003';
  const concurrentUrl = origin + '/feedback/accounts/' + concurrentId;
  const concurrentResolve = feedbackPath + '/' + concurrentId + '/resolve';
  await staff.goto(concurrentUrl);
  await staff2.goto(concurrentUrl);
  await staff.waitFor("Boolean(document.querySelector('#fb-resolve-reason'))", 'first Staff sees the open report');
  await staff2.waitFor("Boolean(document.querySelector('#fb-resolve-reason'))", 'second Staff sees the open report');
  await setInput(staff2, '#fb-resolve-reason', 'Đã kết thúc từ phiên thứ hai.');
  await staff2.click('#fb-action-dismissed');
  await staff2.waitFor("document.querySelector('#fb-status')?.dataset.fbStatus === 'dismissed'", 'second Staff closes the report');
  const lostConflict = new Wire(staff);
  await lostConflict.enable(['*' + concurrentResolve]);
  try {
    lostConflict.drop = { method: 'POST', suffix: concurrentResolve };
    await setInput(staff, '#fb-resolve-reason', 'Lý do chưa ghi của phiên đầu.');
    await staff.click('#fb-action-actioned');
    await staff.waitFor("document.querySelector('#fb-stale-notice')?.textContent.includes('Chưa rõ')",
      'the first Staff loses the response to its write');
    await staff.click('#fb-stale-reload');
    await staff.waitFor("document.querySelector('#fb-notice')?.textContent.includes('một kết luận khác') && document.querySelector('#fb-draft-note')?.textContent.includes('Lý do chưa ghi của phiên đầu.')",
      'Other readback keeps the unsent draft separate');
    check(lostConflict.dropped === 1 && lostConflict.count('POST', concurrentResolve) === 1
      && await staff.eval("document.querySelector('#fb-resolution')?.textContent.includes('Đã kết thúc từ phiên thứ hai.')"),
    '#928 AC-04: Other readback shows the winning conclusion without replaying the write');
  } finally {
    await lostConflict.close();
  }

  // Hold the real GET of an open report, leave via the inbox, then reopen the same ID
  // after a second Staff session closes it. The first answer must stay discarded.
  const lateId = 'bbbbbbbb-0000-4000-8000-000000000004';
  const lateRow = '#fb-item-' + lateId;
  const latePath = feedbackPath + '/' + lateId;
  await staff.goto(origin + '/feedback');
  await staff.waitFor("Boolean(document.querySelector(" + JSON.stringify(lateRow) + "))", 'late-response fixture is in the live inbox');
  await staff.click(lateRow);
  await staff.waitFor("Boolean(document.querySelector('#fb-resolve-reason'))", 'report is open before the held read');
  const lateWire = new Wire(staff);
  await lateWire.enable(['*' + latePath]);
  try {
    lateWire.holdResponse = { method: 'GET', suffix: latePath };
    await staff.click('#fb-reload-detail');
    await lateWire.heldAnswer();
    await staff.click('#fb-back');
    await staff.waitFor("location.pathname === '/feedback'", 'leave the report while its old GET is outstanding');
    await staff2.goto(origin + '/feedback/accounts/' + lateId);
    await staff2.waitFor("Boolean(document.querySelector('#fb-resolve-reason'))", 'second Staff reads the same report');
    await setInput(staff2, '#fb-resolve-reason', 'Kết luận có hiệu lực sau khi mở lại.');
    await staff2.click('#fb-action-dismissed');
    await staff2.waitFor("document.querySelector('#fb-status')?.dataset.fbStatus === 'dismissed'", 'second Staff commits the current conclusion');
    await staff.click(lateRow);
    const current = "document.querySelector('#fb-status')?.dataset.fbStatus === 'dismissed' && document.querySelector('#fb-resolution')?.textContent.includes('Kết luận có hiệu lực sau khi mở lại.') && !document.querySelector('#fb-resolve-reason')";
    await staff.waitFor(current, 'reopened report reads the current conclusion');
    await lateWire.releaseAnswer();
    await frame(staff);
    check(await staff.eval(current) && lateWire.count('GET', latePath) === 2,
      '#928 AC-04: an old read completing after leave and reopen cannot replace the current report or reopen its form');
  } finally {
    await lateWire.close();
  }

  // ---- AC-03: 404 and lost seat remove data the session may no longer read -------------------
  await staff.goto(origin + `/feedback/accounts/${workReport}`);
  await staff.waitFor("Boolean(document.querySelector('#fb-read-error')) && !document.querySelector('#fb-facts')", 'wrong lane is a 404');
  check(true, '#881 AC-03: a report read through the wrong lane is 404 and shows no data');

  // Sign-out through the actual Staff endpoint in another tab leaves this document in place,
  // so the next report read exercises the real 401 response and removes its private draft.
  const anotherFeedback = '/feedback/accounts/bbbbbbbb-0000-4000-8000-000000000001';
  await staff.goto(origin + anotherFeedback);
  await staff.waitFor("Boolean(document.querySelector('#fb-resolve-reason'))", 'open feedback before the Staff session ends');
  await setInput(staff, '#fb-resolve-reason', 'Ghi chú riêng trước khi đổi phiên');
  const logout = await call(coldStaff, '/api/v1/staff/auth/session', { method: 'DELETE' });
  assert.equal(logout.status, 204, 'Staff session actually ended');
  const expired = new Wire(staff);
  try {
    await staff.click('#fb-reload-detail');
    await staff.waitFor("document.querySelector('#admin-session')?.dataset.state === 'expired' && !document.querySelector('#fb-details') && !document.querySelector('#fb-resolve-reason') && !document.querySelector('#fb-unsent-draft')",
      'Staff 401 removes the private detail and draft');
    check(expired.responses.some(response => response.status === 401 && response.path.startsWith(feedbackPath + '/')),
      '#928 AC-02: the report read received a real 401');
  } finally {
    await expired.close();
  }

  check(await staff.eval("document.querySelector('#staff-expired-title')?.textContent.trim() === 'Phiên quản trị đã hết'"),
    '#1353 AC-07: a refused read shows the ended-session page');
  await staff.click('#staff-sign-in-again');
  await staffSignInFull(staff, admin2Account, ctx, 'different Staff principal in the same tab');
  await staff.waitFor("document.querySelector('#fb-resolve-reason')?.value === '' && !document.querySelector('#fb-unsent-draft')",
    'different Staff principal has a fresh form for the same report');
  await staff.goto(origin + '/feedback/accounts/' + f1);
  await staff.waitFor(`document.querySelector('#fb-details-body')?.textContent.includes(${JSON.stringify(secret)})`, 'staff2 reads f1');
  execFileSync(app, ['admin', 'remove', principalAdmin2, 'verify web #881 seat loss'], { env: process.env, stdio: 'pipe' });
  const refused = new Wire(staff);
  try {
    await staff.click('#fb-reload-detail');
    await staff.waitFor(`document.querySelector('#admin-session')?.dataset.state === 'ineligible' && !document.body.textContent.includes(${JSON.stringify(secret)})`,
      'seat loss ends the Staff view and drops the private words');
    check(refused.responses.some(response => response.status === 403 && response.path === feedbackPath + '/' + f1),
      '#928 AC-02: the real report 403 removes private data after seat revocation');
  } finally {
    await refused.close();
  }
  check(staff.errors.length === 0 && staff2.errors.length === 0, '#928 browser: no uncaught exceptions in either Staff page');
}
