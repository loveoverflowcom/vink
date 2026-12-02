// Test-only API client. The account is registered through Product and proves its identity
// again against the Staff origin. Neither cookie is injected into the other browser surface.
import assert from 'node:assert/strict';
import { mailedCode } from './auth-smoke.mjs';

export async function openStaffSession(email, { args, seen }) {
  const base = process.env.VINK_STAFF_ORIGIN;
  assert.ok(base, 'Staff scratch origin must be configured');
  const cookie = (response, name) => {
    const value = response.headers.getSetCookie().find(item => item.startsWith(name + '='));
    assert.ok(value, 'expected host-only Staff cookie');
    assert.match(value, /; Secure(?:;|$)/i);
    assert.match(value, /; HttpOnly(?:;|$)/i);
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
  const post = (path, body, credential) =>
    send('/api/v1/staff/auth/sign-in/' + path, {
      method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body),
    }, credential);
  const started = await post('challenges', { email });
  assert.equal(started.status, 202);
  const code = await mailedCode(args.outbox, email, seen);
  const completed = await post('complete', { code }, cookie(started, '__Host-vink_staff_sign_in'));
  assert.equal(completed.status, 200);
  const session = cookie(completed, '__Host-vink_staff_session');
  const fetchStaff = (path, init) => send(path, init, session);
  const state = await fetchStaff('/api/v1/staff/auth/session');
  assert.equal(state.status, 200);
  assert.equal((await state.json()).state, 'active');
  return { fetch: fetchStaff };
}
