// Real-stack Chromium verification for Issue #882 (Vink Admin: Works review policy, MOD-14
// emergency stop, system status and the cross-case audit) against live `vink-app`,
// `vink-identity`, the loopback `admin-host` and a dedicated scratch PostgreSQL
// (`vink_admin_system_scratch_web`). No real AI provider: the App's evaluator readiness is read.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mailedCode, fill, q } from './auth-smoke.mjs';
import { ageStaffSessions } from './staff-session.mjs';
import { Wire, call, post, enterAdmin } from './publication-author-smoke.mjs';
import { setInput, staffSignInFull } from './admin-moderation-smoke.mjs';

const AUTOMATION = '/api/v1/staff/moderation/automation';
const MODE = AUTOMATION + '/mode';
const STATUS = '/api/v1/staff/system/status';
const AUDIT = '/api/v1/staff/system/audit';
const PROTOBUF = 'application/protobuf';
const REASON = 'verify web #882';

const frame = (page) => page.eval('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');
const settled = "document.querySelector('#automation-status')?.dataset.reading === 'false'";
const panel = (page) => page.eval(`(() => {
  const d = (id, key) => document.getElementById(id)?.dataset[key] ?? null;
  return {
    mode: d('automation-mode', 'mode'), version: Number(d('automation-mode', 'version')),
    policy: d('automation-policy', 'policy'), readiness: d('automation-readiness', 'readiness'),
    routing: d('automation-routing', 'routing'),
    reason: document.getElementById('automation-routing-reason')?.textContent ?? null,
    readinessText: document.getElementById('automation-readiness')?.textContent ?? '',
    notice: document.getElementById('mod-automation-notice')?.textContent ?? '',
  };
})()`);
const binaryAnswer = (wire, path, status) => wire.responses.some((r) =>
  r.path === path && r.status === status && r.contentType === PROTOBUF && r.cache === 'no-store');

async function checkNoOverflow(page, label, check) {
  for (const width of [390, 1440]) {
    await page.viewport(width, 844);
    await frame(page);
    const fits = await page.eval(`innerWidth === ${width} && document.documentElement.scrollWidth <= innerWidth`);
    check(fits, `#882 ${label} fits without horizontal overflow at ${width}px`);
  }
  await page.viewport(1440, 900);
}

async function confirmIntent(page, button, what, stepUp) {
  await page.click(button);
  await page.waitFor("Boolean(document.querySelector('#automation-confirm')?.open)", 'confirmation for ' + what);
  const body = await page.eval("({ ...document.querySelector('#automation-confirm-body')?.dataset })");
  assert.equal(body.stepUp, stepUp ? 'true' : 'false', `${what}: step-up expectation`);
  await frame(page);
  await setInput(page, '#automation-reason', `${REASON} ${what}`);
  await page.click('#automation-confirm-action');
}

async function choosePolicy(page, policy) {
  await page.click(`label:has(#automation-policy-choice-${policy})`);
  await page.waitFor(q('#automation-policy-apply'), `apply ${policy}`);
}

async function reauthenticate(page, account, ctx, check) {
  await page.waitFor("Boolean(document.querySelector('#reauth-dialog')?.open) && " + q('#reauth-username'), 'reauth password step');
  const [width, height, fontSize] = await page.eval('[innerWidth, innerHeight, document.documentElement.style.fontSize]');
  try {
    await page.viewport(320, 900);
    await page.eval("document.documentElement.style.fontSize = '200%'");
    await frame(page);
    const geometry = await page.eval(`(() => {
      const root = document.documentElement;
      const dialog = document.getElementById('reauth-dialog');
      const control = document.getElementById('reauth-password').parentElement;
      const center = (element) => {
        const bounds = element.getBoundingClientRect();
        return bounds.y + bounds.height / 2;
      };
      return {
        pageOverflow: root.scrollWidth - root.clientWidth,
        dialogOverflow: dialog.scrollWidth - dialog.clientWidth,
        revealOffset: Math.abs(center(control.querySelector('.vk-ui-field__reveal button')) -
          center(control.querySelector(':scope > .vk-ui-icon'))),
      };
    })()`);
    check(geometry.pageOverflow === 0 && geometry.dialogOverflow === 0 && geometry.revealOffset <= 1,
      `#920: reauth at 320px and 200% text fits the layout viewport and keeps password icons aligned (${JSON.stringify(geometry)})`);
  } finally {
    await page.viewport(width, height);
    await page.eval(`document.documentElement.style.fontSize = ${JSON.stringify(fontSize)}`);
  }
  await frame(page);
  await fill(page, '#reauth-username', account.username);
  await fill(page, '#reauth-password', account.password);
  await page.click('#reauth-submit');
  await page.waitFor(q('#reauth-code'), 'reauth code step');
  await fill(page, '#reauth-code', await mailedCode(ctx.args.outbox, account.email, ctx.seen));
  await page.click('#reauth-code-submit');
  await page.waitFor("!document.querySelector('#reauth-dialog')?.open", 'reauth dialog closes');
}

async function allAudit(page, query) {
  const items = [];
  let cursor = null;
  do {
    const res = await call(page, `${AUDIT}?${query}&limit=100${cursor ? `&cursor=${cursor}` : ''}`);
    assert.equal(res.status, 200, `audit read ${JSON.stringify(res.body)}`);
    items.push(...res.body.items);
    cursor = res.body.next_cursor;
  } while (cursor);
  return items;
}

const auditSummary = (page) => page.eval("document.querySelector('#audit-summary')?.textContent.trim() ?? ''");
const auditRows = (page) => page.eval(`[...document.querySelectorAll('#audit-list [data-audit-row]')].map((li) => ({
  action: li.dataset.auditAction, target: li.dataset.auditTarget, legacy: li.dataset.auditLegacy, text: li.innerText,
}))`);
const auditLoaded = "/^Đã tải/.test(document.querySelector('#audit-summary')?.textContent.trim() ?? '')";

async function selectValue(page, selector, value) {
  await page.eval(`(() => {
    const el = document.querySelector(${JSON.stringify(selector)});
    el.value = ${JSON.stringify(value)};
    el.dispatchEvent(new Event('change', { bubbles: true }));
  })()`);
}

export async function adminSystemPhase(page, { args, check, openPage }) {
  if (!args.outbox) throw new Error('phase admin-system needs --outbox');
  if (!process.env.VINK_E2E_APP_BIN) throw new Error('phase admin-system needs VINK_E2E_APP_BIN');
  const origin = process.env.VINK_STAFF_ORIGIN;
  const app = process.env.VINK_E2E_APP_BIN;
  const cli = (...argv) => execFileSync(app, argv, { env: process.env, stdio: 'pipe' });
  const ctx = { args, base: args.base, seen: new Set() };
  const stamp = Date.now().toString(36);
  console.log('Vink Admin tự động duyệt, Hệ thống và Nhật ký (#882, real API + PostgreSQL):');

  const context = async () => (await page.cdp.send('Target.createBrowserContext', { disposeOnDetach: false })).browserContextId;
  const [admin1Ctx, admin2Ctx] = [await context(), await context()];
  const product1 = await openPage(admin1Ctx);
  const staff = await openPage(admin1Ctx);
  const product2 = await openPage(admin2Ctx);
  const staff2 = await openPage(admin2Ctx);
  const { principal: admin1, staff: account1 } = await enterAdmin(product1, ctx, `quan-tri-mot-882-${stamp}@vi-du.vn`, 'Quản trị Một 882 [Mẫu]');
  const { principal: admin2, staff: account2 } = await enterAdmin(product2, ctx, `quan-tri-hai-882-${stamp}@vi-du.vn`, 'Quản trị Hai 882 [Mẫu]');
  assert.notEqual(admin1, admin2, 'two isolated principals');
  // The operator CLI seats both; its audit rows have no acting Staff principal (legacy shape).
  cli('admin', 'add', admin1, `${REASON} admin 1`);
  cli('admin', 'add', admin2, `${REASON} admin 2`);

  await staff.viewport(1440, 900);
  await staff.goto(origin + '/kiem-duyet');
  await staffSignInFull(staff, account1, ctx, 'staff1');
  await staff2.viewport(1440, 900);
  await staff2.goto(origin + '/he-thong');
  await staffSignInFull(staff2, account2, ctx, 'staff2');

  // Admin Hai writes enough audit rows for two Nhật ký pages while its sign-in is recent, and
  // leaves automation enabled with the Hybrid policy.
  let state = (await call(staff2, AUTOMATION)).body;
  for (let i = 0; i < 14; i++) {
    for (const mode of state.mode === 'enabled' ? ['paused', 'enabled'] : ['enabled', 'paused']) {
      const res = await post(staff2, MODE, { expected_version: state.version, mode, reason: `${REASON} seed ${i}` });
      assert.equal(res.status, 200, `seed ${mode} ${JSON.stringify(res.body)}`);
      state = res.body;
    }
  }
  if (state.mode !== 'enabled') state = (await post(staff2, MODE, { expected_version: state.version, mode: 'enabled', reason: `${REASON} enable` })).body;
  if (state.work_review_policy !== 'hybrid') {
    state = (await post(staff2, MODE, { expected_version: state.version, work_review_policy: 'hybrid', reason: `${REASON} hybrid` })).body;
  }
  assert.equal(`${state.mode}/${state.work_review_policy}`, 'enabled/hybrid', 'seeded automation state');

  // ---- AC-01: policy, server readiness and MOD-14 shown apart, as the App reports them ---------
  const first = new Wire(staff);
  try {
    await first.enable(['*' + AUTOMATION + '*']);
    await staff.goto(origin + '/kiem-duyet');
    await staff.waitFor(settled + ` && document.getElementById('automation-mode')?.dataset.version === '${state.version}'`, 'automation panel read');
    const ui = await panel(staff);
    check(ui.mode === state.mode && ui.version === state.version && ui.policy === state.work_review_policy &&
      ui.readiness === state.evaluator_readiness && ui.routing === state.work_routing,
      '#882 AC-01: the panel shows the App’s mode, Works policy, readiness and routing separately');
    check(state.evaluator_readiness !== 'mock_#536' || ui.readinessText.includes('không phải AI thật'),
      '#882 AC-01: Mock #536 is never labelled as real AI');
    check(state.evaluator_readiness !== 'not_configured' || ui.readinessText.includes('MOD-06'),
      '#882 AC-01: an unconfigured evaluator names the MOD-06 gate');
    check((state.work_routing === 'human_queue') === Boolean(ui.reason) &&
      (state.work_routing !== 'human_queue' || ui.reason.includes('Evaluator chưa sẵn sàng')),
      '#882 AC-01: an unready evaluator sends new Works to people and says why');
    check(binaryAnswer(first, AUTOMATION, 200), '#882 AC-01: automation reads negotiate Protobuf with no-store');
  } finally { await first.close(); }
  await checkNoOverflow(staff, '/kiem-duyet automation', check);

  // ---- AC-02: emergency stop with an old session, Thủ công without step-up, Kết hợp with it ---
  check(ageStaffSessions(10) >= 2, 'both Staff sessions are outside the reauthentication window');
  const writes = new Wire(staff);
  try {
    await writes.enable(['*' + AUTOMATION + '*']);
    await confirmIntent(staff, '#automation-pause', 'pause', false);
    await staff.waitFor(settled + " && document.getElementById('automation-mode')?.dataset.mode === 'paused'", 'paused by an old session');
    let api = (await call(staff2, AUTOMATION)).body;
    check(!(await staff.eval("Boolean(document.querySelector('#reauth-dialog')?.open)")) &&
      writes.count('POST', MODE) === 1 && writes.count('GET', AUTOMATION) === 1 &&
      api.mode === 'paused' && api.work_routing === 'human_queue' && api.version === state.version + 1,
      '#882 AC-02: an old Staff session pauses at once, then the panel reads the record back');
    check((await panel(staff)).reason?.includes('dừng khẩn cấp'), '#882 AC-02: the stop is shown apart from the Works policy');

    await choosePolicy(staff, 'human');
    await confirmIntent(staff, '#automation-policy-apply', 'human', false);
    await staff.waitFor(settled + " && document.getElementById('automation-policy')?.dataset.policy === 'human'", 'human policy applied');
    check(writes.count('POST', MODE) === 2 && writes.count('GET', AUTOMATION) === 2 &&
      (await call(staff2, AUTOMATION)).body.work_review_policy === 'human',
      '#882 AC-02: Thủ công uses the current session and is read back');

    await choosePolicy(staff, 'hybrid');
    await confirmIntent(staff, '#automation-policy-apply', 'cancelled hybrid', true);
    await staff.waitFor("Boolean(document.querySelector('#reauth-dialog')?.open)", 'step-up for Kết hợp');
    await staff.key('Escape');
    await staff.waitFor("!document.querySelector('#reauth-dialog')?.open", 'step-up closes on Escape');
    api = (await call(staff2, AUTOMATION)).body;
    check(writes.count('POST', MODE) === 3 && api.work_review_policy === 'human',
      '#882 AC-02: a cancelled step-up leaves the Works policy unchanged');

    const prior = api.version;
    await choosePolicy(staff, 'hybrid');
    await confirmIntent(staff, '#automation-policy-apply', 'hybrid', true);
    await reauthenticate(staff, account1, ctx, check);
    await staff.waitFor(settled + " && document.getElementById('automation-policy')?.dataset.policy === 'hybrid'", 'hybrid after step-up');
    api = (await call(staff2, AUTOMATION)).body;
    check(writes.count('POST', MODE) === 5 && writes.count('GET', AUTOMATION) === 4 && api.version === prior + 1,
      '#882 AC-02: after step-up the confirmed change is sent once, after a version check, then read back');
    check(binaryAnswer(writes, MODE, 403) && binaryAnswer(writes, MODE, 200),
      '#882 AC-02: the browser reads the typed refusal and the binary success');

    await confirmIntent(staff, '#automation-resume', 'resume', true);
    await staff.waitFor(settled + " && document.getElementById('automation-mode')?.dataset.mode === 'enabled'", 'resumed inside the new window');
    check(!(await staff.eval("Boolean(document.querySelector('#reauth-dialog')?.open)")),
      '#882 AC-02: a fresh sign-in resumes without another step-up');

    // ---- AC-04: a failed read-back keeps the written state and says so ----------------------
    writes.failBefore = { method: 'GET', suffix: AUTOMATION };
    await confirmIntent(staff, '#automation-pause', 'pause, read-back fails', false);
    await staff.waitFor("document.getElementById('mod-automation-notice')?.textContent.includes('chưa đọc lại được')", 'read-back failure notice');
    check((await panel(staff)).mode === 'paused' && (await call(staff2, AUTOMATION)).body.mode === 'paused',
      '#882 AC-04: a failed read-back shows the saved stop and asks for a fresh read');
    await staff.click('#automation-read');
    await staff.waitFor(settled + " && document.getElementById('mod-automation-notice')?.textContent.trim() === ''", 'fresh read after failure');
    check((await panel(staff)).version === (await call(staff2, AUTOMATION)).body.version, '#882 AC-04: Đọc lại reconciles with the App');
  } finally { await writes.close(); }

  // ---- AC-03: system status and Nhật ký ----------------------------------------------------
  const reads = new Wire(staff);
  try {
    await reads.enable(['*' + STATUS + '*', '*' + AUDIT + '*']);
    await staff.eval("document.querySelector('#admin-rail [data-destination=system]').focus()");
    await staff.key('Enter');
    await staff.waitFor("location.pathname === '/he-thong' && Boolean(document.getElementById('system-status-facts'))", 'keyboard opens Hệ thống');
    check(true, '#882 AC-04: the rail moves between groups with the keyboard');
    const status = (await call(staff, STATUS)).body;
    const facts = await staff.eval(`(() => { const d = document.getElementById('system-status-facts').dataset; return {
      mode: d.mode, version: Number(d.version), dead: Number(d.outboxDead),
      signIn: document.getElementById('system-staff-sign-in').dataset.enabled,
      window: document.getElementById('system-reauth-window').textContent.trim() }; })()`);
    check(facts.mode === status.automation.mode && facts.version === status.automation.version &&
      facts.dead === status.outbox_dead_count && facts.signIn === String(status.staff.sign_in_enabled) &&
      facts.window === `${status.staff.reauthentication_window_seconds / 60} phút`,
      '#882 AC-03: Hệ thống shows the operational facts the App reports');
    check(binaryAnswer(reads, STATUS, 200), '#882 AC-03: system status negotiates Protobuf with no-store');

    await staff.click('#system-audit-link');
    await staff.waitFor("location.pathname === '/he-thong/nhat-ky' && " + auditLoaded, 'Nhật ký first page');
    await setInput(staff, '#audit-actor', admin2);
    await staff.key('Enter');
    await staff.waitFor(`${auditLoaded} && document.querySelector('#audit-summary').textContent.includes('khớp bộ lọc')`, 'actor filter applied');
    const expected = await allAudit(staff, `actor=${admin2}`);
    let rows = await auditRows(staff);
    check(expected.length >= 28 && rows.length === 25 && Boolean(await staff.eval(q('#audit-more-btn'))),
      '#882 AC-03: Nhật ký pages the filtered events 25 at a time');
    while (await staff.eval(q('#audit-more-btn'))) {
      const before = rows.length;
      await staff.click('#audit-more-btn');
      await staff.waitFor(`document.querySelectorAll('#audit-list [data-audit-row]').length > ${before} && ${auditLoaded}`, 'next audit page');
      rows = await auditRows(staff);
    }
    check(rows.length === expected.length && rows.every((row, i) => row.action === expected[i].action_kind),
      '#882 AC-03: every page follows the App’s newest-first order without gaps or repeats');
    check(binaryAnswer(reads, AUDIT, 200), '#882 AC-03: audit pages negotiate Protobuf with no-store');
    const text = await staff.eval("document.querySelector('#audit-page').innerText");
    check(!text.includes(REASON), '#882 AC-03: no reason text reaches Nhật ký');

    await staff.click('#audit-reset');
    await staff.waitFor(auditLoaded, 'filter cleared');
    await selectValue(staff, '#audit-action', 'seat_added');
    await staff.click('#audit-apply');
    await staff.waitFor(`${auditLoaded} && document.querySelector('#audit-summary').textContent.includes('khớp bộ lọc')`, 'seat filter applied');
    const seats = await allAudit(staff, 'action_kind=seat_added');
    rows = await auditRows(staff);
    const legacy = rows.filter((row) => row.legacy === 'true');
    check(seats.some((e) => e.actor_id === null && e.result === null) && legacy.length > 0 &&
      legacy.every((row) => row.text.includes('Không ghi nhận (bản ghi cũ)')) && rows.every((row) => row.action === 'seat_added'),
      '#882 AC-03: an older event without actor or result stays readable');

    const auditGets = reads.count('GET', AUDIT);
    await setInput(staff, '#audit-from', '2026-02-30');
    await staff.key('Enter');
    await staff.waitFor("document.activeElement?.id === 'audit-from'", 'invalid date keeps focus on its field');
    check(reads.count('GET', AUDIT) === auditGets && (await staff.eval("document.querySelector('#audit-filters').innerText")).includes('YYYY-MM-DD'),
      '#882 AC-03: an invalid date is refused in place and sends nothing');
    await setInput(staff, '#audit-from', '');
    await checkNoOverflow(staff, '/he-thong/nhat-ky', check);

    await staff.click('#audit-back');
    await staff.waitFor("location.pathname === '/he-thong'", 'back to Hệ thống');
    await staff.eval('history.back()');
    await staff.waitFor("location.pathname === '/he-thong/nhat-ky' && document.querySelectorAll('#audit-list [data-audit-row]').length > 0", 'Nhật ký restored');
    check(reads.count('GET', AUDIT) === auditGets, '#882 AC-03: returning to Nhật ký keeps the loaded rows without a new read');
  } finally { await reads.close(); }

  // ---- AC-04: a seat lost while a read is in flight drops the late answer -------------------
  await staff.goto(origin + '/kiem-duyet');
  await staff.waitFor(settled, 'panel before seat loss');
  const late = new Wire(staff);
  const tab = await openPage(admin1Ctx);
  try {
    late.holdResponse = { method: 'GET', suffix: AUTOMATION };
    await late.enable(['*' + AUTOMATION + '*']);
    await staff.click('#automation-read');
    await late.heldAnswer();
    cli('admin', 'remove', admin1, `${REASON} seat loss`);
    await tab.goto(origin + '/he-thong');
    await tab.waitFor("document.querySelector('#admin-session')?.dataset.state === 'ineligible'", 'second tab sees the lost seat');
    await tab.eval("(() => { const c = new BroadcastChannel('vink-admin-session'); c.postMessage('changed'); c.close(); })()");
    await staff.waitFor("document.querySelector('#admin-session')?.dataset.state === 'ineligible'", 'first tab drops the Staff shell');
    await late.releaseAnswer();
    await frame(staff);
    check(await staff.eval("!document.getElementById('automation-status') && !document.querySelector('#admin-rail')"),
      '#882 AC-04: after the seat is lost a late automation answer restores nothing');
  } finally {
    await late.close();
    cli('admin', 'add', admin1, `${REASON} restore`);
  }
}
