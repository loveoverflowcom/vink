// Google sign-in browser checks (#1244, PR 5, R3.3): runs against real `vink-app` and
// `vink-identity` (`google-fixture`) on scratch PostgreSQL with the loopback fixture issuer.
// Navigation to `https://accounts.google.com/o/oauth2/v2/auth` is intercepted inside Chrome;
// nothing ever leaves loopback. Fault injections (e.g., 503 cancel, 429 Retry-After, hostile
// authorize_url, a late answer) are labeled where used.

import { HYDRATED, STANDING, account, cookies, fill, mailedCode, q, signIn } from './auth-smoke.mjs';
import { holdAnswer } from './auth-browser-network.mjs';
import { APPEARANCE_SETTLED } from './visual-evidence.mjs';

const READER = '/w/33333333-3333-4333-8333-333333333333/mau-mua-tren-pho-cu';
const TAB_SIGNAL = `(() => { const c = new BroadcastChannel('vink-session'); c.postMessage('changed'); c.close(); })()`;

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

const COPY = {
  cancelled: 'Bạn đã hủy đăng nhập bằng Google.',
  closed: 'Lượt đăng nhập này không còn hiệu lực. Hãy bấm Tiếp tục với Google lần nữa.',
  unavailable: 'Google chưa phản hồi. Hãy thử lại hoặc đăng nhập bằng cách khác.',
  unverified: 'Google chưa xác minh email này. Hãy đăng ký bằng email.',
  limited: 'Có quá nhiều yêu cầu. Hãy chờ ít phút rồi thử lại.',
  suspended: 'Tài khoản đang bị tạm khóa trên Vink nên chưa thể đăng nhập.',
  disabled: 'Tài khoản đang bị khóa đăng nhập. Hãy liên hệ Vink để được hỗ trợ.',
  wrongCode: 'Mã chưa đúng. Hãy kiểm tra thư và nhập lại.',
  alreadyLinked: 'Tài khoản Vink này đã liên kết với một tài khoản Google khác. Hãy đăng nhập bằng mật khẩu hoặc mã email.',
};

async function approve(issuer, attempt, sub, facts) {
  const response = await fetch(`${issuer}/approve`, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({
      code_challenge: attempt.code_challenge,
      nonce: attempt.nonce,
      sub,
      facts,
    }),
  });
  if (!response.ok) throw new Error(`fixture issuer /approve returned ${response.status}`);
  return (await response.json()).code;
}

function parseGoogleAuthorize(urlString) {
  const url = new URL(urlString);
  if (
    url.protocol !== 'https:' ||
    url.hostname !== 'accounts.google.com' ||
    url.port !== '' ||
    url.username !== '' ||
    url.password !== '' ||
    url.pathname !== '/o/oauth2/v2/auth' ||
    url.hash !== ''
  ) {
    throw new Error('unexpected Google authorize endpoint');
  }
  const params = url.searchParams;
  return {
    state: params.get('state') ?? '',
    nonce: params.get('nonce') ?? '',
    code_challenge: params.get('code_challenge') ?? '',
    method: params.get('code_challenge_method') ?? '',
    scope: params.get('scope') ?? '',
    redirect_uri: params.get('redirect_uri') ?? '',
  };
}

/** Presses the Google button and stops the navigation at Chrome's edge: nothing leaves loopback. */
async function startGoogleAndCapture(page, check, label, clickTarget = '#google-sign-in') {
  let authorizeUrl = null;
  const handler = (event) => {
    if (event.sessionId !== page.sessionId || event.method !== 'Fetch.requestPaused') return;
    // The address Chrome was really sent to, whatever codec the App answered in.
    authorizeUrl = event.params.request.url;
    page.send('Fetch.failRequest', { requestId: event.params.requestId, errorReason: 'Aborted' }).catch(() => {});
  };
  page.cdp.listeners.push(handler);
  await page.send('Fetch.enable', { patterns: [{ urlPattern: 'https://accounts.google.com/*', requestStage: 'Request' }] });
  try {
    await page.waitFor(`document.querySelector(${JSON.stringify(clickTarget)})?.dataset.state === 'enabled'`, `${label}: Google button enabled`);
    await page.click(clickTarget);
    const deadline = Date.now() + 8000;
    while (!authorizeUrl && Date.now() < deadline) await sleep(50);
    check(Boolean(authorizeUrl), `#1244 ${label}: Chrome is sent to accounts.google.com and stopped there`);
    return parseGoogleAuthorize(authorizeUrl);
  } finally {
    page.cdp.listeners.splice(page.cdp.listeners.indexOf(handler), 1);
    await page.send('Fetch.disable').catch(() => {});
  }
}

/** Returns from Google as the browser would. The App redirects, so the final URL is the caller's to await. */
async function comeBack(page, base, attempt, code) {
  await page.send('Page.navigate', {
    url: `${base}/api/v1/auth/google/callback?state=${encodeURIComponent(attempt.state)}&code=${encodeURIComponent(code)}`,
  });
}

/**
 * Lets the server finish the next `method path` but keeps its whole answer, `Set-Cookie`
 * included, away from Chrome until `release()`: the order in which two answers reach the cookie
 * jar is then ours. The request is the page's own; only the transport is replayed from Node.
 */
async function holdWholeAnswer(page, base, method, path) {
  let held;
  const arrived = new Promise((resolve, reject) => {
    held = async (event) => {
      if (event.sessionId !== page.sessionId || event.method !== 'Fetch.requestPaused') return;
      const { requestId, request } = event.params;
      if (request.method !== method || new URL(request.url).pathname !== path) {
        await page.send('Fetch.continueRequest', { requestId }).catch(() => {});
        return;
      }
      try {
        const { cookies } = await page.send('Network.getCookies', { urls: [base] });
        const response = await fetch(request.url, {
          method,
          redirect: 'manual',
          headers: {
            ...Object.fromEntries(Object.entries(request.headers).filter(([name]) => /^(accept|content-type)$/i.test(name))),
            Origin: base,
            Cookie: cookies.map((c) => `${c.name}=${c.value}`).join('; '),
          },
          body: request.postDataEntries?.length
            ? Buffer.concat(request.postDataEntries.map((part) => Buffer.from(part.bytes, 'base64')))
            : undefined,
        });
        const body = Buffer.from(await response.arrayBuffer()).toString('base64');
        const headers = [...response.headers].filter(([name]) => name !== 'set-cookie')
          .concat(response.headers.getSetCookie().map((value) => ['set-cookie', value]))
          .map(([name, value]) => ({ name, value }));
        resolve({ requestId, status: response.status, headers, body, setCookies: response.headers.getSetCookie() });
      } catch (error) {
        reject(error);
      }
    };
  });
  page.cdp.listeners.push(held);
  await page.send('Fetch.enable', { patterns: [{ urlPattern: `*${path}`, requestStage: 'Request' }] });
  return {
    arrived,
    async release() {
      const answer = await arrived;
      await page.send('Fetch.fulfillRequest', {
        requestId: answer.requestId, responseCode: answer.status, responseHeaders: answer.headers, body: answer.body,
      });
      page.cdp.listeners.splice(page.cdp.listeners.indexOf(held), 1);
      await page.send('Fetch.disable');
    },
  };
}

async function clearCookies(page) {
  await page.send('Network.clearBrowserCookies');
}

async function measurePositions(page) {
  return page.eval(`(() => {
    const box = (sel) => {
      const el = document.querySelector(sel);
      if (!el) return null;
      const r = el.getBoundingClientRect();
      return { x: Math.round(r.x), y: Math.round(r.y), w: Math.round(r.width), h: Math.round(r.height) };
    };
    const btn = document.querySelector('#google-sign-in');
    const mark = btn?.querySelector('.vk-google-mark');
    const svg = btn?.querySelector('svg');
    return {
      username: box('#password-login-username'),
      password: box('#password-login-password'),
      submit: box('#password-login-submit'),
      google: box('#google-sign-in'),
      googleText: btn?.textContent.trim() ?? null,
      googleMarkBg: mark ? getComputedStyle(mark).backgroundColor : null,
      googleColors: svg ? [...svg.querySelectorAll('path')].map((p) => p.getAttribute('fill')) : [],
      sdkScripts: [...document.querySelectorAll('script[src]')].filter((s) => /google|gsi|apis\\.google/.test(s.src)).length,
      filledCount: document.querySelectorAll('.vk-auth-entry .vk-ui-button--filled').length,
      fits: document.documentElement.scrollWidth <= document.documentElement.clientWidth + 1,
    };
  })()`);
}

async function verifyConfirmSurface(page, check, label) {
  const state = await page.eval(`(() => {
    const lead = document.querySelector('#google-confirm-lead')?.textContent.trim() ?? '';
    const html = document.querySelector('#google-confirm')?.innerText ?? '';
    return {
      lead,
      hasEmail: /@/.test(html),
      hasStepper: Boolean(document.querySelector('.vk-auth-stepper')),
      hasResend: /Gửi lại/i.test(html),
      hasExpiry: /hiệu lực đến/i.test(html),
      hasOther: Boolean(document.querySelector('#google-confirm-other')),
      hasCode: Boolean(document.querySelector('#google-confirm-code')),
      focused: document.activeElement?.id ?? null,
      filledCount: document.querySelectorAll('.vk-auth-entry .vk-ui-button--filled').length,
    };
  })()`);
  check(
    state.lead.includes('Vink đã gửi mã 6 số tới email của tài khoản Google bạn vừa chọn.') &&
      !state.hasEmail &&
      !state.hasStepper &&
      !state.hasResend &&
      !state.hasExpiry &&
      state.hasOther &&
      state.hasCode &&
      state.filledCount === 1,
    `#1244 ${label}: #google-confirm stays neutral and omits email/resend/expiry/stepper (${JSON.stringify(state)})`,
  );
  return state;
}

async function checkNoteState(page, check, base, stateKey, expectedCopy, expectedTone) {
  await page.goto(`${base}/me?google=${stateKey}`);
  await page.waitFor(`${HYDRATED} && document.querySelector('#auth-note')`, `auth-note for ${stateKey}`);
  // The person has just come back: the sentence takes focus once.
  await page.waitFor(`document.activeElement?.id === 'auth-note'`, `${stateKey} note receives focus`);
  const measured = await page.eval(`(() => {
    const note = document.querySelector('#auth-note');
    const icon = note.querySelector('.vk-ui-icon');
    return {
      text: note.textContent.trim(),
      tone: note.dataset.tone,
      focused: document.activeElement?.id === 'auth-note',
      hasDigits: /\\d/.test(note.textContent),
      iconColor: icon ? getComputedStyle(icon).color : null,
      bg: getComputedStyle(note).backgroundColor,
    };
  })()`);
  check(
    measured.text === expectedCopy && measured.tone === expectedTone && (stateKey !== 'limited' || !measured.hasDigits),
    `#1244 state ${stateKey}: ${JSON.stringify(measured)}`,
  );
}

/** Main Google sign-in browser qualification phase (`--phase google-sign-in`). */
export async function googleSignInChecks(page, { args, check, textContrast, openPage }) {
  const issuer = args.issuer;
  const outbox = args.outbox;
  if (!issuer || !outbox) throw new Error('--phase google-sign-in requires --issuer and --outbox');

  const seenMail = new Set();

  // --- AC-01: brand, visibility, 0px layout shift on toggle, light/dark captures, no SDK ---
  await clearCookies(page);
  const response = await fetch(`${args.base}/me`);
  const html = await response.text();
  check(response.ok && /no-store/.test(response.headers.get('cache-control')) &&
    !html.includes('id="google-sign-in"') && !html.includes('id="google-confirm"') &&
    !html.includes('accounts.google.com/gsi/'),
    '#1244 AC-01 private SSR defers the Google capability and includes no SDK');
  await page.viewport(1280, 900);
  await page.goto(`${args.base}/me`);
  await page.waitFor(`${HYDRATED} && ${STANDING} === 'anonymous' && document.querySelector('#google-sign-in')`, 'Google button visible on /me');

  const withGoogle = await measurePositions(page);
  check(
    withGoogle.googleText === 'Tiếp tục với Google' &&
      withGoogle.googleMarkBg === 'rgb(255, 255, 255)' &&
      withGoogle.googleColors.join(',') === '#4285F4,#34A853,#FBBC05,#EA4335' &&
      withGoogle.sdkScripts === 0 &&
      withGoogle.filledCount === 1 &&
      withGoogle.fits,
    `#1244 AC-01 button brand, white G backing, no SDK, single filled button (${JSON.stringify(withGoogle)})`,
  );

  const { nodes } = await page.send('Accessibility.getFullAXTree');
  check(nodes.filter((node) => !node.ignored && node.role?.value === 'button' &&
    node.name?.value === 'Tiếp tục với Google').length === 1,
    '#1244 AC-01 Chrome exposes one named Google button');

  // #1240 AC-03: Tab follows the reading order.
  await page.eval(`${q('#password-login-username')}.focus()`);
  const stops = [];
  for (let i = 0; i < 8; i++) {
    stops.push(await page.eval(`(() => { const a = document.activeElement; return a.id || (a.closest('.vk-ui-field__reveal') ? 'reveal' : a.tagName); })()`));
    if (stops.at(-1) === 'google-sign-in') {
      check(await page.eval(`(() => {
        const ring = getComputedStyle(document.activeElement);
        return ring.outlineStyle === 'solid' && ring.outlineWidth === '3px' && ring.outlineOffset === '2px';
      })()`), '#1244 AC-03 keyboard focus keeps the R3.3 Google button perimeter on /me');
    }
    await page.key('Tab');
  }
  stops.push(await page.eval('document.activeElement?.id'));
  const order = ['password-login-username', 'password-login-password', 'password-login-submit', 'google-sign-in', 'use-email-code', 'use-registration'];
  check(JSON.stringify(stops.filter((id) => order.includes(id))) === JSON.stringify(order), `#1240 AC-03 Tab order on /me (${stops.join(' → ')})`);

  // The Tab sequence can end on the skip link. Capture the resting login, not its focus overlay.
  await page.eval('document.activeElement?.blur()');
  // Light/dark captures at wide (1280x900) and narrow (390x844).
  for (const [w, h, tag] of [[1280, 900, 'wide'], [390, 844, 'narrow']]) {
    await page.viewport(w, h);
    for (const theme of ['light', 'dark']) {
      await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: theme }] });
      await page.waitFor(APPEARANCE_SETTLED, 'Google login theme transitions finished');
      await textContrast(page, theme, `google-login-${tag}`, ['#password-login-submit', '#google-sign-in', '#use-email-code', '#use-registration']);
      await page.capture(`google-login-${tag}-${theme}`);
    }
  }
  await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: 'light' }] });
  await page.waitFor(APPEARANCE_SETTLED, 'Google login light theme restored');

  // 320px + 200% font size overflow check
  await page.viewport(320, 800);
  await page.eval(`document.documentElement.style.fontSize = '200%'`);
  check(
    await page.eval(`document.documentElement.scrollWidth <= document.documentElement.clientWidth + 1`),
    '#1244 AC-03 no horizontal overflow at 320px with 200% text',
  );
  await page.eval(`document.documentElement.style.fontSize = ''`);

  // Toggle Google off via intercepted session read (fault injection: hide flag only) -> 0px shift.
  await page.viewport(1280, 900);
  await page.send('Fetch.enable', {
    patterns: [{ urlPattern: '*/api/v1/auth/session', requestStage: 'Request' }],
  });
  const hideGoogle = async (event) => {
    if (event.sessionId !== page.sessionId || event.method !== 'Fetch.requestPaused') return;
    await page.send('Fetch.fulfillRequest', {
      requestId: event.params.requestId,
      responseCode: 200,
      responseHeaders: [{ name: 'content-type', value: 'application/json' }],
      body: Buffer.from(JSON.stringify({ state: 'anonymous' })).toString('base64'),
    }).catch(() => {});
  };
  page.cdp.listeners.push(hideGoogle);
  try {
    await page.goto(`${args.base}/me`);
    await page.waitFor(`${HYDRATED} && ${STANDING} === 'anonymous' && document.querySelector('#password-login-submit')`, '/me with Google hidden');
    const withoutGoogle = await measurePositions(page);
    const samePos = (a, b) => a && b && Math.abs(a.x - b.x) <= 1 && Math.abs(a.y - b.y) <= 1;
    check(
      withoutGoogle.google === null &&
        samePos(withGoogle.username, withoutGoogle.username) &&
        samePos(withGoogle.password, withoutGoogle.password) &&
        samePos(withGoogle.submit, withoutGoogle.submit),
      `#1244 AC-01 toggling Google keeps inputs and primary button fixed (${JSON.stringify({ withGoogle, withoutGoogle })})`,
    );
  } finally {
    page.cdp.listeners = page.cdp.listeners.filter((fn) => fn !== hideGoogle);
    await page.send('Fetch.disable').catch(() => {});
  }

  // Register Step 1/3 also offers Google on /me when available.
  await page.goto(`${args.base}/me`);
  await page.waitFor(`${HYDRATED} && document.querySelector('#google-sign-in')`, 'reload /me with Google');
  await page.click('#use-registration');
  await page.waitFor(`document.querySelector('#registration-email') && document.querySelector('#google-sign-in')`, 'Google shown on registration step 1/3');
  await page.click('#use-password');
  await page.waitFor(`document.querySelector('#password-login')`, 'back to login');

  // --- AC-02: spoofed google=ok never redirects when server says anonymous ---
  await page.goto(`${args.base}/me?google=ok&next=%2Fdesk`);
  await page.waitFor(`${HYDRATED} && ${STANDING} === 'anonymous' && document.querySelector('#password-login')`, 'spoofed google=ok stays on login');
  check(
    await page.eval(`location.pathname === '/me' && !document.querySelector('#auth-note')`),
    '#1244 AC-02 spoofed ?google=ok never redirects or shows success when anonymous',
  );

  // --- AC-02: hostile authorize_url returned from API is refused without navigating ---
  await page.send('Fetch.enable', {
    patterns: [{ urlPattern: '*/api/v1/auth/google/start', requestStage: 'Request' }],
  });
  const evilStart = async (event) => {
    if (event.sessionId !== page.sessionId || event.method !== 'Fetch.requestPaused') return;
    await page.send('Fetch.fulfillRequest', {
      requestId: event.params.requestId,
      responseCode: 200,
      responseHeaders: [{ name: 'content-type', value: 'application/json' }],
      body: Buffer.from(JSON.stringify({ authorize_url: 'https://evil.example/o/oauth2/v2/auth?state=x' })).toString('base64'),
    }).catch(() => {});
  };
  page.cdp.listeners.push(evilStart);
  try {
    await page.click('#google-sign-in');
    await page.waitFor(`document.querySelector('#auth-note')`, 'hostile authorize_url shows error');
    check(
      await page.eval(`location.pathname === '/me' && document.querySelector('#auth-note').textContent.trim() === ${JSON.stringify(COPY.unavailable)}`),
      '#1244 AC-02 hostile authorize_url is rejected client-side',
    );
  } finally {
    page.cdp.listeners = page.cdp.listeners.filter((fn) => fn !== evilStart);
    await page.send('Fetch.disable').catch(() => {});
  }

  // --- AC-02: new Gmail user -> needs_principal (empty pen name, no stepper) -> next ---
  await clearCookies(page);
  await page.goto(`${args.base}/me?next=%2Fdesk%3Ftab%3Ddrafts`);
  await page.waitFor(`${HYDRATED} && document.querySelector('#google-sign-in')`, 'guest /me with next');
  const gmailAttempt = await startGoogleAndCapture(page, check, 'new-gmail');
  // The navigation above was stopped, as a person can do: the page stays, so must the button.
  await page.waitFor(`${q('#google-sign-in')}?.dataset.state === 'enabled'`, 'Google button works again after a stopped navigation', 12000);
  check(
    gmailAttempt.method === 'S256' && gmailAttempt.scope === 'openid email' &&
      gmailAttempt.state && gmailAttempt.nonce && gmailAttempt.code_challenge &&
      gmailAttempt.redirect_uri === 'https://vink.example/api/v1/auth/google/callback',
    '#1244 AC-02 PKCE S256, state, nonce, minimal scope and Product callback',
  );
  const gmailCode = await approve(issuer, gmailAttempt, 'sub-web-gmail-new', {
    email: 'moi.web@gmail.com',
    email_verified: true,
    name: 'Tên Google Không Được Điền',
  });
  await comeBack(page, args.base, gmailAttempt, gmailCode);
  await page.waitFor(`${HYDRATED} && ${STANDING} === 'needs_principal' && document.querySelector('#pen-name-form')`, 'needs_principal after gmail callback');
  check(
    await page.eval(`document.querySelector('#pen-name').value === '' && !document.querySelector('.vk-auth-stepper')`),
    '#1244 AC-02 new Google user reaches pen name screen with empty input and no stepper',
  );
  await fill(page, '#pen-name', 'Người Mới Google');
  await page.click('#pen-name-save');
  await page.waitFor(`location.pathname === '/desk' && location.search === '?tab=drafts'`, 'redirects to safe next after pen name');

  // --- AC-02: returning Google user goes straight to safe next after server read ---
  await clearCookies(page);
  await page.goto(`${args.base}/me?next=%2Fdesk%3Ftab%3Ddrafts`);
  await page.waitFor(`${HYDRATED} && document.querySelector('#google-sign-in')`, 'guest /me returning');
  // A full-page callback sets the cookie outside the current tab's auth dispatch.
  const peer = await openPage();
  await peer.goto(`${args.base}/me`);
  await peer.waitFor(`${HYDRATED} && ${STANDING} === 'anonymous' && ${q('#google-sign-in')}`, 'guest in another tab');
  await page.send('Page.bringToFront');
  const returnAttempt = await startGoogleAndCapture(page, check, 'returning-gmail');
  const returnCode = await approve(issuer, returnAttempt, 'sub-web-gmail-new', {
    email: 'moi.web@gmail.com',
    email_verified: true,
  });
  await comeBack(page, args.base, returnAttempt, returnCode);
  await page.waitFor(`location.pathname === '/desk' && location.search === '?tab=drafts'`, 'returning Google user lands on safe next');

  await peer.waitFor(`${STANDING} === 'active'`, 'background tab follows Google sign-in');
  check(await peer.eval("!document.querySelector('#google-sign-in')"),
    '#1244 AC-03 Google callback refreshes the background tab without focusing it');
  const { targetInfo } = await peer.send('Target.getTargetInfo');
  await page.cdp.send('Target.closeTarget', { targetId: targetInfo.targetId });
  await page.eval('history.back()');
  await page.waitFor(`location.pathname === '/me' && ${STANDING} === 'active' && !location.search.includes('google')`, 'Back stays on the confirmed account');

  await page.send('Page.navigate', { url: `${args.base}/me?google=ok&next=%252Fdesk` });
  await page.waitFor(`${HYDRATED} && ${STANDING} === 'active' && location.search === '?next=%252Fdesk'`,
    'an active visit strips the callback hint');
  check(await page.eval("location.pathname === '/me' && !document.querySelector('#google-sign-in')"),
    '#1244 AC-02 a double-encoded next cannot redirect an active session');

  // --- AC-03: third-party mailbox (google_sign_up) and existing email (google_link) identical ---
  await clearCookies(page);
  await page.goto(`${args.base}/me`);
  await page.waitFor(`${HYDRATED} && document.querySelector('#google-sign-in')`, 'third-party sign-up start');
  const signUpAttempt = await startGoogleAndCapture(page, check, 'google-sign-up');
  const signUpCode = await approve(issuer, signUpAttempt, 'sub-web-third-party', {
    email: 'khach.moi@example.test',
    email_verified: true,
  });
  await comeBack(page, args.base, signUpAttempt, signUpCode);
  await page.waitFor(`${HYDRATED} && document.querySelector('#google-confirm')`, 'confirm screen for sign-up');
  const signUpView = await verifyConfirmSurface(page, check, 'google_sign_up');
  // This attempt is cancelled below; its code must not be mistaken for the next one.
  const sent = await mailedCode(outbox, 'khach.moi@example.test', seenMail);
  const wrong = sent === '000000' ? '111111' : '000000';
  await page.waitFor("document.activeElement?.id === 'google-confirm-code'", 'focus after Google callback');

  // Edit the digits while the server's refusal is in flight. A 422 belongs to the submitted value.
  const delayed = await holdAnswer(page, 'POST', '/api/v1/auth/google/link/complete');
  await fill(page, '#google-confirm-code', wrong);
  await page.key('Enter');
  check(await delayed.held() === 422, '#1244 AC-03 real OTP refusal held before delivery');
  await fill(page, '#google-confirm-code', '123');
  await delayed.finish(false, true);
  await page.waitFor(`${q('#google-confirm-submit')}?.dataset.state === 'enabled'`, 'verification lane released');
  check(await page.eval(`${q('#google-confirm-code')}.value === '123' &&
    document.activeElement === ${q('#google-confirm-code')} &&
    ${q('#google-confirm-form [role="alert"]')}?.innerText.includes('Bạn đã sửa thông tin') &&
    !document.body.innerText.includes(${JSON.stringify(COPY.wrongCode)})`),
    '#1244 AC-03 a late refusal keeps the edit and reports only the previous attempt');

  // Wrong OTP keeps 6 digits and focuses input.
  await fill(page, '#google-confirm-code', wrong);
  await page.click('#google-confirm-submit');
  await page.waitFor(`document.body.innerText.includes(${JSON.stringify(COPY.wrongCode)})`, 'wrong OTP copy');
  check(
    await page.eval(`document.querySelector('#google-confirm-code').value.length === 6 && document.activeElement?.id === 'google-confirm-code'`),
    '#1244 AC-03 wrong OTP keeps 6 digits and focuses input',
  );

  // Cancel failure (fault injection 503) keeps #google-confirm mounted.
  await page.send('Fetch.enable', {
    patterns: [{ urlPattern: '*/api/v1/auth/google', requestStage: 'Request' }],
  });
  const failCancel = async (event) => {
    if (event.sessionId !== page.sessionId || event.method !== 'Fetch.requestPaused') return;
    if (event.params.request.method === 'DELETE') {
      await page.send('Fetch.fulfillRequest', {
        requestId: event.params.requestId,
        responseCode: 503,
        responseHeaders: [{ name: 'content-type', value: 'application/json' }],
        body: Buffer.from(JSON.stringify({ error: { code: 'dependency_unavailable', message: 'down' } })).toString('base64'),
      }).catch(() => {});
      return;
    }
    await page.send('Fetch.continueRequest', { requestId: event.params.requestId }).catch(() => {});
  };
  page.cdp.listeners.push(failCancel);
  try {
    await page.click('#google-confirm-other');
    await page.waitFor(`document.querySelector('#google-cancel-error')`, 'cancel 503 stays on screen');
    check(await page.eval(`Boolean(document.querySelector('#google-confirm'))`), '#1244 AC-03 failed cancel keeps #google-confirm');
  } finally {
    page.cdp.listeners = page.cdp.listeners.filter((fn) => fn !== failCancel);
    await page.send('Fetch.disable').catch(() => {});
  }

  // Real cancel (204) returns to login and strips ?google=confirm.
  await page.click('#google-confirm-other');
  await page.waitFor(`document.querySelector('#password-login') && !location.search.includes('google=confirm')`, 'cancel 204 returns to login');

  // Another tab's session signal remounts the guest form. The cancelled attempt must stay closed.
  await page.eval(`${q('#password-login')}.dataset.before = 'signal'`);
  await page.eval(TAB_SIGNAL);
  await page.waitFor(`${STANDING} === 'anonymous' && ${q('.vk-auth-entry form')} && !document.querySelector('[data-before=signal]')`, 'guest form remounted by the tab signal');
  check(await page.eval(`Boolean(${q('#password-login')}) && !${q('#google-confirm')}`), '#1244 AC-03 a tab signal never reopens a cancelled Google attempt');

  // The same person tries again and finishes: a new account, no email shown before the code.
  const again = await startGoogleAndCapture(page, check, 'google-sign-up-again');
  await comeBack(page, args.base, again, await approve(issuer, again, 'sub-web-third-party', {
    email: 'khach.moi@example.test', email_verified: true,
  }));
  await page.waitFor(`${HYDRATED} && document.querySelector('#google-confirm')`, 'confirm screen again');
  await page.reload();
  await page.waitFor(`document.querySelector('#google-confirm')`, 'reload keeps the pending code step');
  await fill(page, '#google-confirm-code', await mailedCode(outbox, 'khach.moi@example.test', seenMail));
  await page.click('#google-confirm-submit');
  await page.waitFor(`${STANDING} === 'needs_principal' && document.querySelector('#pen-name')`, 'sign-up reaches the pen name');
  check(await page.eval(`!location.search.includes('google') && ${q('#pen-name')}.value === ''`), '#1244 AC-02 confirmed sign-up asks for a pen name, prefills nothing and drops the hint');
  await fill(page, '#pen-name', 'Khách Mới');
  await page.click('#pen-name-save');
  await page.waitFor(`${STANDING} === 'active'`, 'third-party sign-up is active');
  await page.eval(`fetch('/api/v1/auth/session', { method: 'DELETE' })`);
  await page.eval(TAB_SIGNAL);
  await page.waitFor(`${STANDING} === 'anonymous' && document.querySelector('#password-login')`, 'signed out on the same document');
  check(await page.eval(`!document.querySelector('#google-confirm')`), '#1244 AC-03 signing out never reopens the finished code step');

  // Compare with google_link confirm screen (same email already exists -> moi.web@gmail.com).
  const linkAttempt = await startGoogleAndCapture(page, check, 'google-link');
  const linkCode = await approve(issuer, linkAttempt, 'sub-web-link-other', {
    email: 'moi.web@gmail.com',
    email_verified: true,
  });
  await comeBack(page, args.base, linkAttempt, linkCode);
  await page.waitFor(`${HYDRATED} && document.querySelector('#google-confirm')`, 'confirm screen for link');
  const linkView = await verifyConfirmSurface(page, check, 'google_link');
  check(signUpView.lead === linkView.lead, '#1244 AC-03 sign-up and link confirm screens match identically');

  // The same refusal remains neutral for an already-linked account until the correct code.
  const linkOtp = await mailedCode(outbox, 'moi.web@gmail.com', seenMail);
  await fill(page, '#google-confirm-code', linkOtp === '000000' ? '111111' : '000000');
  await page.click('#google-confirm-submit');
  await page.waitFor(`document.body.innerText.includes(${JSON.stringify(COPY.wrongCode)})`, 'same wrong OTP copy for link');
  await verifyConfirmSurface(page, check, 'google_link refused');
  // Only a correct OTP can reveal that the account is already linked.
  await fill(page, '#google-confirm-code', linkOtp);
  await page.click('#google-confirm-submit');
  await page.waitFor(`document.querySelector('#auth-note')`, 'google_already_linked note');
  check(
    await page.eval(`document.querySelector('#auth-note').textContent.trim() === ${JSON.stringify(COPY.alreadyLinked)}`),
    '#1244 AC-03 state 8 google_already_linked copy',
  );

  // --- AC-03: all callback hint states (including limited with NO invented seconds) ---
  for (const [key, copy, tone] of [
    ['cancelled', COPY.cancelled, 'info'],
    ['closed', COPY.closed, 'info'],
    ['unavailable', COPY.unavailable, 'error'],
    ['unverified', COPY.unverified, 'info'],
    ['limited', COPY.limited, 'info'],
    ['suspended', COPY.suspended, 'error'],
    ['disabled', COPY.disabled, 'error'],
  ]) {
    await checkNoteState(page, check, args.base, key, copy, tone);
  }

  // --- AC-03: 429 with Retry-After on API shows countdown with aria-live="off" ---
  await page.goto(`${args.base}/me`);
  await page.waitFor(`${HYDRATED} && document.querySelector('#google-sign-in')`, '429 Retry-After setup');
  await page.send('Fetch.enable', {
    patterns: [{ urlPattern: '*/api/v1/auth/google/start', requestStage: 'Request' }],
  });
  const limitStart = async (event) => {
    if (event.sessionId !== page.sessionId || event.method !== 'Fetch.requestPaused') return;
    await page.send('Fetch.fulfillRequest', {
      requestId: event.params.requestId,
      responseCode: 429,
      responseHeaders: [
        { name: 'content-type', value: 'application/json' },
        { name: 'retry-after', value: '42' },
      ],
      body: Buffer.from(JSON.stringify({ error: { code: 'rate_limited', message: 'slow' } })).toString('base64'),
    }).catch(() => {});
  };
  page.cdp.listeners.push(limitStart);
  try {
    await page.click('#google-sign-in');
    await page.waitFor(`document.querySelector('#auth-note')`, '429 countdown note');
    const countdown = await page.eval(`(() => {
      const p = document.querySelector('#auth-note p[aria-live="off"]');
      return p ? p.textContent.trim() : null;
    })()`);
    check(
      Boolean(countdown && countdown.includes('giây')),
      `#1244 AC-03 API 429 Retry-After renders countdown with aria-live=off (${countdown})`,
    );
  } finally {
    page.cdp.listeners = page.cdp.listeners.filter((fn) => fn !== limitStart);
    await page.send('Fetch.disable').catch(() => {});
  }

  // --- AC-01: the Reader shares the form but never offers Google, and keeps the typed comment ---
  await page.goto(args.base + READER);
  await page.waitFor(`${HYDRATED} && document.querySelector('#root-composer-send')?.dataset.state === 'enabled'`, 'guest Reader');
  await fill(page, '#root-composer', 'Nhận xét đang soạn dở');
  await page.click('#root-composer-send');
  await page.waitFor(`${q('#reader-auth')}?.open && ${q('#reader-auth #password-login')}`, 'Reader sign-in sheet');
  check(
    await page.eval(`fetch('/api/v1/auth/session', { headers: { accept: 'application/json' } }).then((r) => r.json()).then((s) => s.google_available === true)`) &&
      await page.eval(`!document.querySelector('#google-sign-in, #auth-legal') && Boolean(${q('#reader-auth #use-email-code')}) && ${q('#root-composer')}.value === 'Nhận xét đang soạn dở'`),
    '#1244 AC-01 Reader omits Google while the server offers it, and keeps the comment',
  );

  // --- google_link: a Vink account made by email gains Google and stays the same account ---
  await isolated(page, openPage, async (tab) => {
    await tab.goto(`${args.base}/me`);
    await tab.waitFor(`${HYDRATED} && ${STANDING} === 'anonymous'`, 'email account tab');
    await signIn(tab, { args, seen: seenMail }, 'lien.ket@example.test', { newNativeAccount: true });
    await fill(tab, '#pen-name', 'Đã Có Từ Trước');
    await tab.click('#pen-name-save');
    await tab.waitFor(`${STANDING} === 'active'`, 'email account active');
    const before = (await account(tab)).body.principal_id;
    await clearCookies(tab);
    await tab.goto(`${args.base}/me?next=%2F%3Fmode%3Dfollowing`);
    await tab.waitFor(`${HYDRATED} && document.querySelector('#google-sign-in')`, 'guest again');
    const attempt = await startGoogleAndCapture(tab, check, 'link-existing');
    await comeBack(tab, args.base, attempt, await approve(issuer, attempt, 'sub-web-linked', {
      email: 'lien.ket@example.test', email_verified: true,
    }));
    await tab.waitFor(`${HYDRATED} && document.querySelector('#google-confirm')`, 'link asks for the code');
    await fill(tab, '#google-confirm-code', await mailedCode(outbox, 'lien.ket@example.test', seenMail));
    await tab.click('#google-confirm-submit');
    await tab.waitFor(`location.pathname === '/' && location.search === '?mode=following' &&
      ${q('#explore-mode-following[aria-current="page"]')} && ${q('[data-feed-state="no-follows"]')}`,
      '#1244 Google confirmation returns to the signed-in Following feed automatically');
    const linked = await account(tab);
    check(linked.status === 200 && linked.body.principal_id === before,
      '#1244 AC-02 linking Google opens the same active Vink account on Following');
  });

  // --- #1243 residual: two sign-ins whose Set-Cookie answers reach Chrome in reverse order ---
  await isolated(page, openPage, async (first, context) => {
    await first.goto(`${args.base}/me`);
    await first.waitFor(`${HYDRATED} && document.querySelector('#google-sign-in')`, 'reversed answers: first tab');
    const attempt = await startGoogleAndCapture(first, check, 'reversed-answers');
    await comeBack(first, args.base, attempt, await approve(issuer, attempt, 'sub-web-order', {
      email: 'thu.tu@example.test', email_verified: true,
    }));
    await first.waitFor(`${HYDRATED} && document.querySelector('#google-confirm')`, 'reversed answers: code step');
    await fill(first, '#google-confirm-code', await mailedCode(outbox, 'thu.tu@example.test', seenMail));
    const late = await holdWholeAnswer(first, args.base, 'POST', '/api/v1/auth/google/link/complete');
    await first.eval(`${q('#google-confirm-submit')}.click()`);
    const answer = await late.arrived;
    check(answer.status === 200 && answer.setCookies.some((c) => c.startsWith('__Host-vink_session=')), 'reversed answers: the server finished the first sign-in');

    const second = await openPage(context);
    await second.goto(`${args.base}/me`);
    await second.waitFor(`${HYDRATED} && ${STANDING} === 'anonymous'`, 'reversed answers: second tab');
    await signIn(second, { args, seen: seenMail }, 'lien.ket@example.test');
    await second.waitFor(`${STANDING} === 'active'`, 'reversed answers: second sign-in wins first');

    const sessionName = '__Host-vink_session';
    const winner = (await cookies(second, args.base))[sessionName];
    await late.release();
    // The second login carried the pending Google handle and revoked its issued session.
    // Verify both delivery order and the server's verdict, independently of the two UIs.
    const delivered = (await cookies(second, args.base))[sessionName];
    check(winner && delivered && winner.value !== delivered.value &&
      answer.setCookies.some((c) => c.split(';')[0] === `${sessionName}=${delivered.value}`),
      '#1243 Chrome applied the delayed Google cookie last');
    const serverState = () => second.eval(`fetch('/api/v1/auth/session', { headers: { accept: 'application/json' } })
      .then((r) => r.json()).then((s) => s.state)`);
    check(await serverState() === 'anonymous', '#1243 Identity rejected the replaced Google session');
    for (const [tab, name] of [[first, 'first'], [second, 'second']]) {
      await tab.waitFor(`${STANDING} === 'anonymous' && ${q('#password-login')}`, `reversed answers: ${name} tab returns to login`);
    }
    check((await account(second)).status === 401, '#1243 neither account is accessible via the late cookie');

    // Positive control: re-deliver the second cookie, then replay it after a real logout.
    const restoreWinner = () => second.send('Network.setCookie', {
      name: winner.name, value: winner.value, url: args.base, secure: true, httpOnly: true, sameSite: 'Lax', path: '/',
    });
    await restoreWinner();
    await second.reload();
    await second.waitFor(`${STANDING} === 'active'`, 'the second sign-in is still valid before logout');
    const out = await second.eval(`fetch('/api/v1/auth/session', { method: 'DELETE' }).then((r) => r.status)`);
    await restoreWinner();
    await second.reload();
    await second.waitFor(`${HYDRATED} && ${STANDING} === 'anonymous'`, 'stale cookie after sign-out');
    check(out === 204 && await serverState() === 'anonymous', '#1243 replay after logout never restores the revoked session');
  });
}

/** Runs `body` in its own cookie jar, then returns to the main tab. */
async function isolated(page, openPage, body) {
  const { browserContextId } = await page.cdp.send('Target.createBrowserContext');
  try {
    await body(await openPage(browserContextId), browserContextId);
  } finally {
    await page.cdp.send('Target.disposeBrowserContext', { browserContextId });
    await page.send('Page.bringToFront');
  }
}
