// Test-only Staff API client. The admin registered through Product with a password and a
// verified address, and proves both factors again against the Staff origin (#747 Q14): the
// password, then the code Identity mails. Neither cookie is injected into the other surface.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mailedCode } from './auth-smoke.mjs';

const identityScratch = process.env.VINK_STAFF_IDENTITY_SCRATCH;
delete process.env.VINK_STAFF_IDENTITY_SCRATCH;

export async function openStaffSession(account, { args, seen }) {
  const base = process.env.VINK_STAFF_ORIGIN;
  assert.ok(base, 'Staff scratch origin must be configured');
  assert.ok(account?.username && account?.password && account?.email, 'Staff needs a password account');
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
    const started = await post('/api/v1/staff/auth/login',
      { username: account.username, password: account.password }, session);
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

/** Gives the visible Admin tab a real near-term expiry to observe. With `username`, only that
 * person's sessions end; other signed-in Admins keep theirs. */
export function shortenStaffSessions(username) {
  if (username !== undefined) assert.match(username, /^[a-z0-9]+$/);
  return updateStaffSessions(`expires_at = now() + interval '12 seconds'`,
    username && `AND account_id = (SELECT account_id FROM account_passwords WHERE username = '${username}')`);
}

function updateStaffSessions(update, owner = '') {
  const db = identityScratch && new URL(identityScratch);
  if (!db || db.pathname !== '/vink_verify_web_identity' ||
      !['127.0.0.1', 'localhost', '[::1]'].includes(db.hostname))
    throw new Error('missing the Identity scratch database of verify web');
  return execFileSync('psql', ['-XAtq', '-v', 'ON_ERROR_STOP=1'], {
    env: {
      ...process.env,
      PGDATABASE: db.pathname.slice(1),
      PGHOST: db.hostname.replace(/^\[(.*)\]$/, '$1'),
      PGPORT: db.port,
      PGUSER: decodeURIComponent(db.username),
      PGPASSWORD: decodeURIComponent(db.password),
    },
    input: `UPDATE sessions SET ${update}
             WHERE purpose = 'staff' AND revoked_at IS NULL ${owner} RETURNING 1;`,
    encoding: 'utf8',
  }).trim().split('\n').filter(Boolean).length;
}
