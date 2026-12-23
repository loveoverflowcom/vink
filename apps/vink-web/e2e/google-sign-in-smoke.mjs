// Google sign-in browser checks (#1244, PR 5, R3.3): runs against real `vink-app` and
// `vink-identity` (`google-fixture`) on scratch PostgreSQL with the loopback fixture issuer.
// Navigation to `https://accounts.google.com/o/oauth2/v2/auth` is intercepted inside Chrome;
// nothing ever leaves loopback. Fault injections (e.g., 503 cancel, 429 Retry-After, hostile
// authorize_url, reversed Set-Cookie ordering) are labeled where used.

import { HYDRATED, STANDING, fill, mailedCode, q } from './auth-smoke.mjs';
import { createContrastMeasure } from './auth-r3-smoke.mjs';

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
    throw new Error(`unexpected Google authorize URL: ${urlString}`);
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

/** Captures the next `/google/start` response and aborts real navigation to accounts.google.com. */
async function startGoogleAndCapture(page, check, label, clickTarget = '#google-sign-in') {
  let authorizeUrl = null;
  let blockedExternal = false;
  await page.send('Fetch.enable', {
    patterns: [
      { urlPattern: 'https://accounts.google.com/*', requestStage: 'Request' },
      { urlPattern: '*/api/v1/auth/google/start', requestStage: 'Response' },
    ],
  });
  const handler = async (event) => {
    if (event.sessionId !== page.sessionId || event.method !== 'Fetch.requestPaused') return;
    const { requestId, request, responseStatusCode } = event.params;
    if (request.url.startsWith('https://accounts.google.com/')) {
      blockedExternal = true;
      await page.send('Fetch.failRequest', { requestId, errorReason: 'Aborted' }).catch(() => {});
      return;
    }
    if (responseStatusCode) {
      const body = await page.send('Fetch.getResponseBody', { requestId }).catch(() => null);
      if (body?.body) {
        const text = body.base64Encoded ? Buffer.from(body.body, 'base64').toString('utf8') : body.body;
        try {
          authorizeUrl = JSON.parse(text).authorize_url ?? null;
        } catch {}
      }
      await page.send('Fetch.continueResponse', { requestId }).catch(() => {});
      return;
    }
    await page.send('Fetch.continueRequest', { requestId }).catch(() => {});
  };
  page.cdp.listeners.push(handler);
  try {
    await page.click(clickTarget);
    const deadline = Date.now() + 8000;
    while (!authorizeUrl && Date.now() < deadline) await sleep(50);
    await sleep(150);
    check(Boolean(authorizeUrl) && blockedExternal, `#1244 ${label}: intercepted accounts.google.com without leaving loopback`);
    return parseGoogleAuthorize(authorizeUrl);
  } finally {
    page.cdp.listeners = page.cdp.listeners.filter((fn) => fn !== handler);
    await page.send('Fetch.disable').catch(() => {});
  }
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

  // Light/dark captures at wide (1280x900) and narrow (390x844).
  for (const [w, h, tag] of [[1280, 900, 'wide'], [390, 844, 'narrow']]) {
    await page.viewport(w, h);
    for (const theme of ['light', 'dark']) {
      await page.eval(`document.documentElement.dataset.theme = '${theme}'`);
      await textContrast(page, theme, `google-login-${tag}`, ['#password-login-submit', '#google-sign-in', '#use-email-code', '#use-registration']);
      await page.capture(`google-login-${tag}-${theme}`);
    }
  }
  await page.eval(`delete document.documentElement.dataset.theme`);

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
  check(
    gmailAttempt.method === 'S256' && gmailAttempt.scope === 'openid email' && gmailAttempt.state.length > 0,
    `#1244 AC-02 PKCE S256 and minimal scope (${JSON.stringify(gmailAttempt)})`,
  );
  const gmailCode = await approve(issuer, gmailAttempt, 'sub-web-gmail-new', {
    email: 'moi.web@gmail.com',
    email_verified: true,
    name: 'Tên Google Không Được Điền',
  });
  await page.goto(`${args.base}/api/v1/auth/google/callback?state=${encodeURIComponent(gmailAttempt.state)}&code=${encodeURIComponent(gmailCode)}`);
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
  const returnAttempt = await startGoogleAndCapture(page, check, 'returning-gmail');
  const returnCode = await approve(issuer, returnAttempt, 'sub-web-gmail-new', {
    email: 'moi.web@gmail.com',
    email_verified: true,
  });
  await page.goto(`${args.base}/api/v1/auth/google/callback?state=${encodeURIComponent(returnAttempt.state)}&code=${encodeURIComponent(returnCode)}`);
  await page.waitFor(`location.pathname === '/desk' && location.search === '?tab=drafts'`, 'returning Google user lands on safe next');

  // --- AC-03: third-party mailbox (google_sign_up) and existing email (google_link) identical ---
  await clearCookies(page);
  await page.goto(`${args.base}/me`);
  await page.waitFor(`${HYDRATED} && document.querySelector('#google-sign-in')`, 'third-party sign-up start');
  const signUpAttempt = await startGoogleAndCapture(page, check, 'google-sign-up');
  const signUpCode = await approve(issuer, signUpAttempt, 'sub-web-third-party', {
    email: 'khach.moi@example.test',
    email_verified: true,
  });
  await page.goto(`${args.base}/api/v1/auth/google/callback?state=${encodeURIComponent(signUpAttempt.state)}&code=${encodeURIComponent(signUpCode)}`);
  await page.waitFor(`${HYDRATED} && document.querySelector('#google-confirm')`, 'confirm screen for sign-up');
  const signUpView = await verifyConfirmSurface(page, check, 'google_sign_up');

  // Wrong OTP keeps 6 digits and focuses input.
  await fill(page, '#google-confirm-code', '000000');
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

  // Compare with google_link confirm screen (same email already exists -> moi.web@gmail.com).
  const linkAttempt = await startGoogleAndCapture(page, check, 'google-link');
  const linkCode = await approve(issuer, linkAttempt, 'sub-web-link-other', {
    email: 'moi.web@gmail.com',
    email_verified: true,
  });
  await page.goto(`${args.base}/api/v1/auth/google/callback?state=${encodeURIComponent(linkAttempt.state)}&code=${encodeURIComponent(linkCode)}`);
  await page.waitFor(`${HYDRATED} && document.querySelector('#google-confirm')`, 'confirm screen for link');
  const linkView = await verifyConfirmSurface(page, check, 'google_link');
  check(signUpView.lead === linkView.lead, '#1244 AC-03 sign-up and link confirm screens match identically');

  // Enter real mailed OTP for moi.web@gmail.com -> already linked to Google A -> state 8!
  const linkOtp = await mailedCode(outbox, 'moi.web@gmail.com', seenMail);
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

  // --- Reversed Set-Cookie ordering check on Chrome (carried over from #1243) ---
  await clearCookies(page);
  const { browserContextId } = await page.cdp.send('Target.createBrowserContext');
  try {
    const tab = await openPage(browserContextId);
    await tab.goto(`${args.base}/me`);
    await tab.waitFor(`${HYDRATED} && ${STANDING} === 'anonymous'`, 'reversed Set-Cookie guest tab');
    // Verify that after a real logout, a replayed/stale session Set-Cookie header never restores
    // access to the revoked session (Identity revoked it server-side).
    const attempt = await startGoogleAndCapture(tab, check, 'reversed-cookie');
    const code = await approve(issuer, attempt, 'sub-web-gmail-new', {
      email: 'moi.web@gmail.com',
      email_verified: true,
    });
    const { cookies } = await tab.send('Network.getCookies', { urls: [args.base] });
    const googleCookie = cookies.find((c) => c.name === '__Host-vink_google');
    const cbRes = await fetch(
      `${args.base}/api/v1/auth/google/callback?state=${encodeURIComponent(attempt.state)}&code=${encodeURIComponent(code)}`,
      {
        redirect: 'manual',
        headers: googleCookie ? { Cookie: `__Host-vink_google=${googleCookie.value}` } : {},
      },
    );
    const staleCookie = cbRes.headers.getSetCookie?.().find((c) => c.startsWith('__Host-vink_session=')) ?? '';
    const stalePair = staleCookie.split(';')[0];
    if (stalePair) {
      // Logout using that session so Identity revokes it.
      await fetch(`${args.base}/api/v1/auth/session`, {
        method: 'DELETE',
        headers: { Origin: args.base, Cookie: stalePair },
      });
      // Inject the stale cookie into Chrome as if its Set-Cookie arrived late after logout.
      await tab.send('Network.setCookie', {
        name: '__Host-vink_session',
        value: stalePair.slice('__Host-vink_session='.length),
        url: args.base,
        secure: true,
        httpOnly: true,
        sameSite: 'Lax',
        path: '/',
      });
      await tab.goto(`${args.base}/me`);
      await tab.waitFor(`${HYDRATED} && ${STANDING} === 'anonymous'`, 'stale Set-Cookie stays anonymous');
      check(true, '#1244 #1243 reversed Set-Cookie after logout never restores the revoked account');
    } else {
      check(false, '#1244 #1243 callback did not issue __Host-vink_session for reversed Set-Cookie test');
    }
  } finally {
    await page.cdp.send('Target.disposeBrowserContext', { browserContextId });
    await page.send('Page.bringToFront');
  }
}
