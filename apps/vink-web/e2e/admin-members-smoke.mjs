// Real-stack Chromium verification for Issue #879 (Vink Admin Thành viên, Moderator & Ghế Admin)
// against live `vink-app`, `vink-identity`, loopback `admin-host/serve.mjs`, and scratch PostgreSQL.
// Runs inside `publication-author-smoke.mjs` after `qualifyStaffBrowser` so all four ACs execute on
// the real stack without mock backends.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { mailedCode, fill, q } from './auth-smoke.mjs';
import { copyIdentity, longEmail, narrowIdentity } from './admin-identity.mjs';
import { seedStaffEmails, whileEmailReadIsBlocked, ageStaffSessions, expireStaffSessions, checkStaffLayout } from './staff-session.mjs';
import { dialogFits, dialogSays, escapeReturnsFocus } from './admin-dialog.mjs';

const ANH_THU_1 = 'aaaaaaaa-0000-4000-8000-000000000001';
const ANH_THU_2 = 'aaaaaaaa-0000-4000-8000-000000000002';

const sameName = [
  { id: '00000000-0000-7000-8000-000000001451', subject: randomUUID(), email: longEmail },
  { id: '00000000-0000-7000-8000-000000001452', subject: randomUUID(), email: 'second@example.test' },
  { id: '00000000-0000-7000-8000-000000001453', subject: randomUUID(), email: 'handle@example.test' },
];
const absentId = '00000000-0000-7000-8000-000000001454';
const deletedId = '00000000-0000-7000-8000-000000001455';

async function checkMemberIdentity(staff, origin, check) {
  const row = id => '#member-link-' + id;
  const ready = id => `Boolean(document.querySelector('${row(id)} .vk-admin-row__email'))`;
  const profile = id => `location.pathname === '/members/${id}' && Boolean(document.querySelector('#profile-email'))`;
  await staff.goto(origin + '/members');
  await staff.waitFor(ready(deletedId), 'identity fixtures loaded');
  await narrowIdentity(staff, 'members', row(sameName[0].id), check);
  for (const { id, email } of sameName) {
    const handle = id === sameName[2].id ? '@ban-doc-thu' : 'Chưa có địa chỉ';
    const info = await staff.eval(`['name','email','handle'].map(part => document.querySelector('${row(id)} .vk-admin-row__' + part).textContent.trim())`);
    assert.deepEqual(info, ['Minh Thư', email, handle]);
    await staff.click(row(id));
    await staff.waitFor(profile(id) + " && Boolean(document.querySelector('#action-appoint'))", 'identity before granting roles');
    assert.equal(await staff.eval("document.querySelector('#profile-heading').textContent.trim()"), 'Minh Thư');
    assert.equal(await staff.eval("document.querySelector('#profile-email').textContent.trim()"), email);
    assert.equal(await staff.eval("document.querySelector('#profile-handle').textContent.trim()"), handle);
    if (email === longEmail) {
      await copyIdentity(staff, 'profile', '#profile-email', '#profile-copy-email', '#profile-reference', '#profile-copy-id', id, check);
    } else {
      await narrowIdentity(staff, id === sameName[2].id ? 'handle' : 'twin', '#profile-heading', check);
    }
    await staff.click('#profile-back-btn');
    await staff.waitFor(ready(deletedId), 'return to directory');
  }
  check(true, '#1445 distinguishes members with the same name before assigning authority, with or without a handle');
  const missing = async (id, state, label) => {
    const read = selector => staff.eval(`(() => { const el = document.querySelector('${selector}'); return [el.dataset.emailState, el.textContent.trim()]; })()`);
    assert.deepEqual(await read(row(id) + ' .vk-admin-row__email'), [state, label]);
    await staff.click(row(id));
    await staff.waitFor(profile(id), 'profile ' + state);
    assert.deepEqual(await read('#profile-email'), [state, label]);
    assert.equal(await staff.eval("Boolean(document.querySelector('#profile-copy-email'))"), false);
    await staff.click('#profile-back-btn');
    await staff.waitFor(ready(deletedId), 'directory still usable after ' + state);
  };
  await missing(absentId, 'absent', 'Chưa có email');
  await missing(deletedId, 'deleted', 'Đã xóa (không còn email)');
  await whileEmailReadIsBlocked(async () => {
    await staff.goto(origin + '/members');
    await staff.waitFor(ready(deletedId), 'list after real Identity timeout');
    await missing(sameName[1].id, 'unavailable', 'Chưa đọc được email');
  });
  check(true, '#1445 absent, deleted and timed out email states stay distinct on the directory and profile');
}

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

  seedStaffEmails(sameName);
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
BEGIN;
INSERT INTO principals (id, display_name) VALUES
  ${sameName.map(({ id }) => `('${id}', 'Minh Thư')`).join(',')},
  ('${absentId}', 'Người đọc chưa có email'), ('${deletedId}', 'Người đọc đã xóa');
INSERT INTO principal_bindings (authority, subject_id, principal_id) VALUES
  ${sameName.map(({ id, subject }) => `('vink-identity','${subject}','${id}')`).join(',')},
  ('vink-identity','${randomUUID()}','${deletedId}');
INSERT INTO account_deletions (account_id, operation_id, accepted_at, principal_id)
  VALUES ('${randomUUID()}','${randomUUID()}',now(),'${deletedId}');
INSERT INTO author_handle_names (handle, principal_id) VALUES ('ban-doc-thu','${sameName[2].id}');
INSERT INTO author_profiles (principal_id, current_handle, setup_complete) VALUES ('${sameName[2].id}','ban-doc-thu',true);
COMMIT;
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

const BOT_RULE = 'Bot không thể làm Moderator hoặc giữ ghế Admin.';
/** The three role cards and every role button of a profile. */
const ROLE_PARTS = '#profile-moderator, #profile-seat, #moderator-groups, [id^="action-"]';

/** The operator CLI is the only way to make a bot; the App then declares its kind by itself. */
export function createBot(name) {
  const said = execFileSync(process.env.VINK_E2E_APP_BIN, ['bot', 'create', randomUUID(), name],
    { env: process.env, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] });
  const id = /^created bot ([0-9a-f-]{36}) /m.exec(said)?.[1];
  assert.ok(id, 'vink-app bot create names the new principal');
  return id;
}

/** The same member reads as an App of another version would answer them. `account_kind` is field
 *  12 of `Member`: moved to an unused number it reads as absent, with another value as unknown.
 *  Both edits keep the length, so the framing of the real Protobuf answer stays valid. */
class OtherAppVersion {
  static BOT = Buffer.from('\x62\x03bot', 'latin1');
  static AS = {
    absent: Buffer.from('\x7a\x03bot', 'latin1'),
    unknown: Buffer.from('\x62\x03xyz', 'latin1'),
  };

  constructor(page, kind) {
    this.page = page;
    this.kind = kind; // 'absent', 'unknown', or null for the answer as it is
    this.hold = false; // keep the next member read until release()
    this.held = null;
    this.edited = 0;
    this.requests = [];
    this.responses = [];
    this.listener = (message) => {
      if (message.sessionId !== page.sessionId) return;
      const { method, params } = message;
      if (method === 'Network.requestWillBeSent') {
        this.requests.push(`${params.request.method} ${new URL(params.request.url).pathname}`);
      }
      if (method === 'Network.responseReceived') {
        this.responses.push(`${params.response.status} ${new URL(params.response.url).pathname}`);
      }
      if (method === 'Fetch.requestPaused') this.answer(params).catch((error) => { this.failed = error; });
    };
    page.cdp.listeners.push(this.listener);
  }

  open() {
    return this.page.send('Fetch.enable', { patterns: [{ urlPattern: '*/api/v1/staff/members*', requestStage: 'Response' }] });
  }

  async answer(paused) {
    const { requestId, request, responseStatusCode, responseHeaders } = paused;
    if (this.hold && request.method === 'GET') {
      this.hold = false;
      this.held = paused;
      return;
    }
    if (!this.kind || request.method !== 'GET' || responseStatusCode !== 200) {
      await this.page.send('Fetch.continueRequest', { requestId });
      return;
    }
    const { body, base64Encoded } = await this.page.send('Fetch.getResponseBody', { requestId });
    const bytes = Buffer.from(body, base64Encoded ? 'base64' : 'utf8');
    for (let at = bytes.indexOf(OtherAppVersion.BOT); at >= 0; at = bytes.indexOf(OtherAppVersion.BOT, at + 1)) {
      OtherAppVersion.AS[this.kind].copy(bytes, at);
      this.edited += 1;
    }
    await this.page.send('Fetch.fulfillRequest', {
      requestId, responseCode: 200, body: bytes.toString('base64'),
      responseHeaders: responseHeaders.filter(({ name }) => !/^content-(length|encoding)$/i.test(name)),
    });
  }

  async release() {
    const paused = this.held;
    assert.ok(paused, 'a member read is held');
    this.held = null;
    await this.answer(paused);
  }

  count(method, path) {
    return this.requests.filter((request) => request === `${method} ${path}`).length;
  }

  async close() {
    this.page.cdp.listeners = this.page.cdp.listeners.filter((listener) => listener !== this.listener);
    await this.page.send('Fetch.disable').catch(() => {});
    assert.equal(this.failed, undefined, 'every edited member read was answered');
  }
}

/** The refused role change: its title, the rule, and that closing it leads to the profile. */
async function refusedForBot(staff, title, check) {
  await staff.waitFor("Boolean(document.querySelector('#member-overtaken')?.open)", `“${title}” is reported`);
  const said = await staff.eval(`(() => {
    const dialog = document.querySelector('#member-overtaken');
    return { title: document.getElementById(dialog.getAttribute('aria-labelledby'))?.textContent.trim(), text: dialog.innerText };
  })()`);
  check(said.title === title && said.text.includes(BOT_RULE) && !said.text.includes('vừa thay đổi') &&
    !(await staff.eval("Boolean(document.querySelector('#member-action-dialog')?.open)")),
  `#1293 AC-04: “${title}” gives the rule for bots (${JSON.stringify(said)})`);
  await staff.click('#member-overtaken-view');
  await staff.waitFor("!document.querySelector('#member-overtaken')?.open && document.activeElement?.id === 'profile-heading'",
    '“Xem hồ sơ” moves focus to the profile heading');
}

const BOT_PROFILE = `document.querySelector('#profile-bot-notice')?.textContent.trim() === ${JSON.stringify(BOT_RULE)} &&
  document.querySelector('#profile-kind')?.textContent.trim() === 'Bot' && !document.querySelector('${ROLE_PARTS}')`;

async function confirmRole(staff, action, reason) {
  await staff.click(action);
  await staff.waitFor("Boolean(document.querySelector('#member-action-dialog')?.open)", `${action} dialog opens`);
  await setInput(staff, '#member-action-reason', reason);
  await staff.click('#member-action-confirm');
}

/** Every Bot label is whole and nothing reaches past the page, at the review widths, both text
 *  sizes and both themes. 320 px is the narrowest width D1 promises. */
async function botLayout(staff, scene, target, shown, check) {
  const failures = [];
  try {
    for (const width of [320, 390, 768, 1280]) for (const scale of [100, 200]) for (const theme of ['light', 'dark']) {
      await staff.viewport(width, 900);
      await staff.send('Emulation.setEmulatedMedia', { features: [
        { name: 'prefers-color-scheme', value: theme }, { name: 'prefers-reduced-motion', value: 'reduce' }] });
      await staff.eval(`document.documentElement.style.fontSize = '${scale}%'; window.scrollTo(0, 0)`);
      await staff.eval('document.fonts.ready.then(() => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r))))');
      const wrong = await staff.eval(`(() => {
        const labels = [...document.querySelectorAll('#main .vk-admin-bot-label')];
        const cut = labels.filter(label => {
          const box = label.getBoundingClientRect(), word = label.lastElementChild.getBoundingClientRect();
          return label.innerText.trim() !== 'Bot' || word.right > box.right || word.height > box.height ||
            label.scrollWidth > label.clientWidth;
        });
        const page = document.documentElement.clientWidth;
        const wide = [...document.querySelectorAll('#main *')].filter(el => {
          const box = el.getBoundingClientRect();
          return box.width > 1 && (box.left < -1 || box.right > page + 1);
        });
        return { labels: labels.length, cut: cut.length, scrolls: document.documentElement.scrollWidth > innerWidth,
          wide: wide.slice(0, 3).map(el => el.id || el.className.toString()) };
      })()`);
      if (!wrong.labels || wrong.cut || wrong.scrolls || wrong.wide.length) failures.push(`${width}/${scale}/${theme} ${JSON.stringify(wrong)}`);
      if (shown) await staff.eval(`document.querySelector('${shown}').scrollIntoView({ block: 'center', behavior: 'instant' })`);
      await staff.capture(`admin-1293-${scene}-${width}x900-${scale}-${theme}`, {
        scenario: '#1293-admin-bot-members', state: scene, target,
        requestedScene: { width, height: 900, scale, theme: 'system' }, emulatedColorScheme: theme,
        boundary: 'Admin CSR · App + Identity + PostgreSQL scratch',
      });
    }
  } finally {
    await staff.eval("document.documentElement.style.removeProperty('font-size')");
    await staff.send('Emulation.setEmulatedMedia', { features: [] });
    await staff.viewport(1440, 900);
  }
  check(failures.length === 0, `#1293 AC-06: ${scene} fits 320/390/768/1280 px, 100% and 200% text, light and dark ${failures.join('; ')}`);
}

/** #1293: a bot is told apart in the list and on its profile, and no role is offered or sent for
 *  it. Needs a sign-in younger than five minutes, so a role change is not stopped earlier. */
async function botMembers(staff, { origin, check }) {
  const name = 'Bản tin Sách mới';
  const longName = 'Người Kể Chuyện Đêm Khuya Ở Những Thị Trấn Miền Thượng';
  const bot = createBot(name);
  const suspended = createBot(longName);
  execFileSync(process.env.VINK_E2E_APP_BIN, ['principal', 'suspend', suspended, 'verify #1293'], { env: process.env, stdio: 'pipe' });
  const memberPath = `/api/v1/staff/members/${bot}`;
  const row = (id) => `document.querySelector('#member-link-${id}')`;
  const axNames = async (role) => (await staff.send('Accessibility.getFullAXTree')).nodes
    .filter((node) => !node.ignored && node.role?.value === role).map((node) => node.name?.value ?? '');

  // ---- AC-01, AC-06: the list --------------------------------------------------------------------
  await staff.goto(origin + '/members');
  await staff.waitFor(`Boolean(${row(bot)}) && Boolean(${row(suspended)})`, 'both bots are on the first page');
  const list = await staff.eval(`(() => {
    const bots = ['${bot}', '${suspended}'];
    const rows = [...document.querySelectorAll('#members-list .vk-admin-list__item')];
    const labelled = rows.filter(row => row.querySelector('.vk-admin-bot-label')).map(row => row.dataset.member);
    return {
      others: rows.length - bots.length,
      onlyBots: labelled.length === 2 && bots.every(id => labelled.includes(id)),
      afterName: bots.every(id => document.querySelector('#member-link-' + id + ' .vk-admin-row__name').lastElementChild.matches('.vk-admin-bot-label')),
      pills: document.querySelector('#member-link-${suspended} .vk-admin-row__badges').innerText.trim(),
    };
  })()`);
  check(list.others > 20 && list.onlyBots && list.afterName,
    `#1293 AC-01: only the two bots carry the label, right after the name (${JSON.stringify(list)})`);
  check(list.pills === 'Đang bị đình chỉ', '#1293 AC-01: a suspended bot shows its label and its suspension together');
  const links = await axNames('link');
  check(links.some((link) => link.startsWith(`${name} Bot Chưa có email @`)) && links.some((link) => link.startsWith(`${longName} Bot Chưa có email @`)) &&
    !links.some((link) => link.startsWith('Thành viên mẫu') && link.includes('Bot')),
  '#1293 AC-06: a bot row is announced as its name, then “Bot”; a member row is not');
  await botLayout(staff, 'danh-sach-bot', '#members-list', `#member-link-${bot}`, check);

  // ---- AC-02, AC-06: the profile -----------------------------------------------------------------
  await staff.eval(`${row(bot)}.focus()`);
  await staff.key('Enter');
  await staff.waitFor(`location.pathname === '/members/${bot}' && ${BOT_PROFILE}`, 'Enter opens the profile of the bot');
  await staff.waitFor("document.activeElement?.id === 'profile-heading'", 'focus is on the profile heading');
  const { nodes } = await staff.send('Accessibility.getFullAXTree');
  check(nodes.some(node => !node.ignored && node.role?.value === 'group' &&
    node.name?.value === `${name} Bot` && node.description?.value === BOT_RULE) &&
    await staff.eval("document.activeElement.getAttribute('aria-describedby') === 'profile-bot-notice'"),
    '#1293 AC-06: the focused profile header names the bot and describes why it cannot hold a role');
  check(await staff.eval(`(() => {
    const heading = document.querySelector('#profile-heading');
    const last = [...document.querySelectorAll('#profile-account > .vk-ui-stack > *')].at(-1);
    return heading.querySelector('h1').textContent.trim() === ${JSON.stringify(name)} &&
      heading.lastElementChild.matches('.vk-admin-bot-label[data-profile]') && last.id === 'profile-bot-notice' &&
      document.querySelector('#profile-facts').innerText.startsWith('Loại tài khoản');
  })()`), '#1293 AC-02: label beside the name, “Loại tài khoản” first, the rule at the end of the account card');
  await staff.key('Tab');
  check(await staff.eval("!document.querySelector('.vk-admin-profile-head, #profile-account').contains(document.activeElement) && !document.querySelector('#profile-account').contains(document.activeElement)"),
    '#1293 AC-06: the label and the rule add no focus stop');
  check((await axNames('StaticText')).includes(BOT_RULE) && (await axNames('heading')).includes(name),
    '#1293 AC-06: the rule is text in the accessibility tree and the heading is the name alone');
  await botLayout(staff, 'ho-so-bot', '#profile-account', null, check);
  await staff.goto(`${origin}/members/${suspended}`);
  await staff.waitFor(`${BOT_PROFILE} && document.querySelector('#profile-standing')?.textContent.trim() === 'Đang bị đình chỉ'`,
    'a direct link to a suspended bot shows its kind and its suspension');
  await botLayout(staff, 'ho-so-bot-ten-dai', '#profile-account', '#profile-bot-notice', check);

  // ---- AC-01: an App that names no kind, or one this page does not know ---------------------------
  const other = new OtherAppVersion(staff, 'unknown');
  const MEMBER_PROFILE = "Boolean(document.querySelector('#action-appoint')) && Boolean(document.querySelector('#action-add-seat')) && " +
    "!document.querySelector('.vk-admin-bot-label, #profile-kind, #profile-bot-notice, #profile-heading[aria-describedby~=profile-bot-notice]')";
  try {
    await other.open();
    for (const kind of ['unknown', 'absent']) {
      other.kind = kind;
      await staff.goto(origin + '/members');
      await staff.waitFor(`Boolean(${row(bot)})`, `the list with an ${kind} kind`);
      check(await staff.eval("!document.querySelector('.vk-admin-bot-label')"), `#1293 AC-01: an ${kind} kind adds no label to the list`);
      await staff.goto(`${origin}/members/${bot}`);
      await staff.waitFor(MEMBER_PROFILE, `the profile with an ${kind} kind`);
    }
    check(other.edited >= 6, '#1293 AC-01: the profile stays as it is when the App names no known kind');

    // ---- AC-04: the App refuses, the page says why and reads the profile again ---------------------
    let reads = other.count('GET', memberPath);
    await confirmRole(staff, '#action-appoint', 'verify #1293 appoint a bot');
    await refusedForBot(staff, 'Chưa bổ nhiệm được', check);
    check(other.responses.includes(`409 ${memberPath}/moderator`) && other.count('POST', `${memberPath}/moderator`) === 1 &&
      other.count('GET', memberPath) === reads + 1,
    '#1293 AC-04: 409 bot_role_forbidden is sent once and the profile is read again');
    await staff.waitFor(MEMBER_PROFILE, 'the profile is read again from the same App');
    reads = other.count('GET', memberPath);
    other.kind = null;
    await confirmRole(staff, '#action-add-seat', 'verify #1293 seat a bot');
    await refusedForBot(staff, 'Chưa cấp ghế được', check);
    await staff.waitFor(BOT_PROFILE, 'the profile read after the refusal is the bot profile');
    check(other.responses.includes('409 /api/v1/staff/admin-seats') && other.count('POST', '/api/v1/staff/admin-seats') === 1 &&
      other.count('GET', memberPath) === reads + 1,
    '#1293 AC-04: a refused seat is not sent again and the profile now shows the bot');

    // A dialog opened on a row without a kind, then the profile answers that this is a bot.
    other.kind = 'absent';
    await staff.goto(origin + '/members');
    await staff.waitFor(`Boolean(${row(bot)})`, 'the list before the late profile');
    other.hold = true;
    const sent = other.count('POST', `${memberPath}/moderator`);
    await staff.click(`#member-link-${bot}`);
    await staff.waitFor(MEMBER_PROFILE, 'the profile of the loaded row');
    await staff.click('#action-appoint');
    await staff.waitFor("Boolean(document.querySelector('#member-action-dialog')?.open)", 'the dialog opens before the profile answers');
    await setInput(staff, '#member-action-reason', 'verify #1293 late kind');
    other.kind = null;
    await other.release();
    await staff.waitFor(BOT_PROFILE, 'the late profile says this is a bot');
    await staff.click('#member-action-confirm');
    await refusedForBot(staff, 'Chưa bổ nhiệm được', check);
    check(other.count('POST', `${memberPath}/moderator`) === sent, '#1293 AC-03: a confirmation for a known bot sends nothing');
  } finally {
    await other.close();
  }
}

/** #1353 AC-06: the authority changes while this Admin signs in again. The waiting action is
 *  checked against the current record and is not sent. Three sign-ins with the bot of #1293: the
 *  caller's phase must have that much left of the App's ceiling (10 per network in 15 minutes). */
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
  // #1293 AC-03: the App stops the appointment for its second sign-in, then names the account a bot.
  const bot = createBot('Mỗi ngày một câu thơ');
  const other = new OtherAppVersion(staff, 'absent');
  try {
    await other.open();
    await staff.goto(`${origin}/members/${bot}`);
    await staff.waitFor("Boolean(document.querySelector('#action-appoint'))", 'the profile without a kind');
    check(ageStaffSessions(10) >= 1, 'aged Staff session before appointing the bot');
    await confirmRole(staff, '#action-appoint', 'verify #1293 replay for a bot');
    await staff.waitFor("Boolean(document.querySelector('#reauth-dialog')?.open)", 'the appointment of the bot asks for a second sign-in');
    other.kind = null;
    await adminReauthDialog(staff, account, ctx);
    await refusedForBot(staff, 'Chưa bổ nhiệm được', check);
    const post = `/api/v1/staff/members/${bot}/moderator`;
    check(other.count('POST', post) === 1 && other.responses.includes(`403 ${post}`) && await staff.eval(BOT_PROFILE),
      '#1293 AC-03: after the second sign-in the waiting appointment of a bot is not sent');
  } finally {
    await other.close();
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
    for (const width of [320, 390, 834, 1280, 1440]) {
      await page.viewport(width, 900);
      for (const scale of [100, 200]) for (const theme of ['light', 'dark']) {
        await page.eval(`document.documentElement.style.fontSize = '${scale}%'; window.scrollTo(0, 0)`);
        await page.send('Emulation.setEmulatedMedia', {
          features: [{ name: 'prefers-color-scheme', value: theme }],
        });
        // A theme switch runs colour transitions: shoot the settled state, not a blend.
        await page.eval('Promise.all(document.getAnimations().map(a => a.finished.catch(() => null)))');
        await page.eval('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');
        const fits = await page.eval(`(() => {
          const dialog = document.querySelector('dialog[open]');
          return document.documentElement.scrollWidth <= innerWidth &&
            (!dialog || dialog.scrollWidth <= dialog.clientWidth);
        })()`);
        if (!fits) {
          const overflow = await page.eval(`[...document.querySelectorAll('#main *')].filter(el => el.clientWidth && el.scrollWidth > el.clientWidth).map(el => [el.id || el.className, el.clientWidth, el.scrollWidth, getComputedStyle(el).overflowWrap])`);
          console.error('Overflow', JSON.stringify(overflow));
        }
        assert.ok(fits, `#1442: ${scene} fits at ${width}px, ${scale}% in ${theme}`);
        if (scene === 'danh-sach') {
          const hintFits = await page.eval(`(() => {
            const field = document.querySelector('#members-q');
            const hint = document.querySelector('#members-search .vk-ui-search__compact-placeholder');
            return field.placeholder === 'Tên, email hoặc @địa chỉ…' && hint.textContent === 'Tên, email, @địa chỉ…' &&
              (!hint.getClientRects().length || (hint.scrollWidth <= hint.clientWidth && hint.scrollHeight <= hint.clientHeight));
          })()`);
          assert.ok(hintFits, `#1442: full search hint at ${width}px and ${scale}%`);
        }
        if (scene === 'empty' || scene === 'error') {
          await page.eval("document.querySelector('#members-results .vk-ui-panel').scrollIntoView({ block: 'center', behavior: 'instant' })");
        }
        await page.capture(`admin-926-${scene}-${width}x900-${theme}${scale === 100 ? '' : '-200'}`, {
          scenario: '#926-admin-members-r2',
          state: scene,
          requestedScene: { width, height: 900, scale, theme: 'system' },
          emulatedColorScheme: theme,
          target,
          boundary: 'Admin CSR · App + Identity + PostgreSQL scratch',
        });
      }
    }
  } finally {
    await page.eval("document.documentElement.style.removeProperty('font-size')");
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
  await checkMemberIdentity(staff, origin, check);

  // Both the router fallback and the asynchronous missing-member result focus the real H1.
  for (const [scene, path] of [['404', '/khong-co'], ['missing', '/members/' + randomUUID()]]) {
    await staff.goto(origin + path);
    await staff.waitFor("document.activeElement?.matches('.vk-admin-page-state h1')", 'missing page focuses its heading');
    await captureMembersR2(staff, scene, '.vk-admin-page-state h1');
    await staff.key('Tab');
    check(await staff.eval("document.activeElement?.matches('.vk-admin-page-state a')"),
      '#1442: Tab from the missing heading reaches the return link');
    if (scene === 'missing') {
      check(await staff.eval("document.activeElement.firstElementChild?.matches('svg.vk-ui-icon')"),
        'the return link of a missing member leads with an icon');
    }
  }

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
  const list = await staff.eval(`(() => {
    const shell = document.querySelector('#members-search .vk-ui-search__shell');
    const submits = document.querySelectorAll('#members-search [type=submit]');
    const lines = [...document.querySelectorAll('#members-list > li')].slice(0, 3)
      .map(row => getComputedStyle(row).borderTopWidth);
    return {
      width: shell.getBoundingClientRect().width,
      submits: submits.length,
      ends: shell.lastElementChild === submits[0],
      lines: lines.join(' '),
    };
  })()`);
  check(list.width === 560 && list.submits === 1 && list.ends,
    `the search bar stops at 35rem and ends with its only submit button (${JSON.stringify(list)})`);
  check(list.lines === '0px 1px 1px', `a line parts the member rows (${list.lines})`);

  const withoutAddress = await staff.eval(`[...document.querySelectorAll('#members-list .vk-admin-row__handle')]
    .find(el => el.textContent.trim() === 'Chưa có địa chỉ')?.closest('a')?.id`);
  assert.ok(withoutAddress, 'the first page includes a member without an address');
  await staff.click('#' + withoutAddress);
  await staff.waitFor("document.querySelector('#profile-handle')?.textContent.trim() === 'Chưa có địa chỉ'",
    'the list and profile use the same missing address text');
  await staff.click('#profile-back-btn');
  await staff.waitFor("Boolean(document.querySelector('#members-load-more'))", 'back to the directory');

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
    await staff.waitFor(`location.pathname === '/members/${targetPid}' && Boolean(document.querySelector('#profile-standing'))`,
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
  const offline = new Wire(staff);
  try {
    await offline.enable(['*' + memberSearch + '*']);
    offline.failBefore = { method: 'GET', suffix: memberSearch };
    await setInput(staff, '#members-q', 'khongcothanhvien1442');
    await staff.click('#members-search [type=submit]');
    await staff.waitFor("document.querySelector('#members-results .vk-ui-panel button')?.innerText.trim() === 'Thử lại'",
      'interrupted search offers retry');
    await captureMembersR2(staff, 'error', '#members-results .vk-ui-panel');
    await staff.click('#members-results .vk-ui-panel button');
    await staff.waitFor("document.querySelector('#members-results .vk-ui-panel button')?.innerText.trim() === 'Xóa tìm kiếm'",
      'retry searches again and offers to clear the empty result');
    check(offline.count('GET', memberSearch) === 2, '#1442: one failed read and one explicit retry');
  } finally {
    await offline.close();
  }
  await captureMembersR2(staff, 'empty', '#members-results .vk-ui-panel');
  await staff.click('#members-results .vk-ui-panel button');
  await staff.waitFor(q('#members-load-more'), 'clear search returns to the first page');
  check(await staff.eval(`(() => {
    const summary = document.querySelector('#members-summary[role="status"][aria-live="polite"]');
    const count = document.querySelectorAll('#members-list a').length;
    return count > 0 && summary?.textContent.includes('Đã tải ' + count + ' thành viên') &&
      summary.getBoundingClientRect().width <= 1 && document.querySelector('#members-q').value === '';
  })()`), '#1442: clear restores the list and its visually hidden live count');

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
  await staff.click('#members-search [type=submit]');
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
    await staff.waitFor("document.querySelector('#admin-session')?.dataset.state === 'active' && Boolean(document.querySelector('#profile-standing'))",
      'deep-link reload restores active profile via find_member_by_id');
    check(lookupWire.count('GET', `${memberSearch}/${ANH_THU_1}`) === 1 && lookupWire.count('GET', memberSearch) === 0,
      '#1349 AC-04: a deep link reads the member once and never scans the directory');
  } finally {
    await lookupWire.close();
  }
  const resolvedName = await staff.eval("document.querySelector('#admin-page-title')?.textContent.trim()");
  const resolvedHandle = await staff.eval("document.querySelector('#profile-handle')?.textContent.trim() ?? ''");
  check(
    resolvedName === 'Ánh Thư' && resolvedHandle === '@anh-thu' &&
      await staff.eval(`!document.querySelector('#profile-account') && !document.querySelector('#profile-page').innerText.includes('${ANH_THU_1}')`),
    '#879 AC-01 (CHOICE-01): deep-link reload resolves exact principal_id among similar handles',
  );

  // Navigate back to list and search `tac-gia` for AC-02 & AC-04 tests on `principalA`.
  await staff.click('#profile-back-btn');
  await staff.waitFor("location.pathname === '/members'", 'returns to /members');
  await setInput(staff, '#members-q', 'Tác giả [Mẫu]');
  await staff.click('#members-search [type=submit]');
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
    const buttons = (await staff.send('Accessibility.getFullAXTree')).nodes
      .filter(node => !node.ignored && node.role?.value === 'button').map(node => node.name?.value);
    check(buttons.includes('Bổ nhiệm Tác giả [Mẫu] làm Moderator') && buttons.includes('Cấp ghế Admin cho Tác giả [Mẫu]'),
      '#1442: compact action labels retain the person and role in the accessibility tree');
    await staff.click('#action-appoint');
    await dialogSays(staff, 'member-action-dialog', appointCopy, check);
    await staff.click('label[for=member-action-term-30d]');
    await staff.key('ArrowRight');
    check(await staff.eval(`(() => {
      const terms = [...document.querySelectorAll('#member-action-term input[type=radio][name=member-action-term]')];
      const selected = document.activeElement;
      return terms.length === 4 && terms.every(el => el.getBoundingClientRect().height >= 48) &&
        selected.id === 'member-action-term-90d' && selected.checked && selected.matches(':focus-visible') &&
        getComputedStyle(selected.closest('label')).outlineStyle !== 'none';
    })()`), '#1442: four full-height native radios, ArrowRight moves both focus and selection');
    await captureMembersR2(staff, 'term', '#member-action-term');
    const cancelFill = await staff.eval(`(() => {
      const cancel = document.querySelector('#member-action-cancel');
      const tint = getComputedStyle(cancel).backgroundColor;
      return { tonal: cancel.classList.contains('vk-ui-button--tonal'), tint };
    })()`);
    check(cancelFill.tonal && /[/,] ?0\.12\)$/.test(cancelFill.tint),
      `Hủy carries its own light fill on the dialog (${JSON.stringify(cancelFill)})`);
    try {
      await staff.send('Emulation.setEmulatedMedia', { features: [{ name: 'forced-colors', value: 'active' }] });
      await staff.viewport(390, 900);
      await staff.key('ArrowLeft');
      check(await staff.eval(`(() => {
        const selected = document.querySelector('#member-action-term-30d:checked:focus-visible');
        return matchMedia('(forced-colors: active)').matches && selected?.getBoundingClientRect().height >= 48 &&
          getComputedStyle(selected.closest('label')).textDecorationLine.includes('underline');
      })()`), '#1442: forced colors retains a non-color selection cue, distinct from keyboard focus');
      await staff.capture('admin-1442-term-forced', { scenario: '#1442', state: 'forced-colors', target: '#member-action-term' });
    } finally {
      await staff.send('Emulation.setEmulatedMedia', { features: [] });
      await staff.viewport(1440, 900);
    }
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
    check(expireStaffSessions(account.email) > 0, 'expire only this Admin in scratch');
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
  const ownHandle = await staff.eval("document.querySelector('#profile-handle').textContent.trim()");
  const confirmsSelf = async () => staff.eval(`(() => {
    const text = document.querySelector('#last-seat-panel').innerText;
    return text.includes(${JSON.stringify(ownHandle)}) && !text.includes('${principalAdmin}') &&
      text.includes('0 ghế Admin') && text.includes('mất quyền Staff ngay') && text.includes('vink-app admin add');
  })()`);
  await captureMembersR2(staff, 'ho-so', '#profile-heading');
  await staff.click('#action-last-seat');
  await staff.waitFor(`location.pathname === '/members/${principalAdmin}/last-seat' && Boolean(document.querySelector('#last-seat-step1-next'))`,
    'last-seat Step 1 renders');
  await captureMembersR2(staff, 'ghe-cuoi', '#last-seat-heading');
  check(ownHandle.startsWith('@') && await confirmsSelf(), '#1442: the warning identifies the sole holder and recovery');
  await staff.click('#last-seat-step1-next');
  await staff.waitFor(q('#last-seat-reason-error'), 'empty reason blocks the password step');

  await setInput(staff, '#last-seat-reason', 'verify #879 last seat self revoke');
  await staff.click('#last-seat-step1-next');
  await staff.waitFor(q('#last-seat-confirm-error'), 'missing acknowledgement blocks the password step');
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

  check(await confirmsSelf(), '#1442: the final confirmation repeats the same holder, immediate loss and operator recovery');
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
  await botMembers(staff, { origin, check });
  check(true, '#879 AC-01..AC-04 all passed on live stack');
}
