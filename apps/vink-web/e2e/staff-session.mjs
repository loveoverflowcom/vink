// Test-only Staff API client. The admin registered through Product with a password and a
// verified address, and proves both factors again against the Staff origin (#747 Q14): the
// password, then the code Identity mails. Neither cookie is injected into the other surface.
import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import { once } from 'node:events';
import { mailedCode } from './auth-smoke.mjs';

const identityScratch = process.env.VINK_STAFF_IDENTITY_SCRATCH;
delete process.env.VINK_STAFF_IDENTITY_SCRATCH;

export async function openStaffSession(account, { args, seen }) {
  const base = process.env.VINK_STAFF_ORIGIN;
  assert.ok(base, 'Staff scratch origin must be configured');
  assert.ok(account?.password && account?.email, 'Staff needs a password account');
  const cookie = (response, name) => {
    const value = response.headers.getSetCookie().find(item => item.startsWith(name + '='));
    assert.ok(value, 'expected host-only Staff cookie ' + name);
    assert.match(value, /; Secure(?:;|$)/i);
    assert.match(value, /; HttpOnly(?:;|$)/i);
    assert.match(value, /; SameSite=Strict(?:;|$)/i);
    assert.doesNotMatch(value, /; Domain=/i);
    return value.split(';', 1)[0];
  };
  const send = (path, init = {}, credential) => {
    assert.ok(path.startsWith('/api/v1/staff/'), 'Staff client may only call the Staff surface');
    const headers = new Headers(init.headers);
    headers.set('origin', base);
    if (credential) headers.set('cookie', credential);
    return fetch(base + path, { ...init, headers, redirect: 'error' });
  };
  const post = (path, body, credential) => send(path, {
    method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body),
  }, credential);
  let session;
  const authenticate = async () => {
    const started = session
      ? await post('/api/v1/staff/auth/reauthentication', { password: account.password }, session)
      : await post('/api/v1/staff/auth/login', { email: account.email, password: account.password });
    assert.equal(started.status, 202, 'the password is only the first factor');
    assert.equal(started.headers.getSetCookie().some(item => item.startsWith('__Host-vink_staff_session=')), false,
      'a password alone issues no Staff session');
    const code = await mailedCode(args.outbox, account.email, seen);
    const completed = await post('/api/v1/staff/auth/sign-in/complete', { code },
      [session, cookie(started, '__Host-vink_staff_sign_in')].filter(Boolean).join('; '));
    assert.equal(completed.status, 200);
    session = cookie(completed, '__Host-vink_staff_session');
    const state = await send('/api/v1/staff/auth/session', {}, session);
    assert.equal(state.status, 200);
    const body = await state.json();
    assert.equal(body.state, 'active');
    assert.ok(body.session?.recent_until, 'the projection states the reauthentication window');
  };
  await authenticate();
  // A sensitive operation after the five-minute window answers `reauthentication_required`:
  // sign in again with both factors, then send the same request once more (as the app does).
  const fetchStaff = async (path, init) => {
    const response = await send(path, init, session);
    if (response.status !== 403) return response;
    const body = await response.clone().json().catch(() => null);
    if (body?.error?.code !== 'reauthentication_required') return response;
    await authenticate();
    return send(path, init, session);
  };
  return { fetch: fetchStaff };
}

/** Scratch only: moves the sign-in time of every open Staff session `minutes` into the past,
 * so the App's reauthentication window has passed without waiting for it. */
export function ageStaffSessions(minutes) {
  assert.ok(Number.isInteger(minutes) && minutes > 0);
  return updateStaffSessions(`created_at = created_at - interval '${minutes} minutes'`);
}

function staffAccountClause(identifier) {
  if (identifier.includes('@')) {
    assert.match(identifier, /^[a-z0-9@._+\-]+$/i);
    return `AND account_id = (SELECT account_id FROM account_emails WHERE address = '${identifier}')`;
  }
  assert.match(identifier, /^[a-z0-9]+$/);
  return `AND account_id = (SELECT account_id FROM account_passwords WHERE username = '${identifier}')`;
}

/** Gives the visible Admin tab a real near-term expiry to observe. With `identifier`, only that
 * person's sessions end; other signed-in Admins keep theirs. */
export function shortenStaffSessions(identifier) {
  return updateStaffSessions(`expires_at = now() + interval '12 seconds'`,
    identifier && staffAccountClause(identifier));
}

export function expireStaffSessions(identifier) {
  assert.ok(typeof identifier === 'string' && identifier.length > 0);
  return updateStaffSessions("created_at = now() - interval '9 hours', expires_at = now() - interval '1 second'",
    staffAccountClause(identifier));
}

// Exercise the real Identity RPC without altering a login or pending challenge.
export function seedStaffEmails(accounts) {
  const statements = accounts.map(({ subject, email }) => {
    assert.match(subject, /^[0-9a-f-]{36}$/);
    assert.match(email, /^[a-z0-9@.\-]+$/);
    return `INSERT INTO accounts(id) VALUES ('${subject}');
      INSERT INTO account_emails(account_id,address,verified_at) VALUES ('${subject}','${email}',now());`;
  });
  execFileSync('psql', ['-XAtq', '-v', 'ON_ERROR_STOP=1'], {
    env: identityEnvironment(), input: 'BEGIN;\n' + statements.join('\n') + '\nCOMMIT;',
  });
}

// Block the optional email query only. Staff authentication still uses sessions and accounts.
export async function whileEmailReadIsBlocked(run) {
  const lock = spawn('psql', ['-XAtq', '-v', 'ON_ERROR_STOP=1'], { env: identityEnvironment() });
  const exit = once(lock, 'exit');
  try {
    lock.stdin.write("BEGIN; SET LOCAL idle_in_transaction_session_timeout='40s'; LOCK TABLE account_emails IN ACCESS EXCLUSIVE MODE; SELECT 'locked';\n");
    const [line] = await Promise.race([once(lock.stdout, 'data'), exit]);
    assert.equal(String(line).trim(), 'locked');
    await run();
  } finally {
    lock.stdin.end('ROLLBACK;\n');
    assert.equal((await exit)[0], 0);
  }
}

function identityEnvironment() {
  const db = identityScratch && new URL(identityScratch);
  if (!db || db.pathname !== '/vink_verify_web_identity' ||
      !['127.0.0.1', 'localhost', '[::1]'].includes(db.hostname))
    throw new Error('missing the Identity scratch database of verify web');
  return {
    ...process.env,
    PGDATABASE: db.pathname.slice(1),
    PGHOST: db.hostname.replace(/^\[(.*)\]$/, '$1'),
    PGPORT: db.port,
    PGUSER: decodeURIComponent(db.username),
    PGPASSWORD: decodeURIComponent(db.password),
  };
}

function updateStaffSessions(update, owner = '') {
  return execFileSync('psql', ['-XAtq', '-v', 'ON_ERROR_STOP=1'], {
    env: identityEnvironment(),
    input: `UPDATE sessions SET ${update}
             WHERE purpose = 'staff' AND revoked_at IS NULL ${owner} RETURNING 1;`,
    encoding: 'utf8',
  }).trim().split('\n').filter(Boolean).length;
}

// Check real Admin screens before typing secrets and restore the caller's viewport and scale.
export async function checkStaffLayout(page, prefix, check) {
  const password = '#' + prefix + '-password';
  const login = prefix === 'staff-sign-in';
  const [w, h, font] = await page.eval('[innerWidth, innerHeight, document.documentElement.style.fontSize]');
  if (!login) await page.waitFor(`document.activeElement?.id === '${prefix}-password'`, 'password receives focus');
  check(await page.eval(`(() => {
    const field = document.querySelector('${password}');
    const hint = field.form.querySelector('input[autocomplete=username]');
    return field.autocomplete === 'current-password' && field.type === 'password' &&
      !field.form.innerText.toLowerCase().includes('tên đăng nhập') &&
      (${login} ? hint?.inputMode === 'email' && hint.name === 'email' && hint.type === 'text'
        : hint?.type === 'hidden' && !hint.name && field.form.querySelectorAll('input:not([type=hidden])').length === 1);
  })()`), prefix + ' exposes the expected password-manager fields');
  try {
    for (const width of [390, 1280]) for (const theme of ['light', 'dark']) {
      await page.viewport(width, 900);
      await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: theme }] });
      for (const scale of [100, 200]) {
        await page.eval(`document.documentElement.style.fontSize = '${scale}%'`);
        await page.eval(`document.querySelector('${password}').scrollIntoView({ block: 'center', behavior: 'instant' })`);
        await page.eval('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');
        await page.eval('Promise.all(document.getAnimations().filter(a => a.effect.getTiming().iterations !== Infinity).map(a => a.finished.catch(() => null)))');
        check(await page.eval(`(() => {
          const input = document.querySelector('${password}');
          const bounds = input.getBoundingClientRect();
          const frame = input.closest('dialog') || input.form;
          return bounds.width > 0 && bounds.left >= 0 && bounds.right <= innerWidth + 1 &&
            bounds.top >= 0 && bounds.bottom <= innerHeight + 1 &&
            frame.scrollWidth <= frame.clientWidth + 1 && document.documentElement.scrollWidth <= innerWidth + 1;
        })()`), `${prefix} fits ${width}px at ${scale}% in ${theme}`);
        await page.capture(`admin-1359-${prefix}-${width}-${theme}-${scale}`, {
          scenario: '#1359-admin-auth', state: prefix, target: password,
          requestedScene: { width, height: 900, scale, theme: 'system' }, emulatedColorScheme: theme,
          boundary: 'Admin CSR · App + Identity + PostgreSQL scratch',
        });
      }
    }
  } finally {
    await page.send('Emulation.setEmulatedMedia', { features: [] });
    await page.eval(`document.documentElement.style.fontSize = ${JSON.stringify(font)}`);
    await page.viewport(w, h);
  }
}
