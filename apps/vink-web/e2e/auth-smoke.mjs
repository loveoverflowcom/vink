// Auth Web browser checks: email → code → first pen name → Bàn viết → sign out, against the
// real App and the real Identity process (email-code authority) on scratch PostgreSQL. The only
// thing that is not production is the mail transport: codes are read from Identity's local
// outbox directory (`--outbox`). No LocalFixture principal exists in this phase.
//
// Real answers: 202 challenge, 422 code_rejected, 409 challenge_closed (attempts exhausted),
// 204 sign-out, 401 after the session ended, 404 for another account's draft and 429 with
// `Retry-After` from the App's own limiter. Fabricated answers, each named where it is used: the
// contract-shaped `501`/`503` of a code request and a `503` of one sign-out (the request never
// reaches the server). Interception otherwise only delays real responses.
//
// D-05 stays Provisional: this qualifies the Web flow in a test environment, not production
// authentication (no production mail transport is exercised here).

import { holdEditorDebounce } from './editor-autosave.mjs';
import { saveDraft } from './editor-panel.mjs';
import { wakeDesk } from './desk-lifecycle.mjs';
import { randomUUID } from 'node:crypto';
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { contextualReaderAuth } from './reader-auth-smoke.mjs';
import { readerSaveSsr } from './saved-works-smoke.mjs';
import { checkAuthPending, snapshotAuthAction } from './auth-r3-smoke.mjs';
import { captureRequest, holdAnswer } from './auth-browser-network.mjs';
import { recordTransport } from './web-request-ledger.mjs';

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
export const HYDRATED = `document.documentElement.dataset.hydrated === 'true'`;
export const STANDING = `document.querySelector('#account-session')?.dataset.standing`;
export const EDITOR_READY = `document.querySelector('[data-testid=editor-body] .cm-content[contenteditable=true]')`;
const PANEL_TEXT = `(document.querySelector('.vk-account')?.textContent ?? '')`;
const PEN_NAME_A = 'Nguyễn Thị Ánh';
const PEN_NAME_B = 'Bút danh thứ hai';
const TITLE_A = 'Auth Web — bản nháp của người thứ nhất';
const BODY_A = '# ' + TITLE_A + '\n\nDòng đầu viết sau khi đăng nhập,\n  dòng thụt vào còn nguyên dấu: ỹ ỷ ữ ợ Đ đ.';
const UNSAVED = '\n\nKhổ chưa lưu khi phiên kết thúc.';
const UNSAVED_LINE = 'Khổ chưa lưu khi phiên kết thúc.';

export function q(selector) {
  return `document.querySelector(${JSON.stringify(selector)})`;
}

/** Replaces the value of a text field as committed input. */
export async function fill(page, selector, text) {
  await page.eval(`(() => { const el = ${q(selector)}; el.focus(); el.select(); })()`);
  if (text) await page.send('Input.insertText', { text });
  else await page.key('Backspace');
}

export async function autofillEmail(page, selector, address) {
  await page.send('DOM.enable');
  const { root } = await page.send('DOM.getDocument');
  const { nodeId } = await page.send('DOM.querySelector', { nodeId: root.nodeId, selector });
  const { node } = await page.send('DOM.describeNode', { nodeId });
  await page.send('Autofill.trigger', { fieldId: node.backendNodeId,
    address: { fields: [{ name: 'EMAIL_ADDRESS', value: address }] } });
  await page.waitFor(`${q(selector + ':autofill')}?.value === ${JSON.stringify(address)}`,
    selector + ' receives native Chrome autofill');
}

// Simulate only the interrupted IME. Chrome performs the replacement itself.
async function replaceComposition(page, selector, address) {
  await page.eval(`(() => {
    const field = ${q(selector)};
    field.focus();
    field.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true }));
    field.dispatchEvent(new InputEvent('input', { bubbles: true, isComposing: true }));
  })()`);
  await autofillEmail(page, selector, address);
}

// #1092 regression across #sign-in-email: active CDP composition, lost compositionend,
// committed paste recovery, Chrome native autofill recovery, and explicit click/Enter submit.
// Never log raw email addresses or OTP codes.
export async function checkEmailSignInIme(page, check, address, { submitWith = 'click' } = {}) {
  const challengePosts = captureRequest(page, 'POST', '/api/v1/auth/sign-in/challenges');
  await page.eval(`(() => {
    const el = ${q('#sign-in-address')};
    const trace = window.__emailImeTrace = [];
    const push = (ev) => {
      trace.push({
        type: ev.type,
        isTrusted: ev.isTrusted,
        inputType: 'inputType' in ev ? ev.inputType : null,
        isComposing: 'isComposing' in ev ? ev.isComposing : null,
      });
    };
    window.__emailImeStop = () => {
      for (const name of ['compositionstart', 'compositionend', 'input']) {
        el.removeEventListener(name, push);
      }
      delete window.__emailImeTrace;
      delete window.__emailImeStop;
    };
    for (const name of ['compositionstart', 'compositionend', 'input']) {
      el.addEventListener(name, push);
    }
  })()`);
  try {
    // 1. Active CDP composition: Enter while composing keeps text and sends 0 POST;
    // committing composition never auto-submits.
    await fill(page, '#sign-in-address', '');
    await page.eval(`${q('#sign-in-address')}.focus()`);
    await page.send('Input.imeSetComposition', { text: address, selectionStart: address.length, selectionEnd: address.length });
    await page.key('Enter');
    const activeImeBlocked = challengePosts.count() === 0
      && await page.eval(`${q('#sign-in-address')}.value === ${JSON.stringify(address)} && window.__emailImeTrace.some(e => e.type === 'compositionstart' && e.isTrusted)`);
    check(activeImeBlocked, '#1092 active CDP composition blocks Enter and preserves text');
    await page.send('Input.insertText', { text: address });
    // CDP can report compositionend with isTrusted=false. Verify ordering and the committed value.
    check(await page.eval(`window.__emailImeTrace.some(e => e.type === 'compositionend')
      && ${q('#sign-in-address')}.value === ${JSON.stringify(address)}`), 'Chrome commits the active composition');
    check(challengePosts.count() === 0, '#1092 finishing composition never auto-submits');

    // 2. Interrupted composition (missing compositionend) + untrusted input:
    // Enter and click both block with field warning & focus; untrusted input keeps guard.
    await fill(page, '#sign-in-address', address);
    await page.eval(`(() => {
      const el = ${q('#sign-in-address')};
      el.focus();
      el.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true }));
      el.dispatchEvent(new InputEvent('input', { bubbles: true, isComposing: true }));
    })()`);
    await page.key('Enter');
    check(challengePosts.count() === 0
      && await page.eval(`${q('#sign-in-address')}.value === ${JSON.stringify(address)}`),
      '#1092 interrupted composition blocks Enter and preserves address');
    await page.click('#sign-in-send');
    await page.waitFor(`${fieldError('sign-in-address')}.includes('Bộ gõ chưa xác nhận')
      && ${q('#sign-in-address')}.getAttribute('aria-invalid') === 'true'
      && document.activeElement === ${q('#sign-in-address')}`,
      '#1092 blocked click shows IME warning and focuses #sign-in-address');
    await page.eval(`${q('#sign-in-address')}.dispatchEvent(new Event('input', { bubbles: true }))`);
    const interruptedBlocked = challengePosts.count() === 0
      && await page.eval(`${fieldError('sign-in-address')}.includes('Bộ gõ chưa xác nhận')
        && ${q('#sign-in-address')}.getAttribute('aria-invalid') === 'true'
        && ${q('#sign-in-address')}.value === ${JSON.stringify(address)}`);
    check(interruptedBlocked, '#1092 untrusted Event("input") keeps the IME guard and 0 POST');

    // 3. Recovery via real trusted clipboard paste (insertFromPaste), without auto-submit.
    await page.send('Browser.grantPermissions', { permissions: ['clipboardReadWrite', 'clipboardSanitizedWrite'] });
    await page.eval(`navigator.clipboard.writeText(${JSON.stringify(address)})`);
    await page.eval(`(() => { const el = ${q('#sign-in-address')}; el.focus(); el.select(); })()`);
    for (const type of ['rawKeyDown', 'keyUp']) {
      await page.send('Input.dispatchKeyEvent', {
        type,
        key: 'v',
        code: 'KeyV',
        modifiers: page.mod,
        windowsVirtualKeyCode: 86,
        nativeVirtualKeyCode: 86,
        ...(type === 'rawKeyDown' ? { commands: ['Paste'] } : {}),
      });
    }
    await page.waitFor(`!${fieldError('sign-in-address')}.includes('Bộ gõ chưa xác nhận')
      && ${q('#sign-in-address')}.getAttribute('aria-invalid') !== 'true'
      && ${q('#sign-in-address')}.value === ${JSON.stringify(address)}`,
      '#1092 committed clipboard paste clears IME warning');
    const pasteRecovered = challengePosts.count() === 0
      && await page.eval(`window.__emailImeTrace.some(e => e.type === 'input' && e.inputType === 'insertFromPaste' && e.isTrusted === true)`);
    check(pasteRecovered, '#1092 trusted insertFromPaste recovers IME guard without auto-submitting');

    // Submit directly after paste on Enter. Exercise native autofill on the click path.
    let autofillRecovered = null;
    if (submitWith === 'click') {
      // 4. Recovery via Chrome native :autofill after interrupted composition.
      await fill(page, '#sign-in-address', '');
      await replaceComposition(page, '#sign-in-address', address);
      autofillRecovered = challengePosts.count() === 0
        && await page.eval(`!${fieldError('sign-in-address')}.includes('Bộ gõ chưa xác nhận')
          && ${q('#sign-in-address')}.getAttribute('aria-invalid') !== 'true'`);
      check(autofillRecovered, '#1092 Chrome autofill clears IME guard without auto-submitting');
    }

    // 5. Explicit submit sends exactly one POST.
    if (submitWith === 'enter') {
      await page.eval(`${q('#sign-in-address')}.focus()`);
      await page.key('Enter');
    } else {
      await page.click('#sign-in-send');
    }
    await page.waitFor(q('#sign-in-digits'), 'code step');
    const postCountAfterSubmit = challengePosts.count();
    check(postCountAfterSubmit === 1, `#1092 ${submitWith} submit after recovery requests one code`);

    check(await page.eval(`(() => {
      const submit = ${q('#sign-in-complete')};
      const resend = ${q('#sign-in-resend')};
      const change = ${q('#sign-in-change')};
      const field = ${q('#sign-in-digits')}.getBoundingClientRect();
      const method = ${q('#use-password')};
      return submit.classList.contains('vk-ui-button--filled') &&
        [resend, change, method].every(button => button.type === 'button' &&
          button.classList.contains('vk-ui-button--tonal') &&
          parseFloat(getComputedStyle(button, '::before').height) >= 44) &&
        change.getBoundingClientRect().bottom <= field.top && field.bottom <= resend.getBoundingClientRect().top &&
        resend.getBoundingClientRect().bottom < submit.getBoundingClientRect().top &&
        method.offsetWidth < submit.offsetWidth && !method.querySelector('svg') &&
        /^Gửi lại [(][0-9]+s[)]$/.test(resend.textContent.trim()) &&
        change.getAttribute('aria-label') === 'Đổi email';
    })()`), 'OTP pairs the change and resend actions with their context and keeps the method compact');

    const events = await page.eval('window.__emailImeTrace');
    console.log('#1092 sign-in-email IME trace:', JSON.stringify({
      submitWith,
      activeImeBlocked,
      interruptedBlocked,
      pasteRecovered,
      autofillRecovered,
      postCountAfterSubmit,
      events,
      simulation: 'CDP Input.imeSetComposition + synthetic compositionstart + Chrome Autofill; real OS IME not tested',
    }));
  } finally {
    await page.eval('window.__emailImeStop?.()');
    challengePosts.close();
  }
}

/** Reads the code Identity wrote for `address` to its local outbox (a file per challenge). */
export async function mailedCode(outbox, address, seen) {
  const deadline = Date.now() + 15000;
  while (Date.now() < deadline) {
    for (const name of readdirSync(outbox)) {
      if (seen.has(name)) continue;
      const text = readFileSync(join(outbox, name), 'utf8');
      if (!text.includes(`To: ${address}\n`)) continue;
      seen.add(name);
      const code = /^X-Vink-Code: (\d{6})$/m.exec(text)?.[1];
      if (!code) throw new Error(`outbox message ${name} carries no code`);
      return code;
    }
    await sleep(100);
  }
  throw new Error(`no outbox message for ${address} within 15s`);
}

export async function registrationChallenge(page, outbox, address, seen = new Set()) {
  await fill(page, '#registration-address', address);
  await page.click('#registration-send');
  await page.waitFor(q('#registration-code'), 'registration challenge issued');
  return mailedCode(outbox, address, seen);
}

export async function registrationProof(page, outbox, address, seen = new Set()) {
  const code = await registrationChallenge(page, outbox, address, seen);
  await fill(page, '#registration-code', code);
  await page.click('#registration-verify-submit');
  await page.waitFor(q('#password-register'), 'registration email verified');
  return code;
}

export async function cookies(page, base) {
  const { cookies } = await page.send('Network.getCookies', { urls: [base] });
  return Object.fromEntries(cookies.map((c) => [c.name, c]));
}

export async function openSettings(page) {
  await page.waitFor(q('#settings-link, #account-settings-title'), 'account or settings screen');
  if (await page.eval("!!document.querySelector('#settings-link')")) await page.click('#settings-link');
  await page.waitFor(q('#page-appearance'), 'member settings confirmed');
}

export async function checkRetiredSettings(page, check) {
  await openSettings(page);
  await page.waitFor(q('#account-management-link'), 'account management entry available');
  check(await page.eval(`!document.querySelector('#password-credential,[id^="password-enroll"]') &&
    !performance.getEntriesByType('resource').some(entry => new URL(entry.name).pathname.startsWith('/api/v1/auth/password/enroll'))`),
    'signed-in settings expose no enrollment controls and make no enrollment request');
}

export async function openAccount(page, base, standing) {
  await page.goto(`${base}/me`);
  await page.waitFor(`${HYDRATED} && ${STANDING} === ${JSON.stringify(standing)}`, `Tôi: ${standing}`);
}

export async function useEmail(page) {
  await page.waitFor(`${STANDING} === 'anonymous' && (${q('#sign-in-address')} || ${q('#use-email-code')})`, 'guest auth');
  if (!(await page.eval(`Boolean(${q('#sign-in-address')})`))) await page.click('#use-email-code');
  await page.waitFor(q('#sign-in-address'), 'email sign-in form');
}

/** Email → code through the form. Leaves the tab at the pen-name step or signed in. */
export async function signIn(page, ctx, address, { newNativeAccount = false, after } = {}) {
  const { args, seen } = ctx;
  await useEmail(page);
  await fill(page, '#sign-in-address', address);
  await page.click('#sign-in-send');
  await page.waitFor(q('#sign-in-digits'), `code step for ${address}`);
  const code = await mailedCode(args.outbox, address, seen);
  await fill(page, '#sign-in-digits', code);
  await page.click('#sign-in-complete');
  if (newNativeAccount) {
    await page.waitFor(q('#registration-from-sign-in'), 'new native mailbox requires credentials');
    await fill(page, '#password-register-password', randomUUID());
    await page.click('#password-register-submit');
  }
  await page.waitFor(after ?? `['needs_principal','active'].includes(${STANDING})`, `session for ${address}`);
  return code;
}

export async function signOut(page, base) {
  const answers = [];
  const listener = (message) => {
    if (message.sessionId !== page.sessionId || message.method !== 'Network.responseReceived') return;
    const { response } = message.params;
    if (response.url === `${base}/api/v1/auth/session` && message.params.type !== 'Preflight') answers.push(response.status);
  };
  page.cdp.listeners.push(listener);
  if (!await page.eval("!!document.querySelector('#sign-out')")) await openSettings(page);
  // Before a pen name is set, logout is inside the collapsed account disclosure.
  if (await page.eval("!!document.querySelector('.vk-auth-exit:not([open]) #sign-out')")) {
    await page.click('.vk-auth-exit summary');
  }
  await page.click('#sign-out');
  await page.waitFor(`${STANDING} === 'anonymous'`, 'signed out');
  page.cdp.listeners.splice(page.cdp.listeners.indexOf(listener), 1);
  return answers;
}

/** Answers the next request matching `method path` itself; the server never sees it. */
export async function fabricate(page, method, path, status, body, headers = []) {
  let done;
  const answered = new Promise((resolve) => (done = resolve));
  const listener = (message) => {
    if (message.sessionId !== page.sessionId || message.method !== 'Fetch.requestPaused') return;
    const { requestId, request } = message.params;
    if (request.method === method && new URL(request.url).pathname === path) {
      page.send('Fetch.fulfillRequest', {
        requestId,
        responseCode: status,
        responseHeaders: [{ name: 'Content-Type', value: 'application/json' }, { name: 'Cache-Control', value: 'no-store' }, ...headers],
        body: Buffer.from(JSON.stringify(body)).toString('base64'),
      }).then(done);
    } else page.send('Fetch.continueRequest', { requestId }).catch(() => {});
  };
  page.cdp.listeners.push(listener);
  await page.send('Fetch.enable', { patterns: [{ urlPattern: `*${path}`, requestStage: 'Request' }] });
  return async () => {
    await answered;
    page.cdp.listeners.splice(page.cdp.listeners.indexOf(listener), 1);
    await page.send('Fetch.disable');
  };
}

/** Holds the first real draft-list response; later ones pass. */
class ListGate {
  constructor(page) {
    this.page = page;
    this.first = null;
    this.passed = 0;
    this.listener = (message) => {
      if (message.sessionId !== page.sessionId || message.method !== 'Fetch.requestPaused') return;
      const { requestId, request, responseStatusCode } = message.params;
      const list = request.method === 'GET' && new URL(request.url).pathname === '/api/v1/author/works';
      if (list && !this.first) this.first = { requestId, status: responseStatusCode };
      else {
        if (list) this.passed += 1;
        page.send('Fetch.continueRequest', { requestId }).catch(() => {});
      }
    };
  }

  async enable() {
    this.page.cdp.listeners.push(this.listener);
    await this.page.send('Fetch.enable', { patterns: [{ urlPattern: '*/api/v1/author/works*', requestStage: 'Response' }] });
  }

  async held() {
    const deadline = Date.now() + 15000;
    while (!this.first) {
      if (Date.now() > deadline) throw new Error('timed out waiting for the draft list response');
      await sleep(50);
    }
    return this.first;
  }

  async release() {
    await this.page.send('Fetch.continueRequest', { requestId: this.first.requestId });
  }

  async disable() {
    this.page.cdp.listeners.splice(this.page.cdp.listeners.indexOf(this.listener), 1);
    await this.page.send('Fetch.disable');
  }
}

const storedText = (draft) => draft.document.source;
export const account = (page) => page.eval(`fetch('/api/v1/auth/session/account').then(async (r) => ({ status: r.status, body: r.ok ? await r.json() : null }))`);
const fieldError = (id) => `(document.getElementById(${JSON.stringify(id)})?.getAttribute('aria-describedby') ?? '').split(' ').map((i) => document.getElementById(i)?.textContent ?? '').join(' ')`;

export async function authWeb(page, { args, check, openPage }) {
  if (!args.outbox) throw new Error('phase auth needs --outbox');
  const base = args.base;
  const ctx = { args, seen: new Set() };
  const stamp = Date.now().toString(36);
  const mailA = `nguoi-viet-a-${stamp}@vi-du.vn`;
  const mailB = `nguoi-viet-b-${stamp}@vi-du.vn`;
  const mailC = `nguoi-quen-ma-${stamp}@vi-du.vn`;

  console.log('Auth Web: a guest, and nothing about a session in server HTML:');
  const html = await (await fetch(`${base}/me`)).text();
  check(html.includes('name="vink-sign-in"') && html.includes('data-standing="unknown"') && !html.includes('id="sign-in-email"'), 'SSR says only whether sign-in is open; the standing is unknown until the browser asks');
  await openAccount(page, base, 'anonymous');
  check(await page.eval(`${q('#password-login')} && ${q('#use-email-code')} && !${q('#sign-out')} && !${q('#auth-appearance, #page-appearance')} && !${q('#pen-name-form')}`), 'a guest sees password sign-in first and can choose email');
  check(await page.eval(`document.querySelectorAll('main h1').length === 1 &&
    document.querySelector('#page-account h1#me-title')?.textContent === 'Tài khoản' &&
    document.querySelector('.vk-auth-heading h2')?.textContent === 'Đăng nhập' &&
    !document.querySelector('.vk-account-status, #bottom-navigation [data-destination=notifications]')`),
  '#520 guest /me retains the semantic page title and the visible sign-in heading');
  check(await page.eval(`!document.querySelector('#sign-in-email')`), 'only one guest form is visible');
  // A real email-only deployment: the App gate is open, but the Identity method is unavailable.
  await fill(page, '#password-login-password', 'local browser fixture');
  const loginPosts = captureRequest(page, 'POST', '/api/v1/auth/login');
  await replaceComposition(page, '#password-login-email', mailC);
  const focusReads = captureRequest(page, 'GET', '/api/v1/auth/session');
  const sessionAnswer = await holdAnswer(page, 'GET', '/api/v1/auth/session');
  await page.eval(`window.loginField = document.activeElement;
    for (let i=0; i<4; ++i) dispatchEvent(new Event('focus'))`);
  await sessionAnswer.held();
  const intact = () => page.eval(`document.activeElement === window.loginField &&
    window.loginField === document.querySelector('#password-login-email') &&
    window.loginField.value === ${JSON.stringify(mailC)} && !document.querySelector('#password-login-submit[aria-busy=true]')`);
  const during = await intact();
  await sessionAnswer.finish(false, true);
  console.log('#1120 Product focus', { reads: focusReads.count(), during, after: await intact() });
  check(during && await intact() && focusReads.count() === 1, 'same guest retains the active form and one focus check');
  // A new visit must not rely on an answer that predates leaving the tab.
  await page.send('Emulation.setFocusEmulationEnabled', { enabled: false });
  const oldVisit = await holdAnswer(page, 'GET', '/api/v1/auth/session');
  await page.eval("dispatchEvent(new Event('focus'))");
  await oldVisit.held();
  const away = await openPage();
  await away.send('Page.bringToFront');
  await page.waitFor('document.hidden', 'leave login with the check pending');
  await page.send('Page.bringToFront');
  await page.waitFor('document.hasFocus()', 'return to the login field');
  await sleep(200);
  await oldVisit.finish(false, true);
  await away.send('Page.close');
  check(focusReads.count() === 3 && await intact(), 'new visit checks the cookie even while an older check is in flight');
  focusReads.close();
  await page.send('Emulation.setFocusEmulationEnabled', { enabled: true });
  check(loginPosts.count() === 0, 'autofill never submits credentials automatically');
  await page.key('Enter');
  await page.waitFor(`${PANEL_TEXT}.includes('chưa mở đăng nhập và đăng ký bằng mật khẩu')`, 'real email-only method refusal');
  check(loginPosts.count() === 1, 'Enter after autofill submits login once');
  loginPosts.close();
  check(await page.eval(`Boolean(${q('#use-email-code')} && !${q('#auth-appearance, #page-appearance')})`), '#327 real 501 on password login leaves email available');
  await page.goto(`${base}/desk`);
  await page.waitFor(`${HYDRATED} && ${q('#desk-sign-in')}`, 'guest desk');
  check(await page.eval(`${q('#desk-sign-in')}.getAttribute('href') === '/me?next=%2Fdesk' && !${q('#create-draft')} && !${q('[data-testid=draft-empty]')}`), 'F-06 Bàn viết points a guest to Tôi with a return target and no private controls');
  await page.goto(`${base}/desk/33333333-3333-4333-8333-333333333333`);
  await page.waitFor(`${HYDRATED} && ${q('[data-testid=desk-error] #desk-sign-in')}`, 'guest opens a private draft link');
  check(await page.eval(`${q('#desk-sign-in')}.getAttribute('href') === '/me?next=%2Fdesk'`), 'F-06 a private draft also returns its guest to the Desk after sign-in');

  console.log('Auth Web: code request failures keep the typed address:');
  await openAccount(page, base, 'anonymous');
  await useEmail(page);
  await fill(page, '#sign-in-address', 'khong-phai-email');
  await page.click('#sign-in-send');
  await page.waitFor(`${fieldError('sign-in-address')}.includes('Địa chỉ email chưa đúng')`, 'local email refusal');
  check(await page.eval(`performance.getEntriesByType('resource').every((e) => !e.name.includes('/auth/sign-in/'))`), 'an address without @ is refused before any request');
  for (const [status, code, text] of [
    [503, 'dependency_unavailable', 'tạm thời chưa phản hồi'],
    [501, 'authority_not_configured', 'Vink chưa mở đăng nhập'],
  ]) {
    await fill(page, '#sign-in-address', mailC);
    // Fabricated: contract-shaped answer; the request does not reach the App.
    const done = await fabricate(page, 'POST', '/api/v1/auth/sign-in/challenges', status, { error: { code, message: 'test fixture' } });
    await page.click('#sign-in-send');
    await done();
    await page.waitFor(`${PANEL_TEXT}.includes(${JSON.stringify(text)})`, `${status} recovery copy`);
    check(await page.eval(`${q('#sign-in-address')}.value === ${JSON.stringify(mailC)} && ${q('#sign-in-email')} && !${PANEL_TEXT}.includes('test fixture')`), `${status} ${code} (fabricated): own recovery copy, the address stays, server text is not echoed`);
  }

  console.log('Auth Web: wrong code, then a challenge closed by the real Identity:');
  await checkEmailSignInIme(page, check, mailC, { submitWith: 'click' });
  const realC = await mailedCode(args.outbox, mailC, ctx.seen);
  const challenge = (await cookies(page, base))['__Host-vink_sign_in'];
  check(challenge?.httpOnly && challenge.secure && !(await page.eval(`document.cookie`)).includes('vink'), 'the pending challenge is an HttpOnly Secure cookie scripts cannot read');
  check(await page.eval(`${q('#sign-in-sent')}.textContent.includes(${JSON.stringify(mailC)}) && ${q('#sign-in-resend')}.getAttribute('aria-disabled') === 'true' && ${fieldError('sign-in-resend')}.includes('Có thể gửi lại sau')`), 'the code step names the address and makes a resend wait, with the reason in text');
  await fill(page, '#sign-in-digits', '12');
  await page.click('#sign-in-complete');
  await page.waitFor(`${fieldError('sign-in-digits')}.includes('đúng 6 chữ số')`, 'local code refusal');
  const wrong = String((Number(realC) + 1) % 1000000).padStart(6, '0');
  await fill(page, '#sign-in-digits', wrong);
  const completionPath = '/api/v1/auth/sign-in/complete';
  const completion = await holdAnswer(page, 'POST', completionPath);
  const requests = captureRequest(page, 'POST', completionPath);
  const otp = await snapshotAuthAction(page, '#sign-in-complete');
  check((await snapshotAuthAction(page, '#sign-in-resend')).icon === 'mail',
    '#625 disabled resend retains its Mail icon');
  await page.click('#sign-in-complete');
  check(await completion.held() === 422, 'Identity rejected the wrong code');
  await checkAuthPending(page, check, '#sign-in-complete', otp, null, 'Đăng nhập', 'sign-in-complete');
  await page.key('Enter');
  check(requests.count() === 1, '#625 pending OTP sends one completion');
  await completion.finish();
  requests.close();
  await page.waitFor(`${fieldError('sign-in-digits')}.includes('Mã chưa đúng')`, 'wrong code');
  check(await page.eval(`${q('#sign-in-digits')}.value === ${JSON.stringify(wrong)} && ${STANDING} === 'anonymous'`), '422 code_rejected: the same step accepts another attempt and keeps what was typed');
  let attempts = 1;
  while (await page.eval(`Boolean(${q('#sign-in-digits')})`)) {
    if (attempts > 7) throw new Error('the challenge never closed');
    await page.waitFor(`!${q('#sign-in-digits')} || ${q('#sign-in-complete')}.getAttribute('aria-disabled') !== 'true'`, 'attempt settled');
    if (!(await page.eval(`Boolean(${q('#sign-in-digits')})`))) break;
    await page.click('#sign-in-complete');
    attempts += 1;
    await sleep(250);
    await page.waitFor(`!${q('#sign-in-digits')} || ${q('#sign-in-complete')}.getAttribute('aria-busy') !== 'true'`, 'attempt answered');
  }
  await page.waitFor(`${PANEL_TEXT}.includes('Hãy xin mã mới')`, 'closed challenge');
  check(attempts >= 5 && attempts <= 7 && await page.eval(`${q('#sign-in-address')}.value === ${JSON.stringify(mailC)}`), `409 challenge_closed after ${attempts} wrong codes: back to the email step with the address kept`);

  console.log('Auth Web: a new person signs in and chooses a pen name:');
  await openAccount(page, base, 'anonymous');
  await signIn(page, ctx, mailA);
  await page.waitFor(`${STANDING} === 'needs_principal' && ${q('#pen-name-form')}`, 'pen-name step');
  const session = (await cookies(page, base))['__Host-vink_session'];
  check(session?.httpOnly && session.secure && session.path === '/' && !(await page.eval(`document.cookie`)).includes('vink'), 'the session is an HttpOnly Secure __Host- cookie');
  check(await page.eval(`(() => { const all = JSON.stringify([Object.entries(localStorage), Object.entries(sessionStorage)]); return !all.includes('vi-du.vn') && !all.includes('vink_s'); })()`), 'no address or credential reaches browser storage');
  await page.reload();
  await page.waitFor(`${STANDING} === 'needs_principal' && ${q('#pen-name')}`, 'pen-name step after reload');
  check(true, 'a reload in the middle resumes at the pen-name step');
  await page.click('#pen-name-save');
  await page.waitFor(`${fieldError('pen-name')}.includes('1 đến 80 ký tự') &&
    document.activeElement === ${q('#pen-name')} && ${q('#pen-name')}.getAttribute('aria-invalid') === 'true'`, 'F-11 empty pen name marks and focuses the field');
  await fill(page, '#pen-name', PEN_NAME_A);
  await page.click('#pen-name-save');
  await page.waitFor(`${STANDING} === 'active'`, 'active account');
  const first = await account(page);
  check(first.status === 200 && first.body.display_name === PEN_NAME_A && await page.eval(`${PANEL_TEXT}.includes(${JSON.stringify(PEN_NAME_A)}) && Boolean(${q('#settings-link')})`), 'the account region shows the Vietnamese pen name and offers Settings');
  await checkRetiredSettings(page, check);
  const principalA = first.body.principal_id;
  const again = await page.eval(`fetch('/api/v1/auth/principal', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ pen_name: 'Tên gửi lại' }) }).then(async (r) => ({ status: r.status, body: await r.json().catch(() => null) }))`);
  const afterRetry = await account(page);
  check(again.status < 500 && afterRetry.body.principal_id === principalA && afterRetry.body.display_name === PEN_NAME_A && (again.body?.principal_id ?? principalA) === principalA, `a repeated principal request (${again.status}) creates no second account and changes nothing`);

  console.log('Auth Web: Bàn viết through the real session:');
  await page.click('#navigation-primary a[href="/desk"]');
  await page.waitFor(`location.pathname === '/desk' && ${q('#create-draft')}`, 'own desk');
  await page.click('#create-draft');
  await page.waitFor(`location.pathname.startsWith('/desk/') && ${EDITOR_READY}`, 'new draft editor');
  await page.typeInBody(BODY_A);
  await saveDraft(page);
  await page.waitStatus('saved', 'first save');
  const workA = await page.eval(`location.pathname.split('/').pop()`);
  await page.reload();
  await page.waitFor(`${EDITOR_READY}`, 'draft read again');
  check((await page.body()) === BODY_A, 'the draft is created, saved and read again with lines and marks intact');
  const stored = await page.draft(workA);
  check(storedText(stored) === BODY_A && stored.title === TITLE_A, `the App stored it for this principal${storedText(stored) === BODY_A ? '' : `: ${JSON.stringify(stored)}`}`);

  console.log('Auth Web: sign-out, and typed text when the session ends:');
  // Exercise an unsaved stanza at logout even when the second tab takes longer than the debounce.
  await holdEditorDebounce(page);
  try {
    await page.typeInBody(UNSAVED);
    await page.waitStatus('unsaved');
  } finally {
    await page.eval('window.__restoreEditorClock?.()');
  }
  const other = await openPage();
  await openAccount(other, base, 'active');
  // Fabricated: Identity did not confirm the revocation. The request does not reach the App.
  const refused = await fabricate(other, 'DELETE', '/api/v1/auth/session', 503, { error: { code: 'dependency_unavailable', message: 'test fixture' } });
  await openSettings(other);
  await other.click('#sign-out');
  await refused();
  await other.waitFor(q('#sign-out-unconfirmed'), 'unconfirmed sign-out');
  check(await other.eval(`${STANDING} === 'active' && ${q('#sign-out-unconfirmed')}.textContent.includes('Chưa đăng xuất xong') && ${q('#sign-out-unconfirmed')}.textContent.includes('vẫn còn hiệu lực')`) && (await account(other)).status === 200, '503 on sign-out (fabricated): reported as not completed; the session is still shown and still valid');
  check((await page.status()) === 'unsaved' && storedText(await page.draft(workA)) === BODY_A,
    'the new stanza is still local when the real session is revoked');
  const answers = await signOut(other, base);
  check(answers.includes(204) && !(await cookies(other, base))['__Host-vink_session'] && (await account(other)).status === 401, `sign-out answers 204 without a body (${answers.join(',')}); the cookie is gone and the account read is 401`);
  check(other.errors.length === 0, `the 204 is not parsed as JSON${other.errors.length ? `: ${other.errors.join(' | ')}` : ''}`);
  await saveDraft(page);
  await page.waitStatus('failed', 'save after the session ended');
  check(await page.eval(`${q('#editor-save-details')}.textContent.includes('Phiên đăng nhập đã hết')`) && (await page.body()).endsWith(UNSAVED_LINE), 'the editor in the other tab keeps the unsaved stanza and says the session ended');

  console.log('Auth Web: the same person returns:');
  await signIn(other, ctx, mailA);
  await other.waitFor(`${STANDING} === 'active'`, 'returning account');
  const returned = await account(other);
  check(returned.body.principal_id === principalA && returned.body.display_name === PEN_NAME_A && !(await other.eval(`Boolean(${q('#pen-name-form')})`)), 'a returning address gets the same principal and no second pen-name step');
  await sleep(500);
  check((await page.body()).endsWith(UNSAVED_LINE), 'the text typed before the session ended is still in the editor');
  await saveDraft(page);
  await page.waitStatus('saved', 'save after signing in again');
  check(storedText(await page.draft(workA)) === BODY_A + UNSAVED, 'and is saved once the same account is back');

  console.log('Auth Web: another account takes over the browser (two tabs):');
  await page.typeInBody(' (A)');
  await page.waitStatus('unsaved');
  const desk = await openPage();
  const gate = new ListGate(desk);
  await desk.goto(`${base}/desk?tab=drafts`);
  await desk.waitFor(`${q('[data-testid=draft-row]')} && document.body.textContent.includes(${JSON.stringify(TITLE_A)})`, "A's desk in a third tab");
  await gate.enable();
  await wakeDesk(desk);
  const held = await gate.held();
  check(held.status === 200, "A's desk lists the draft; a second list answer (200) is held before the page receives it");
  const out = await signOut(other, base);
  check(out.includes(204), 'A signs out (204)');
  await signIn(other, ctx, mailB);
  await other.waitFor(`${STANDING} === 'needs_principal' && ${q('#pen-name')}`, "B's pen-name step");
  await fill(other, '#pen-name', PEN_NAME_B);
  await other.click('#pen-name-save');
  await other.waitFor(`${STANDING} === 'active'`, 'B active');
  const second = await account(other);
  check(second.body.principal_id !== principalA && second.body.display_name === PEN_NAME_B, 'B is another principal');
  // #202: a new scope does not wait for the abandoned old scope's transport. Only B's
  // real provider response may populate this desk, even while A's response remains held.
  await desk.waitFor(`${q('[data-testid=draft-empty]')} && ${q('#create-draft')}`, "B's own empty desk arrives without releasing A's old answer");
  check(gate.passed >= 1 && await desk.eval(`!document.body.textContent.includes(${JSON.stringify(TITLE_A)}) && !${q('[data-testid=draft-row]')}`), "B's list commits independently; no A title or row survives the session change");
  await gate.release();
  await sleep(150);
  check(await desk.eval(`${q('[data-testid=draft-empty]')} && !document.body.textContent.includes(${JSON.stringify(TITLE_A)}) && !${q('[data-testid=draft-row]')}`), "A's late real 200 cannot replace B's already accepted desk");
  check(await desk.eval('(async () => (await indexedDB.databases()).length === 0)()'),
    "switching A to B and releasing A's late reply creates no IndexedDB database on this origin");
  await gate.disable();
  await page.waitFor(`!document.body.textContent.includes(${JSON.stringify(UNSAVED_LINE)}) && !document.body.textContent.includes(${JSON.stringify(TITLE_A)})`, "A's editor let go of A's text");
  check(await page.eval(`!document.body.textContent.includes('Dòng đầu viết sau khi đăng nhập') && !document.body.textContent.includes(${JSON.stringify(TITLE_A)})`), "the editor tab holds none of A's title or text once B is confirmed");
  const foreign = await page.eval(`fetch('/api/v1/drafts/${workA}').then((r) => r.status)`);
  check(foreign === 404, "the App answers 404 for A's draft to B");
  await desk.reload();
  await desk.waitFor(`${q('[data-testid=draft-empty]')}`, "B's desk after reload");
  check(await desk.eval(`!document.body.textContent.includes(${JSON.stringify(TITLE_A)})`), "a reload shows B's desk only");

  await contextualReaderAuth(other, { args, check, openPage, seen: ctx.seen });
  // #388 on the shipped SSR/hydration path, with B's real session. The isolated guest tab of
  // contextualReaderAuth was last in front; B continues the journey there, so it comes back to
  // the front (Page.send also does so before every screenshot).
  await other.send('Page.bringToFront');
  await readerSaveSsr(other, { args, check });

  const discussionReader = await discussionSessionRaces(other, ctx, mailA, mailB, openPage, check);

  const logoutHistory = process.env.E2E_860_AUTH_BACK === '1'
    ? await beginReaderLogoutHistory(await openPage(), base, check) : null;
  console.log('Auth Web: the real limiter answers 429 with Retry-After:');
  check((await signOut(other, base)).includes(204), 'B signs out (204)');
  await discussionReader.waitFor(`!document.querySelector('#own-comments')`, 'real revoked logout clears Reader private region');
  check(await discussionReader.eval(`document.querySelector('#root-composer').value === 'B đang viết sau đổi phiên' && !document.body.textContent.includes('Bình luận nêu danh tính đời thực') && !document.body.textContent.includes('Một góc nhìn khác về khổ hai.') && !document.querySelector('[data-testid=discussion-receipt]')?.textContent?.trim()`), 'Reader/Auth real 204 logout removes own fixture body/reason/receipt and keeps only B typed text');
  check(await discussionReader.eval(`fetch('/api/v1/works/33333333-3333-4333-8333-333333333333/discussion/me').then(r=>r.status)`) === 401, 'Reader/Auth expired authority answers 401; the existing Session owner handles refresh');
  await logoutHistory?.checkBack();
  await openAccount(other, base, 'anonymous');
  await useEmail(other);
  await fill(other, '#sign-in-address', mailB);
  let burned = 0;
  for (; burned < 14; burned++) {
    const status = await other.eval(`fetch('/api/v1/auth/sign-in/challenges', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ email: 'gioi-han-${stamp}-${burned}@vi-du.vn' }) }).then((r) => r.status)`);
    if (status === 429) break;
    if (status !== 202) throw new Error(`unexpected ${status} while reaching the limit`);
  }
  check(burned < 14, `the App's sign-in limit is reached after ${burned} more request(s)`);
  const challengePath = '/api/v1/auth/sign-in/challenges';
  const rateRequests = captureRequest(other, 'POST', challengePath);
  try {
    const response = await holdAnswer(other, 'POST', challengePath);
    await other.click('#sign-in-send');
    const status = await response.held();
    const retryAfter = Number(response.responseHeader('retry-after'));
    // A real window can have just one second left. Pin the browser clock before
    // delivery so that even that second is observable, without changing the server.
    const releasedAt = await other.eval(`window.authRateClock = Date.now;
      window.authRateTime = Date.now();
      Date.now = () => window.authRateTime;
      window.authRateTime`);
    await response.finish();
    check(status === 429 && Number.isSafeInteger(retryAfter) && retryAfter > 0,
      '429 (real): the UI request returns a positive Retry-After in seconds');
    await other.waitFor(`${PANEL_TEXT}.includes('Có quá nhiều yêu cầu')`, '429 recovery copy');
    const rateLimit = await other.eval(`({
      alert: ${q('#sign-in-email .vk-ui-visually-hidden[role=alert]')}?.textContent.trim(),
      addressKept: ${q('#sign-in-address')}.value === ${JSON.stringify(mailB)},
      disabled: ${q('#sign-in-send')}.getAttribute('aria-disabled') === 'true',
      note: ${fieldError('sign-in-send')},
      observedAt: window.authRateClock(),
    })`);
    const elapsed = rateLimit.observedAt - releasedAt;
    const waitText = (seconds) => seconds < 60 ? `${seconds} giây` : `${Math.ceil(seconds / 60)} phút`;
    const countdown = (seconds) => `Có thể gửi lại sau ${waitText(seconds)}.`;
    check(rateLimit.alert === 'Có quá nhiều yêu cầu.' && rateLimit.addressKept && rateLimit.disabled &&
      elapsed >= 0 && elapsed <= 2_000 && rateLimit.note.trim() === countdown(retryAfter),
      `429 (real): Retry-After ${retryAfter}s matches the displayed countdown after ${elapsed}ms (${JSON.stringify(rateLimit)})`);

    const deadline = releasedAt + retryAfter * 1000;
    for (const remaining of [Math.min(retryAfter, 5) * 1000, 1]) {
      await other.eval(`window.authRateTime = ${deadline - remaining}`);
      const expected = countdown(Math.ceil(remaining / 1000));
      await other.waitFor(`${q('#sign-in-send')}?.getAttribute('aria-disabled') === 'true' &&
        ${fieldError('sign-in-send')}.trim() === ${JSON.stringify(expected)}`,
        `countdown shows “${expected}” with ${remaining}ms left before the real Retry-After deadline`);
    }
    await other.eval(`window.authRateTime = ${deadline}`);
    await other.waitFor(`${q('#sign-in-send')}?.dataset.state === 'enabled' &&
      !${PANEL_TEXT}.includes('Có quá nhiều yêu cầu') &&
      !${fieldError('sign-in-send')}.includes('Có thể gửi lại sau')`, 'cooldown settles at the Retry-After deadline');
    check(rateRequests.count() === 1 && await other.eval(`${q('#sign-in-address')}.value === ${JSON.stringify(mailB)}`),
      'Retry-After expiry reenables the action, keeps the address and never resends automatically');
  } finally {
    rateRequests.close();
    await other.eval(`if (window.authRateClock) {
      Date.now = window.authRateClock;
      delete window.authRateClock;
      delete window.authRateTime;
    }`);
  }

  for (const [name, tab] of [['account', other], ['desk', desk]]) {
    check(tab.errors.length === 0, `no console errors in the ${name} tab${tab.errors.length ? `: ${tab.errors.join(' | ')}` : ''}`);
  }
}

/** Reader privacy/races through real App + Identity. Cookies below are server-issued; CDP
 * switches between two still-valid test sessions to exercise direct A→B as well as logout.
 * No identity response is fabricated. A gate holds real responses, never their payloads. */

async function beginReaderLogoutHistory(page, base, check) {
  const work = '33333333-3333-4333-8333-333333333333';
  const reader = '/w/' + work + '/mau-mua-tren-pho-cu';
  const endpoint = '/api/v1/works/' + work + '/discussion/me';
  const privateText = 'Riêng B — nhận xét được đọc qua phiên thật';
  const ready = HYDRATED + " && !!document.querySelector('#reader-paper')";
  const responses = [];
  const misses = [];
  const listener = event => {
    if (event.sessionId !== page.sessionId) return;
    if (event.method === 'Page.backForwardCacheNotUsed') {
      const explain = tree => tree ? {
        reasons: tree.explanations?.map(({reason,type})=>({reason,type})) ?? [],
        children: (tree.children ?? []).map(explain),
      } : null;
      misses.push({reasons:event.params.notRestoredExplanations?.map(({reason,type})=>({reason,type})) ?? [],
        tree:explain(event.params.notRestoredExplanationsTree)});
    }
    if (event.method === 'Network.responseReceived' && event.params.type === 'Document' &&
        event.params.response.url === base + reader) {
      const {response} = event.params;
      const header = Object.entries(response.headers).find(([name])=>name.toLowerCase()==='cache-control');
      responses.push({status:response.status, cache:header?.[1] ?? null, diskCache:response.fromDiskCache ?? false});
    }
  };
  page.cdp.listeners.push(listener);
  const ledger = recordTransport(page, base, ()=>'native-reader-logout-back');
  let watch;
  try {
    await page.goto(base + reader);
    await page.waitFor(`${ready} && document.querySelector('#own-comments')?.textContent.includes(${JSON.stringify(privateText)})`,
      'BFCache qualification starts with B’s real private comment');
    check(responses[0]?.cache?.includes('no-store'), 'native Reader document retains its cache contract for a signed-in viewer');
    const before = await page.eval(`(() => {
      window.vinkLogoutHistory = {visits:[]};
      window.addEventListener('pageshow', event=>window.vinkLogoutHistory.visits.push({trusted:event.isTrusted,persisted:event.persisted}));
      return performance.timeOrigin;
    })()`);
    watch = await page.send('Page.addScriptToEvaluateOnNewDocument', {source:`(() => {
      const privateText = ${JSON.stringify(privateText)};
      window.vinkHistoryLeak = false;
      const inspect = () => { window.vinkHistoryLeak ||= document.body?.textContent.includes(privateText) ?? false; };
      new MutationObserver(inspect).observe(document,{subtree:true,childList:true,characterData:true});
      window.addEventListener('pageshow',inspect);
    })()`});
    const away = new URL(base);
    away.hostname = 'localhost';
    await page.goto(away.href);
    return {
      async checkBack() {
        try {
          const from = ledger.rows.length;
          await page.eval('history.back()');
          await page.waitFor(`location.pathname === ${JSON.stringify(reader)} && ${ready} &&
            document.querySelector('#reader-auth')?.dataset.standing === 'anonymous'`, 'native Reader Back resolves to guest');
          const returned = await page.eval(`(() => {
            const navigation = performance.getEntriesByType('navigation')[0];
            const reduce = tree=>tree ? { reasons:tree.reasons?.map(({reason})=>reason) ?? [], children:(tree.children ?? []).map(reduce) } : null;
            return {timeOrigin: performance.timeOrigin, navigation: navigation?.type ?? null,
              persisted: window.vinkLogoutHistory?.visits.some(event=>event.trusted&&event.persisted) ?? false,
              noStalePrivate: window.vinkHistoryLeak === false && !document.body.textContent.includes(${JSON.stringify(privateText)}) &&
                !document.querySelector('#own-comments') && !document.querySelector('[data-testid=discussion-receipt]')?.textContent?.trim(),
              notRestoredReasons:reduce(navigation?.notRestoredReasons)};
          })()`);
          const reads = Object.fromEntries(['document','public-discussion','own-discussion','actor-discussion','session'].map(kind=>
            [kind, ledger.rows.slice(from).filter(row=>row.kind===kind&&row.method==='GET').length]));
          const privateStatus = await page.eval(`fetch(${JSON.stringify(endpoint)}).then(response=>response.status)`);
          const evidence = {before, ...returned, misses, responses, reads, privateStatus};
          console.log('#860 coverage authenticated-cold-back ' + JSON.stringify(evidence));
          check(returned.navigation === 'back_forward' && returned.timeOrigin !== before && !returned.persisted &&
            returned.noStalePrivate && misses.length > 0 && responses.at(-1)?.cache?.includes('no-store') &&
            reads['own-discussion'] === 0 && privateStatus === 401,
            'native no-store Back fails closed after a real logout and shows no previous private comment');
        } finally {
          ledger.stop();
          page.cdp.listeners = page.cdp.listeners.filter(item=>item!==listener);
          await page.send('Page.removeScriptToEvaluateOnNewDocument',{identifier:watch.identifier});
        }
      }
    };
  } catch(error) {
    ledger.stop();
    page.cdp.listeners = page.cdp.listeners.filter(item=>item!==listener);
    if (watch) await page.send('Page.removeScriptToEvaluateOnNewDocument',{identifier:watch.identifier});
    throw error;
  }
}

async function discussionSessionRaces(other, ctx, mailA, mailB, openPage, check) {
  const base = ctx.args.base;
  const work = '33333333-3333-4333-8333-333333333333';
  const endpoint = `/api/v1/works/${work}/discussion`;
  const cookieB = (await cookies(other, base))['__Host-vink_session'];
  const avatarB = await other.eval(`document.querySelector('.vk-nav-account-avatar [data-initials]')?.dataset.initials`);
  const announce = async () => other.eval(`(() => { const c = new BroadcastChannel('vink-session'); c.postMessage('changed'); c.close(); dispatchEvent(new Event('focus')); })()`);
  const select = async (cookie) => {
    if (cookie) await other.send('Network.setCookie', { name: cookie.name, value: cookie.value, url: base, path: '/', secure: true, httpOnly: true, sameSite: cookie.sameSite });
    else await other.send('Network.deleteCookies', { name: '__Host-vink_session', url: base });
    await announce();
  };
  const post = async (tab, body) => tab.eval(`fetch('${endpoint}/comments', { method:'POST', headers:{'Content-Type':'application/json'}, body:JSON.stringify({target_id:null, body:${JSON.stringify(body)}, command_key:crypto.randomUUID()}) }).then(async r=>({status:r.status, body:await r.json()}))`);
  const textB = 'Riêng B — nhận xét được đọc qua phiên thật';
  const createdB = await post(other, textB);
  check(createdB.status === 201, 'Reader/Auth: B creates a real pending comment');
  // Keep B's session valid at Identity, select guest in this browser and issue A another session.
  await select(null);
  await openAccount(other, base, 'anonymous');
  await signIn(other, ctx, mailA);
  await other.waitFor(`${STANDING} === 'active'`, 'Reader: A active');
  const cookieA = (await cookies(other, base))['__Host-vink_session'];
  const textA = 'Riêng A — nhận xét được đọc qua phiên thật';
  const createdA = await post(other, textA);
  check(createdA.status === 201, 'Reader/Auth: A creates a real pending comment');
  const reader = await openPage();
  await reader.goto(`${base}/w/${work}/mau-mua-tren-pho-cu`);
  const ownText = `(document.querySelector('#own-comments')?.textContent ?? '')`;
  const settled = `document.querySelector('#own-comments')?.getAttribute('aria-busy') !== 'true' && document.querySelector('#comments-mode')?.getAttribute('aria-busy') !== 'true'`;
  await reader.waitFor(`${ownText}.includes(${JSON.stringify(textA)}) && ${settled}`, 'Reader: own A loaded');
  for (const theme of ['light', 'dark']) {
    for (const [width, height] of [[1440, 900], [390, 844]]) {
      await reader.viewport(width, height);
      await reader.eval(`document.documentElement.dataset.theme='${theme}'; document.querySelector('#feedback-heading').scrollIntoView()`);
      check(await reader.eval("!document.querySelector('#discussion-refresh, #own-comments-refresh, #own-comments-retry') && document.documentElement.scrollWidth <= innerWidth + 1"),
        `#557 authenticated discussion fits ${width} × ${height} in ${theme}`);
      await reader.capture(`557-discussion-auth-${width}-${theme}`, {
        boundary: 'real-app-postgres-identity',
        requestedScene: { width, height, theme, scale: 100 }, skipSceneValidation: true,
      });
    }
  }
  await reader.eval("delete document.documentElement.dataset.theme");
  await reader.viewport(1280, 900);
  const html = await reader.eval(`fetch(location.href).then(r=>r.text())`);
  check(!html.includes(textA) && !html.includes(textB) && !html.includes('own_pending') && !html.includes('viewer_is_work_author'), 'Reader/Auth: SSR and hydration contain no own body or viewer facts');
  await reader.typeAtEnd('#root-composer', 'Nháp của A');
  await reader.eval("window.previousActorComposer = document.activeElement");
  // Hold one real own-list response, let later requests through even before it is released.
  const gate = new ListGate(reader);
  gate.listener = (message) => {
    if (message.sessionId !== reader.sessionId || message.method !== 'Fetch.requestPaused') return;
    const { requestId, request, responseStatusCode } = message.params;
    const u = new URL(request.url);
    if (u.pathname === `${endpoint}/me` && !u.searchParams.has('ids') && !gate.first) gate.first = { requestId, status: responseStatusCode };
    else if (u.pathname === `${endpoint}/public` && gate.first && !gate.publicFirst) gate.publicFirst = { requestId, status: responseStatusCode };
    else { gate.passed++; reader.send('Fetch.continueRequest', {requestId}).catch(()=>{}); }
  };
  gate.enable = async () => {
    reader.cdp.listeners.push(gate.listener);
    await reader.send('Fetch.enable', {patterns:[{urlPattern:`*${endpoint}/me*`, requestStage:'Response'},{urlPattern:`*${endpoint}/public*`, requestStage:'Response'}]});
  };
  await gate.enable();
  // Hold the own projection from the first wake, then the public head from the next wake.
  await wakeDiscussion(reader);
  await gate.held();
  await wakeDiscussion(reader);
  const publicDeadline = Date.now()+10000;
  while (!gate.publicFirst) { if (Date.now()>publicDeadline) throw new Error('held public response missing'); await sleep(30); }
  await select(cookieB); // Direct A → B; no anonymous observation in between.
  await reader.waitFor(`${ownText}.includes(${JSON.stringify(textB)}) && !${ownText}.includes(${JSON.stringify(textA)}) && ${settled}`, 'B loads before the obsolete A answer is released');
  check(gate.passed > 0 && await reader.eval(`(() => {
    const field = document.querySelector('#root-composer'), previous = window.previousActorComposer;
    return field.value === '' && previous?.id === 'root-composer' && !previous.isConnected
      && field !== previous && document.activeElement !== field;
  })()`), 'Reader/Auth direct A→B: private draft, native node and focus do not cross actors; B progresses before old A response');
  check(await reader.eval(`(() => {
    const field = document.querySelector('#root-composer');
    field.focus();
    document.execCommand('undo');
    return field.value === '';
  })()`), 'Reader/Auth direct A→B: native Undo cannot recover the previous actor’s text');
  await reader.eval('delete window.previousActorComposer');
  await gate.release().catch(()=>{}); // The canceled fetch may already be detached by Chrome.
  await reader.send('Fetch.continueRequest',{requestId:gate.publicFirst.requestId}).catch(()=>{});
  await gate.disable();
  check(await reader.eval(`!${ownText}.includes(${JSON.stringify(textA)}) && ${settled}`), 'Reader/Auth: released A response neither leaks data nor strands loading');
  // A → guest → A keeps only typed text, reads private facts again, never revives receipts.
  await select(cookieA);
  await reader.waitFor(`${ownText}.includes(${JSON.stringify(textA)}) && ${settled}`, 'return A');
  await reader.typeAtEnd('#root-composer', 'Chữ mới của A');
  await select(null);
  await reader.waitFor(`!document.querySelector('#own-comments') && document.querySelector('#root-composer').value === 'Chữ mới của A'`, 'A to guest clears private state and keeps own text');
  await select(cookieA);
  await reader.waitFor(`${ownText}.includes(${JSON.stringify(textA)}) && ${settled}`, 'guest to same A reads fresh own data');
  const returnedFacts = await reader.eval(`({text:document.querySelector('#root-composer').value, receipt:document.querySelector('[data-testid=discussion-receipt]')?.textContent?.trim() ?? ''})`);
  check(returnedFacts.text === 'Chữ mới của A' && !returnedFacts.receipt, `Reader/Auth A→guest→A: text survives; no old receipt returns ${JSON.stringify(returnedFacts)}`);
  // A real write commits, but its ACK is held across another account generation.
  let ack;
  const listener = m => {
    if (m.sessionId !== reader.sessionId || m.method !== 'Fetch.requestPaused') return;
    ack = m.params;
  };
  reader.cdp.listeners.push(listener);
  await reader.send('Fetch.enable',{patterns:[{urlPattern:`*${endpoint}/comments`,requestStage:'Response'}]});
  await reader.click('#root-composer-send');
  const deadline = Date.now()+10000;
  while (!ack) { if (Date.now()>deadline) throw new Error('held real comment ACK missing'); await sleep(30); }
  check(ack.responseStatusCode === 201, 'Reader/Auth: held ACK belongs to a genuinely committed comment');
  await select(null);
  await reader.waitFor(`!document.querySelector('#own-comments')`, 'A write to guest');
  await select(cookieB);
  await reader.waitFor(`${ownText}.includes(${JSON.stringify(textB)}) && ${settled}`, 'A→guest→B while write answer held');
  await reader.typeAtEnd('#root-composer','B đang viết sau đổi phiên');
  await reader.send('Fetch.continueRequest',{requestId:ack.requestId});
  reader.cdp.listeners.splice(reader.cdp.listeners.indexOf(listener),1);
  await reader.send('Fetch.disable');
  await reader.waitFor(`document.querySelector('#root-composer-send')?.getAttribute('aria-busy') !== 'true'`, 'B send is not busy after A ACK');
  check(await reader.eval(`document.querySelector('#root-composer').value === 'B đang viết sau đổi phiên' && !${ownText}.includes(${JSON.stringify(textA)}) && !document.querySelector('[data-testid=discussion-receipt]')?.textContent?.trim()`), 'Reader/Auth A→guest→B: A ACK cannot clear B text, restore receipt, or own data');
  // Real remove ACKs in two generations: old completion must not clear the new busy owner.
  const removes = [];
  const removeListener = m => {
    if (m.sessionId !== reader.sessionId || m.method !== 'Fetch.requestPaused') return;
    removes.push(m.params);
  };
  reader.cdp.listeners.push(removeListener);
  await reader.send('Fetch.enable',{patterns:[{urlPattern:`*${endpoint}/comments/*`,requestStage:'Response'}]});
  const waitRemoves = async count => { const until = Date.now()+10000; while (removes.length<count) { if (Date.now()>until) throw new Error('held remove ACK missing'); await sleep(30); } };
  await reader.eval(`document.querySelector('#own-comments-toggle[aria-expanded="false"]')?.click()`); // “Nhận xét của bạn” starts folded.
  await reader.click(`#remove-comment-${createdB.body.comment_id}`);
  await reader.waitFor(`document.querySelector('#confirm-remove-comment-${createdB.body.comment_id}')`, 'B removal asks for confirmation in place');
  await reader.click(`#confirm-remove-comment-${createdB.body.comment_id}`);
  await waitRemoves(1);
  await select(cookieA);
  await reader.waitFor(`document.querySelector('#remove-comment-${createdA.body.comment_id}') && ${settled}`, 'A loads while obsolete B removal ACK is held');
  await reader.eval(`document.querySelector('#own-comments-toggle[aria-expanded="false"]')?.click()`);
  await reader.click(`#remove-comment-${createdA.body.comment_id}`);
  await reader.waitFor(`document.querySelector('#confirm-remove-comment-${createdA.body.comment_id}')`, 'A removal asks for confirmation in place');
  await reader.click(`#confirm-remove-comment-${createdA.body.comment_id}`);
  await waitRemoves(2);
  await reader.send('Fetch.continueRequest',{requestId:removes[0].requestId});
  check(await reader.eval(`document.querySelector('#comments-mode')?.getAttribute('aria-busy') === 'true'`), 'Reader/Auth: B removal ACK cannot clear the new A mutation busy owner');
  await reader.send('Fetch.continueRequest',{requestId:removes[1].requestId});
  reader.cdp.listeners.splice(reader.cdp.listeners.indexOf(removeListener),1);
  await reader.send('Fetch.disable');
  await reader.waitFor(settled, 'A mutation completes and releases busy');
  await select(cookieB);
  await reader.waitFor(`document.querySelector('.vk-nav-account-avatar [data-initials]')?.dataset.initials === ${JSON.stringify(avatarB)} && ${settled}`, 'return B confirmed by the Session-driven avatar after removals');
  check(await reader.eval(`(async () => {
    const response = await fetch(${JSON.stringify(endpoint + '/me')});
    if (!response.ok) return false;
    const projection = await response.json();
    return Array.isArray(projection.comments) && projection.comments.length === 0
      && !projection.next_cursor && !document.querySelector('#own-comments');
  })()`), 'Reader/Auth: a confirmed empty own projection has no private section');
  check((await post(other, textB)).status === 201, 'Reader/Auth: B creates a fresh pending comment after removal');
  await wakeDiscussion(reader);
  await reader.waitFor(`${ownText}.includes(${JSON.stringify(textB)}) && ${settled}`, 'fresh B read after removals');
  await reader.typeAtEnd('#root-composer','B đang viết sau đổi phiên');
  // Fabricated failure of own/capability only; public GET remains real and usable.
  const publicBefore = await reader.eval(`document.querySelector('#root-list')?.textContent`);
  const failed = m => {
    if (m.sessionId !== reader.sessionId || m.method !== 'Fetch.requestPaused') return;
    reader.send('Fetch.fulfillRequest',{requestId:m.params.requestId,responseCode:503,responseHeaders:[{name:'Content-Type',value:'application/json'}],body:Buffer.from(JSON.stringify({error:{code:'dependency_unavailable',message:'fixture Identity outage'}})).toString('base64')}).catch(()=>{});
  };
  reader.cdp.listeners.push(failed);
  await reader.send('Fetch.enable',{patterns:[{urlPattern:`*${endpoint}/me*`,requestStage:'Request'},{urlPattern:`*${endpoint}?limit=1`,requestStage:'Request'}]});
  await wakeDiscussion(reader);
  await reader.waitFor(`${ownText}.includes('Chưa làm mới được') && ${settled}`, 'private failure is local');
  const failureFacts = await reader.eval(`({publicText:document.querySelector('#root-list')?.textContent, draft:document.querySelector('#root-composer').value})`);
  check(failureFacts.publicText === publicBefore && failureFacts.draft === 'B đang viết sau đổi phiên', `Reader/Auth fabricated Identity read failure: public timeline and newer text remain ${JSON.stringify(failureFacts)}`);
  await reader.capture('discussion-own-private-error',{boundary:'fabricated-identity-outage-real-auth-session'});
  reader.cdp.listeners.splice(reader.cdp.listeners.indexOf(failed),1);
  await reader.send('Fetch.disable');
  await reader.click('#own-comments-retry');
  await reader.waitFor(`${ownText}.includes(${JSON.stringify(textB)}) && !${ownText}.includes('Chưa làm mới được') && ${settled}`, 'private retry recovers with real B data');
  check(await reader.eval(`(() => { const stored=JSON.stringify([Object.entries(localStorage),Object.entries(sessionStorage)]); return !stored.includes(${JSON.stringify(textA)}) && !stored.includes(${JSON.stringify(textB)}) && !stored.includes('B đang viết sau đổi phiên') && !stored.includes('Chờ duyệt'); })()`), 'Reader/Auth: own bodies, draft and receipt never enter localStorage/sessionStorage');
  const previous = await reader.eval(`fetch('${endpoint}/me').then(r => r.json()).then(page => page.comments)`);
  check(previous.length === 1 && previous[0].body === textB && previous[0].status === 'pending',
    'Reader/Auth: the real B comment is the sole pending item before the fixture');
  await discussionOwnFixtures(reader, endpoint, check, previous[0]);
  await openAccount(other, base, 'active'); // B remains selected for the existing limiter test.
  return reader;
}

/** Use the existing discussion lifecycle without reloading a page or moving focus. */
async function wakeDiscussion(page) {
  await page.eval("(() => { const now = performance.now.bind(performance); performance.now = () => now() + 121000; window.dispatchEvent(new Event('focus')); })()");
}

/** Labelled provider fixtures for off-page/unlisted/rejected and reconciliation, separate
 * from the real-session race evidence above. No fixture is claimed as database mutation. */
async function discussionOwnFixtures(page, endpoint, check, previous) {
  // An omitted lookup ID preserves its last known status. Explicitly retire B's
  // item in this fixture only. The real logout/history case still needs it.
  const removed = {...previous, status: 'removed', body: null, can_remove: false};
  const fixture = JSON.parse(readFileSync(new URL('../../../services/vink-app/contracts/http/v1/fixtures/discussion.me.get.json', import.meta.url),'utf8'));
  let own = structuredClone(fixture);
  const ownCursors = [], ownBatches = [];
  const collectionPath = endpoint.replace(/\/discussion$/, '/collections');
  let holdCollections = false, heldCollections;
  const listener = m => {
    if (m.sessionId !== page.sessionId || m.method !== 'Fetch.requestPaused') return;
    const u = new URL(m.params.request.url);
    if (u.pathname === collectionPath) {
      if (holdCollections && !heldCollections) heldCollections = m.params.requestId;
      else page.send('Fetch.continueRequest',{requestId:m.params.requestId}).catch(()=>{});
      return;
    }
    const ids = u.searchParams.get('ids')?.split(',');
    const cursor = u.searchParams.get('cursor');
    if (ids) ownBatches.push(ids); else ownCursors.push(cursor);
    const body = {...own, comments: ids ? [...own.comments, removed].filter(c=>ids.includes(c.comment_id)) : cursor ? own.comments.slice(2) : own.comments.slice(0,2), next_cursor: ids || cursor ? null : 'fixture-own-next'};
    page.send('Fetch.fulfillRequest',{requestId:m.params.requestId,responseCode:200,responseHeaders:[{name:'Content-Type',value:'application/json'},{name:'Cache-Control',value:'no-store'}],body:Buffer.from(JSON.stringify(body)).toString('base64')}).catch(()=>{});
  };
  page.cdp.listeners.push(listener);
  await page.send('Fetch.enable',{patterns:[
    {urlPattern:`*${endpoint}/me*`,requestStage:'Request'},
    {urlPattern:`*${collectionPath}`,requestStage:'Response'},
  ]});
  await wakeDiscussion(page);
  const rejected=fixture.comments[2];
  await page.waitFor(`document.querySelector('#own-comments-more') && document.querySelector('#own-comments')?.getAttribute('aria-busy') !== 'true'`, 'independent own cursor');
  check(ownBatches.some(ids => ids.includes(previous.comment_id)) &&
    await page.eval(`!document.querySelector('[data-own-comment="${previous.comment_id}"]') &&
      !document.querySelector('#own-comments').textContent.includes(${JSON.stringify(previous.body)})`),
    'exact removed lookup clears the previous real item from the simulated list');
  check(await page.eval(`document.querySelector('#own-comments-toggle')?.getAttribute('aria-expanded') === 'false' && document.querySelector('#own-comments-list')?.hidden === true`), 'Nhận xét của bạn starts folded to one summary row');
  await page.eval(`document.querySelector('#own-comments-toggle[aria-expanded="false"]')?.click()`);
  await page.click('#own-comments-more');
  await page.waitFor("!document.querySelector('#own-comments-more') && document.querySelector('#own-comments')?.getAttribute('aria-busy') === 'false'", 'own cursor exhausted');
  check(await page.eval(`document.querySelector('[data-own-comment="${rejected.comment_id}"] .vk-discussion-own-chip')?.dataset.tone === 'adverse' &&
    document.querySelector('[data-own-comment="${rejected.comment_id}"] .vk-discussion-own-rejection')?.textContent.includes(${JSON.stringify(rejected.rejection_reason)}) &&
    !document.querySelector('#root-list').textContent.includes(${JSON.stringify(rejected.rejection_reason)}) &&
    document.querySelectorAll('[data-own-comment="${fixture.comments[0].comment_id}"]').length === 1`),
    'only the writer sees the rejection reason, alongside their pending comments');
  check(await page.eval(`(() => {
    const label = document.querySelector('#remove-comment-${rejected.comment_id} .vk-ui-button__label');
    if (!label || label.textContent.trim() !== 'Gỡ') return false;
    const range = document.createRange();
    range.selectNodeContents(label);
    return range.getClientRects().length === 1;
  })()`), 'compact remove label fits on one line');
  check(ownCursors.includes('fixture-own-next') && ownBatches.every(b=>b.length<=20 && b.length===new Set(b).size) && ownBatches.some(b=>b.length>1), 'labelled own fixtures: separate own cursor and deduplicated multi-ID lookup batches <=20');
  check(await page.eval(`!!document.querySelector('#own-comments [data-own-comment="${fixture.comments[1].comment_id}"]') && !document.querySelector('#root-list').textContent.includes(${JSON.stringify(rejected.body)})`), 'labelled own fixtures: off-page pending, unlisted-root reply and own rejection remain outside the public timeline');
  check(await page.eval(`(() => {
    const items = [...document.querySelectorAll('#own-comments-list [data-own-comment]')].map(n => n.dataset.ownComment);
    const title = document.querySelector('#own-comments-toggle .vk-discussion-own-toggle__title')?.textContent ?? '';
    return items[0] === ${JSON.stringify(rejected.comment_id)} && items.length === 3
      && title.includes('2 chờ duyệt · 1 bị từ chối')
      && !document.querySelector('#own-comments').textContent.includes('Nhánh chưa có');
  })()`), 'owner choice 18/12/2026: counts title the section and the rejected item leads the private list');
  const beforeInput = await page.eval(`document.querySelector('#root-composer').value`);
  await page.eval(`window.__discussionInput = document.querySelector('#root-composer'); window.__discussionInput.focus(); window.__discussionInput.setSelectionRange(window.__discussionInput.value.length,window.__discussionInput.value.length)`);
  await page.send('Input.imeSetComposition',{text:'d',selectionStart:1,selectionEnd:1});
  await page.send('Input.imeSetComposition',{text:'đ',selectionStart:1,selectionEnd:1});
  // Hold the real secondary Collections response while the same session revalidates.
  // A detached and reinserted textarea would still be the same node after the response.
  const beforeWake = ownCursors.length;
  holdCollections = true;
  try {
    await wakeDiscussion(page);
    for (const deadline = Date.now() + 10000; !heldCollections || ownCursors.length === beforeWake;) {
      if (Date.now() > deadline) throw new Error('own reconciliation and the real Collections refresh did not follow the wake');
      await sleep(30);
    }
    check(await page.eval(`document.activeElement === window.__discussionInput && window.__discussionInput.isConnected
      && window.__discussionInput === document.querySelector('#root-composer')`),
    'same-session wake keeps native composition focused while the real Collections response is pending');
  } finally {
    holdCollections = false;
    if (heldCollections) await page.send('Fetch.continueRequest',{requestId:heldCollections});
  }
  await page.waitFor(`document.querySelector('#own-comments')?.getAttribute('aria-busy') === 'false'`, 'own refresh during simulated composition');
  await page.send('Input.insertText',{text:'đ'});
  check(await page.eval(`document.activeElement === window.__discussionInput
    && window.__discussionInput === document.querySelector('#root-composer')
    && window.__discussionInput.value === ${JSON.stringify(beforeInput+'đ')}`),
  'own fixture refresh preserves native focus, composition and input identity (CDP simulation)');
  for (const [command, modifiers, expected] of [['undo',page.mod,beforeInput],['redo',page.mod|8,beforeInput+'đ'],['undo',page.mod,beforeInput]]) {
    await page.send('Input.dispatchKeyEvent',{type:'keyDown',key:'z',code:'KeyZ',modifiers,commands:[command]});
    await page.send('Input.dispatchKeyEvent',{type:'keyUp',key:'z',code:'KeyZ',modifiers});
    check(await page.eval(`window.__discussionInput.value === ${JSON.stringify(expected)}`), `own refresh keeps native ${command} history (CDP editing command)`);
  }
  await page.eval(`document.querySelector('#own-comments-toggle[aria-expanded="false"]')?.click(); window.__discussionInput.focus(); window.__discussionInput.setSelectionRange(2,5)`);
  for (const width of [320,390,834,1280,1440]) for (const theme of ['light','dark']) for (const scale of [100,200]) {
    await page.viewport(width);
    await page.eval(`document.documentElement.dataset.theme='${theme}'; document.documentElement.style.fontSize='${scale}%'; document.querySelector('#own-comments').scrollIntoView({block:'start'})`);
    check(await page.eval(`document.documentElement.scrollWidth <= innerWidth+1 && window.__discussionInput === document.querySelector('#root-composer') && document.activeElement === window.__discussionInput && window.__discussionInput.selectionStart === 2 && window.__discussionInput.selectionEnd === 5`), `own fixture ${width}/${theme}/${scale}: reflows and preserves input identity/selection`);
    await page.capture(`discussion-own-${width}-${theme}-${scale}`,{boundary:'intercepted-provider-own-fixture-real-auth-session',textScale:scale});
  }
  own.comments[0].status='approved';
  await wakeDiscussion(page);
  // VDR-DISCUSSION-R4@r2 (PENDING): approved belongs to the public list, even off-page.
  await page.waitFor(`!document.querySelector('[data-own-comment="${own.comments[0].comment_id}"]') && document.querySelector('#own-comments')?.getAttribute('aria-busy') !== 'true'`, 'off-page approval leaves Nhận xét của bạn');
  own.comments[1].status='removed'; own.comments[1].body=null; own.comments[1].can_remove=false;
  own.comments[0].status='removed'; own.comments[0].body=null; own.comments[0].can_remove=false;
  await wakeDiscussion(page);
  await page.waitFor(`!document.querySelector('[data-own-comment="${own.comments[1].comment_id}"]') && document.querySelector('#own-comments')?.getAttribute('aria-busy') !== 'true'`, 'pending item removed by a fresh lookup');
  check(await page.eval(`!document.querySelector('[data-own-comment="${own.comments[0].comment_id}"]') && !document.body.textContent.includes(${JSON.stringify(fixture.comments[0].body)})`),'labelled fixture removed stays out of Nhận xét của bạn and strips body');
  await page.capture('discussion-own-removed',{boundary:'intercepted-provider-own-fixture-real-auth-session',textScale:200});
  page.cdp.listeners.splice(page.cdp.listeners.indexOf(listener),1);
  await page.send('Fetch.disable');
  await page.eval(`document.documentElement.style.fontSize=''; delete document.documentElement.dataset.theme; delete window.__discussionInput`);
  await page.viewport(1280);
}
