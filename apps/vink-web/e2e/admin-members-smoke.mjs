// Real-stack Chromium verification for Issue #879 (Vink Admin Thành viên, Moderator & Ghế Admin)
// against live `vink-app`, `vink-identity`, loopback `admin-host/serve.mjs`, and scratch PostgreSQL.
// Runs inside `publication-author-smoke.mjs` after `qualifyStaffBrowser` so all four ACs execute on
// the real stack without mock backends.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mailedCode, fill, q } from './auth-smoke.mjs';
import { ageStaffSessions, expireStaffSessions, checkStaffLayout } from './staff-session.mjs';
import { dialogFits, dialogSays, escapeReturnsFocus } from './admin-dialog.mjs';

const ANH_THU_1 = 'aaaaaaaa-0000-4000-8000-000000000001';
const ANH_THU_2 = 'aaaaaaaa-0000-4000-8000-000000000002';

function seedScratchMembers() {
  const dbUrl = process.env.DATABASE_URL;
  const db = dbUrl && new URL(dbUrl);
  if (
    !db ||
    db.pathname !== '/vink_verify_web_publication' ||
    !['127.0.0.1', 'localhost', '[::1]'].includes(db.hostname)
  ) {
    throw new Error('admin-members-smoke may only seed the loopback vink_verify_web_publication database');
  }

  const rows = [
    [ANH_THU_1, 'Ánh Thư', 'anh-thu'],
    [ANH_THU_2, 'Ánh Thư (bản hai)', 'anh-thu-2'],
  ];
  for (let i = 1; i <= 32; i++) {
    const suffix = String(i + 2).padStart(12, '0');
    const pad = String(i).padStart(2, '0');
    rows.push([
      `aaaaaaaa-0000-4000-8000-${suffix}`,
      `Thành viên mẫu ${pad}`,
      `thanh-vien-${pad}`,
    ]);
  }

  const sqlEsc = (s) => s.replace(/'/g, "''");
  const valuesPrincipals = rows
    .map(([id, name]) => `('${id}'::uuid, '${sqlEsc(name)}')`)
    .join(',\n  ');
  const valuesBindings = rows
    .map(([id, , handle]) => `('https://seed.vink.local', 'seed-${handle}', '${id}'::uuid)`)
    .join(',\n  ');
  const valuesHandles = rows
    .map(([id, , handle]) => `('${handle}', '${id}'::uuid)`)
    .join(',\n  ');
  const valuesProfiles = rows
    .map(([id, , handle]) => `('${id}'::uuid, '${handle}', true)`)
    .join(',\n  ');

  const sql = `
INSERT INTO principals (id, display_name) VALUES
  ${valuesPrincipals}
ON CONFLICT (id) DO NOTHING;

INSERT INTO principal_bindings (authority, subject_id, principal_id) VALUES
  ${valuesBindings}
ON CONFLICT DO NOTHING;

INSERT INTO author_handle_names (handle, principal_id) VALUES
  ${valuesHandles}
ON CONFLICT (handle) DO NOTHING;

INSERT INTO author_profiles (principal_id, current_handle, setup_complete) VALUES
  ${valuesProfiles}
ON CONFLICT (principal_id) DO NOTHING;
`;

  execFileSync('psql', ['-XAtq', '-v', 'ON_ERROR_STOP=1'], {
    env: {
      ...process.env,
      PGDATABASE: db.pathname.slice(1),
      PGHOST: db.hostname.replace(/^\[(.*)\]$/, '$1'),
      PGPORT: db.port,
      PGUSER: decodeURIComponent(db.username),
      PGPASSWORD: decodeURIComponent(db.password),
    },
    input: sql,
    encoding: 'utf8',
    stdio: ['pipe', 'pipe', 'pipe'],
  });
}

async function setInput(page, selector, value) {
  await page.eval(`(() => {
    const el = document.querySelector(${JSON.stringify(selector)});
    if (!el) throw new Error('missing input ' + ${JSON.stringify(selector)});
    el.focus();
    const proto = el.tagName === 'TEXTAREA' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
    const setter = Object.getOwnPropertyDescriptor(proto, 'value')?.set;
    setter ? setter.call(el, ${JSON.stringify(value)}) : (el.value = ${JSON.stringify(value)});
    el.dispatchEvent(new Event('input', { bubbles: true }));
  })()`);
}

async function setCheckbox(page, selector, wanted) {
  const checked = await page.eval(`Boolean(document.querySelector(${JSON.stringify(selector)})?.checked)`);
  if (checked !== wanted) {
    await page.click(selector);
  }
}

async function fillCredentials(page, userSel, passSel, account) {
  await page.eval('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');
  await fill(page, userSel, account.email);
  await fill(page, passSel, account.password);
  const ok = await page.eval(
    `document.querySelector(${JSON.stringify(userSel)})?.value === ${JSON.stringify(account.email)} && ` +
    `document.querySelector(${JSON.stringify(passSel)})?.value === ${JSON.stringify(account.password)}`
  );
  if (!ok) {
    await fill(page, userSel, account.email);
    await fill(page, passSel, account.password);
  }
}

async function adminReauthDialog(page, account, ctx) {
  await page.waitFor(q('#reauth-password'), 'reauth dialog password step');
  await fill(page, '#reauth-password', account.password);
  await page.click('#reauth-submit');
  await page.waitFor(q('#reauth-code'), 'reauth dialog OTP step');
  await fill(page, '#reauth-code', await mailedCode(ctx.args.outbox, account.email, ctx.seen));
  await page.click('#reauth-code-submit');
}

/** #1353 AC-06: the authority changes while this Admin signs in again. The waiting action is
 *  checked against the current record and is not sent. Two sign-ins: the caller's phase must have
 *  that much left of the App's ceiling (10 per network in 15 minutes). */
export async function overtakenAuthority(staff, { Wire, origin, account, adminName, principal, name, ctx, check }) {
  const modPath = `/api/v1/staff/members/${principal}/moderator`;
  const cli = (...argv) => execFileSync(process.env.VINK_E2E_APP_BIN, argv, { env: process.env, stdio: 'pipe' });
  cli('moderator', 'appoint', principal, 'never', 'verify #1353 before the overtaken revocation');
  await staff.goto(origin + '/members/' + principal);
  await staff.waitFor("document.querySelector('#moderator-status')?.innerText.trim() === 'Vô hạn'", 'the appointed member profile');
  check(ageStaffSessions(10) >= 1, 'aged Staff session before the overtaken revocation');
  const overtakenWire = new Wire(staff);
  try {
    await staff.click('#action-revoke-mod');
    await dialogSays(staff, 'member-action-dialog', {
      title: `Thu hồi quyền Moderator của ${name}?`, consequence: 'Bài đang duyệt dở trở lại hàng chờ.', label: 'Lý do nội bộ', max: 200,
    }, check);
    await setInput(staff, '#member-action-reason', 'verify #1353 overtaken revoke');
    await staff.click('#member-action-confirm');
    await staff.waitFor("Boolean(document.querySelector('#reauth-dialog')?.open)", 'the revocation asks for a second sign-in');
    check(await staff.eval(`document.querySelector('#reauth-dialog')?.textContent.includes('Thu hồi quyền Moderator của ${name}') && document.querySelector('#reauth-admin-name')?.textContent.trim() === '${adminName}'`),
      '#1353 AC-06: the second sign-in names the waiting action and the Admin');
    cli('moderator', 'revoke', principal);
    await adminReauthDialog(staff, account, ctx);
    await staff.waitFor("Boolean(document.querySelector('#member-overtaken')?.open)", 'the overtaken action is reported');
    const said = await staff.eval("document.querySelector('#member-overtaken').innerText");
    check(said.includes('Chưa thu hồi được quyền') && said.includes(`Quyền của ${name} vừa thay đổi.`) &&
      overtakenWire.count('DELETE', modPath) === 1,
      '#1353 AC-06: a changed authority stops the waiting action before a second request');
    await staff.click('#member-overtaken-view');
    await staff.waitFor("!document.querySelector('#member-overtaken')?.open && document.querySelector('#moderator-status')?.innerText.trim() === 'Chưa có'",
      '“Xem hồ sơ” shows the current authority');
  } finally {
    await overtakenWire.close();
  }
  // The same for an appointment that someone else made first.
  check(ageStaffSessions(10) >= 1, 'aged Staff session before the overtaken appointment');
  const appointWire = new Wire(staff);
  try {
    await staff.click('#action-appoint');
    await staff.waitFor("Boolean(document.querySelector('#member-action-dialog')?.open)", 'appoint dialog opens');
    await setInput(staff, '#member-action-reason', 'verify #1353 overtaken appoint');
    await staff.click('#member-action-confirm');
    await staff.waitFor("Boolean(document.querySelector('#reauth-dialog')?.open)", 'the appointment asks for a second sign-in');
    cli('moderator', 'appoint', principal, 'never', 'verify #1353 appointed elsewhere');
    await adminReauthDialog(staff, account, ctx);
    await staff.waitFor("document.querySelector('#member-overtaken')?.open && document.querySelector('#member-overtaken').innerText.includes('Chưa bổ nhiệm được')", 'the overtaken appointment is reported');
    check(appointWire.count('POST', modPath) === 1, '#1353 AC-06: “Chưa bổ nhiệm được” after one refused request and no second one');
    await staff.click('#member-overtaken-view');
    await staff.waitFor("document.querySelector('#moderator-status')?.innerText.trim() === 'Vô hạn'", 'the profile shows the appointment made elsewhere');
  } finally {
    await appointWire.close();
  }
}

async function adminSignInFull(page, account, ctx) {
  await page.waitFor(q('#staff-sign-in-email'), 'staff sign-in password step');
  await fillCredentials(page, '#staff-sign-in-email', '#staff-sign-in-password', account);
  await page.click('#staff-sign-in-submit');
  await page.waitFor(q('#staff-sign-in-code'), 'staff sign-in OTP step');
  await fill(page, '#staff-sign-in-code', await mailedCode(ctx.args.outbox, account.email, ctx.seen));
  await page.click('#staff-sign-in-code-submit');
}

// R2 #914 artboards 01/02/03/12: the same real state at phone, rail and wide widths, light and
// dark, for side-by-side review against the design. PNGs are written only with --capture full.
async function captureMembersR2(page, scene, target) {
  try {
    for (const [width, themes] of [[390, ['light', 'dark']], [834, ['light']], [1280, ['light', 'dark']], [1440, ['light', 'dark']]]) {
      await page.viewport(width, 900);
      await page.eval('window.scrollTo(0, 0)');
      for (const theme of themes) {
        await page.send('Emulation.setEmulatedMedia', {
          features: [{ name: 'prefers-color-scheme', value: theme }],
        });
        // A theme switch runs colour transitions: shoot the settled state, not a blend.
        await page.eval('Promise.all(document.getAnimations().map(a => a.finished.catch(() => null)))');
        await page.eval('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');
        await page.capture(`admin-926-${scene}-${width}x900-${theme}`, {
          scenario: '#926-admin-members-r2',
          state: scene,
          requestedScene: { width, height: 900, scale: 100, theme: 'system' },
          emulatedColorScheme: theme,
          target,
          boundary: 'Admin CSR · App + Identity + PostgreSQL scratch',
        });
      }
    }
  } finally {
    await page.send('Emulation.setEmulatedMedia', { features: [] });
    await page.viewport(1440, 900);
  }
}

async function checkNoOverflow(page, label, check) {
  for (const width of [320, 390, 834, 1280, 1440]) {
    await page.viewport(width, 844);
    await page.eval('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');
    const fits = await page.eval(`innerWidth === ${width} && document.documentElement.scrollWidth <= innerWidth`);
    check(fits, `#926 ${label} fits without horizontal overflow at ${width}px`);
  }
  await page.viewport(1440, 900);
}

export async function adminMembers(staff, { ctx, account, principalAdmin, principalA, authorPage, Wire, call, check }) {
  console.log('  #879 Vink Admin Thành viên, Moderator & Ghế Admin (real API + PostgreSQL):');
  const origin = process.env.VINK_STAFF_ORIGIN;
  seedScratchMembers();

  // ---- AC-01: search, cursor pagination, exact principal_id & Back preservation ------------------
  await staff.viewport(1440, 900);
  const observer = await staff.send('Page.addScriptToEvaluateOnNewDocument', { source: `{
    const blocked = window.adminStyleViolations = [];
    document.addEventListener('securitypolicyviolation', event => {
      if (event.disposition === 'enforce' && event.effectiveDirective.startsWith('style-src')) {
        blocked.push(event.effectiveDirective);
      }
    });
  }` });
  await staff.goto(origin + '/members');
  await staff.send('Page.removeScriptToEvaluateOnNewDocument', observer);
  await staff.waitFor("document.querySelectorAll('#members-list .vk-admin-list__item').length >= 30 && Boolean(document.querySelector('#members-load-more'))",
    'members first page loaded with cursor continuation');
  await checkNoOverflow(staff, '/members', check);
  await captureMembersR2(staff, 'danh-sach', '#members-list');

  // The scaffold sets the measured bottom bar height through CSSOM, which CSP allows.
  const styles = await staff.eval(`({
    blocked: window.adminStyleViolations,
    inlinePrimitives: Array.from(document.querySelectorAll(
      ':is(.vk-ui-surface, .vk-ui-stack, .vk-ui-grid, .vk-ui-avatar)[style]',
    ), el => el.className),
  })`);
  check(styles.blocked.length === 0 && styles.inlinePrimitives.length === 0,
    `Admin CSP: no blocked styles or inline styles on the four UI primitives (${JSON.stringify(styles)})`);
  const avatarTone = await staff.eval(`(() => {
    const avatar = document.querySelector('#members-list .vk-ui-avatar:not([data-tone="neutral"])');
    if (!avatar) return null;
    const css = getComputedStyle(avatar);
    const want = css.getPropertyValue('--vk-avatar-' + avatar.dataset.tone).trim();
    return want !== '' && css.getPropertyValue('--vk-ui-avatar-bg').trim() === want;
  })()`);
  check(avatarTone === true, 'Admin CSP: member Avatar takes its identity tone from data-tone');

  // Check 4 navigation destinations and pill search bar presence (R2 00/01/12/15).
  const navCount = await staff.eval("document.querySelectorAll('#admin-rail .vk-ui-nav-item').length");
  check(navCount === 4, '#926 AC-01: shell renders all 4 Admin destinations in rail');
  const hasSearchPill = await staff.eval("Boolean(document.querySelector('#members-search .vk-ui-search__shell'))");
  check(hasSearchPill, '#926 AC-02: member search renders filled pill bar');

  // Load page 2, scroll down, open a lower row, and test Back restores pages + scroll + focus.
  await staff.click('#members-load-more');
  await staff.waitFor("document.querySelectorAll('#members-list .vk-admin-list__item').length > 30",
    'cursor pagination appends second page');
  const countAfterMore = await staff.eval("document.querySelectorAll('#members-list .vk-admin-list__item').length");
  check(countAfterMore >= 34, `cursor pagination loaded ${countAfterMore} seeded rows`);

  const targetRowId = await staff.eval("document.querySelectorAll('#members-list a.vk-admin-row')[25]?.id ?? ''");
  const targetPid = targetRowId.replace(/^member-link-/, '');
  assert.ok(targetPid.length > 10, 'expected a row link id to focus');
  await staff.eval(`(() => { const el = document.getElementById(${JSON.stringify(targetRowId)}); el.scrollIntoView({ block: 'center' }); })()`);
  await staff.eval('window.scrollY > 100 || window.scrollTo(0, 600)');
  const savedScroll = await staff.eval('window.scrollY');

  const navWire = new Wire(staff);
  try {
    await staff.click('#' + targetRowId);
    await staff.waitFor(`location.pathname === '/members/${targetPid}' && Boolean(document.querySelector('#profile-facts'))`,
      'member profile opens from list row');
    const card = await staff.eval(`(() => {
      const surface = document.querySelector('.vk-ui-surface:has(> #profile-moderator)');
      const stack = document.querySelector('#profile-moderator > .vk-ui-stack');
      if (!surface || !stack) return null;
      const s = getComputedStyle(surface);
      return [s.paddingTop, s.borderTopLeftRadius, getComputedStyle(stack).rowGap].join(' ');
    })()`);
    check(card === '24px 20px 12px',
      `Admin CSP: profile card keeps Surface padding/radius and Stack gap (got ${card})`);
    const getsBeforeBack = navWire.count('GET', '/api/v1/staff/members');
    await staff.click('#profile-back-btn');
    await staff.waitFor("location.pathname === '/members' && Boolean(document.querySelector('#members-list'))",
      'Back returns to /members');
    await staff.waitFor(`document.activeElement?.id === ${JSON.stringify(targetRowId)}`,
      'Back restores focus onto previously opened member row');
    const restoredCount = await staff.eval("document.querySelectorAll('#members-list .vk-admin-list__item').length");
    const restoredScroll = await staff.eval('window.scrollY');
    check(
      restoredCount === countAfterMore &&
      navWire.count('GET', '/api/v1/staff/members') === getsBeforeBack &&
      Math.abs(restoredScroll - savedScroll) < 40,
      '#879 AC-01: Back restores loaded pages, scroll position and focus without resetting list',
    );
  } finally {
    await navWire.close();
  }

  // Similar handles (`anh-thu` vs `anh-thu-2`), deep-link reload via find_member_by_id, Back keeps q.
  const memberSearch = '/api/v1/staff/members';
  const searchWire = new Wire(staff);
  try {
    await setInput(staff, '#members-q', 'anh-thu');
    await staff.key('Enter');
    await staff.waitFor(`Boolean(document.querySelector('#member-link-${ANH_THU_1}')) && Boolean(document.querySelector('#member-link-${ANH_THU_2}'))`,
      'Enter submits the member search');
    check(searchWire.count('GET', memberSearch) === 1, '#920: Enter submits the member search once');

    await staff.key('Tab');
    check(await staff.eval("document.activeElement?.id === 'members-q-clear'"),
      '#920: Tab reaches the member search clear action');
    await staff.key('Enter');
    await staff.waitFor("document.querySelectorAll('#members-list .vk-admin-list__item').length >= 30",
      'clearing the member search restores the first unfiltered page');
    check(searchWire.count('GET', memberSearch) === 2 &&
      await staff.eval("document.activeElement?.id === 'members-q' && document.activeElement.value === ''"),
    '#920: clearing the search reads the unfiltered list once and returns focus');
  } finally {
    await searchWire.close();
  }

  await setInput(staff, '#members-q', 'anh-thu');
  await staff.click('#members-search-submit');
  await staff.waitFor(`Boolean(document.querySelector('#member-link-${ANH_THU_1}')) && Boolean(document.querySelector('#member-link-${ANH_THU_2}'))`,
    'search shows both similar handles anh-thu and anh-thu-2');
  await staff.click(`#member-link-${ANH_THU_1}`);
  await staff.waitFor(`location.pathname === '/members/${ANH_THU_1}' && document.querySelector('#admin-page-title')?.textContent.trim() === 'Ánh Thư'`,
    'opens exact principal_id for anh-thu');
  await checkNoOverflow(staff, '/members/:principal_id', check);

  // Deep-link reload against PostgreSQL resolves exact `principal_id` without confusing anh-thu-2.
  const lookupWire = new Wire(staff);
  try {
    await staff.send('Page.reload', { ignoreCache: true });
    await staff.waitFor("document.querySelector('#admin-session')?.dataset.state === 'active' && Boolean(document.querySelector('#profile-facts'))",
      'deep-link reload restores active profile via find_member_by_id');
    check(lookupWire.count('GET', `${memberSearch}/${ANH_THU_1}`) === 1 && lookupWire.count('GET', memberSearch) === 0,
      '#1349 AC-04: a deep link reads the member once and never scans the directory');
  } finally {
    await lookupWire.close();
  }
  const resolvedName = await staff.eval("document.querySelector('#admin-page-title')?.textContent.trim()");
  const resolvedHandle = await staff.eval("document.querySelector('#profile-handle')?.textContent.trim() ?? ''");
  check(
    resolvedName === 'Ánh Thư' && resolvedHandle === '@anh-thu',
    '#879 AC-01 (CHOICE-01): deep-link reload resolves exact principal_id among similar handles',
  );

  // Navigate back to list and search `tac-gia` for AC-02 & AC-04 tests on `principalA`.
  await staff.click('#profile-back-btn');
  await staff.waitFor("location.pathname === '/members'", 'returns to /members');
  await setInput(staff, '#members-q', 'Tác giả [Mẫu]');
  await staff.click('#members-search-submit');
  await staff.waitFor(`Boolean(document.querySelector('#member-link-${principalA}'))`, 'finds principalA by display name');
  await staff.click(`#member-link-${principalA}`);
  await staff.waitFor(`location.pathname === '/members/${principalA}' && Boolean(document.querySelector('#action-appoint'))`,
    'opens principalA profile ready for Moderator appointment');

  // Verify read-only moderation groups call succeeds (JSON returns top-level array).
  const groupsResp = await call(staff, '/api/v1/staff/moderation/groups');
  check(groupsResp.status === 200 && Array.isArray(groupsResp.body),
    '#879 AC-02: GET /api/v1/staff/moderation/groups contract is reachable read-only');

  // ---- AC-02 + AC-04: Appoint Moderator (30d) + double-click gate ----------------------------
  const modPath = `/api/v1/staff/members/${principalA}/moderator`;
  const doubleWire = new Wire(staff);
  try {
    doubleWire.hold = { method: 'POST', suffix: modPath };
    await doubleWire.enable(['*' + modPath]);
    const appointCopy = { title: 'Bổ nhiệm Tác giả [Mẫu] làm Moderator?', label: 'Lý do nội bộ', max: 200 };
    await staff.click('#action-appoint');
    await dialogSays(staff, 'member-action-dialog', appointCopy, check);
    await dialogFits(staff, 'member-action-dialog', check);
    await escapeReturnsFocus(staff, 'member-action-dialog', 'action-appoint', check);
    await staff.click('#action-appoint');
    await dialogSays(staff, 'member-action-dialog', appointCopy, check);
    await staff.click('label[for=member-action-term-30d]');
    await setInput(staff, '#member-action-reason', 'verify #879 appoint bounded moderator');
    await staff.click('#member-action-confirm');
    await doubleWire.heldRequest();
    // Second click while in flight must be ignored (Pending state / InFlight gate).
    await staff.eval("document.querySelector('#member-action-confirm')?.click()");
    check(doubleWire.count('POST', modPath) === 1,
      '#879 AC-04: double-click while in flight sends only one POST /moderator');
    await doubleWire.release();
    await staff.waitFor("document.querySelector('#moderator-status')?.innerText.includes('Tới ')",
      'bounded Moderator appointment is reflected on profile');
  } finally {
    await doubleWire.close();
  }

  // ---- AC-03 (5m step-up) + AC-02 Renew Moderator to indefinite -------------------------------
  check(ageStaffSessions(10) >= 1, 'aged Staff session past 5-minute window before renew');
  const renewWire = new Wire(staff);
  try {
    await staff.click('#action-renew');
    await staff.waitFor("Boolean(document.querySelector('#member-action-dialog')?.open)", 'renew dialog opens');
    await staff.click('label[for=member-action-term-indefinite]');
    await setInput(staff, '#member-action-reason', 'verify #879 renew indefinite');
    await staff.click('#member-action-confirm');
    await staff.waitFor("Boolean(document.querySelector('#reauth-dialog')?.open)",
      '5m step-up reauth dialog opens on PATCH /moderator refusal');
    await checkStaffLayout(staff, 'reauth', check);
    await staff.key('Escape');
    await staff.waitFor("!document.querySelector('#reauth-dialog')?.open", 'cancelling reauth closes dialog');
    check(
      renewWire.count('PATCH', modPath) === 1 &&
      await staff.eval("document.querySelector('#moderator-status')?.innerText.includes('Tới ')"),
      '#879 AC-03: cancelled 5m step-up leaves bounded Moderator term unchanged',
    );
    await staff.click('#action-renew');
    await staff.waitFor("Boolean(document.querySelector('#member-action-dialog')?.open)", 'reopen renew dialog');
    await staff.click('label[for=member-action-term-indefinite]');
    await setInput(staff, '#member-action-reason', 'verify #879 renew after step-up');
    await staff.click('#member-action-confirm');
    await staff.waitFor("Boolean(document.querySelector('#reauth-dialog')?.open)", 'reauth dialog opens again');
    await fill(staff, '#reauth-password', 'wrong-test-password');
    await staff.click('#reauth-submit');
    await staff.waitFor(`document.querySelector('#reauth-dialog')?.open &&
      document.querySelector('#reauth-dialog').innerText.includes('Mật khẩu chưa đúng.') &&
      document.activeElement.id === 'reauth-password' && document.activeElement.value === ''`,
      'wrong password leaves the dialog open and focuses the cleared field');
    check(expireStaffSessions(account.username) > 0, 'expire only this Admin in scratch');
    await fill(staff, '#reauth-password', account.password);
    await staff.click('#reauth-submit');
    await staff.waitFor(`document.querySelector('#staff-sign-in-email') && !document.querySelector('#reauth-dialog')?.open`,
      'an expired session switches to full login');
    check(renewWire.count('PATCH', modPath) === 2, 'recovery waits for both factors');
    await adminSignInFull(staff, account, ctx);
    await staff.waitFor("document.querySelector('#moderator-status')?.innerText.includes('Vô hạn')",
      'reauth completes and PATCH /moderator replays once to indefinite');
    check(renewWire.count('PATCH', modPath) === 3,
      '#879 AC-03: reauth replays PATCH /moderator exactly once');
    // The App only extends a term, so an indefinite appointment offers no working “Đổi thời hạn”.
    check(await staff.eval("document.querySelector('#action-set-term')?.getAttribute('aria-disabled') === 'true' && Boolean(document.querySelector('#action-revoke-mod')) && !document.querySelector('#action-renew')"),
      '#1353 AC-02: an indefinite appointment offers revocation, with the term change held back');
  } finally {
    await renewWire.close();
  }

  // ---- AC-04 (dropped ACK -> Uncertain -> reconcile) + AC-02 (Admin seat grant/revoke) -----
  const seatsPath = '/api/v1/staff/admin-seats';
  const lostSeatWire = new Wire(staff);
  try {
    lostSeatWire.drop = { method: 'POST', suffix: seatsPath };
    await lostSeatWire.enable(['*' + seatsPath]);
    await staff.click('#action-add-seat');
    await staff.waitFor("Boolean(document.querySelector('#member-action-dialog')?.open)", 'add admin seat dialog opens');
    await setInput(staff, '#member-action-reason', 'verify #879 grant admin seat lost ACK');
    await staff.click('#member-action-confirm');
    await staff.waitFor("document.querySelector('#seat-notice')?.innerText.includes('Chưa rõ') && Boolean(document.querySelector('#seat-notice button'))",
      'dropped ACK shows Uncertain notice with reconcile action');
    check(lostSeatWire.dropped === 1 && lostSeatWire.count('POST', seatsPath) === 1,
      '#879 AC-04: dropped ACK triggers uncertain state and never blind-replays POST /admin-seats');
  } finally {
    await lostSeatWire.close();
  }
  await staff.click('#seat-notice button');
  await staff.waitFor("document.querySelector('#seat-status')?.innerText.trim() === 'Đang có ghế'",
    'reconcile read confirms committed seat count (2 seats)');

  // Revoke Moderator on principalA while keeping Admin seat & Product isolation (ADM-01@r3).
  await staff.click('#action-revoke-mod');
  await staff.waitFor("Boolean(document.querySelector('#member-action-dialog')?.open)", 'revoke mod dialog opens');
  await setInput(staff, '#member-action-reason', 'verify #879 revoke moderator keep seat');
  await staff.click('#member-action-confirm');
  await staff.waitFor("document.querySelector('#moderator-status')?.innerText.trim() === 'Chưa có'",
    'Moderator appointment revoked');
  check(await staff.eval("document.querySelector('#seat-status')?.innerText.trim() === 'Đang có ghế'"),
    '#879 AC-02: revoking Moderator keeps Admin seat independent (ADM-01@r3)');
  check((await call(authorPage, '/api/v1/moderation/works/queue')).status === 403,
    '#879 AC-02: Admin seat grant does not grant Product moderation access');

  // Remove principalA's Admin seat cleanly.
  await staff.click('#action-remove-seat');
  await staff.waitFor("Boolean(document.querySelector('#member-action-dialog')?.open)", 'remove admin seat dialog opens');
  await setInput(staff, '#member-action-reason', 'verify #879 remove second admin seat');
  await staff.click('#member-action-confirm');
  await staff.waitFor("document.querySelector('#seat-status')?.innerText.trim() === 'Chưa có'",
    'principalA Admin seat removed cleanly (back to 1 seat)');

  // ---- AC-03: Last Admin seat self-revoke (/last-seat): cancel, concurrent conflict, 2FA -> 204 ----
  await staff.goto(origin + `/members/${principalAdmin}`);
  await staff.waitFor("Boolean(document.querySelector('#action-last-seat')) && document.querySelector('#seat-status')?.innerText.trim() === 'Ghế Admin duy nhất'",
    'viewer sole seat shows Thao tác ghế cuối');
  await captureMembersR2(staff, 'ho-so', '#profile-heading');
  await staff.click('#action-last-seat');
  await staff.waitFor(`location.pathname === '/members/${principalAdmin}/last-seat' && Boolean(document.querySelector('#last-seat-step1-next'))`,
    'last-seat Step 1 renders');
  await captureMembersR2(staff, 'ghe-cuoi', '#last-seat-heading');

  await setInput(staff, '#last-seat-reason', 'verify #879 last seat self revoke');
  await setCheckbox(staff, '#last-seat-confirm', true);
  await staff.click('#last-seat-step1-next');
  await staff.waitFor(q('#last-seat-password'), 'last-seat Step 2 password step');

  await checkStaffLayout(staff, 'last-seat', check);
  // Mid-flow cancel keeps the seat intact.
  await staff.click('#last-seat-cancel');
  await staff.waitFor(`location.pathname === '/members/${principalAdmin}' && Boolean(document.querySelector('#action-last-seat'))`,
    'mid-flow cancel returns to profile with sole seat preserved');

  // Concurrent seat change triggers 409 not_last_seat & reconciles cleanly.
  await staff.click('#action-last-seat');
  await staff.waitFor(q('#last-seat-step1-next'), 're-enter last-seat Step 1');
  await setInput(staff, '#last-seat-reason', 'verify #879 concurrent seat change');
  await setCheckbox(staff, '#last-seat-confirm', true);
  await staff.click('#last-seat-step1-next');
  await staff.waitFor(q('#last-seat-password'), 'last-seat Step 2 before concurrent seat add');

  execFileSync(process.env.VINK_E2E_APP_BIN, ['admin', 'add', principalA, 'verify #879 concurrent seat'], { env: process.env, stdio: 'pipe' });
  await fill(staff, '#last-seat-password', account.password);
  await staff.click('#last-seat-password-submit');
  await staff.waitFor("Boolean(document.querySelector('#last-seat-stale-back')) && document.querySelector('#last-seat-notice')?.innerText.includes('không còn là ghế Admin cuối')",
    '409 not_last_seat reconciles stale last-seat basis');
  await staff.click('#last-seat-stale-back');
  await staff.waitFor(`location.pathname === '/members/${principalAdmin}' && Boolean(document.querySelector('#action-remove-seat'))`,
    'reconciled profile reflects 2 admin seats (no longer last seat)');

  // Remove principalA's seat via CLI, reload viewer profile, then complete full last-seat self-revoke.
  execFileSync(process.env.VINK_E2E_APP_BIN, ['admin', 'remove', principalA, 'verify #879 restore single seat'], { env: process.env, stdio: 'pipe' });
  await staff.goto(`${origin}/members/${principalAdmin}`);
  await staff.waitFor("Boolean(document.querySelector('#action-last-seat')) && document.querySelector('#seat-status')?.innerText.trim() === 'Ghế Admin duy nhất'",
    'reloaded profile returns to 1 admin seat');

  await staff.click('#action-last-seat');
  await staff.waitFor(q('#last-seat-step1-next'), 'last-seat Step 1 final run');
  await setInput(staff, '#last-seat-reason', 'verify #879 complete last seat revoke');
  await setCheckbox(staff, '#last-seat-confirm', true);
  await staff.click('#last-seat-step1-next');
  await staff.waitFor(q('#last-seat-password'), 'last-seat Step 2 final run');
  await fill(staff, '#last-seat-password', account.password);
  await staff.click('#last-seat-password-submit');
  await staff.waitFor(q('#last-seat-code') + " && document.activeElement?.id === 'last-seat-code'",
    'last-seat Step 3 email OTP opens and focuses code input');

  await fill(staff, '#last-seat-code', await mailedCode(ctx.args.outbox, account.email, ctx.seen));
  await staff.click('#last-seat-code-submit');
  await staff.waitFor("document.querySelector('#admin-session')?.dataset.state === 'ineligible' && Boolean(document.querySelector('#last-seat-revoked-notice'))",
    '204 last-seat revoke moves session to ineligible with operator recovery notice');
  check(
    await staff.eval("document.querySelector('#last-seat-revoked-notice')?.innerText.includes('vink-app admin add')"),
    '#879 AC-03: ineligible screen explains 0 admin seats and vink-app admin add recovery',
  );

  // Restore viewer's admin seat and sign back in cleanly for downstream publication tests.
  await staff.click('#staff-ineligible-logout');
  await staff.waitFor("document.querySelector('#admin-session')?.dataset.state === 'anonymous'",
    'ineligible sign-out clears session cleanly');
  execFileSync(process.env.VINK_E2E_APP_BIN, ['admin', 'add', principalAdmin, 'restore viewer admin seat after #879'], { env: process.env, stdio: 'pipe' });
  await adminSignInFull(staff, account, ctx);
  await staff.waitFor("document.querySelector('#admin-session')?.dataset.state === 'active'",
    'restored admin signs back in cleanly for publication suite');
  check(true, '#879 AC-01..AC-04 all passed on live stack');
}
