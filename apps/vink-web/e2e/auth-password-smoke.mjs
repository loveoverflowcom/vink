import { composingLanguage, guestLanguage, legacyLanguage, memberLanguage, pinGuestLanguage, retainedLanguage } from './reading-language-smoke.mjs';
import { appearanceRows, appearanceValue, chooseAppearance } from './appearance-menu.mjs';
import { openSettings } from './auth-smoke.mjs';
// AUTH-PASSWORD-WEB-01: real Chrome, App, native Identity, separate scratch PostgreSQL.
// The mail carrier is a local outbox. Faults delay/drop a real response or inject a refusal.
// The equal-expiry fixture covers form state only. Don't log bodies, credentials or cookies.

import { holdEditorDebounce } from './editor-autosave.mjs';
import { chooseAudience, saveDraft, sendToReview } from './editor-panel.mjs';
import { checkAuthR31, checkModeSwitches, createContrastMeasure, snapshotAuthAction, checkAuthPending } from './auth-r3-smoke.mjs';
import { accountDeletionFixtureSql, authorFixtureSql, standaloneFixtureSql } from './author-fixtures.mjs';
import { randomUUID } from 'node:crypto';
import { guestWriting, writingReady, writingBack, writingSession, writingTab, writingFactor } from './sketch-writing.mjs';
import { wakeDesk } from './desk-lifecycle.mjs';
import { followingFeed } from './following-feed-smoke.mjs';
import { authorFollows, checkPrivateRelationship } from './author-follow-smoke.mjs';
import { authorHandles } from './author-handle-smoke.mjs';
import { authorProfiles } from './author-profile-smoke.mjs';
import { avatarPicker } from './avatar-picker-smoke.mjs';
import { EDITOR_READY, HYDRATED, STANDING, account, autofillEmail, checkEmailSignInIme, checkRetiredSettings, cookies, fabricate, fill, mailedCode, openAccount, q, registrationChallenge, registrationProof, signIn, signOut } from './auth-smoke.mjs';
import { deskGuest } from './desk-empty-smoke.mjs';
import { requestBody } from './protobuf-request.mjs';
import { captureRequest, holdAnswer } from './auth-browser-network.mjs';
import { APPEARANCE_SETTLED } from './visual-evidence.mjs';
import { nativeAuthorMetrics } from './work-view-author.mjs';
import { standaloneWorkViewCheck } from './work-views-smoke.mjs';
import { readerSave } from './saved-works-smoke.mjs';
import { taxonomyRequestLedger } from './discovery-taxonomy-ledger.mjs';
import { splitJourney } from './web-split-performance.mjs';
import { canonicalUrlRedirectsAndNav } from './canonical-urls-smoke.mjs';

const API = '/api/v1/auth/password';
const LOGIN_URL = '/api/v1/auth/login';
const PANEL = '#account-session';
const LOGIN = '#password-login';
const REGISTER_VERIFY = '#registration-verify';
const REGISTER = '#password-register';
const sessionCookie = '__Host-vink_session';
const regSessionCookie = '__Host-vink_reg_session';
const SECRET_A = '  Mùa hạ bên hiên 𐐷  ';
// Nine code points after NFKC despite combining marks. The astral letter adds exactly one.
const SHORT_PASSWORD = 'Hạ ven hồ'.normalize('NFD');
const SECRET_B = SHORT_PASSWORD + '𐐷';
const DRAFT_TEXT = 'Dòng đầu có dấu: ỹ ỷ ữ ợ Đ đ.\n\nDòng sau để đọc lại.';
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const contains = (text) => `${q(PANEL)}?.innerText.includes(${JSON.stringify(text)})`;
const bodyText = (draft) => draft.document.source;
const notificationTab = '#bottom-navigation [data-destination=notifications]';
const openInbox = 'location.pathname === "/notifications"';
const guestTabs = `[...document.querySelectorAll('#bottom-navigation a')].map(a => a.getAttribute('href')).join('|') === '/|/sketches|/desk|/me'`;

const read = (page, path) => page.eval(`fetch(${JSON.stringify(path)}).then(async r => ({
  status: r.status, cache: r.headers.get('cache-control'), data: r.ok ? await r.json() : null
}))`);

// Send only a real current or earlier scope from this scratch browser session.
async function notificationGateway(page, validScope, earlierScope = null) {
  return page.eval(`(async () => {
    const count = scope => fetch('/api/v1/me/notifications/count', {
      headers: { 'x-vink-notification-scope': scope }, cache: 'no-store',
    }).then(response => ({ status: response.status, noStore: response.headers.get('cache-control') === 'no-store' }));
    return { current: await count(${JSON.stringify(validScope)}),
      earlier: ${earlierScope !== null} ? await count(${JSON.stringify(earlierScope)}) : null };
  })()`);
}

async function registrationPassword(page, password) {
  await page.waitFor(q(REGISTER + '-password'), 'registration password field');
  await fill(page, REGISTER + '-password', password);
}

async function loginCredentials(page, identifier, password) {
  // Signing out in Settings reports `anonymous` there first. The form mounts after the return to /me.
  await page.waitFor(q(LOGIN + '-email'), 'login email field');
  await fill(page, LOGIN + '-email', identifier);
  await fill(page, LOGIN + '-password', password);
}

async function checkOtpUnderline(page, check, selector) {
  check(await page.eval(`(() => {
    const input = ${q(selector)};
    const field = input.closest('[data-otp]');
    const lines = [...(field?.querySelectorAll('.vk-ui-otp__indicators[aria-hidden="true"] > span') ?? [])];
    return field?.querySelectorAll('input').length === 1 && input.inputMode === 'numeric'
      && input.autocomplete === 'one-time-code' && lines.length === 6 && lines.every((line, i) => {
        const style = getComputedStyle(line);
        const box = line.getBoundingClientRect();
        return box.width > 0 && (!i || box.left > lines[i - 1].getBoundingClientRect().right)
          && style.borderTopWidth === '0px' && style.borderInlineStartWidth === '0px'
          && style.borderBottomWidth === (document.activeElement === input ? '2px' : '1px');
      });
  })()`), selector + ' keeps one native OTP input and six separate underlines');
}

// Exercise a missing compositionend on pointer submit, then a real delayed refusal.
// Keep all comparisons in the page. Never print a field value or the response body.
async function checkSubmitFeedback(page, check, form, field, path, status, value) {
  const posts = captureRequest(page, 'POST', path);
  const input = q(field);
  await page.eval(`(() => {
    const el = ${input};
    el.focus();
    el.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true }));
    el.dispatchEvent(new InputEvent('input', { bubbles: true, isComposing: true }));
    el.dispatchEvent(new Event('input', { bubbles: true }));
  })()`);
  await page.click(form + '-submit');
  await page.waitFor(`${contains('Bộ gõ chưa xác nhận')} && ${input}.getAttribute('aria-invalid') === 'true' &&
    document.activeElement === ${input}`, form + ' explains the interrupted composition at the field');
  check(posts.count() === 0 && await page.eval(`${input}.value === ${JSON.stringify(value)}`),
    form + ' blocked submit preserves input and sends no POST');
  if (form === LOGIN) {
    // The missing end event never arrives. Resume with a committed native edit.
    await fill(page, field, value);
  } else {
    await page.eval(`${input}.dispatchEvent(new CompositionEvent('compositionend', { bubbles: true }))`);
  }
  await page.waitFor(`!${contains('Bộ gõ chưa xác nhận')}`, form + ' committed edit clears the hint');
  check(posts.count() === 0, form + ' commit does not replay submit');
  const late = await holdAnswer(page, 'POST', path);
  await page.click(form + '-submit');
  check(await late.held() === status, form + ' held the real HTTP ' + status);
  await page.eval(`${input}.focus()`);
  await page.lineEnd();
  await page.key('Backspace');
  await page.send('Input.insertText', { text: value.slice(-1) });
  await late.finish(false, true);
  await page.waitFor(`${q(form + ' [role=alert]')}?.innerText.includes('Bạn đã sửa thông tin')`,
    form + ' late refusal explains that the input was edited');
  check(posts.count() === 1 && await page.eval(`${input}.value === ${JSON.stringify(value)} &&
    document.activeElement === ${input} && !${q(form + ' [aria-invalid=true]')} &&
    !${contains('Mã chưa đúng')} && !${contains('Email hoặc mật khẩu không đúng')}`),
    form + ' keeps the retyped value without stale errors, focus change or replay');
  posts.close();
  // This is the first real POST in each bucket. Isolate its single hit in the
  // disposable App database so the five existing registration attempts still fit.
  const bucket = form === REGISTER_VERIFY
    ? 'password.register.verify'
    : form === REGISTER
      ? 'password.register'
      : 'password.login';
  const hit = authorFixtureSql(`DELETE FROM auth_rate_limits WHERE bucket = '${bucket}' AND hits = 1 RETURNING hits`);
  check(hit === '1', form + ' App counted exactly one submit in the fresh scratch bucket');
}

async function setPenName(page, penName, { returnToDesk = false } = {}) {
  await page.waitFor(`${STANDING} === 'needs_principal' && ${q('#pen-name')}`, 'pen name');
  await fill(page, '#pen-name', penName);
  await page.click('#pen-name-save');
  if (returnToDesk) {
    await page.waitFor(`location.pathname === '/desk' && ${q('#create-draft')}`, 'active session returns to Bàn viết');
  } else {
    await page.waitFor(`${STANDING} === 'active'`, 'active session on Tôi');
  }
  return (await account(page)).body;
}

async function createDraft(page, title) {
  if (await page.eval("location.pathname !== '/desk'")) {
    await page.click('#navigation-primary a[href="/desk"]');
  }
  await page.waitFor(`location.pathname === '/desk' && ${q('#create-draft')}`, 'own writing desk');
  await page.click('#create-draft');
  await page.waitFor(`location.pathname.startsWith('/desk/') && ${EDITOR_READY}`, 'new draft');
  await page.typeInBody('# '+title+'\n\n'+DRAFT_TEXT);
  await saveDraft(page);
  await page.waitStatus('saved');
  const id = await page.eval("location.pathname.split('/').pop()");
  await page.reload();
  await page.waitFor(`${EDITOR_READY}`, 'saved title after reload');
  if (await page.body() !== '# '+title+'\n\n'+DRAFT_TEXT) throw new Error('saved draft body changed on reload');
  return id;
}

async function expiredDesk(page, {base, check, openPage}) {
  const cookie = (await cookies(page, base))[sessionCookie];
  const { browserContextId } = await page.cdp.send('Target.createBrowserContext');
  try {
    const desk = await openPage(browserContextId);
    await desk.send('Network.setCookie', {name:cookie.name, value:cookie.value, url:base,
      path:'/', secure:true, httpOnly:true, sameSite:cookie.sameSite});
    await openAccount(desk, base, 'active');
    await openSettings(desk);
    await chooseAppearance(desk, 'theme', 'dark');
    await desk.waitFor("document.documentElement.dataset.theme === 'dark'", 'active Desk fixture saves a member theme');
    const reads = captureRequest(desk, 'GET', '/api/v1/author/works');
    // VDR-DESK-TABS@r1: a never-public draft lists under “Bản nháp”.
    await desk.goto(base+'/desk?tab=drafts');
    await desk.waitFor(q('[data-testid=draft-row]'), '#308 active scope loads its own draft');
    await desk.waitFor("document.documentElement.dataset.theme === 'dark'", 'the scoped member theme reaches Desk');
    check(reads.count()===1, '#308 active scope starts exactly one initial read');
    const late = await holdAnswer(desk, 'GET', '/api/v1/author/works');
    await desk.send('Network.deleteCookies', {name:sessionCookie, url:base});
    await wakeDesk(desk);
    check(await late.held()===401, '#308 holding the real 401 from a private refresh after session loss');
    await late.finish();
    await desk.waitFor(q('#desk-sign-in'), '#308 late 401 reconciles through the session owner');
    await expectDefaultAppearance(desk, check, 'private 401 after the browser loses its session cookie');
    check(reads.count()===2 && await desk.eval("!document.querySelector('#draft-search, #retry-drafts, [data-testid=draft-row]')"),
      '#308 previous rows and controls are gone with no further list read');
    reads.close();
    await setSession(desk, cookie, base);
    await writingTab(desk, base, check, sessionCookie);
  } finally {
    await page.cdp.send('Target.disposeBrowserContext', {browserContextId});
  }
}

const announce = (target) => target.eval(`(() => {
  const channel = new BroadcastChannel('vink-session');
  channel.postMessage('changed');
  channel.close();
})()`);
const setSession = (target, cookie, base) => target.send('Network.setCookie', {name: cookie.name, value: cookie.value,
  url: base, path: '/', secure: true, httpOnly: true, sameSite: cookie.sameSite});

// #492: Bàn viết asks the session once (the answer carries the account), then lists. A session
// that changes mid-way, a suspended principal and a second tab never show another account's works.
async function deskSessionChain(page, { base, check, openPage, other, titleA, titleB, principalB }) {
  console.log('Auth password: Bàn viết session → list chain, mid-way change, suspension, two tabs (#492):');
  const rows = (title) => `[...document.querySelectorAll('[data-testid=draft-row]')].some(row =>
    row.textContent.includes(${JSON.stringify(title)}))`;
  const only = (shown, hidden) => `${rows(shown)} && !${rows(hidden)}`;
  await page.goto(base + '/desk?tab=drafts');
  await page.waitFor(rows(titleA), 'A’s own list after a document load');
  const chain = await page.eval(`performance.getEntriesByType('resource')
    .map(r => ({path: new URL(r.name).pathname, start: r.startTime, end: r.responseEnd}))
    .filter(r => r.path.startsWith('/api/v1/auth/session') || r.path === '/api/v1/author/works')`);
  const of = (path) => chain.filter(r => r.path === path);
  const [session] = of('/api/v1/auth/session');
  const [works] = of('/api/v1/author/works');
  check(of('/api/v1/auth/session').length === 1 && of('/api/v1/auth/session/account').length === 0 &&
    of('/api/v1/author/works').length === 1 && works.start >= session.end,
    '#492 one session read carries the account; the list starts only after it answered');

  const aCookie = (await cookies(page, base))[sessionCookie];
  const bCookie = (await cookies(other, base))[sessionCookie];
  const tab = await openPage();
  try {
    await tab.goto(base + '/desk?tab=drafts');
    await tab.waitFor(rows(titleA), 'same-profile second tab lists A’s works');
    const late = await holdAnswer(tab, 'GET', '/api/v1/auth/session');
    await tab.eval("window.dispatchEvent(new Event('focus'))");
    check(await late.held() === 200, '#492 the second tab holds a real Active answer for A');
    await setSession(page, bCookie, base);
    await announce(page);
    await tab.waitFor(only(titleB, titleA), '#492 the second tab lists B’s works after the change signal');
    await page.waitFor(only(titleB, titleA), '#492 the first tab lists B’s works after the change signal');
    await late.finish(false, true);
    await tab.eval('new Promise(resolve => setTimeout(resolve, 300))');
    check(await tab.eval(only(titleB, titleA)), '#492 A’s answer delivered after the change never brings A’s works back');

    authorFixtureSql(`INSERT INTO principal_suspensions (id, principal_id, reason)
      VALUES ('${randomUUID()}', '${principalB}', 'Kiểm thử #492')`);
    const reads = captureRequest(tab, 'GET', '/api/v1/author/works');
    await tab.eval("window.dispatchEvent(new Event('focus'))");
    await tab.waitFor("document.querySelector('.vk-desk-access h2')?.textContent === 'Tài khoản đang bị tạm khóa'",
      '#492 a suspension found by the session read closes the Desk');
    check(reads.count() === 0 && await tab.eval(`!${rows(titleB)} && !document.querySelector('#draft-search, #create-draft')`),
      '#492 the suspended principal keeps no rows or private controls and starts no list read');
    reads.close();
    authorFixtureSql(`UPDATE principal_suspensions SET lifted_at = now()
      WHERE principal_id = '${principalB}' AND lifted_at IS NULL`);
  } finally {
    await tab.send('Page.close').catch(() => {});
  }
  await setSession(page, aCookie, base);
  await announce(page);
  await page.waitFor(only(titleA, titleB), '#492 A returns to the shared browser with only A’s works');
}

async function checkKeyboardPath(page, check, stops, scene) {
  await page.eval(`document.getElementById(${JSON.stringify(stops[0])}).focus()`);
  const seen = [];
  for (let i = 0; i < stops.length + 4; i++) {
    const id = await page.eval('document.activeElement?.id');
    if (stops.includes(id)) seen.push(id);
    if (id === stops.at(-1)) break;
    await page.key('Tab');
  }
  check(JSON.stringify(seen) === JSON.stringify(stops), `AC-08 ${scene} keyboard order (${seen.join(', ')})`);
  await page.eval('document.activeElement?.blur(); scrollTo({top:0,behavior:"instant"})');
}

async function matrix(page, scenario, anchor, check) {
  const path = JSON.stringify(anchor);
  const authMode = ['login', 'registration', 'registration-verify', 'registration-complete', 'email'].includes(scenario);
  const actions = ({
    login: ['#password-login-submit', '#use-email-code', '#use-registration'],
    registration: ['#registration-send', '#use-password'],
    'registration-verify': ['#registration-back', '#registration-resend', '#registration-verify-submit', '#use-password'],
    'registration-complete': ['#registration-back', '#password-register-submit', '#use-password'],
    email: ['#sign-in-send', '#use-password'],
    'pen-name': ['#pen-name-save'],
    closed: [],
  })[scenario];
  const guest = actions !== undefined;
  const boundary = scenario === 'closed' ? 'App (sign-in disabled) + scratch PostgreSQL' :
    'native Identity + App + scratch PostgreSQL';
  const widths = guest ? [320, 390, 834, 1280, 1440] : [320, 390, 1280];
  for (const width of widths) for (const theme of ['light', 'dark']) for (const scale of authMode ? [100, 125, 200] : [100, 200]) {
    await page.viewport(width, width === 834 ? 600 : width === 390 && scenario === 'registration-complete' ? 844 : 900);
    await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: theme }] });
    await page.eval("document.documentElement.style.fontSize = ''");
    if (guest) await expectDefaultAppearance(page, check, scenario);
    await page.waitFor(APPEARANCE_SETTLED, 'Auth appearance colours settle');
    const endTarget = actions?.at(-1) ?? anchor;
    const measured = await page.eval(`(async () => {
      if (${scale} === 125) document.documentElement.dataset.text = '125';
      if (${scale} === 200) document.documentElement.style.fontSize = '200%';
      const panel = ${q(PANEL)}, section = document.querySelector(${path});
      if (${guest}) scrollTo({top: 0, behavior: 'instant'});
      else section.scrollIntoView({block: 'start', behavior: 'instant'});
      await document.fonts.ready;
      await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
      const rect = section.getBoundingClientRect();
      const clipped = [...panel.querySelectorAll('input,button,.vk-ui-field__help,.vk-ui-field__error,[role=alert]')]
        .filter(el => !el.classList.contains('vk-ui-visually-hidden'))
        .some(el => {
          // OtpField reserves a clipped trailing advance for the native caret.
          const r = (el.closest('[data-otp] .vk-ui-field__control') ?? el).getBoundingClientRect();
          return r.width > 1 && (r.left < -1 || r.right > document.documentElement.clientWidth + 1 ||
            el.scrollWidth > el.clientWidth + 1 && el.tagName !== 'INPUT');
        });
      const font = [...document.fonts].some(f => f.family.includes('Be Vietnam Pro') && f.status === 'loaded');
      const compare = (${createContrastMeasure})();
      const contrast = el => {
        for (let p = el; p; p = p.parentElement) {
          const fill = getComputedStyle(p).backgroundColor;
          if (fill !== 'rgba(0, 0, 0, 0)' && fill !== 'transparent') {
            return compare(getComputedStyle(el).color, fill);
          }
        }
        return null;
      };
      const contrasts = [...section.querySelectorAll('label,.vk-account-error,.vk-ui-field__help,.vk-ui-field__error')]
        .filter(el => !el.classList.contains('vk-ui-visually-hidden')).map(contrast).filter(r => r !== null);
      const entry = document.querySelector('.vk-auth-entry');
      const logo = entry?.querySelector('.vk-brand__lockup');
      const logoAsset = logo ? getComputedStyle(logo).backgroundImage : '';
      const target = document.querySelector('${endTarget}');
      const bottomNav = document.querySelector('#bottom-navigation');
      const barTop = bottomNav?.getClientRects().length ? bottomNav.getBoundingClientRect().top : innerHeight;
      const fields = [...section.querySelectorAll('input:not([type=hidden]):not(.vk-ui-visually-hidden)')].map(el => el.getBoundingClientRect());
      const singleColumn = fields.every((r, i) => i === 0 ||
        Math.abs(r.left - fields[0].left) <= 1 && r.top >= fields[i-1].bottom);
      const ordered = ${JSON.stringify(actions ?? [])}.map(sel => document.querySelector(sel)?.getBoundingClientRect())
        .every((r, i, rects) => r && r.width > 0 && r.height > 0 && (!i || r.top >= rects[i-1].bottom - 1));
      return { logoAsset, logoVisible: Boolean(logo?.checkVisibility()), singleColumn, ordered,
        minContrast: contrasts.length ? Math.min(...contrasts) : null, ok: !!rect.width && !clipped && document.documentElement.scrollWidth <= innerWidth + 1 && font,
        width: rect.width, left: rect.left, font, device: devicePixelRatio,
        rootSize: getComputedStyle(document.documentElement).fontSize,
        focus: document.activeElement?.id,
        partial: (target?.getBoundingClientRect().bottom ?? rect.bottom) > barTop };
    })()`);
    check(measured.ok, `${scenario} at ${width}px / ${theme} / text ${scale}%: no horizontal clipping, Be Vietnam Pro loaded (${JSON.stringify(measured)})`);
    if (scenario === 'registration-complete' && width === 390 && scale === 100)
      check(!measured.partial, 'registration fits above the bottom bar at 390×844');
    if (measured.minContrast !== null) check(measured.minContrast >= 4.5, `${scenario}: measured label/help/error contrast ≥ 4.5:1`);
    if (guest) check(measured.logoVisible && measured.logoAsset.includes(`/brand/quote-mark-${theme}.svg`) &&
      measured.singleColumn && measured.ordered, `#327 ${scenario} ${width}/${theme}/${scale}: theme asset and one-column reading order`);
    check(measured.rootSize === `${16 * scale / 100}px`, 'Auth uses the expected root text size');
    const actionsR31 = authMode ? await checkAuthR31(page, check, `/toi ${width}/${theme}/${scale}`, scenario) : undefined;
    const textScaleLane = scale === 100 ? 'default-100' : 'dom-override-geometry-only';
    const emailLayout = ['login', 'registration-complete'].includes(scenario);
    if (emailLayout && scale === 200 && width <= 1280) {
      const stops = scenario === 'login'
        ? ['password-login-email', 'password-login-password', 'password-login-password-reveal']
        : ['registration-back', 'password-register-password', 'password-register-password-reveal'];
      stops.push(...actions.map(id => id.slice(1)).filter(id => !stops.includes(id)));
      await checkKeyboardPath(page, check, stops, `${scenario} ${width}/${theme}/${scale}`);
    }
    if ((emailLayout && scale === 200 && width <= 1280) ||
        ((width === 390 || authMode && width === 1440) && scale === 100) || (width === 320 && scale === 200 && theme === 'dark') ||
        (width === 1280 && scale === 100 && theme === 'light')) {
      await page.capture(`auth-password-${scenario}-${width}-${theme}-${scale}`, {
        boundary,
        requiredTargets: measured.partial ? [] : [anchor],
        scenario, textScale: scale, textScaleLane, font: 'Be Vietnam Pro', ...measured, actionsR31,
      });
      if (measured.partial) {
        await page.eval(`(() => {
          const end = document.querySelector('${endTarget}');
          end.scrollIntoView({block:'center',behavior:'instant'});
        })()`);
        await page.capture(`auth-password-${scenario}-${width}-${theme}-${scale}-end`, {
          boundary, scenario, textScale: scale, textScaleLane, font: 'Be Vietnam Pro',
        });
      }
    }
    if (authMode && scale === 125) await page.eval("delete document.documentElement.dataset.text");
    if (guest && width <= 390 && scale === 200) {
      check(await page.eval(`(() => {
        const nav = document.querySelector('#bottom-navigation'), barTop = nav?.getClientRects().length ? nav.getBoundingClientRect().top : innerHeight;
        const targets = ${JSON.stringify(actions)};
        return targets.every(sel => {
          const action = document.querySelector(sel);
          action.scrollIntoView({block:'center',behavior:'instant'});
          const r = action.getBoundingClientRect();
          return r.top >= 0 && r.bottom <= barTop + 1 &&
            action.contains(document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2));
        });
      })()`), `#576 ${scenario} actions remain reachable above bottom navigation: ${width}/${theme}/${scale}`);
    }
  }
  await page.eval("document.documentElement.style.fontSize = ''");
  await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: 'light' }] });
  await page.viewport(1280);
  await page.eval("scrollTo({top:0,behavior:'instant'})");
}

const MISSING_APPEARANCE = `!${q('#page-appearance, #auth-appearance, a[href="#page-appearance"]')}`;
const ROOT_DEFAULTS = `['theme', 'text', 'rail'].every(name => !document.documentElement.dataset[name])
  && getComputedStyle(document.documentElement).fontSize === '16px'`;
const DARK_LARGE_COMPACT = `document.documentElement.dataset.theme === 'dark' &&
  document.documentElement.dataset.text === '125' && document.documentElement.dataset.rail === 'compact'`;

async function expectDefaultAppearance(page, check, state) {
  await page.waitFor(`${MISSING_APPEARANCE} && ${ROOT_DEFAULTS}`, `${state}: system defaults and no appearance controls`);
  const { nodes } = await page.send('Accessibility.getFullAXTree');
  check(!nodes.some(node => !node.ignored && ['Giao diện', 'Chế độ màu', 'Cỡ chữ', 'Thanh điều hướng'].includes(node.name?.value)),
    `${state}: the accessibility tree has no appearance actions or settings`);
}

async function seedLegacyAppearance(page) {
  await page.eval(`localStorage.setItem('vink.ui.theme', 'dark');
    localStorage.setItem('vink.ui.text', '200'); localStorage.setItem('vink.ui.rail', 'compact')`);
}

async function firstPaintAppearance(page, base, check, mode, standing = 'guest') {
  const response = await fetch(base + '/me', {headers: {accept: 'text/html'}});
  const html = await response.text();
  check(response.ok && !/id="(?:auth-appearance|page-appearance)"|<html[^>]+data-(?:theme|text|rail)=/.test(html),
    `${mode}: initial HTML contains neither appearance controls nor personal root overrides`);

  const errorsBefore = page.errors.length;
  await page.send('Network.setBlockedURLs', { urls: ['*/pkg/vink.js*', '*/pkg/vink_bg.wasm*'] });
  try {
    await page.goto(base + '/me');
    await page.waitFor(`${ROOT_DEFAULTS} && ${MISSING_APPEARANCE} &&
      document.documentElement.dataset.hydrated !== 'true'`, `${mode}: first paint while the app bundle is blocked`);
    for (const theme of ['dark', 'light']) {
      await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: theme }] });
      await page.waitFor(`document.querySelector('#vink-manifest')?.href.endsWith('-${theme}.webmanifest') && ${ROOT_DEFAULTS} &&
        [...document.querySelectorAll('meta[name="theme-color"]')].map(bar => bar.content).join() ===
          Array(2).fill(getComputedStyle(document.documentElement).getPropertyValue('--vk-bg-page').trim()).join()`,
      `${mode}: system ${theme} changes head assets without app hydration`);
    }
    await page.capture(`appearance-${mode}-${standing}-before-session`, { textScale: 100, textScaleLane: 'default-100' });
  } finally {
    await page.send('Network.setBlockedURLs', { urls: [] });
    const blockedImport = `TypeError: Failed to fetch dynamically imported module: ${base}/pkg/vink.js`;
    if (mode === 'ssr') {
      for (const deadline = Date.now() + 5000; page.errors.length === errorsBefore && Date.now() < deadline;) await sleep(50);
    }
    page.errors = [...page.errors.slice(0, errorsBefore), ...page.errors.slice(errorsBefore).filter(error => error !== blockedImport)];
  }
}

export async function closedAccountAppearance(page, { args, check }) {
  await page.goto(args.base + '/me');
  await page.waitFor(`${HYDRATED} && ${q('#sign-in-closed')}`, 'closed sign-in on Tôi');
  check(await page.eval(`!${q('#password-login, #password-register, #sign-in-email, #pen-name-form')} &&
    ${q('#sign-in-closed')}.textContent.includes('Vink chưa mở đăng nhập')`), '#327 closed gate has no Auth form');
  await matrix(page, 'closed', '#sign-in-closed', check);
}

async function nativeAccountZoom(page, openPage, check, member) {
  const settings = await openPage();
  const { targetInfo } = await settings.send('Target.getTargetInfo');
  const defaultZoom = 'new Promise(resolve => chrome.settingsPrivate.getDefaultZoom(resolve))';
  try {
    await settings.send('Page.navigate', {url: 'chrome://settings/appearance'});
    await settings.waitFor("typeof chrome.settingsPrivate?.setDefaultZoom === 'function'", 'Chrome native zoom setting');
    check(await settings.eval(defaultZoom) === 1, 'Chrome starts at native zoom 100%');
    await page.viewport(1440);
    await settings.eval('chrome.settingsPrivate.setDefaultZoom(2)');
    check(await settings.eval(defaultZoom) === 2, 'Chrome native zoom is 200%');
    await page.send('Page.bringToFront');
    const expectedSize = member ? '20px' : '16px';
    await page.waitFor(`innerWidth === 720 && devicePixelRatio === 2 &&
      getComputedStyle(document.documentElement).fontSize === '${expectedSize}'`, 'real zoom halves CSS width and doubles pixel ratio');
    check(await page.eval(`${member ? q('#page-appearance') + " && document.documentElement.dataset.text === '125'" : MISSING_APPEARANCE} &&
      document.documentElement.scrollWidth <= document.documentElement.clientWidth + 1`),
    member ? 'member app text remains 125% at browser zoom 200%' : 'guest email form keeps 100% app text at browser zoom 200%');
  } finally {
    await settings.eval('chrome.settingsPrivate?.setDefaultZoom(1)').catch(() => {});
    await page.cdp.send('Target.closeTarget', {targetId: targetInfo.targetId});
    await page.send('Page.bringToFront');
    await page.viewport(1280);
  }
}

async function authR3Login(page, check, openPage) {
  check(await page.eval(`(() => {
    const entry = document.querySelector('.vk-auth-entry'), form = ${q(LOGIN)};
    return entry?.contains(form) && entry.querySelectorAll('form').length === 1
      && !document.querySelector('#page-account .vk-account-status, #pen-name-form')
      && !form.querySelector('a[href*="quen"], [role=tablist]')
      && document.activeElement !== form.querySelector('input')
      && ${q(LOGIN + '-submit')}.textContent.trim() === 'Đăng nhập'
      && ${q('#use-registration')}.textContent.trim() === 'Tạo tài khoản'
      && ${q('#use-email-code')}.textContent.trim() === 'Dùng mã email';
  })()`), '#559 login renders one R3 form without the guest status card, premature pen-name step, duplicate actions or autofocus');
  await matrix(page, 'login', LOGIN, check);
  await page.eval(`${q(LOGIN + '-email')}.focus()`);
  check(await page.eval(`!${q('#account-management-help')}`), '#848 guest Auth has no account management support row');
  for (const id of [LOGIN + '-password', LOGIN + '-password-reveal', LOGIN + '-submit', '#use-email-code', '#use-registration']) {
    await page.key('Tab');
    check(await page.eval(`document.activeElement === ${q(id)} && document.activeElement.matches(':focus-visible')`), `#327 keyboard order and focus-visible: ${id}`);
  }
  await page.click('#use-email-code');
  await page.waitFor(`document.activeElement?.id === 'sign-in-address'`, 'email mode focuses its input');
  check(await page.eval(`${q('.vk-auth-entry .vk-auth-heading h2')}.textContent.trim() === 'Đăng nhập bằng email'
    && ${q('#sign-in-send')}.textContent.trim() === 'Gửi mã đăng nhập'
    && ${q('#use-password')}.textContent.trim() === 'Dùng mật khẩu'
    && !${q('#sign-in-email > p.vk-muted')}`),
    '#585 email mode identifies the method and each action without a duplicate introduction');
  await matrix(page, 'email', '#sign-in-email', check);
  await nativeAccountZoom(page, openPage, check, false);
  await page.click('#use-password');
  await page.waitFor(q(LOGIN), 'password mode after email');
  const { browserContextId } = await page.cdp.send('Target.createBrowserContext');
  try {
    const direct = await openPage(browserContextId);
    await openAccount(direct, await page.eval('location.origin'), 'anonymous');
    // A fresh CDP target can retain its initial about:blank entry.
    await direct.send('Page.resetNavigationHistory');
    const { entries, currentIndex } = await direct.send('Page.getNavigationHistory');
    check(entries.length === 1 && currentIndex === 0 && new URL(entries[0].url).pathname === '/me',
      '#559 /me is the only entry in the direct-entry fixture');
    await checkModeSwitches(direct, check, '/me from direct entry');
  } finally {
    await page.cdp.send('Target.disposeBrowserContext', { browserContextId });
    await page.send('Page.bringToFront');
  }
}

async function memberAppearance(page, { base, check, openPage, other, registrationEmail, principalA, principalB }) {
  const sessionPath = '/api/v1/auth/session';
  await openAccount(page, base, 'active');
  await openSettings(page);
  await page.waitFor(`${DARK_LARGE_COMPACT} && ${q('#page-appearance')}`, 'member A restores all three choices after reload');

  const outage = await fabricate(page, 'GET', sessionPath, 503, {error: {code: 'dependency_unavailable'}});
  await page.eval("window.dispatchEvent(new Event('focus'))");
  await outage();
  await expectDefaultAppearance(page, check, 'failed read after a confirmed active session');
  check(await page.eval(`${STANDING} === 'active'`), 'a failed read retains the existing account UI state without exposing preferences');
  const recovery = await holdAnswer(page, 'GET', sessionPath);
  await page.eval("window.dispatchEvent(new Event('focus'))");
  check(await recovery.held() === 200, 'real A session read answers during recovery');
  await expectDefaultAppearance(page, check, 'reconfirmation pending');
  await recovery.finish();
  await page.waitFor(DARK_LARGE_COMPACT, 'reconfirmation restores only A’s choices');

  const tab = await openPage();
  const { targetInfo } = await tab.send('Target.getTargetInfo');
  try {
    await openAccount(tab, base, 'active');
    await tab.waitFor(DARK_LARGE_COMPACT, 'same-profile second tab sees A’s choices');
    const old = await holdAnswer(tab, 'GET', sessionPath);
    await tab.eval("window.dispatchEvent(new Event('focus'))");
    check(await old.held() === 200, 'the other tab holds a real session answer for A');
    await signOut(page, base);
    await expectDefaultAppearance(page, check, 'confirmed logout');
    await tab.waitFor(`${STANDING} === 'anonymous'`, 'cross-tab logout accepted');
    await expectDefaultAppearance(tab, check, 'cross-tab logout');
    await old.finish(false, true);
    await expectDefaultAppearance(tab, check, 'old Active answer delivered after logout');

    // Reuse B's real Identity cookie from the isolated test profile. The shared login
    // quota is also exercised by the later password recovery fixture.
    const bSession = (await cookies(other, base))[sessionCookie];
    check(bSession?.httpOnly && bSession.secure, 'B already has a real browser session');
    await page.send('Network.setCookie', {name: bSession.name, value: bSession.value, url: base,
      path: '/', secure: true, httpOnly: true, sameSite: bSession.sameSite});
    const notifyTabs = () => page.eval(`(() => {
      const channel = new BroadcastChannel('vink-session');
      channel.postMessage('changed');
      channel.close();
    })()`);
    await notifyTabs();
    await openSettings(tab);
    await openSettings(page);
    await tab.waitFor(`${q('#page-appearance')} && ${ROOT_DEFAULTS}`, 'cross-tab B receives its defaults');
    await page.waitFor(`${q('#page-appearance')} && ${ROOT_DEFAULTS}`, 'B does not inherit A choices');
    check((await account(page)).body.principal_id === principalB, 'real account B receives defaults while A preferences are saved');
    await chooseAppearance(page, 'theme', 'light');
    await page.waitFor(`document.documentElement.dataset.theme === 'light'`, 'B saves its own theme');
    await chooseAppearance(page, 'theme', 'system');
    await page.send('Network.deleteCookies', {name: sessionCookie, url: base});
    await notifyTabs();
    await page.waitFor(`${STANDING} === 'anonymous'`, 'the shared browser loses B’s cookie');
    await expectDefaultAppearance(page, check, 'B’s session is absent from the shared browser');
    await loginCredentials(page, registrationEmail, SECRET_A);
    await page.click(LOGIN + '-submit');
    await tab.waitFor(DARK_LARGE_COMPACT, 'cross-tab return to A restores A choices');
    await page.waitFor(DARK_LARGE_COMPACT, 'A reloads its choices without B theme');
    check((await account(page)).body.principal_id === principalA, 'real account A restores its theme, text and rail after B');
    await openSettings(page);
    await chooseAppearance(page, 'theme', 'system');
    await chooseAppearance(page, 'text', 100);
    await chooseAppearance(page, 'rail', 'auto');
    await page.waitFor(ROOT_DEFAULTS, 'restore A defaults for the subsequent profile audits');
  } finally {
    await page.cdp.send('Target.closeTarget', { targetId: targetInfo.targetId });
    await page.send('Page.bringToFront');
  }
}

const accountReadSettled = "!!document.querySelector('#profile-privacy-link')";
const PRIVACY_PATH = '/settings/privacy';
const LEGACY_PRIVACY = '/me/edit#quyen-rieng-tu';

function settingsTop(heading, back) {
  return `document.scrollingElement.scrollTop <= 1 &&
    [${q(heading)}, ${q(back)}].every(node => {
      const rect = node?.getBoundingClientRect();
      return rect && rect.top >= 0 && rect.bottom <= innerHeight;
    })`;
}

// Measure DOM frames and network dispositions using only route/control metadata.
async function navigationFrames(page, from, path, heading, ready) {
  await page.eval(`(() => {
    const source = ${q(from)};
    const shell = document.querySelector('#noi-dung');
    source.addEventListener('click', () => {
      const start = performance.now();
      const frames = window.settingsFrames = {
        sourceScroll: Math.round(document.scrollingElement.scrollTop),
        firstFrameMs: null, readyFrameMs: null,
      };
      const observe = () => {
        const elapsed = performance.now() - start;
        if (location.pathname + location.search === ${JSON.stringify(path)} && ${q(heading)}) {
          if (frames.firstFrameMs === null) {
            frames.firstFrameMs = Math.round(elapsed);
            frames.firstScroll = Math.round(document.scrollingElement.scrollTop);
            frames.sameShell = shell === document.querySelector('#noi-dung');
            frames.indicator = !!document.querySelector('.vk-pending-read :is(.vk-ui-arc, .vk-ui-skeleton)');
          }
          if (${q(ready)}) {
            frames.readyFrameMs = Math.round(elapsed);
            return;
          }
        }
        if (elapsed < 5000) requestAnimationFrame(observe);
      };
      requestAnimationFrame(observe);
    }, {once:true});
  })()`);
}

async function privacyNavigation(page, { base, check, mode }) {
  const row = '#profile-privacy-link', heading = '#privacy-heading', back = '#privacy-back';
  const controls = '#profile-following-visibility-self';
  const account = () => page.waitFor(q(row), 'privacy entry belongs to the active account');
  const expectTop = () => page.waitFor(`location.pathname === '${PRIVACY_PATH}' && !location.hash &&
    ${settingsTop(heading, back)} && document.activeElement?.id === 'privacy-heading'`,
    '#858 Privacy commits at the top and focuses its heading');
  const original = await page.eval('({ width: innerWidth, height: innerHeight })');
  await openSettings(page);
  await page.waitFor(accountReadSettled, 'account summary is settled before measuring privacy');
  const profileReads = captureRequest(page, 'GET', '/api/v1/me/profile');
  const handleReads = captureRequest(page, 'GET', '/api/v1/me/handle');
  try {
    await page.viewport(390, 420);
    await navigationFrames(page, row, PRIVACY_PATH, heading, controls);
    await page.eval(`${q(row)}.scrollIntoView({block:'start',behavior:'instant'}); ${q(row)}.focus({preventScroll:true})`);
    await page.key('Enter');
    await expectTop();
    await page.waitFor(`Number.isFinite(window.settingsFrames?.readyFrameMs) && ${q(controls)}`, 'record the ready frame');
    const frames = await page.eval('window.settingsFrames');
    check(frames.sourceScroll > 1 && frames.firstScroll <= 1 && frames.sameShell && !frames.indicator &&
      profileReads.count() === 1 && handleReads.count() === 0,
      `#858 ${mode} Privacy from a scrolled entry, one profile read and no Handle read (${JSON.stringify(frames)})`);

    check(await page.eval(`Boolean(document.querySelector('#bottom-navigation a[href="/me"][aria-current=page]'))`),
      '#858 the mobile navigation still selects Tài khoản on the dedicated privacy screen');

    await page.eval('history.back()');
    await page.waitFor("location.pathname === '/settings' && document.activeElement?.id === 'profile-privacy-link'",
      '#858 Browser Back restores the privacy row');
    await page.eval('history.forward()');
    await expectTop();
    await page.waitFor(q(controls), 'Forward remounts the private settings');
    await page.click(back);
    await page.waitFor("location.hash === '#profile-privacy-link' && document.activeElement?.id === 'profile-privacy-link'",
      '#858 Privacy BackLink restores the privacy row');

    if (mode === 'ssr') {
      await page.waitFor(accountReadSettled, 'settle Account before the Privacy fault');
      const failed = await holdAnswer(page, 'GET', '/api/v1/me/profile');
      await page.click(row);
      await expectTop();
      check(await failed.held() === 200, '#858 waits on a real authorized profile response');
      check(await page.eval(`${q('.vk-profile-edit .vk-pending-read')} && !${q('#quyen-rieng-tu')}`),
        '#858 pending frame reserves the private region without guessed controls');
      await page.waitFor(q('.vk-profile-edit .vk-pending-read .vk-ui-arc'), '#858 slow read shows the gated indicator');
      check(await page.eval(settingsTop(heading, back)), '#858 slow response does not move the title or Back');
      await failed.finish(true);
      await page.waitFor(q('.vk-profile-edit [role=alert]'), '#858 dropped profile response shows an error');
      await page.click('.vk-profile-edit button');
      await page.waitFor(q(controls), '#858 retry loads authorized radio values');
      await page.click(back);
      await account();
      await page.waitFor(accountReadSettled, 'settle Account before holding the next private read');

      const late = await holdAnswer(page, 'GET', '/api/v1/me/profile');
      await page.click(row);
      await expectTop();
      check(await late.held() === 200, '#858 a second real response is held before Back');
      await page.eval('history.back()');
      await account();
      check(await late.cancelled(), '#858 leaving cancels the owned fetch');
      check(await page.eval(`!${q(heading)} && document.activeElement?.id === 'profile-privacy-link'`),
        '#858 the late response cannot remount privacy or take focus');
      await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'reduce' }] });
      await page.click(row);
      await page.waitFor(q(controls), '#858 privacy ready with reduced motion');
      check(await page.eval("getComputedStyle(document.querySelector('.vk-account-settings-enter')).animationName === 'none'"),
        '#858 reduced motion disables the content fade');
      await page.send('Emulation.setEmulatedMedia', { features: [] });

      for (const [width, scale] of [[320, 200], [390, 150], [834, 100], [1440, 100]]) {
        await page.viewport(width, 900);
        await page.eval(`document.documentElement.style.fontSize = '${scale === 100 ? '' : scale + '%'}'`);
        check(await page.eval(`document.documentElement.scrollWidth <= innerWidth + 1 &&
          ${q('#quyen-rieng-tu')}.scrollWidth <= ${q('#quyen-rieng-tu')}.clientWidth + 1`),
          `#858 Privacy has no horizontal overflow at ${width}px/${scale}%`);
        for (const theme of ['light', 'dark']) {
          await page.eval(`document.documentElement.dataset.theme = '${theme}'; scrollTo(0, 0)`);
          await page.capture(`account-privacy-${width}-${theme}-${scale}`, {
            textScale: scale, textScaleLane: scale === 100 ? 'default-100' : 'dom-override-geometry-only',
            requiredTargets: [heading, back],
          });
        }
      }
    }
    await page.goto(base + PRIVACY_PATH);
    await page.waitFor(q(controls), '#858 canonical privacy route works after direct load');
    await page.send('Page.navigate', { url: base + '/toi/chinh-ho-so#quyen-rieng-tu' });
    await page.waitFor("location.pathname === '/me/edit' && location.hash === '#quyen-rieng-tu' && document.activeElement?.id === 'quyen-rieng-tu'",
      '#778 legacy Vietnamese edit+fragment redirects 301 while preserving #quyen-rieng-tu and focusing the Edit Profile privacy group');
    check(await page.eval(`Boolean(${q('#edit-profile-heading')} && ${q('#profile-bio')}) && !${q(heading)}`),
      '#778 the legacy group still belongs to the edit form');
    await page.viewport(390, 420);
    const explore = '#bottom-navigation a[href="/"]';
    const legacyGroup = "document.activeElement?.id === 'quyen-rieng-tu'";
    for (const wheel of [false, true]) {
      await page.click(explore);
      await page.waitFor("location.pathname === '/' && !document.getElementById('edit-profile-heading')",
        '#858 leave the legacy entry through the shell');
      // The shell survives navigation. Leave focus in main before testing history restore.
      await page.eval("document.getElementById('noi-dung').focus({preventScroll:true})");
      const delayed = await holdAnswer(page, 'GET', '/api/v1/me/profile');
      await page.eval('history.back()');
      await page.waitFor(`location.pathname + location.hash === '${LEGACY_PRIVACY}' &&
        ${q('#edit-profile-heading')} && !${q('#quyen-rieng-tu')}`, '#858 history returns before the legacy group mounts');
      check(await delayed.held() === 200, '#858 history waits on a real authorized profile response');
      if (wheel) {
        await page.send('Input.dispatchMouseEvent', { type: 'mouseWheel', x: 190, y: 220, deltaX: 0, deltaY: 180 });
      } else {
        // A real read can outlive the four-second fallback used for ordinary return links.
        await sleep(4250);
      }
      await delayed.finish(false, true);
      await page.waitFor(q('#quyen-rieng-tu'), '#858 the delayed history target mounts');
      await page.eval('new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
      if (wheel) {
        check(await page.eval(`!(${legacyGroup})`), '#858 late history target does not move focus after a wheel gesture');
      } else {
        await page.waitFor(legacyGroup, '#858 history restores focus to the legacy group after a slow read');
      }
    }
    await page.goto(base + '/settings');
    await account();
  } finally {
    profileReads.close();
    handleReads.close();
    await page.eval("document.documentElement.style.fontSize = ''; delete window.settingsFrames");
    await page.viewport(original.width, original.height);
  }
}

async function openManagement(page) {
  await page.click('#account-management-link');
  await page.waitFor(`${q('#page-account-management')} && location.pathname === '/settings/account' &&
    ${q('#account-deletion-link')}`, '#718 Quản lý tài khoản opens from the settings row');
}

async function leaveManagement(page) {
  await page.click('#account-management-back');
  await page.waitFor(`location.pathname === '/settings' && location.search === '' && ${q('#sign-out')}`,
    '#718 Back returns from Quản lý tài khoản to Cài đặt');
}

// #718: real read-only email, four honest placeholders and one real deletion link.
async function accountManagement(page, base, check, email) {
  // Arm interception before loading the document that will issue the read.
  // The account landing page must not fetch the email ahead of the keyboard action.
  const emailPath = '/api/v1/auth/email';
  const emailRead = captureRequest(page, 'GET', emailPath);
  const delayed = await holdAnswer(page, 'GET', emailPath);
  await openAccount(page, base, 'active');
  await openSettings(page);
  await page.waitFor(accountReadSettled, 'account summary is settled before measuring management');
  const before = await page.eval("performance.getEntriesByType('resource').length");
  const heading = '#account-management-title', back = '#account-management-back';
  const row = '#account-management-link', path = '/settings/account';
  const ui = '#account-email .vk-account-setting-value';
  await page.viewport(390, 420);
  await navigationFrames(page, row, path, heading, ui);
  await page.eval(`${q(row)}.scrollIntoView({block:'start',behavior:'instant'}); ${q(row)}.focus({preventScroll:true})`);
  check(emailRead.count() === 0, '#858 the private email is read only on entering management');
  await page.key('Enter');
  await page.waitFor(`location.pathname + location.search === '${path}' && ${settingsTop(heading, back)} &&
    document.activeElement?.id === 'account-management-title'`, '#858 management query mode commits at the top');
  let status;
  try {
    status = await delayed.held();
  } catch (error) {
    const state = await page.eval(`({
      active: ${STANDING} === 'active',
      pending: !!${q('#account-email .vk-pending-read')},
      retry: !!${q('#account-email button, #auth-session-retry')},
      settled: !!${q(ui)},
    })`);
    throw new Error(`#858 expected a held email response; requests=${emailRead.count()} state=${JSON.stringify(state)}`,
      { cause: error });
  }
  check(status === 200, '#858 management waits for a real email response');
  await page.waitFor(q('#account-email .vk-ui-arc'), '#858 only the pending email row shows feedback');
  check(await page.eval(`!${q(ui)} && ${q('#account-deletion-link')} && ${settingsTop(heading, back)}`),
    '#858 management shows known groups immediately and withholds private email');
  await delayed.finish(true);
  await page.waitFor(q('#account-email button'), '#858 failed email read exposes retry');
  await page.click('#account-email button');
  await page.waitFor(`${q('#account-email')}?.textContent.includes(${JSON.stringify(email)})`,
    '#718 Quản lý tài khoản shows the verified sign-in email read-only');
  await page.waitFor("Number.isFinite(window.settingsFrames?.readyFrameMs)", '#858 measure management retry ready frame');
  const frames = await page.eval('window.settingsFrames');
  check(frames.sourceScroll > 1 && frames.firstScroll <= 1 && frames.sameShell && emailRead.count() === 2,
    `#858 management resets the scrolled query transition and retries one request (${JSON.stringify(frames)})`);
  emailRead.close();
  await page.viewport(1440, 900);
  const shape = await page.eval(`(() => {
    const root = document.querySelector('#page-account-management');
    const rows = ['#account-email', '#account-sign-in-methods', '#account-devices', '#account-two-step',
      '#account-export', '#account-deletion-link'].map(selector => root.querySelector(selector));
    const placeholders = rows.slice(1, 5);
    const rootStyle = getComputedStyle(document.documentElement);
    const canvas = document.createElement('canvas').getContext('2d');
    const color = value => { canvas.fillStyle = value; return canvas.fillStyle; };
    const error = color(rootStyle.getPropertyValue('--vk-error').trim());
    const deletion = rows.at(-1);
    return {
      oneTitle: root.querySelectorAll('h1').length === 1 && root.querySelector('h1').textContent.trim() === 'Quản lý tài khoản',
      groups: [...root.querySelectorAll('h2')].map(h => h.textContent.trim()).join('|') === 'Đăng nhập và bảo mật|Dữ liệu tài khoản',
      rows: rows.every(Boolean),
      honest: placeholders.every(row => row.dataset.supported === 'false' &&
        row.textContent.includes('Sắp ra mắt') && !row.querySelector('a, button, input, [tabindex]') &&
        !row.matches('a, button, [tabindex]')),
      emailReadOnly: !root.querySelector('#account-email a, #account-email input, #account-email button'),
      emailVerifiedWorded: root.querySelector('#account-email .vk-account-setting-badge')?.textContent.trim() === 'Đã xác minh',
      deletion: deletion.matches('a[href="/settings/account/delete"]') &&
        color(getComputedStyle(deletion).color) === error &&
        !root.querySelector('#delete-account-form, #open-account-deletion'),
      onlyErrorRow: [...root.querySelectorAll('a, button')].filter(node =>
        color(getComputedStyle(node).color) === error).length === 1,
      groupedSurfaces: (() => {
        const lists = [...root.querySelectorAll('.vk-account-settings__list')];
        const danger = root.querySelector('.vk-account-settings__list--danger');
        const strokeless = node => ['Top', 'Right', 'Bottom', 'Left'].every(side =>
          getComputedStyle(node)['border' + side + 'Width'] === '0px') && getComputedStyle(node).boxShadow === 'none';
        return lists.length === 3 && lists.every(strokeless) && rows.every(row => strokeless(row) &&
          getComputedStyle(row).backgroundColor !== 'rgba(0, 0, 0, 0)') &&
          [...root.querySelectorAll('.vk-account-setting-badge')].every(strokeless) &&
          rows.slice(0, 5).every(row => row.parentElement.matches('.vk-account-settings__list:not(.vk-account-settings__list--danger)')) &&
          danger?.children.length === 1 && danger.firstElementChild === deletion &&
          deletion.textContent.includes('Xóa vĩnh viễn tài khoản và dữ liệu liên quan');
      })(),
      oneAxis: (() => {
        const backIcon = root.querySelector('#account-management-back svg').getBoundingClientRect().left;
        const textLeft = node => { const range = document.createRange(); range.selectNodeContents(node);
          return range.getBoundingClientRect().left; };
        const lefts = [root.querySelector('h1'), ...root.querySelectorAll('h2')].map(textLeft)
          .concat([...root.querySelectorAll('.vk-account-settings__list')].map(node => node.getBoundingClientRect().left));
        return lefts.every(left => Math.abs(left - backIcon) <= 3);
      })(),
      icons24: rows.every(row => { const icon = row.querySelector('svg').getBoundingClientRect(); return icon.width === 24 && icon.height === 24; }),
    };
  })()`);
  check(Object.values(shape).every(Boolean), `#718 management groups, honest placeholders and one real deletion link (${JSON.stringify(shape)})`);
  for (const [width, scale] of [[320, 200], [390, 150], [834, 100], [1440, 100]]) {
    await page.viewport(width, width === 390 ? 844 : 900);
    await page.eval(`document.documentElement.style.fontSize = '${scale === 100 ? '' : scale + '%'}'`);
    const fit = await page.eval(`(() => {
      const root = document.querySelector('#page-account-management');
      const edge = root.getBoundingClientRect();
      const overflowing = [...root.querySelectorAll('.vk-account-setting-row')].filter(row => {
        const rect = row.getBoundingClientRect();
        return !(rect.height >= 48 && rect.left >= edge.left - 1 && rect.right <= edge.right + 1 &&
          row.scrollWidth <= row.clientWidth + 1);
      }).map(row => row.id || row.className);
      return {ok: overflowing.length === 0 && document.documentElement.scrollWidth <= innerWidth + 1, overflowing};
    })()`);
    check(fit.ok, `#718 management rows fit without overflow at ${width}px/${scale}% (${JSON.stringify(fit.overflowing)})`);
    for (const theme of ['light', 'dark']) {
      await page.eval(`document.documentElement.dataset.theme = '${theme}'`);
      await page.capture(`account-management-${width}-${theme}-${scale}`, { textScale: scale,
        textScaleLane: scale === 100 ? 'default-100' : 'dom-override-geometry-only', requiredTargets: ['#page-account-management'] });
    }
  }
  await page.eval("document.documentElement.style.fontSize = ''; delete document.documentElement.dataset.theme");
  await page.viewport(1440, 900);
  const writes = await page.eval(`performance.getEntriesByType('resource').slice(${before})
    .map(entry => new URL(entry.name).pathname).filter(path => path.startsWith('/api/') && path !== '/api/v1/auth/email' &&
      !path.startsWith('/api/v1/auth/session') && !path.startsWith('/api/v1/me/'))`);
  check(writes.length === 0, `#718 placeholders issue no request (${JSON.stringify(writes)})`);
  await page.eval("document.querySelector('#account-two-step').click(); document.querySelector('#account-export').click()");
  check(await page.eval("location.pathname === '/settings/account'"), '#718 clicking a placeholder does not navigate');
  await page.click('#account-deletion-link');
  await page.waitFor(`${q('#page-account-deletion')} && document.activeElement?.id === 'account-deletion-title' &&
    document.querySelector('#account-deletion-back')?.getAttribute('href') === '/settings/account#account-deletion-link'`,
    '#718 Xóa tài khoản opens the existing deletion page with Back to Quản lý tài khoản');
  check(await page.eval(`!${q('#delete-account-form')}`), '#718 the warning form waits for an explicit open');
  await page.eval('history.back()');
  await page.waitFor(`${q('#page-account-management')} && document.activeElement?.id === 'account-deletion-link'`,
    '#718 Browser Back restores focus to Xóa tài khoản');
  await leaveManagement(page);
  await page.waitFor("document.activeElement?.id === 'account-management-link'", '#718 Back restores focus to Quản lý tài khoản');
}

async function accountSettingsGeometry(page) {
  return page.eval(`(() => {
    const region = document.querySelector('.vk-account-settings'), me = document.querySelector('#me');
    const edge = region.getBoundingClientRect(), rootStyle = getComputedStyle(document.documentElement);
    const rows = [...region.querySelectorAll('.vk-account-settings__list > *')].filter(row => row.checkVisibility());
    const lists = [...region.querySelectorAll('.vk-account-settings__list')].filter(list => list.checkVisibility());
    const canvas = document.createElement('canvas').getContext('2d');
    const color = value => { canvas.fillStyle = value; return canvas.fillStyle; };
    const surface = color(getComputedStyle(lists[0]).getPropertyValue('--vk-account-row-surface').trim());
    const icons = rows.map(row => row.querySelector('svg').getBoundingClientRect());
    const labels = rows.map(row => row.querySelector('.vk-account-setting-label, .vk-ui-button__label, .vk-ui-choice__label').getBoundingClientRect());
    const spread = boxes => Math.max(...boxes.map(box => Math.abs(box.left - boxes[0].left)));
    const settingsFit = rows.every((row, index) => {
      const rect = row.getBoundingClientRect(), face = row.matches('.vk-account-setting-row') ? row : row.querySelector('button');
      const style = getComputedStyle(face);
      return rect.height >= 52 && Math.abs(rect.left - edge.left) <= 1 && Math.abs(rect.right - edge.right) <= 1 &&
        row.scrollWidth <= row.clientWidth + 1 && color(style.backgroundColor) === surface &&
        style.textDecorationLine === 'none' && (index === 0 || rows[index - 1].getBoundingClientRect().bottom <= rect.top);
    });
    // Space parts the groups: 2px inside, 20px (at 100% text) between, no rule and no visible heading.
    const quietGroups = lists.every((list, index) => getComputedStyle(list).borderTopWidth === '0px' &&
        (index === 0 || list.getBoundingClientRect().top - lists[index - 1].getBoundingClientRect().bottom >= 1.25 * parseFloat(rootStyle.fontSize) - 1)) &&
      [...region.querySelectorAll('h2')].every(title => title.getBoundingClientRect().width <= 1);
    const palette = color(rootStyle.getPropertyValue('--vk-error').trim());
    // #718: email and deletion live in Quản lý tài khoản; Tài khoản has no error-coloured row.
    const managedElsewhere = !region.querySelector('#account-email, #account-deletion-settings-link, #account-deletion-link') &&
      ![...region.querySelectorAll('a, button')].some(node => color(getComputedStyle(node).color) === palette);
    const column = parseFloat(rootStyle.getPropertyValue('--vk-size-page-column')) * parseFloat(rootStyle.fontSize);
    const main = document.querySelector('.vk-main').getBoundingClientRect(), box = me.getBoundingClientRect();
    return {
      settingsFit, iconSpread: spread(icons), labelSpread: spread(labels), quietGroups, managedElsewhere,
      icons24: icons.every(icon => icon.width === 24 && icon.height === 24),
      column: box.width <= column + 1 && Math.abs((box.left - main.left) - (main.right - box.right)) <= 1,
      groups: lists.length, overflow: Math.max(0, document.documentElement.scrollWidth - innerWidth),
    };
  })()`);
}

async function checkAccountSettingsGeometry(page, check, context) {
  const geometry = await accountSettingsGeometry(page);
  check(geometry.settingsFit && geometry.iconSpread <= 1 && geometry.labelSpread <= 1 && geometry.icons24 && geometry.quietGroups &&
    geometry.groups >= 4 && geometry.managedElsewhere && geometry.column && geometry.overflow <= 1,
    `#602 ${context}: every setting is one aligned row in a centred column (${JSON.stringify(geometry)})`);
  check(await appearanceRows(page), `#602 ${context}: each preference shows its whole label and current value in one target`);
}

// Each journey borrows the two account tabs and may open more tabs for cross-tab checks.
// Release its own tabs before the next journey builds another set of hydrated Web clients.
async function withJourneyTabs(cdp, openPage, journey) {
  const opened = new Set();
  async function openJourneyPage(context) {
    const tab = await openPage(context);
    const { targetInfo } = await tab.send('Target.getTargetInfo');
    opened.add(targetInfo.targetId);
    return tab;
  }
  try {
    await journey(openJourneyPage);
  } finally {
    const { targetInfos } = await cdp.send('Target.getTargets');
    for (const { targetId } of targetInfos) {
      if (opened.has(targetId)) await cdp.send('Target.closeTarget', { targetId });
    }
  }
}

// Client-only race fixture. Another tab takes the mailbox after OTP sign-in
// opened setup. No server registration or session cookie is fabricated.
async function occupiedDuringSetup(page, check) {
  const respond = async (path, status, body, button) => {
    const answered = await fabricate(page, 'POST', '/api/v1/auth/' + path, status, body);
    await page.click(button);
    await answered();
  };
  const expires_at = new Date(Date.now() + 600_000).toISOString();
  await page.click('#use-email-code');
  await page.waitFor(q('#sign-in-address'), 'race fixture starts from email sign-in');
  await fill(page, '#sign-in-address', 'writer@example.test');
  await respond('sign-in/challenges', 202, { expires_at }, '#sign-in-send');
  await page.waitFor(q('#sign-in-digits'), 'race fixture opens OTP');
  await fill(page, '#sign-in-digits', '123456');
  await respond('sign-in/complete', 200, {
    state: 'anonymous', registration_required: { expires_at, masked_email: 'w***@example.test' },
  }, '#sign-in-complete');
  await page.waitFor(q('#registration-from-sign-in'), 'race fixture opens new mailbox setup');
  await registrationPassword(page, SECRET_B);
  await respond('password/register', 409, { error: { code: 'email_already_registered' } }, REGISTER + '-submit');
  await page.waitFor(`${q('#registration-already-registered')} &&
    document.activeElement?.id === 'registration-existing-login'`, 'late mailbox conflict focuses login');
  check(await page.eval(`${q('#registration-use-email-code')} &&
    !${q('#registration-from-sign-in, #password-register-password, #password-register-submit, #use-password')}`),
    'a late conflict replaces contradictory setup instructions and credentials with sign-in choices');
  await page.key('Enter');
  await page.waitFor(q(LOGIN), 'login is keyboard accessible after a late mailbox conflict');
}

export async function passwordAuth(page, { args, check, openPage, textContrast }) {
  const { base } = args;
  const ctx = { args, seen: new Set() };
  const registrationEmail = 'nhap-da-luu@vi-du.vn';
  const penA = 'An Nhiên';
  const penB = 'Người giữ mùa thu';
  const email = 'taikhoan-email@vi-du.vn';
  const workQueuePath = '/api/v1/moderation/works/queue/page';

  await deskGuest(page, {args,check}, true);
  const unavailable = await fabricate(page, 'GET', '/api/v1/auth/session', 503, {error:{code:'dependency_unavailable'}});
  const gated = captureRequest(page, 'GET', '/api/v1/author/works');
  await page.goto(base+'/desk');
  await unavailable();
  await page.waitFor(q('#desk-session-retry'), '#308 initial session failure offers a session retry');
  await page.click('#desk-session-retry');
  await page.waitFor(q('#desk-sign-in'), '#308 session retry confirms guest');
  check(gated.count()===0, '#308 unavailable and confirmed guest never query the private list');
  await page.click('#desk-sign-in');
  await page.waitFor(`location.pathname==='/me' && new URLSearchParams(location.search).get('next') === '/desk' && ${q(LOGIN)}`,
    'F-06 Desk sign-in links to the existing form with a return target');
  const suspended = await fabricate(page, 'GET', '/api/v1/auth/session', 200, {state:'suspended'});
  await page.goto(base+'/desk');
  await suspended();
  await page.waitFor("document.querySelector('.vk-desk-access h2')?.textContent==='Tài khoản đang bị tạm khóa'", '#308 suspended session is distinct');
  check(gated.count()===0 && await page.eval("!document.querySelector('#draft-search, #retry-drafts')"), '#308 suspended state (intercepted) has no private controls or reads');
  gated.close();

  console.log('Auth password: registration, browser input, server cookie and own draft:');
  const guestReview = captureRequest(page, 'HEAD', workQueuePath);
  await openAccount(page, base, 'anonymous');
  check(await page.eval(`${q(LOGIN)} && !${q(REGISTER)} && !${q('#sign-in-email')}`), 'password is the default guest form');
  check(await page.eval(`!${q('#google-sign-in')}`), '#1244 AC-01 Google stays hidden with the real gate off');
  check(await page.eval(`(() => {
    const e = ${q(LOGIN + '-email')}, p = ${q(LOGIN + '-password')};
    return e.type === 'text' && e.inputMode === 'email' && e.name === 'email' &&
      e.autocomplete === 'username' && e.getAttribute('autocapitalize') === 'none' &&
      e.getAttribute('autocorrect') === 'off' && e.getAttribute('spellcheck') === 'false' &&
      e.getAttribute('aria-required') === 'true' &&
      p.type === 'password' && p.name === 'password' && p.autocomplete === 'current-password' &&
      !p.hasAttribute('maxlength') && p.getAttribute('aria-required') === 'true';
  })()`), 'AC-01 native login field attributes and autocomplete, with no raw maxlength');

  await loginCredentials(page, registrationEmail, SECRET_A);
  await page.click('#use-email-code');
  await page.waitFor(`${q('#sign-in-address')}?.value === ${JSON.stringify(registrationEmail)} && !${q(LOGIN + '-password')}`,
    'switching to email code retains the email and removes the secret');
  await fill(page, '#sign-in-address', email);
  await page.click('#use-password');
  await page.waitFor(`${q(LOGIN + '-email')}?.value === ${JSON.stringify(email)} && ${q(LOGIN + '-password')}?.value === ''`,
    'switching back uses the edited email and a fresh password field');
  await legacyLanguage(page, check);
  await seedLegacyAppearance(page);
  await firstPaintAppearance(page, base, check, 'ssr');
  await openAccount(page, base, 'anonymous');
  check(await page.eval("!document.querySelector('#forgot-password, #password-recovery')"),
    '#329 default Account deployment keeps recovery closed');
  await authR3Login(page, check, openPage);
  const loginField = (name) => q(LOGIN + '-' + name);
  const invalid = (name, message) =>
    `${loginField(name)}.getAttribute('aria-invalid') === 'true' &&
    ${loginField(name)}.getAttribute('aria-describedby').split(' ').some(id =>
      document.getElementById(id)?.textContent.includes(${JSON.stringify(message)}))`;
  const blankLogin = captureRequest(page, 'POST', LOGIN_URL);
  await page.click(LOGIN + '-submit');
  await page.waitFor(`${invalid('email', 'Hãy nhập email.')} &&
    ${invalid('password', 'Hãy nhập mật khẩu.')} && document.activeElement === ${loginField('email')}`,
    'F-11 empty login marks both fields and focuses the first');
  await page.waitFor(APPEARANCE_SETTLED, 'Auth error indicator settles');
  const invalidPaint = await page.eval(`(() => {
    const fields = [...document.querySelectorAll('#password-login input')];
    return fields.map(input => {
      const paint = getComputedStyle(input);
      const error = getComputedStyle(document.getElementById(input.id + '-error')).color;
      const width = input === document.activeElement ? 2 : 1;
      return paint.boxShadow === error + ' 0px -' + width + 'px 0px 0px inset' &&
        paint.outlineWidth === '0px' && paint.borderWidth === '0px';
    });
  })()`);
  check(invalidPaint.length === 2 && invalidPaint.every(Boolean),
    '#952 invalid login uses the inline error color on its bottom edge and thickens the focused edge');
  for (const bad of ['@an-nhien', 'sai@dinhdang']) {
    await fill(page, LOGIN + '-email', bad);
    await fill(page, LOGIN + '-password', SECRET_A);
    await page.click(LOGIN + '-submit');
    await page.waitFor(`${invalid('email', 'Email chưa đúng. Hãy kiểm tra lại.')} &&
      document.activeElement === ${loginField('email')}`, `AC-01 rejects ${bad} locally`);
  }
  await fill(page, LOGIN + '-password', '');
  await fill(page, LOGIN + '-email', registrationEmail);
  await page.key('Enter');
  await page.waitFor(`${invalid('password', 'Hãy nhập mật khẩu.')} && document.activeElement === ${loginField('password')} &&
    ${loginField('email')}.getAttribute('aria-invalid') !== 'true' &&
    ${loginField('email')}.value === ${JSON.stringify(registrationEmail)}`, 'F-11 Enter keeps the email and focuses the missing password');
  check(blankLogin.count() === 0, 'F-11/AC-01 blank or invalid login sends zero requests');
  check(guestReview.count() === 0 && await page.eval(`!${q('#me-moderation-link')}`),
    'F-18 the guest has neither a moderation check nor a moderation link');
  blankLogin.close();
  guestReview.close();
  await page.eval(`${q('#use-registration')}.focus()`);
  await page.key('Enter');
  await page.waitFor(`document.activeElement?.id === 'registration-address'`, 'registration focuses the email field');
  await matrix(page, 'registration', '#registration-email', check);
  // Chrome's address autofill engine fills the actual native email control.
  // Use a synthetic address and clear it before submitting or capturing.
  const errorsBeforeAutofill = page.errors.length;
  await autofillEmail(page, '#registration-address', 'autofill@example.test');
  await page.eval("document.querySelector('#registration-address').blur()");
  await checkAuthR31(page, check, '/toi Chrome email autofill, blurred', 'registration');
  await page.eval("document.querySelector('#registration-address').focus()");
  await checkAuthR31(page, check, '/toi Chrome email autofill, focused', 'registration');
  check(page.errors.length === errorsBeforeAutofill, '#952 native autofill leaves keyboard handlers free of exceptions');
  await fill(page, '#registration-address', '');
  await page.key('Enter');
  await page.waitFor(`${q('#registration-address')}?.getAttribute('aria-invalid') === 'true'`, 'blank registration email shows validation');
  check(await page.eval(`(() => {
    const input = ${q('#registration-address')};
    const error = ${q('#registration-address-error')};
    const alert = ${q('#registration-email [role=alert]')};
    return input.getAttribute('aria-describedby')?.split(' ').includes(error.id) &&
      alert.textContent.trim() === error.textContent.trim() && alert.classList.contains('vk-ui-visually-hidden');
  })()`), '#559 registration email error is shown at the field once and announced by a live alert');
  const registrationCode = await registrationChallenge(page, args.outbox, registrationEmail, ctx.seen);
  await page.viewport(834, 1112);
  await page.eval(`${q(REGISTER_VERIFY + ' [role=status] strong')}.style.visibility = 'hidden'`);
  try {
    await matrix(page, 'registration-verify', REGISTER_VERIFY, check);
    await page.viewport(834, 1112);
    for (const theme of ['light', 'dark']) {
      await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: theme }] });
      await page.waitFor(APPEARANCE_SETTLED, 'Registration verify screenshot appearance ready');
      await checkAuthR31(page, check, `registration stage 2 verify ${theme}`, 'registration-verify');
    }
  } finally {
    await page.eval(`${q(REGISTER_VERIFY + ' [role=status] strong')}.style.visibility = ''`);
  }
  const verifyPosts = captureRequest(page, 'POST', API + '/register/verify');
  for (const code of ['', '123', '12x456']) {
    await fill(page, '#registration-code', code);
    await page.click(REGISTER_VERIFY + '-submit');
    await page.waitFor("document.activeElement.id === 'registration-code' && document.activeElement.getAttribute('aria-invalid') === 'true'", 'local OTP validation');
  }
  await fill(page, '#registration-code', '012 345');
  check(await page.eval("document.querySelector('#registration-code').value === '012345'"), 'grouped OTP preserves leading zero');
  check(verifyPosts.count() === 0, 'no registration verify POST for local errors or paste');
  verifyPosts.close();
  const incorrectCode = registrationCode === '000000' ? '111111' : '000000';
  await fill(page, '#registration-code', incorrectCode);
  await checkSubmitFeedback(page, check, REGISTER_VERIFY, '#registration-code', `${API}/register/verify`, 422, incorrectCode);
  await fill(page, '#registration-code', registrationCode);
  await page.waitFor(`!${contains('Bạn đã sửa thông tin')}`, 'typing the next code dismisses the previous attempt notice');
  const verifying = await holdAnswer(page, 'POST', API + '/register/verify');
  await page.click(REGISTER_VERIFY + '-submit');
  check(await verifying.held() === 200, 'mailbox verification issued a registration session');
  await page.eval(`${q('#registration-back')}.click()`);
  check(await page.eval(`${q('#registration-back')}?.getAttribute('aria-disabled') === 'true' &&
    ${q(REGISTER_VERIFY)} && !${q('#registration-address')}`),
    'a pending proof cannot bypass Stage 3 revocation by changing email');
  await verifying.finish();
  await page.waitFor(q(REGISTER), 'Stage 2 verification advances to Stage 3');
  const regSession = (await cookies(page, base))[regSessionCookie];
  check(regSession?.httpOnly && regSession.secure && regSession.sameSite === 'Strict' &&
    !(await page.eval(`document.cookie`)).includes('vink_reg_session'),
    'Stage 2 issues an HttpOnly Secure SameSite=Strict registration session cookie');
  check(await page.eval(`!${q(LOGIN)} && !${q('#registration-code')} && ${q('#registration-back')}?.getAttribute('aria-label') === 'Đổi email' &&
    ${q('.vk-auth-heading h2')}?.textContent.trim() === 'Tạo mật khẩu' &&
    ${q(REGISTER + '-password')}.autocomplete === 'new-password' && (() => {
      const hidden = document.querySelector('#password-register input[type="email"][name="email"]');
      const inputs = document.querySelectorAll('#password-register input');
      const address = document.querySelector('#password-register [role=status] strong');
      return address?.checkVisibility({ visibilityProperty: true, opacityProperty: true }) &&
        address.innerText === ${JSON.stringify(registrationEmail)} &&
        inputs.length === 2 && inputs[0] === hidden && inputs[1] === ${q(REGISTER + '-password')} &&
        hidden && getComputedStyle(hidden).display !== 'none' && hidden.getClientRects().length > 0 &&
        hidden.autocomplete === 'username' && hidden.readOnly &&
        hidden.tabIndex === -1 && hidden.getAttribute('aria-hidden') === 'true' &&
        hidden.classList.contains('vk-ui-visually-hidden') &&
        hidden.value === ${JSON.stringify(registrationEmail)};
    })()`),
    'AC-03 Stage 3 shows Tạo mật khẩu, password only, and hidden verified email for password managers');
  await page.viewport(834, 1112);
  await page.eval(`${q(REGISTER + ' [role=status] strong')}.style.visibility = 'hidden'`);
  try {
    await matrix(page, 'registration-complete', REGISTER, check);
    await page.viewport(834, 1112);
    for (const theme of ['light', 'dark']) {
      await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: theme }] });
      await page.waitFor(APPEARANCE_SETTLED, 'Registration screenshot appearance ready');
      await checkAuthR31(page, check, `#848 registration completion ${theme}`, 'registration-complete');
      await page.capture(`auth-r5-register-credentials-834-${theme}-100`, {
        scenario: 'register-credentials', textScale: 100,
        requiredTargets: [REGISTER + '-password'],
      });
    }
  } finally {
    await page.eval(`${q(REGISTER + ' [role=status] strong')}.style.visibility = ''`);
  }
  check(await page.eval(contains('Dùng từ 10 đến 128 ký tự')), 'registration shows the new password range');
  const localPosts = captureRequest(page, 'POST', API + '/register');
  await fill(page, REGISTER + '-password', SHORT_PASSWORD);
  await page.click(REGISTER + '-submit');
  await page.waitFor(`document.activeElement === ${q(REGISTER + '-password')} && ${q(REGISTER + '-password')}.getAttribute('aria-invalid') === 'true'`, 'local -password');
  check(await page.eval(contains('Mật khẩu cần 10–128 ký tự.')), 'nine normalized characters show the exact length error');
  await fill(page, REGISTER + '-password', SECRET_A);
  check(localPosts.count() === 0, 'no registration POST for local credential errors');
  localPosts.close();
  await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: 'light' }] });
  await page.viewport(1280);
  // DOM autofill simulation: set the actual value, without input events.
  await page.eval(`(() => {
    const p = window.savedInput = ${q(REGISTER + '-password')};
    p.value = ${JSON.stringify(SECRET_A.normalize('NFD'))};
    p.focus(); p.setSelectionRange(2, 7, 'backward');
  })()`);
  const registration = captureRequest(page, 'POST', `${API}/register`);
  let registrationBodyMatches = false;
  const checkRegisterBody = (event) => {
    if (event.sessionId !== page.sessionId || event.method !== 'Network.requestWillBeSent') return;
    const { method, url, postData } = event.params.request;
    if (method === 'POST' && new URL(url).pathname === `${API}/register` && postData) {
      try {
        const body = JSON.parse(postData);
        // Identity compares the displayed mailbox with the shared registration cookie.
        registrationBodyMatches = !Object.hasOwn(body, 'username') && !Object.hasOwn(body, 'code') &&
          body.email === registrationEmail && body.password === SECRET_A.normalize('NFD') &&
          Object.keys(body).length === 2;
      } catch {}
    }
  };
  page.cdp.listeners.push(checkRegisterBody);
  // Arm interception before any activation in this scenario, including the IME negative control.
  const heldRegistration = await holdAnswer(page, 'POST', `${API}/register`);
  await page.click(REGISTER + '-password-reveal');
  check(await page.eval(`(() => {
    const p = ${q(REGISTER + '-password')};
    return p === window.savedInput && p.type === 'text' && p.selectionStart === 2 &&
      p.selectionEnd === 7 && p.selectionDirection === 'backward' && document.activeElement === p &&
      ${q(REGISTER + '-password-reveal')}.getAttribute('aria-pressed') === 'true' &&
      ${q(REGISTER + '-password-reveal [data-icon="visibility-off"]')} &&
      ${q(REGISTER + '-password-reveal')}.getAttribute('aria-label') === 'Hiển thị mật khẩu';
  })()`), 'pointer reveal keeps the same input, focus and selection');
  await page.key('Tab');
  await page.key('Space');
  check(registration.count() === 0 && await page.eval(`
    ${q(REGISTER + '-password')}.type === 'password' && document.activeElement?.id === 'password-register-password-reveal' &&
    ${q(REGISTER + '-password-reveal [data-icon="visibility-outline"]')} &&
    ${q(REGISTER + '-password-reveal')}.getAttribute('aria-pressed') === 'false'
  `), 'keyboard conceal keeps focus on the toggle and sends no mutation');
  await page.eval(`(() => {
    delete window.savedInput;
    const input = ${q(REGISTER + '-password')};
    input.focus();
    const composition = window.authComposition = { enter: null, submits: 0 };
    input.addEventListener('keydown', event => { composition.enter = event; }, { once: true });
    input.form.addEventListener('submit', () => { composition.submits++; }, { capture: true });
    input.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true }));
  })()`);
  await page.key('Enter');
  check(registration.count() === 0 && await page.eval(`(() => {
    const { enter, submits } = window.authComposition;
    return enter?.key === 'Enter' && enter.target === ${q(REGISTER + '-password')} &&
      enter.defaultPrevented && submits === 0;
  })()`), 'Enter during simulated composition is canceled at the input and sends no form or network request');
  await page.eval(`${q(REGISTER + '-password')}.dispatchEvent(new CompositionEvent('compositionend', {bubbles: true}))`);

  await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'reduce' }] });
  await page.eval('new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
  const registerAction = await snapshotAuthAction(page, REGISTER + '-submit');
  await page.eval('window.realRegistrationClock = Date.now; Date.now = () => window.realRegistrationClock() + 24 * 60 * 60 * 1000');
  try {
    await page.key('Enter');
    check(await page.eval('window.authComposition.submits === 1'), 'Enter after composition submits the registration form once');
    check(await heldRegistration.held() === 200, 'registration commits through the App with DOM autofill, Unicode NFD and a skewed browser clock');
  } finally {
    await page.eval('Date.now = window.realRegistrationClock; delete window.realRegistrationClock');
  }
  await page.waitFor(`${q(REGISTER + '-submit')}.getAttribute('aria-busy') === 'true'`, 'registration pending');
  await checkAuthPending(page, check, REGISTER + '-submit', registerAction, null, 'Tạo tài khoản',
    REGISTER.slice(1) + '-password');
  const motion = await page.eval(`(() => {
    const arc = ${q(REGISTER + '-submit .vk-ui-arc svg')};
    if (!arc) return { found: false };
    const style = getComputedStyle(arc);
    return { found: true, iterations: style.animationIterationCount, duration: style.animationDuration,
      animation: style.animationName, preference: matchMedia('(prefers-reduced-motion: reduce)').matches };
  })()`);
  check(motion.preference && motion.found &&
    (Number(motion.iterations) === 0 || Number(motion.iterations) * parseFloat(motion.duration) < .001 || motion.animation === 'none'),
    `pending control keeps an accessible busy state and a static arc in reduced motion (${JSON.stringify(motion)})`);
  await page.click(REGISTER + '-submit');
  check(registration.count() === 1, 'Enter then click while the real response is held sends one registration');
  check(registrationBodyMatches, 'AC-03 only the password and verified mailbox binding, no username or code');
  page.cdp.listeners = page.cdp.listeners.filter(item => item !== checkRegisterBody);
  await page.eval('delete window.authComposition');
  await heldRegistration.finish();
  registration.close();
  await page.send('Emulation.setEmulatedMedia', { features: [] });
  await page.waitFor(`${STANDING} === 'needs_principal'`, 'registration needs pen name');
  check(await page.eval(`!${q(REGISTER + '-password')} && !${q('#password-credential')} &&
    !document.querySelector('.vk-auth-stepper') &&
    document.querySelector('.vk-auth-heading h2')?.textContent.trim() === 'Bạn muốn mọi người gọi mình là gì?' &&
    document.querySelectorAll('.vk-auth-entry form').length === 1 && ${q('#pen-name-save')}.textContent.trim() === 'Tiếp tục'`),
    '#327 the server-confirmed needs_principal replaces the credentials with one pen-name form without stepper; no credential remains');
  check(await page.eval("!document.querySelector('#sign-out').checkVisibility() && !document.querySelector('.vk-auth-entry #sign-out')"),
    'onboarding keeps logout outside the form and collapsed');
  await page.click('.vk-auth-exit summary');
  check((await snapshotAuthAction(page, '#sign-out')).icon === 'logout' &&
    await page.eval("document.querySelector('#sign-out').checkVisibility()"), 'account disclosure exposes logout');
  await page.click('.vk-auth-exit summary');
  await matrix(page, 'pen-name', '#pen-name-form', check);
  const unbound = captureRequest(page, 'GET', '/api/v1/author/works');
  await page.goto(base+'/desk');
  await page.waitFor("document.querySelector('.vk-desk-access h2')?.textContent==='Đặt bút danh để bắt đầu'", '#308 unbound session is distinct');
  check(unbound.count()===0 && await page.eval("!document.querySelector('#draft-search, #retry-drafts')"), '#308 the real unbound session never queries the private list');
  unbound.close();
  await page.click('#desk-pen-name');
  await page.waitFor(`new URLSearchParams(location.search).get('next') === '/desk' && ${q('#pen-name-form')}`,
    'F-06 the Desk pen-name action preserves its return target');
  const A = await setPenName(page, penA, { returnToDesk: true });
  check(A.display_name === penA && A.display_name !== registrationEmail, 'the server confirms a separate pen name');
  const draftA = await createDraft(page, '[Mẫu] Nháp tạo sau đăng ký');
  await writingSession(page, base, check, draftA);
  await expiredDesk(page, {base, check, openPage});
  const writerReview = captureRequest(page, 'HEAD', workQueuePath);
  const sessionReads = captureRequest(page, 'GET', '/api/v1/auth/session');
  const accountFallback = captureRequest(page, 'GET', '/api/v1/auth/session/account');
  await openAccount(page, base, 'active');
  await openSettings(page);
  await page.waitFor(`${q('#profile-privacy-link')} && ${q('#account-management-link')}`,
    'active account projection ready for the request ledger');
  console.log('  #733 request ledger — active Product hydrate ' + JSON.stringify({
    session: sessionReads.count(), accountFallback: accountFallback.count(),
  }));
  check(sessionReads.count() === 1 && accountFallback.count() === 0, 'active hydration reads the session and account together once');
  sessionReads.close();
  accountFallback.close();
  check(writerReview.count() === 0, 'Tôi makes no moderation probe for an ordinary writer');
  writerReview.close();
  check((await read(page, workQueuePath)).status === 403, 'the server refuses the ordinary writer’s queue read');
  await page.waitFor(`document.querySelectorAll('#page-appearance').length === 1 && ${ROOT_DEFAULTS}`,
    'new native member gets one settings region and ignores unowned legacy keys');
  await chooseAppearance(page, 'theme', 'dark');
  await chooseAppearance(page, 'text', 125);
  await chooseAppearance(page, 'rail', 'compact');
  await page.waitFor(DARK_LARGE_COMPACT, 'real A account applies theme, text and rail from Tôi');
  await page.waitFor(`${q('#profile-privacy-link')} && ${q('#account-management-link')}`, '#602/#718 real account settings and the management entry');
  for (const [width, scale] of [[320, 200], [390, 100], [390, 125], [834, 100], [834, 125], [1440, 100]]) {
    const height = width === 834 && scale === 100 ? 1112 : width === 390 ? 844 : 900;
    await page.viewport(width, height);
    for (const theme of ['light', 'dark']) {
      await chooseAppearance(page, 'theme', theme);
      await chooseAppearance(page, 'text', scale === 125 ? 125 : 100);
      await page.eval(`document.documentElement.style.fontSize = '${scale === 200 ? '200%' : ''}'`);
      await page.waitFor(`document.documentElement.dataset.theme === '${theme}' &&
        getComputedStyle(document.documentElement).fontSize === '${16 * scale / 100}px' &&
        ${APPEARANCE_SETTLED}`, 'member appearance matrix');
      await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 1, y: 1 });
      await checkAccountSettingsGeometry(page, check, `${width}px/${scale}% ${theme}`);
      const capture = { textScale: scale, textScaleLane: scale === 200
        ? 'dom-override-geometry-only' : scale === 125 ? 'app-appearance-control' : 'default-100' };
      if (width === 834 && scale === 100) {
        await page.eval("window.scrollTo({top: 0, behavior: 'instant'})");
        await page.capture(`account-tablet-ssr-${theme}-100`, { ...capture, requiredTargets: ['#me'] });
      }
      for (const [region, selector] of [['settings', '#account-settings-title'], ['appearance', '#page-appearance']]) {
        await page.eval(`document.querySelector('${selector}').scrollIntoView({block:'start', behavior:'instant'})`);
        await page.capture(`account-${region}-ssr-${width}-${theme}-${scale}`, { ...capture, requiredTargets: [selector] });
      }
    }
  }
  await page.eval("document.documentElement.style.fontSize = ''");
  const { nodes } = await page.send('Accessibility.getFullAXTree');
  check(['Quyền riêng tư', 'Quản lý tài khoản'].every(name =>
    nodes.some(node => node.role?.value === 'link' && node.name?.value === name)) &&
    ['Chế độ màu', 'Cỡ chữ', 'Thanh điều hướng'].every(name => nodes.some(node =>
      node.role?.value === 'button' && node.name?.value?.startsWith(name + ': '))),
    '#602 AX exposes both settings links and each preference with its current value');
  await page.eval("document.querySelector('#account-settings-title').setAttribute('tabindex', '-1'); document.querySelector('#account-settings-title').focus()");
  await page.key('Tab');
  check(await page.eval("document.activeElement?.id === 'profile-privacy-link' && getComputedStyle(document.activeElement).outlineStyle === 'solid'"),
    '#602 Tab reaches the full privacy row with a visible focus ring');
  await page.eval("document.querySelector('#page-theme-trigger').focus()");
  await page.key('ArrowDown');
  await page.waitFor(`document.activeElement?.matches('#page-theme [aria-checked=true]')`, '#602 Arrow opens the theme menu on its value');
  await page.key('ArrowUp');
  await page.key('Enter');
  await page.waitFor(`${appearanceValue('theme')} === 'light' && document.activeElement?.id === 'page-theme-trigger'`, '#602 keyboard changes the theme and returns to its row');
  await page.key('Tab');
  check(await page.eval("document.activeElement?.id === 'page-text-trigger'"),
    '#602 Tab moves from the theme row to the text size row');
  await chooseAppearance(page, 'theme', 'dark');
  await chooseAppearance(page, 'text', 125);
  await nativeAccountZoom(page, openPage, check, true);
  await firstPaintAppearance(page, base, check, 'ssr', 'active');
  await openAccount(page, base, 'active');
  await page.waitFor(DARK_LARGE_COMPACT, 'SSR active reload applies choices only after confirmation');
  check(await page.eval(`!${q('#me-moderation-link')}`), 'F-18 Tôi offers no moderation link to an ordinary writer');
  await checkRetiredSettings(page, check);
  console.log('Auth password: generic invalid credentials, exact logout and late cookie readback:');
  const refusal = await fabricate(page, 'DELETE', '/api/v1/auth/session', 503, { error: { code: 'dependency_unavailable', message: 'fixture' } });
  await page.click('#sign-out');
  await refusal();
  await page.waitFor(q('#sign-out-unconfirmed'), 'unconfirmed logout');
  const beforeLogout = (await account(page)).body;
  check(beforeLogout.principal_id === A.principal_id, 'fault 503 logout: account still valid and displayed');
  const desktop = await page.eval('({ width: innerWidth, height: innerHeight })');
  await page.viewport(390, 844);
  await page.waitFor(`${q(notificationTab)}?.checkVisibility()`, '#608 a valid Identity cookie offers the mobile Notifications link');
  const accepted = await notificationGateway(page, beforeLogout.notification_scope);
  check(accepted.current.noStore && [200, 503].includes(accepted.current.status),
    '#608 the real App Gateway accepts the scope before checking Notifications availability');
  await page.click(notificationTab);
  await page.waitFor(`${openInbox} && ${q(notificationTab)}?.getAttribute('aria-current') === 'page'`, '#608 valid session selects Inbox');
  await page.click('#bottom-navigation a[href="/me"]');
  // The account shell mounts Logout before the profile and verified email reads
  // finish. Measure the same settled settings layout on both sides of dispatch.
  await openSettings(page);
  await page.waitFor(`${DARK_LARGE_COMPACT} && ${q('#sign-out')} && ${q('#page-appearance')} &&
    ${q('#account-management-link')} && !document.querySelector('.vk-account-hero .vk-pending-read')`,
    'member preferences and public address have settled after leaving Inbox');
  const logoutPath = '/api/v1/auth/session';
  const logoutRequests = captureRequest(page, 'DELETE', logoutPath);
  const logoutResponse = await holdAnswer(page, 'DELETE', logoutPath);
  const logout = await snapshotAuthAction(page, '#sign-out');
  check(await page.eval("document.querySelector('#sign-out').classList.contains('vk-ui-button--text')"),
    '#625 Settings offers Text Logout');
  await page.click('#sign-out');
  check(await logoutResponse.held() === 204, 'real 204 confirms logout');
  await checkAuthPending(page, check, '#sign-out', logout, 'logout', 'Đăng xuất', 'sign-out');
  await page.key('Space');
  check(logoutRequests.count() === 1, '#625 click then Space during pending sends one logout');
  await logoutResponse.finish();
  logoutRequests.close();
  await page.waitFor(guestTabs, '#608 confirmed logout restores exactly the three public destinations');
  const revoked = await notificationGateway(page, beforeLogout.notification_scope);
  check(revoked.current.status === 401 && revoked.current.noStore, '#608 the real Gateway fences the scope after logout');
  await page.goto(base + '/notifications');
  await page.waitFor(`${openInbox} && ${guestTabs} && ${q('main a[href="/"] > svg[data-icon=explore-outline]')}`,
    '#608 anonymous direct Inbox uses the shared NotFound link with leading Explore');
  await page.viewport(desktop.width, desktop.height);
  await openAccount(page, base, 'anonymous');
  await loginCredentials(page, registrationEmail, SECRET_A.trim());
  await checkSubmitFeedback(page, check, LOGIN, LOGIN + '-email', LOGIN_URL, 401, registrationEmail);
  const readbacks = captureRequest(page, 'GET', '/api/v1/auth/session');
  await page.click(LOGIN + '-submit');
  await page.waitFor(contains('Email hoặc mật khẩu không đúng'), 'AC-06 invalid credentials');
  check(readbacks.count() === 0 && await page.eval(`!${contains('Phiên đăng nhập đã kết thúc')} &&
    ${q(LOGIN + '-email')}.value === ${JSON.stringify(registrationEmail)} &&
    ${q(LOGIN + '-password')}.value === '' &&
    document.activeElement === ${q(LOGIN + '-password')}`),
    'AC-06 401 keeps email, clears password, focuses password, no session refresh, spaces were significant');
  readbacks.close();
  await page.eval(`${q(LOGIN + '-email')}.value = ''; ${q(LOGIN + '-password')}.value = ''`);
  await matrix(page, 'invalid-credentials', LOGIN, check);
  await loginCredentials(page, registrationEmail, SECRET_A);
  const unavailableLogin = await fabricate(page, 'POST', LOGIN_URL, 503, { error: { code: 'dependency_unavailable' } });
  await page.click(LOGIN + '-submit');
  await unavailableLogin();
  await page.waitFor(`${q('#password-login-retry')} && ${q('#password-login-retry')}.getAttribute('aria-disabled') !== 'true' &&
    ${q(LOGIN + '-email')}.value === ${JSON.stringify(registrationEmail)}`, 'AC-06 503 keeps email through session readback');
  await page.click('#password-login-retry');
  await page.waitFor(`!${q('#password-login-retry')} && ${q(LOGIN + '-submit')}.getAttribute('aria-disabled') !== 'true'`,
    'AC-06 an explicit retry is possible');
  await loginCredentials(page, registrationEmail, SECRET_A);
  const noWait = await fabricate(page, 'POST', LOGIN_URL, 429, { error: { code: 'rate_limited' } });
  await page.click(LOGIN + '-submit');
  await noWait();
  await page.waitFor(`${contains('Có quá nhiều yêu cầu.')} && !${q(LOGIN + ' [aria-live=off].vk-account-error')} &&
    ${q(LOGIN + '-submit')}.getAttribute('aria-disabled') !== 'true'`, 'AC-06 429 without Retry-After invents no countdown');
  const throttled = await fabricate(page, 'POST', LOGIN_URL, 429,
    { error: { code: 'rate_limited', message: 'fixture' } }, [{ name: 'Retry-After', value: '8' }]);
  await page.click(LOGIN + '-submit');
  await throttled();
  await page.waitFor(`${contains('Có quá nhiều yêu cầu. Hãy thử lại sau')} &&
    ${q(LOGIN + '-submit')}.getAttribute('aria-describedby') === 'password-login-cooldown' &&
    !${q(LOGIN + '-submit-note')}`, 'AC-06 password retry-after feedback');
  check(await page.eval(`${q(LOGIN + '-submit')}.getAttribute('aria-disabled') === 'true'`), '429 disables the password action during Retry-After');
  await page.eval(`window.loginAlert = ${q(LOGIN + ' [role=alert]')};
    window.initialCountdown = ${q(LOGIN + ' [aria-live=off].vk-account-error')}.textContent`);
  await page.waitFor(`${q(LOGIN + ' [aria-live=off].vk-account-error')}?.textContent !== window.initialCountdown &&
    ${q(LOGIN + ' [aria-live=off].vk-account-error')}?.textContent.includes('giây')`, 'AC-06 the visible countdown ticks');
  check(await page.eval(`window.loginAlert?.textContent === 'Có quá nhiều yêu cầu.' &&
    window.loginAlert === ${q(LOGIN + ' [role=alert]')} && document.querySelectorAll('#password-login [role=alert]').length === 1`),
    'AC-06 countdown leaves the single announcement intact');
  await page.eval('delete window.loginAlert; delete window.initialCountdown');
  await matrix(page, 'cooldown', LOGIN, check);
  await page.waitFor(`${q(LOGIN + '-submit')}.getAttribute('aria-disabled') !== 'true' &&
    !${q('#password-login-cooldown')} && !${q(LOGIN + '-submit')}.hasAttribute('aria-describedby')`,
    'password cooldown elapsed and its description is gone');
  // A stale form may not update the replacement form; the late Set-Cookie still has to be read.
  await page.goto(base + '/desk');
  await page.waitFor(q('#desk-sign-in'), 'returning guest at the Desk');
  await page.click('#desk-sign-in');
  await page.waitFor(`location.pathname === '/me' && ${q(LOGIN)}`, 'F-06 returning guest opens contextual sign-in');
  await loginCredentials(page, registrationEmail, SECRET_A);
  const late = await holdAnswer(page, 'POST', LOGIN_URL);
  await page.click(LOGIN + '-submit');
  check(await late.held() === 200, 'real NFC login matches NFD registration');
  await page.click('#use-email-code');
  await page.waitFor(q('#sign-in-address'), 'switch to email while password login is in flight');
  check(await page.eval(`!${q(LOGIN + '-password')} && ${q('#sign-in-send')}.getAttribute('aria-disabled') === 'true'`),
    'switch removes the password and keeps the single auth lane occupied');
  await late.finish();
  await page.waitFor(`location.pathname === '/desk' && ${q('#create-draft')} && !${q('#sign-in-email')}`,
    'F-06 late real cookie makes the Desk available and returns to it');
  const returnedA = (await account(page)).body;
  const replaced = await notificationGateway(page, returnedA.notification_scope, beforeLogout.notification_scope);
  check(returnedA.notification_scope !== beforeLogout.notification_scope &&
    [200, 503].includes(replaced.current.status) && replaced.earlier.status === 401 && replaced.earlier.noStore,
    '#608 the real Gateway rejects the earlier scope even after re-login to the same principal');
  check(returnedA.principal_id === A.principal_id && returnedA.display_name === penA &&
    (bodyText(await page.draft(draftA))).endsWith(DRAFT_TEXT), 'password returns to the same principal, pen name and stored draft');

  console.log('Auth password: read-only verified email and OTP continuity:');
  await accountManagement(page, base, check, registrationEmail);
  await privacyNavigation(page, { base, check, mode: 'ssr' });
  const binding = await read(page, '/api/v1/auth/email');
  check(binding.status === 200 && binding.cache === 'no-store' && binding.data.verified_email === registrationEmail &&
    binding.data.principal_id === A.principal_id, 'private email is bound to the signed-in principal');
  await signOut(page, base);
  const draftsBeforePrompt = authorFixtureSql('SELECT count(*) FROM working_drafts');
  await guestWriting(page, base, check, { viaIndex: true });
  await signIn(page, ctx, registrationEmail, { after: EDITOR_READY });
  await writingReady(page, check, 'email OTP');
  await writingBack(page, check, true);
  check(authorFixtureSql('SELECT count(*) FROM working_drafts') === draftsBeforePrompt,
    '#1522 filtered index → Nét → sign-in → empty editor → Back creates no draft');
  await openAccount(page, base, 'active');
  check((await account(page)).body.principal_id === A.principal_id && (bodyText(await page.draft(draftA))).endsWith(DRAFT_TEXT) &&
    await page.eval(`!${q('#pen-name-form')}`), '#327/#329 sign-in with the registration mailbox returns to the same writer and saved draft, without onboarding');

  console.log('Auth password: account B retains its verified mailbox and drafts:');
  const { browserContextId } = await page.cdp.send('Target.createBrowserContext', { disposeOnDetach: false });
  const other = await openPage(browserContextId);
  await guestWriting(other, base, check);
  await other.click('#use-registration');
  await registrationProof(other, args.outbox, email, ctx.seen);
  await registrationPassword(other, SECRET_B);
  await other.click(REGISTER + '-submit');
  await other.waitFor(q('#pen-name'), 'registration requests a pen name');
  await fill(other, '#pen-name', penB);
  await other.click('#pen-name-save');
  await writingReady(other, check, 'registration and pen name');
  await writingBack(other, check);
  const B = (await account(other)).body;
  const wrongAccount = await notificationGateway(other, B.notification_scope, returnedA.notification_scope);
  check([200, 503].includes(wrongAccount.current.status) && wrongAccount.earlier.status === 401 && wrongAccount.earlier.noStore,
    '#608 the real Gateway rejects account A scope under account B cookie');
  const draftB = await createDraft(other, '[Mẫu] Nháp của tài khoản mã email');
  await deskSessionChain(page, { base, check, openPage, other, principalB: B.principal_id,
    titleA: '[Mẫu] Nháp tạo sau đăng ký', titleB: '[Mẫu] Nháp của tài khoản mã email' });
  await openAccount(other, base, 'active');
  await checkRetiredSettings(other, check);
  await openManagement(other);
  await other.waitFor(`${q('#account-email')}?.textContent.includes(${JSON.stringify(email)})`, 'verified mailbox of B');
  await leaveManagement(other);
  check((await signOut(other, base)).includes(204), 'account B signs out');
  await signIn(other, ctx, email);
  const returnedB = (await account(other)).body;
  check(returnedB.principal_id === B.principal_id && returnedB.display_name === penB &&
    (bodyText(await other.draft(draftB))).endsWith(DRAFT_TEXT) &&
    (await read(other, `/api/v1/drafts/${draftA}`)).status === 404,
    'email sign-in reads the prior draft of the email account; another principal’s draft remains inaccessible');

  const switchActor = async (actor, control = page, standing = 'active') => {
    await openAccount(control, base, standing);
    if (standing === 'active') await signOut(control, base);
    if (actor === 'guest') return;
    await loginCredentials(control, actor === 'a' ? registrationEmail : email, actor === 'a' ? SECRET_A : SECRET_B);
    await control.click(LOGIN + '-submit');
    await control.waitFor(`${STANDING} === 'active'`, 'replacement cookie confirmed');
  };
  await memberAppearance(page, {
    base, check, openPage, other, registrationEmail, principalA: A.principal_id, principalB: B.principal_id,
  });
  await withJourneyTabs(page.cdp, openPage, tabs => authorFollows(page, other, {
    base, openPage: tabs, check, holdAnswer, textContrast, switchActor, chooseAppearance,
    loginFromFollow: async target => {
      await loginCredentials(target, registrationEmail, SECRET_A);
      await target.click(LOGIN + '-submit');
    },
  }));
  await withJourneyTabs(page.cdp, openPage, tabs => followingFeed(page, other, {
    base, openPage: tabs, check, holdAnswer, switchActor, textContrast,
  }));
  await withJourneyTabs(page.cdp, openPage, tabs => authorProfiles(page, other, {
    base, openPage: tabs, check, holdAnswer, textContrast, switchActor,
  }));
  await withJourneyTabs(page.cdp, openPage, tabs => authorHandles(page, {
    base, openPage: tabs, check, holdAnswer, textContrast,
  }));

  console.log('Auth password: tab switch invalidates the prior form:');
  const tab = await openPage();
  await openAccount(tab, base, 'active');
  await signOut(page, base);
  await tab.waitFor(`${STANDING} === 'anonymous' && ${q(LOGIN)}`, 'tab sees confirmed logout');
  await loginCredentials(tab, 'old-mode@example.test', 'temporary browser fixture');
  await guestWriting(page, base, check);
  await loginCredentials(page, registrationEmail, SECRET_A);
  await page.click(LOGIN + '-submit');
  await tab.waitFor(`${STANDING} === 'active' && !${q(LOGIN + '-password')}`, 'same principal, fresh cookie, prior login form gone');
  await writingReady(page, check, 'password');
  await writingBack(page, check);
  await openAccount(page, base, 'active');
  await page.waitFor(`${STANDING} === 'active' && ${q('#settings-link')}`, 'signing-in tab has confirmed the account');
  check((await account(tab)).body.principal_id === A.principal_id, 'server confirms the same principal after the cross-tab round trip');

  console.log('Auth password: a lost registration ACK does not imply the account was not created:');
  await signOut(page, base);
  const lostLogin = await holdAnswer(page, 'POST', LOGIN_URL);
  const loginLoss = captureRequest(page, 'POST', LOGIN_URL);
  await loginCredentials(page, registrationEmail, SECRET_A);
  const login = await snapshotAuthAction(page, LOGIN + '-submit');
  await page.click(LOGIN + '-submit');
  check(await lostLogin.held() === 200, 'the server issued a session before the login ACK is lost');
  await checkAuthPending(page, check, LOGIN + '-submit', login, null, 'Đăng nhập', 'password-login-submit');
  await page.key('Enter');
  await lostLogin.finish(true);
  await page.waitFor(`${STANDING} === 'active' || (${q('#password-login-retry')} && ${q('#password-login-retry')}.getAttribute('aria-disabled') !== 'true')`, 'login readback finished');
  const actual = (await read(page, '/api/v1/auth/session')).data;
  check(loginLoss.count() === 1 && (actual.state === 'active' && actual.principal_id === A.principal_id ||
    actual.state === 'anonymous' && await page.eval(`${q('#password-login-retry')}.getAttribute('aria-disabled') !== 'true'`)),
    'lost login ACK follows the actual cookie and never replays the mutation');
  loginLoss.close();
  if (actual.state === 'active') await signOut(page, base);
  await page.click('#use-registration');
  const occupiedCode = await registrationChallenge(page, args.outbox, registrationEmail, ctx.seen);
  await fill(page, '#registration-code', occupiedCode);
  const occupied = await holdAnswer(page, 'POST', `${API}/register/verify`);
  await page.click(REGISTER_VERIFY + '-submit');
  check(await occupied.held() === 409, 'Stage 2 valid OTP for an already-registered email returns 409 after mailbox ownership is proved');
  await occupied.finish();
  await page.waitFor(`${q('#registration-already-registered')} && ${q('#registration-existing-login')} && ${q('#registration-use-email-code')}`,
    'occupied mailbox guides user to sign in after OTP verification');
  check((await read(page, '/api/v1/auth/session')).data.state === 'anonymous',
    'occupied mailbox refusal grants no session');
  check(await page.eval(`!${q('#use-password')} && document.activeElement?.id === 'registration-existing-login'`),
    'occupied mailbox focuses one login action without a duplicate switch');
  await page.click('#registration-existing-login');
  await occupiedDuringSetup(page, check);
  await page.click('#use-registration');
  // Stage 3 in-place re-verification when the 30-minute registration session expires.
  const reverifyEmail = 'reverify@example.test';
  await registrationProof(page, args.outbox, reverifyEmail, ctx.seen);
  await registrationPassword(page, SECRET_B);
  await page.send('Network.deleteCookies', { name: regSessionCookie, url: base });
  const expiredSubmit = await holdAnswer(page, 'POST', `${API}/register`);
  await page.click(REGISTER + '-submit');
  check(await expiredSubmit.held() === 409, 'expired registration session returns 409 registration_session_expired');
  await expiredSubmit.finish();
  await page.waitFor(`${q('#registration-reverify')} && ${q('#registration-reverify-send')}`,
    'Stage 3 opens inline re-verification panel without leaving the form');
  check(await page.eval(`${q(REGISTER + '-password')}.value === ${JSON.stringify(SECRET_B)} &&
    ${q('#registration-reverify')}.innerText.includes('Thông tin vừa nhập vẫn được giữ') &&
    ${q('#registration-reverify')}.innerText.includes('r***@example.test')`),
    'Stage 3 inline re-verification preserves typed password in memory and masks the email');
  await page.click('#registration-reverify-send');
  await page.waitFor(q('#registration-reverify-code'), 'inline re-verification opens OTP field');
  await checkOtpUnderline(page, check, '#registration-reverify-code');
  const freshCode = await mailedCode(args.outbox, reverifyEmail, ctx.seen);
  await fill(page, '#registration-reverify-code', freshCode);
  const autoRegister = captureRequest(page, 'POST', `${API}/register`);
  await page.eval(`${q('#registration-reverify-code')}.focus()`);
  await page.key('Enter');
  await page.waitFor(`!${q('#registration-reverify')} && ${q('#registration-reverified')} &&
    document.activeElement?.id === 'password-register-submit'`,
    'successful inline re-verification closes panel and returns focus to Tạo tài khoản');
  check(autoRegister.count() === 0 && await page.eval(`${q(REGISTER + '-password')}.value === ${JSON.stringify(SECRET_B)}`) &&
    (await read(page, '/api/v1/auth/session')).data.state === 'anonymous',
    'inline re-verification does NOT auto-submit account creation and preserves typed password');
  autoRegister.close();
  const revoke = await holdAnswer(page, 'DELETE', API + '/register/session');
  await page.click('#registration-back');
  check(await revoke.held() === 204 && await page.eval(`!${q('#registration-address')} &&
    ${q(REGISTER + '-password')}.value === ${JSON.stringify(SECRET_B)} &&
    ${q(REGISTER + '-submit')}.getAttribute('aria-disabled') === 'true'`),
    'changing email waits for revocation before unmounting credentials');
  await revoke.finish(true);
  await page.waitFor(q('#registration-revoke-error'), 'lost revoke ACK offers retry');
  check(await page.eval(`${q(REGISTER + '-password')}.value === ${JSON.stringify(SECRET_B)}`),
    'failed revocation preserves input');
  await page.click('#registration-back');
  await page.waitFor(q('#registration-address'), 'changing email from Stage 3 returns to Stage 1');
  check(!(await cookies(page, base))[regSessionCookie], 'revocation retry clears the registration cookie');
  // AC-02: legacy-username compatibility sign-in via the Email field without any UI hint.
  const legacyEmail = 'legacy-compat@example.test';
  const legacyUser = 'banviet.legacy';
  await registrationProof(page, args.outbox, legacyEmail, ctx.seen);
  const legacyRegisterStatus = await page.eval(`fetch('${API}/register', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ email: ${JSON.stringify(legacyEmail)}, username: ${JSON.stringify(legacyUser)}, password: ${JSON.stringify(SECRET_A)} })
  }).then(r => r.status)`);
  check(legacyRegisterStatus === 200, 'AC-02 legacy account seeded via deprecated username API');
  await openAccount(page, base, 'needs_principal');
  await signOut(page, base);
  await page.waitFor(q(LOGIN + '-email'), 'AC-02 back on login');
  check(await page.eval(`!${q(LOGIN)}.innerText.toLowerCase().includes('tên đăng nhập')`),
    'AC-02 login form contains no legacy username hint');
  // The compatibility case and lost-ACK recovery are separate from the many
  // profile journeys above. Start a fresh password-login window in this scratch
  // App only, keeping the real limit and every other bucket unchanged.
  const previousLogins = authorFixtureSql(`
    WITH prior AS (DELETE FROM auth_rate_limits WHERE bucket = 'password.login' RETURNING hits)
    SELECT COALESCE(sum(hits), 0) FROM prior`);
  check(Number(previousLogins) > 0, `AC-02 separate scratch login window after ${previousLogins} earlier attempts`);
  await loginCredentials(page, legacyUser, SECRET_A);
  await page.click(LOGIN + '-submit');
  await page.waitFor(`${STANDING} === 'needs_principal'`, 'AC-02 legacy username still signs in via Email field');
  check(authorFixtureSql("SELECT sum(hits) FROM auth_rate_limits WHERE bucket = 'password.login'") === '1',
    'AC-02 legacy sign-in sends one real request');
  await signOut(page, base);
  await page.click('#use-registration');
  const lostEmail = 'lost-ack@example.test';
  await registrationProof(page, args.outbox, lostEmail, ctx.seen);
  await registrationPassword(page, SECRET_A);
  const loss = captureRequest(page, 'POST', `${API}/register`);
  const lostRegister = await holdAnswer(page, 'POST', `${API}/register`);
  await page.click(REGISTER + '-submit');
  const status = await lostRegister.held();
  check(status === 200, `registration reached a real successful commit (HTTP ${status})`);
  // Chrome can install Set-Cookie while CDP still holds the response. Failing it wakes
  // the automatic session read immediately, so establish the no-cookie case first.
  const registrationChecks = captureRequest(page, 'GET', '/api/v1/auth/session');
  await page.send('Network.deleteCookies', { name: sessionCookie, url: base });
  check(!(await cookies(page, base))[sessionCookie] && registrationChecks.count() === 0,
    'registration response still paused with no session cookie before readback');
  await lostRegister.finish(true);
  await page.waitFor(contains('Tài khoản có thể đã được tạo'), 'uncertain registration guidance');
  await page.waitFor(`${q('#password-check-session')}.getAttribute('aria-busy') !== 'true'`, 'session readback settled');
  check(registrationChecks.count() > 0 && await page.eval(`${STANDING} === 'anonymous'`),
    'automatic session readback after the lost registration ACK keeps the guest form');
  const readback = await read(page, '/api/v1/auth/session');
  check(readback.data.state === 'anonymous', 'lost ACK without cookie: readback still says guest');
  const beforeExplicitCheck = registrationChecks.count();
  await page.click('#password-check-session');
  await page.waitFor(`${q('#password-check-session')}.getAttribute('aria-busy') !== 'true'`, 'explicit readback settled');
  check(registrationChecks.count() > beforeExplicitCheck && await page.eval(`${STANDING} === 'anonymous'`),
    'explicit check reads the session again and keeps the guest form');
  registrationChecks.close();
  check(loss.count() === 1 && await page.eval(`${q(REGISTER + '-submit')}.getAttribute('aria-disabled') === 'true' &&
    ${q(REGISTER + '-password')}.value === ''`),
    'uncertain registration clears password and never replays the commit');
  loss.close();
  await page.click('#use-password');
  await page.waitFor(q(LOGIN), 'back to login');
  check(await page.eval(`${q(LOGIN + '-password')}.value === '' && ${q(LOGIN + '-password')}.type === 'password'`),
    'switching flow forgets the password and starts hidden');
  await loginCredentials(page, lostEmail, SECRET_A);
  const recoveredLogin = await holdAnswer(page, 'POST', LOGIN_URL);
  await page.click(LOGIN + '-submit');
  const recoveredStatus = await recoveredLogin.held();
  await recoveredLogin.finish();
  check(recoveredStatus === 200, `explicit login after lost registration ACK (HTTP ${recoveredStatus})`);
  await page.waitFor(`${STANDING} === 'needs_principal'`, 'explicit login recovers committed registration');
  check((await read(page, '/api/v1/auth/session')).data.principal_id === undefined, 'unbound session never becomes an active principal');
  check(await page.eval(`(() => {
    const store = JSON.stringify([Object.entries(localStorage), Object.entries(sessionStorage)]);
    return !store.includes(${JSON.stringify(SECRET_A)}) && !store.includes(${JSON.stringify(lostEmail)}) &&
      !document.cookie.includes('vink_s') && !location.search && !location.hash;
  })()`), 'no test credentials in script-visible cookies, storage or the URL');
  check(other.errors.length === 0 && tab.errors.length === 0, 'no console exceptions in the extra password tabs');
  await setPenName(page, 'Tài khoản thử bước hai');
  await writingFactor(page, base, check, lostEmail, SECRET_A);
}

// Use native Tab, including the reverse path back to the method buttons.
// scrollWidth alone misses a negative start margin and the painted outline.
async function deletionKeyboard(page, check, stops, scene, forced = false) {
  await page.eval(`${q('#account-deletion-dialog-title')}.focus()`);
  for (const shift of [false, true]) {
    for (const id of shift ? stops.slice(0, -1).reverse() : stops) {
      await page.key('Tab', shift ? 8 : 0);
      check(await page.eval(`document.activeElement?.id === ${JSON.stringify(id)} &&
        ${q('#account-deletion-dialog')}.contains(document.activeElement)`),
        `${scene} ${shift ? 'Shift+Tab' : 'Tab'} reaches ${id}`);
    }
  }
  check(await page.eval(`(() => {
    const el = document.activeElement, style = getComputedStyle(el);
    const ring = parseFloat(style.outlineWidth) + parseFloat(style.outlineOffset);
    const r = el.getBoundingClientRect(), box = el.closest('.vk-ui-dialog__panel').getBoundingClientRect();
    return matchMedia('(forced-colors: active)').matches === ${forced} &&
      el.matches(':focus-visible') && ring > 0 && r.left - ring >= box.left && r.right + ring <= box.right;
  })()`), `${scene} the first method and its visible focus ring fit inside the modal`);
}

async function deletionLayout(page, check, guest) {
  const stops = ['account-delete-with-password', 'account-delete-with-email'];
  if (guest) stops.push('account-delete-password-email');
  stops.push('account-delete-password', 'account-delete-password-reveal', 'confirm-account-deletion-password', 'cancel-account-deletion');
  const state = guest ? 'guest' : 'member';
  const [w, h, font] = await page.eval('[innerWidth, innerHeight, document.documentElement.style.fontSize]');
  try {
    for (const width of [320, 390, 834, 1280, 1440]) for (const theme of ['light', 'dark']) {
      await page.viewport(width, 900);
      await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: theme }] });
      for (const scale of [100, 200]) {
        const scene = `delete-${state}-${width}-${theme}-${scale}`;
        await page.eval(`document.documentElement.style.fontSize = '${scale}%'`);
        await page.waitFor(APPEARANCE_SETTLED, 'deletion appearance settles');
        check(await page.eval(`(() => {
          const form = document.querySelector('#account-deletion-dialog');
          return form.scrollWidth <= form.clientWidth + 1 && document.documentElement.scrollWidth <= innerWidth + 1 &&
            [...form.querySelectorAll('button,input')].every(el => {
              const r = el.getBoundingClientRect();
              return r.width > 0 && r.height > 0 && r.left >= -1 && r.right <= innerWidth + 1 &&
                (el.tagName === 'INPUT' || el.scrollWidth <= el.clientWidth + 1);
            });
        })()`), `AC-08 ${scene} fields and actions fit`);
        if (scale === 200) {
          if (width === 320) {
            await deletionKeyboard(page, check, stops, scene);
            const scheme = { name: 'prefers-color-scheme', value: theme };
            await page.send('Emulation.setEmulatedMedia', { features: [scheme, { name: 'forced-colors', value: 'active' }] });
            await deletionKeyboard(page, check, stops, scene + '-forced', true);
            await page.capture(scene + '-forced', {
              scenario: 'account-deletion', textScale: scale, textScaleLane: 'dom-override-geometry-only',
              requiredTargets: ['#account-delete-with-password'], emulatedColorScheme: theme,
              boundary: 'native Identity + App + scratch PostgreSQL',
            });
            await page.send('Emulation.setEmulatedMedia', { features: [scheme] });
          } else {
            await checkKeyboardPath(page, check, stops, scene);
          }
        }
        if (scale === 200 || width === 390) {
          // Enlarged text can scroll the popup. Capture the proof itself.
          const fields = ['#account-delete-password', '#confirm-account-deletion-password'];
          if (guest) fields.unshift('#account-delete-password-email');
          const visible = await page.eval(`(() => {
            document.querySelector('#account-delete-password').scrollIntoView({ block: 'center', behavior: 'instant' });
            return ${JSON.stringify(fields)}.every(selector => {
              const el = document.querySelector(selector);
              const r = el.getBoundingClientRect();
              return r.top >= 0 && r.bottom <= innerHeight + 1 &&
                el.contains(document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2));
            });
          })()`);
          check(visible, `AC-08 ${scene} deletion fields and submit are visible in the popup`);
          await page.capture(scene, {
            scenario: 'account-deletion', textScale: scale, requiredTargets: fields,
            textScaleLane: scale === 100 ? 'default-100' : 'dom-override-geometry-only',
            boundary: 'native Identity + App + scratch PostgreSQL', emulatedColorScheme: theme,
          });
        }
      }
    }
  } finally {
    await page.send('Emulation.setEmulatedMedia', { features: [] });
    await page.eval(`document.documentElement.style.fontSize = ${JSON.stringify(font)}`);
    await page.viewport(w, h);
  }
}

// The proof is a modal popup: one tonal trigger opens it, and only Hủy or Escape leaves it.
async function deletionPopup(page, check) {
  const opened = `${q('#account-deletion-dialog')}.matches(':modal')`;
  check(await page.eval(`(() => {
    const open = ${q('#open-account-deletion')}, cancel = ${q('#cancel-account-deletion')};
    return ${opened} && open.classList.contains('vk-ui-button--tonal') && Boolean(open.querySelector('.vk-ui-icon[data-icon=warning]')) &&
      open.getAttribute('aria-haspopup') === 'dialog' && cancel.classList.contains('vk-ui-button--tonal') &&
      ${q('#account-delete-password-email')}.closest('.vk-ui-field--underline')?.querySelector('[data-icon=mail]') &&
      ${q('#account-delete-password')}.closest('.vk-ui-field--underline')?.querySelector('[data-icon=lock-outline]') &&
      ${q('#confirm-account-deletion-password')}.classList.contains('vk-ui-button--danger') &&
      ${q('#account-delete-with-password')}.classList.contains('vk-ui-button--text') &&
      ${q('#account-delete-with-email')}.classList.contains('vk-ui-button--text');
  })()`), 'a tonal trigger with a warning icon opens the deletion popup');
  await fill(page, '#account-delete-password', 'giu-lai-khi-bam-ngoai');
  for (const type of ['mousePressed', 'mouseReleased']) {
    await page.send('Input.dispatchMouseEvent', { type, x: 4, y: 4, button: 'left', clickCount: 1 });
  }
  check(await page.eval(`${opened} && ${q('#account-delete-password')}.value === 'giu-lai-khi-bam-ngoai'`),
    'an outside click keeps the deletion popup and its input');
  await page.key('Escape');
  await page.waitFor(`!${q('#delete-account-form')} && !${opened} && document.activeElement?.id === 'open-account-deletion'`,
    'Escape closes the deletion popup and restores focus');
  await page.click('#open-account-deletion');
  await page.waitFor(`document.activeElement?.id === 'account-deletion-dialog-title' && ${q('#account-delete-password')}?.value === ''`,
    'the reopened deletion popup starts empty');
}

const deletionResultFocus = `!${q('#account-deletion-dialog')}.open &&
  ${q('#account-deletion-result')} === document.activeElement`;
const deletionConfirm = '/api/v1/auth/account-deletion/confirm';
const deletionStatus = '/api/v1/auth/account-deletion/status';

async function deletionSessionChange(page, check, base, bCookie, bId, email) {
  const path = '/api/v1/auth/session';
  const password = q('#account-delete-password');
  const aCookie = (await cookies(page, base))[sessionCookie];
  const posts = captureRequest(page, 'POST', deletionConfirm);
  await fill(page, '#account-delete-password', 'keep-on-focus');
  const focus = await holdAnswer(page, 'GET', path);
  await page.eval("window.dispatchEvent(new Event('focus'))");
  check(await focus.held() === 200 && await page.eval(`!${password}.disabled && ${password}.value === 'keep-on-focus'`),
    'ordinary tab focus keeps the field editable during the GET');
  await focus.finish(false, true);
  check(await page.eval(`${password}.value === 'keep-on-focus'`), 'ordinary focus preserves input after readback');

  const blocked = await holdAnswer(page, 'GET', path);
  await page.eval("window.dispatchEvent(new Event('focus'))");
  check(await blocked.held() === 200, '#1503 a real session check blocks dispatch');
  await page.eval(`${password}.form.requestSubmit()`);
  await blocked.finish(false, true);
  check(posts.count() === 0 && await page.eval(`!${q('#account-deletion-result')} && ${password}.value === ''`),
    '#1503 blocked submit created no confirmation or result');

  await setSession(page, bCookie, base);
  const delayed = await holdAnswer(page, 'GET', path);
  await announce(page);
  check(await delayed.held() === 200, 'held the real session response for B');
  await page.waitFor(`${password}?.disabled && ${password}.value === '' &&
    ${q('#confirm-account-deletion-password')}.getAttribute('aria-disabled') === 'true'`,
    'A → B clears and locks before B is known');
  await page.send('Input.insertText', { text: 'cannot-enter' });
  await delayed.finish(false, true);
  await page.waitFor(`${password} && !${password}.disabled && ${password}.value === ''`, 'B starts empty');
  check((await read(page, path)).data.principal_id === bId, 'B has a different real session');

  await page.click('#account-delete-with-email');
  await fill(page, '#account-delete-email', email);
  await page.click('#send-account-deletion-code');
  await page.waitFor(q('#account-delete-code'), 'B can start an email challenge');
  await fill(page, '#account-delete-code', '123456');
  await setSession(page, aCookie, base);
  const outage = await fabricate(page, 'GET', path, 503, { error: { code: 'dependency_unavailable' } });
  await announce(page);
  await outage();
  const retry = '#account-deletion-dialog #auth-session-retry';
  await page.waitFor(`${q('#account-deletion-dialog')}.matches(':modal') &&
    ${q(retry)}?.innerText.includes('Kiểm tra lại phiên') &&
    !${q('#account-delete-code')} && ${password}?.disabled && ${password}.value === ''`,
    '503 after a session signal discards the code and keeps retry inside the locked popup');
  await page.click(retry);
  await page.waitFor(`!${q(retry)} && ${password} && !${password}.disabled && ${password}.value === '' &&
    ${q('#confirm-account-deletion-password')}.dataset.state === 'enabled'`, 'retry re-enables empty input for A');
  check(posts.count() === 0, 'no deletion was submitted during either session change');
  posts.close();
}

// Lose a refusal: the server has no receipt and restart must not replay the proof.
async function deletionRestart(page, check) {
  const posts = captureRequest(page, 'POST', deletionConfirm);
  await fill(page, '#account-delete-password', 'mot-mat-khau-sai');
  const refused = await holdAnswer(page, 'POST', deletionConfirm);
  await page.click('#confirm-account-deletion-password');
  check(await refused.held() === 401, 'the wrong proof was refused before losing the response');
  await refused.finish(true);
  await page.waitFor(`${deletionResultFocus} && ${q('#check-account-deletion')}?.dataset.state === 'enabled'`,
    'lost refusal also gives the user a lookup');
  await page.click('#check-account-deletion');
  await page.waitFor(q('#restart-account-deletion'), 'no receipt offers restart');
  await page.click('#restart-account-deletion');
  await page.waitFor(`!${q('#account-deletion-result')} && !${q('#check-account-deletion')} &&
    document.activeElement?.id === 'open-account-deletion'`, 'restart clears only the lookup and focuses the opener');
  await page.click('#open-account-deletion');
  await page.waitFor(`${q('#account-delete-password')}?.value === ''`, 'restart opens a fresh form');
  check(posts.count() === 1, 'restart did not resubmit the confirmation');
  posts.close();
}

// Drop a real 202 after Identity commits, then query the same operation as B and as a guest.
async function deletionLostAnswer(page, check, base, bCookie) {
  const posts = captureRequest(page, 'POST', deletionConfirm);
  const reads = captureRequest(page, 'POST', deletionStatus);
  const answer = await holdAnswer(page, 'POST', deletionConfirm);
  await page.click('#confirm-account-deletion-password');
  check(await answer.held() === 202, 'Identity accepted the deletion while App rolled back');
  await answer.finish(true);
  await page.waitFor(`${STANDING} === 'anonymous' && ${deletionResultFocus} && ${contains('Chưa nhận được kết quả xóa tài khoản')}`,
    'the lost ACK closes the popup and focuses the uncertain result');
  await setSession(page, bCookie, base);
  await announce(page);
  await page.waitFor(`${STANDING} === 'active' && ${q('#check-account-deletion')}?.dataset.state === 'enabled'`,
    'the receipt remains available after B signs in');
  const conflict = await holdAnswer(page, 'POST', deletionStatus);
  await page.click('#check-account-deletion');
  check(await conflict.held() === 409, 'the real status endpoint cannot match A’s operation to B');
  await conflict.finish(false, true);
  await page.waitFor(`!${q('#account-deletion-dialog')}.open && !${q('#delete-account-form')} &&
    ${q('#account-deletion-result')}?.innerText === 'Vink chưa tìm thấy yêu cầu xóa này.' &&
    ${q('#check-account-deletion')}?.innerText.includes('Kiểm tra kết quả') &&
    ${q('#restart-account-deletion')}?.innerText.includes('Bắt đầu lại')`,
    '409 preserves the lookup and offers an explicit restart without reopening');
  await page.send('Network.deleteCookies', { name: sessionCookie, url: base });
  await announce(page);
  await page.waitFor(`${STANDING} === 'anonymous' && ${q('#check-account-deletion')}?.dataset.state === 'enabled'`,
    'the guest may retry the same operation');
  await page.click('#check-account-deletion');
  await page.waitFor(`${deletionResultFocus} && ${contains('Yêu cầu đã được tiếp nhận')} && !${q('#restart-account-deletion')}`,
    'the original receipt resolves after the 409');
  check(posts.count() === 1 && reads.count() === 2, 'lost ACK → 409 → accepted issued one confirmation and two lookups');
  posts.close();
  reads.close();
}

// Compare only the operation field in memory. Never retain a request, proof or cookie.
function deletionTraffic(page) {
  const posts = captureRequest(page, 'POST', deletionConfirm);
  const reads = captureRequest(page, 'POST', deletionStatus);
  const id = { 1: ['operation_id', 'string'] };
  let operation;
  let matched = 0;
  const statuses = [];
  const listener = event => {
    if (event.sessionId !== page.sessionId) return;
    if (event.method === 'Network.responseReceived') {
      const { response } = event.params;
      if (new URL(response.url).pathname === deletionStatus) statuses.push(response.status);
    }
    if (event.method !== 'Network.requestWillBeSent') return;
    const { request } = event.params;
    if (request.method !== 'POST') return;
    const path = new URL(request.url).pathname;
    if (path === deletionConfirm) {
      const body = requestBody(request, { 1: ['proof', id], 2: ['proof', id] });
      operation = (body?.proof ?? body)?.operation_id;
    } else if (path === deletionStatus && operation && requestBody(request, id)?.operation_id === operation) {
      matched++;
    }
  };
  page.cdp.listeners.push(listener);
  return {
    matches: (...expected) => posts.count() === 1 && reads.count() === expected.length &&
      matched === expected.length && statuses.length === expected.length &&
      expected.every((status, i) => statuses[i] === status),
    close() {
      posts.close();
      reads.close();
      page.cdp.listeners = page.cdp.listeners.filter(item => item !== listener);
    },
  };
}

// The server has already answered. Change the real session while Chrome is still holding the ACK.
async function deletionInFlight(page, check, base, bCookie, bId, route, email, pen) {
  const aba = route === 'A → B → A';
  const guest = route === 'A → guest';
  const path = '/api/v1/auth/session';
  const aId = aba && (await read(page, path)).data.principal_id;
  const aCookie = aba && (await cookies(page, base))[sessionCookie];
  const traffic = deletionTraffic(page);
  const unknown = `${deletionResultFocus} && ${contains('Chưa nhận được kết quả xóa tài khoản')} &&
    !${q('#delete-account-form')} && !${q('#account-delete-password, #account-delete-code')} &&
    ${q('#check-account-deletion')}?.getAttribute('aria-disabled') === 'true'`;
  const conflict = `${q('#account-deletion-result')}?.innerText === 'Vink chưa tìm thấy yêu cầu xóa này.' &&
    ${q('#check-account-deletion')}?.dataset.state === 'enabled' && ${q('#restart-account-deletion')}`;
  const answer = await holdAnswer(page, 'POST', deletionConfirm);
  await page.click(guest ? '#confirm-account-deletion-code' : '#confirm-account-deletion-password');
  check(await answer.held() === (aba ? 401 : 200), `#1503 ${route} held a real confirmation response`);
  // A second submit event must not replace the admitted operation.
  if (!guest) await fill(page, '#account-delete-password', 'second-submit');
  await page.eval(`${q('#delete-account-form form')}.requestSubmit()`);
  if (guest) await page.send('Network.deleteCookies', { name: sessionCookie, url: base });
  else await setSession(page, bCookie, base);
  await announce(page);
  await page.waitFor(unknown, `#1503 ${route} immediately closes the dialog and focuses the uncertain result`);
  const current = (await read(page, path)).data;
  check(guest ? current.state === 'anonymous' : current.principal_id === bId, `#1503 ${route} switched session`);
  const noPreviousName = `!document.body.innerText.includes(${JSON.stringify(pen)})`;
  await page.waitFor(`${noPreviousName} && ${unknown}`, `#1503 ${route} shell cleared A before delivery`);
  if (aba) {
    await setSession(page, aCookie, base);
    await announce(page);
    check((await read(page, path)).data.principal_id === aId, '#1503 returned to A before the refusal');
  }
  check(traffic.matches() && await page.eval(unknown), `#1503 ${route} no replay or lookup while busy`);
  if (guest) {
    // A late 200 must not settle the result while the new session cannot be confirmed.
    await page.send('Network.setBlockedURLs', { urls: [base + path + '*'] });
    try {
      await answer.finish(false, true);
      await page.waitFor(`${q('#auth-session-retry')} && ${unknown}`, '#1503 stale success cannot bypass session recovery');
      check(traffic.matches(), '#1503 no status before session confirmation, even after the lane drains');
    } finally {
      await page.send('Network.setBlockedURLs', { urls: [] });
    }
    await page.click('#auth-session-retry');
  } else {
    await answer.finish(!aba, true);
  }
  if (!guest) {
    await page.waitFor(conflict, `#1503 ${route} real 409 keeps the lookup and restart actions`);
    check(traffic.matches(409), `#1503 ${route} one confirmation, one matching status 409`);
    check(await page.eval(`!${q('#delete-account-form')} && !${contains('Mật khẩu chưa đúng.')}`),
      `#1503 ${route} no stale form or refusal`);
    check(await page.eval(`!document.body.innerText.includes(${JSON.stringify(email)})`),
      `#1503 ${route} no address`);
    // After ABA the signed-in shell legitimately identifies A again. The result never does.
    check(await page.eval(`!${contains(pen)} && ${aba ? "!document.body.innerText.includes('Tác giả mới')" : noPreviousName}`),
      `#1503 ${route} no previous account in the shell or name in the result`);
    if (aba) {
      await page.click('#restart-account-deletion');
      await page.waitFor(`document.activeElement?.id === 'open-account-deletion'`, '#1503 restart restores focus');
      check(traffic.matches(409), '#1503 restart did not replay the refused confirmation');
      traffic.close();
      return;
    }
    await page.send('Network.deleteCookies', { name: sessionCookie, url: base });
    await announce(page);
    await page.waitFor(`${STANDING} === 'anonymous' && ${conflict}`, '#1503 guest can retry after 409');
    await page.click('#check-account-deletion');
  }
  await page.waitFor(`${deletionResultFocus} && ${contains('Tài khoản đã được xóa vĩnh viễn')}`,
    `#1503 ${route} the permitted lookup resolves the deletion`);
  check(guest ? traffic.matches(200) : traffic.matches(409, 200),
    `#1503 ${route} one confirmation, matching status ${guest ? '200' : '409 → 200'}`);
  traffic.close();
}

async function deletionRaces(page, openPage, check, args, bCookie, bId) {
  for (const guest of [false, true]) {
    const isolated = await page.cdp.send('Target.createBrowserContext');
    try {
      const tab = await openPage(isolated.browserContextId);
      const email = randomUUID() + '@example.test';
      const pen = guest ? 'Chuyển sang khách' : 'Đổi phiên khi xóa';
      const seen = new Set();
      await openAccount(tab, args.base, 'anonymous');
      await tab.click('#use-registration');
      await registrationProof(tab, args.outbox, email, seen);
      await registrationPassword(tab, SECRET_A);
      await tab.click(REGISTER + '-submit');
      await setPenName(tab, pen);
      await tab.goto(args.base + '/settings/account/delete');
      await tab.waitFor(`${STANDING} === 'active' && ${q('#open-account-deletion')}`, '#1503 signed-in deletion');
      await tab.click('#open-account-deletion');
      if (guest) {
        await tab.click('#account-delete-with-email');
        await fill(tab, '#account-delete-email', email);
        await tab.click('#send-account-deletion-code');
        await tab.waitFor(q('#account-delete-code'), '#1503 deletion code issued');
        await fill(tab, '#account-delete-code', await mailedCode(args.outbox, email, seen));
      } else {
        await fill(tab, '#account-delete-password', 'mot-mat-khau-sai');
        await deletionInFlight(tab, check, args.base, bCookie, bId, 'A → B → A', email, pen);
        await tab.click('#open-account-deletion');
        await fill(tab, '#account-delete-password', SECRET_A);
      }
      await deletionInFlight(tab, check, args.base, bCookie, bId, guest ? 'A → guest' : 'A → B', email, pen);
      await tab.reload();
      await tab.waitFor(`${STANDING} === 'anonymous' && ${q('#open-account-deletion')}`, '#1503 reload starts fresh');
      check(!tab.errors.length && await tab.eval(`!${q('#account-deletion-result')}`),
        '#1503 no script errors or receipt after reload');
    } finally {
      await page.cdp.send('Target.disposeBrowserContext', isolated);
    }
  }
  await page.send('Page.bringToFront');
}

export async function accountDeletion(page, { args, check, openPage }) {
  const { base } = args;
  const db = accountDeletionFixtureSql;
  const ownerEmail = 'tacgia-xoa@example.test';
  const pen = 'Bút danh cần thu hồi';
  const deletePath = '/settings/account/delete';
  const ordinary = async label => check(await page.eval(
    "!document.querySelector('#open-account-deletion, #delete-account-form')"), label);
  const goToDeletion = async selector => {
    await page.click(selector);
    await page.waitFor(`${q('#page-account-deletion')} && ${q('#open-account-deletion')} && !${q('.vk-auth-entry')}`, 'dedicated account deletion view');
  };
  await openAccount(page, base, 'anonymous');
  await ordinary('guest Login has no destructive control');
  const direct = await fetch(base + deletePath);
  const html = await direct.text();
  check(direct.ok && html.includes('id="page-account-deletion"') && !html.includes('id="password-login"'),
    'signed-out SSR deep link renders the dedicated page');
  await page.goto(base + deletePath);
  await page.waitFor(`${q('#page-account-deletion')} && ${q('#open-account-deletion')}`, '#848 signed-out deletion stays available outside Auth');
  await page.click('#open-account-deletion');
  await page.waitFor(`document.activeElement?.id === 'account-deletion-dialog-title' && ${q('#account-delete-password-email')} && ${q('#account-delete-password')}`,
    'AC-05 signed-out deletion shows Email and Password and focuses warning');
  await deletionPopup(page, check);
  await deletionLayout(page, check, true);
  await fill(page, '#account-delete-password-email', ownerEmail);
  await fill(page, '#account-delete-password', SECRET_A);
  await page.click('#account-delete-with-email');
  await page.waitFor(`${q('#account-delete-email')}?.value === ${JSON.stringify(ownerEmail)}`, 'deletion shares a valid email');
  check(await page.eval(`Boolean(${q('#account-delete-email')}.closest('.vk-ui-field--underline')?.querySelector('[data-icon=mail]')) &&
    ${q('#send-account-deletion-code')}.classList.contains('vk-ui-button--tonal')`), 'email method uses an underlined Mail field and tonal send');
  await fill(page, '#account-delete-email', '');
  await page.click('#account-delete-with-password');
  await page.waitFor(`${q('#account-delete-password-email')}?.value === '' && ${q('#account-delete-password')}?.value === ''`,
    'deletion never restores a cleared address or a password after changing methods');
  await page.eval(`${q('#cancel-account-deletion')}.focus()`);
  await page.key('Enter');
  await page.waitFor(`!${q('#delete-account-form')} && document.activeElement?.id === 'open-account-deletion'`, 'Cancel dismisses proof and restores focus');
  check((await read(page, '/api/v1/auth/session')).data.state === 'anonymous', 'dedicated guest page grants no session');
  await page.click('#page-account-deletion .vk-ui-back-link');
  await page.waitFor(`${q(LOGIN)} && !location.search`, 'dedicated Back returns to Auth');
  await page.click('#use-registration');
  await ordinary('guest Registration has no destructive control');
  await registrationProof(page, args.outbox, ownerEmail);
  await registrationPassword(page, SECRET_A);
  await page.click(REGISTER + '-submit');
  await setPenName(page, pen);
  const principal = (await read(page, '/api/v1/auth/session')).data.principal_id;
  const { handle } = (await read(page, '/api/v1/me/profile')).data;
  const { browserContextId } = await page.cdp.send('Target.createBrowserContext');
  const other = await openPage(browserContextId);
  await openAccount(other, base, 'anonymous');
  await loginCredentials(other, ownerEmail, SECRET_A);
  await other.click(LOGIN + '-submit');
  await other.waitFor(`${STANDING} === 'active'`, 'second independent browser session');

  // Create the next fixture early so A and B can both be active before the first deletion.
  const replacementEmail = randomUUID() + '@example.test';
  const isolated = await page.cdp.send('Target.createBrowserContext');
  const second = await openPage(isolated.browserContextId);
  await openAccount(second, base, 'anonymous');
  await second.click('#use-registration');
  await registrationProof(second, args.outbox, replacementEmail);
  await registrationPassword(second, SECRET_A);
  await second.click(REGISTER + '-submit');
  const replacement = (await setPenName(second, 'Tác giả mới')).principal_id;
  check(replacement && replacement !== principal, 'B is a distinct principal');
  const bCookie = (await cookies(second, base))[sessionCookie];
  await page.cdp.send('Target.disposeBrowserContext', isolated);
  await page.send('Page.bringToFront');

  const work = randomUUID();
  const revision = randomUUID();
  // A valid runtime Publication binding, cloned from the scratch seed. The owner came from the
  // real registration above. Only the fault trigger is fabricated.
  db(`BEGIN;
    INSERT INTO works (id, owner_id) VALUES ('${work}', '${principal}');
    INSERT INTO revisions (id, work_id, title, document, content_hash, created_by)
      SELECT '${revision}', '${work}', title, document, content_hash, '${principal}'
        FROM revisions WHERE work_id = '33333333-3333-4333-8333-333333333333';
    INSERT INTO work_revision_moderation (work_id, revision_id, decision_version, moderation, provenance_kind)
      VALUES ('${work}', '${revision}', 2, 'approved', 'legacy_bootstrap');
    INSERT INTO work_publications (work_id, audience, lifecycle, generation, intent_revision_id, intent_generation,
      pointer_revision_id, pointer_intent_generation, ever_public, public_epoch)
      VALUES ('${work}', 'public', 'active', 2, '${revision}', 2, '${revision}', 2, ARRAY['${revision}'::uuid], 1);
    INSERT INTO publications (work_id, revision_id, generation, published_at)
      VALUES ('${work}', '${revision}', 2, now());
    CREATE FUNCTION inject_account_deletion_failure() RETURNS trigger LANGUAGE plpgsql AS
      $$BEGIN RAISE EXCEPTION 'scratch-only rollback'; END;$$;
    CREATE TRIGGER inject_account_deletion_failure BEFORE INSERT ON account_deletions
      FOR EACH ROW EXECUTE FUNCTION inject_account_deletion_failure();
    COMMIT`);
  try {
    await page.goto(`${base}/w/${work}/mau-mua-tren-pho-cu`);
    await page.waitFor(q('.vk-document'), 'Reader before deletion');
    await openAccount(page, base, 'active');
    await ordinary('Active settings shows a link, without mounting proof controls');
    await openSettings(page);
    check(await page.eval("!document.querySelector('#account-deletion-settings-link, #account-deletion-link') && Boolean(document.querySelector('#account-settings-title').parentElement.querySelector('#account-management-link'))"),
      '#718 Active settings has one management entry and no direct deletion row');
    await page.click('#account-management-link');
    await page.waitFor(q('#account-deletion-link'), '#718 deletion entry belongs to Quản lý tài khoản');
    await ordinary('#718 Quản lý tài khoản mounts no proof controls before Xóa tài khoản');
    await goToDeletion('#account-deletion-link');
    await page.click('#open-account-deletion');
    await page.waitFor(`document.activeElement?.id === 'account-deletion-dialog-title'`, 'explicit opening focuses the warning');
    await deletionLayout(page, check, false);
    await deletionSessionChange(page, check, base, bCookie, replacement, replacementEmail);
    check(await page.eval(`!${q('#account-delete-password-email')} && Boolean(${q('#account-delete-password')})`),
      'AC-05 signed-in deletion shows only Password');
    await fill(page, '#account-delete-password', 'mot-mat-khau-sai');
    await page.click('#confirm-account-deletion-password');
    await page.waitFor(`${q('#account-delete-password')}.getAttribute('aria-invalid') === 'true' && ${contains('Mật khẩu chưa đúng.')}`,
      'AC-05 wrong password while signed in shows field error and keeps account active');
    await deletionRestart(page, check);
    await fill(page, '#account-delete-password', SECRET_A);
    await deletionLostAnswer(page, check, base, bCookie);
    check((await read(other, '/api/v1/auth/session')).data.state === 'anonymous',
      'the other device lost its session before App recovered');
    check(db('SELECT count(*) FROM account_deletions') === '0', 'failed App transaction wrote no fence receipt');
  } finally {
    db('DROP TRIGGER inject_account_deletion_failure ON account_deletions; DROP FUNCTION inject_account_deletion_failure()');
  }
  const deadline = Date.now() + 20000;
  while (Date.now() < deadline && db('SELECT count(*) FROM account_deletions') === '0') await sleep(150);
  await page.click('#check-account-deletion');
  await page.waitFor(`${deletionResultFocus} && ${contains('Tài khoản đã được xóa vĩnh viễn')}`,
    'background retry committed and focus moves from the removed lookup to the final result');
  await page.eval('history.back()');
  await page.waitFor(`${q('#page-account-management')} && ${q('#account-management-help')} && !${q('#account-deletion-link')}`,
    '#718 Browser Back reaches Quản lý tài khoản as a guest, without member controls');
  await page.eval('history.back()');
  await page.waitFor(`location.pathname === '/me' && ${q(LOGIN)}`, 'Browser Back leaves Settings for guest Account');
  await page.eval("new Promise(resolve => { addEventListener('popstate', () => resolve(), { once: true }); history.back(); })");
  await page.waitFor(`location.pathname === '/me' && ${q(LOGIN)}`, 'prior Account entry stays guest without member data');
  await page.eval('history.back()');
  await page.waitFor(q('[data-testid=reader-author-deleted]'), 'Back from Account loads the neutral Reader replacement');
  check(await page.eval(`!document.querySelector('.vk-document') && !document.body.innerText.includes(${JSON.stringify(pen)})`),
    'the replacement has no original text or author name');
  const old = await fetch(`${base}/@${handle}`, { redirect: 'manual' });
  check(old.status === 410 && !old.headers.has('location'), 'the earlier Handle stays gone');

  await setSession(page, bCookie, base);
  await openAccount(page, base, 'active');
  check((await read(page, '/api/v1/auth/session')).data.principal_id === replacement, 'B remains active after A’s deletion');
  await deletionRaces(page, openPage, check, args, bCookie, replacement);
  // The two original members and the two race fixtures share one loopback network.
  // Give the next registration journey a separate window in this disposable App only.
  const registrations = db(`
    WITH prior AS (DELETE FROM auth_rate_limits WHERE bucket = 'password.register' RETURNING hits)
    SELECT COALESCE(sum(hits), 0) FROM prior`);
  check(registrations === '4', '#1503 exactly four registrations in the scratch setup, deletion limits unchanged');
  // AC-05: session expires mid-deletion -> switches to 2 fields with guidance and deletes nothing.
  await page.goto(base + deletePath);
  await page.waitFor(q('#open-account-deletion'), 'AC-05 deletion page while signed in');
  await page.click('#open-account-deletion');
  await page.waitFor(`!${q('#account-delete-password-email')} && Boolean(${q('#account-delete-password')})`, 'AC-05 starts signed in with Password only');
  const deletionsBefore = db('SELECT count(*) FROM account_deletions');
  await page.send('Network.deleteCookies', { name: sessionCookie, url: base });
  await fill(page, '#account-delete-password', SECRET_A);
  await page.click('#confirm-account-deletion-password');
  await page.waitFor(`${STANDING} === 'anonymous' && ${q('#account-delete-session-expired')}?.innerText.includes('Phiên đã hết. Nhập thêm email để tiếp tục.') && ${q('#account-delete-password-email')}`,
    'AC-05 expired session mid-deletion reveals Email field with guidance');
  check(db('SELECT count(*) FROM account_deletions') === deletionsBefore &&
    db(`SELECT count(*) FROM principals WHERE id = '${replacement}'`) === '1' &&
    await page.eval(`${q('#account-delete-password')}.value === '' && ${q('#account-delete-password-email')} === document.activeElement`),
    'AC-05 mid-deletion session expiry deletes nothing');
  await fill(page, '#account-delete-password-email', replacementEmail);
  await fill(page, '#account-delete-password', 'mot-mat-khau-sai');
  await page.click('#confirm-account-deletion-password');
  await page.waitFor(contains('Email hoặc mật khẩu không đúng.'), 'AC-05 signed-out password deletion wrong proof');
  await fill(page, '#account-delete-password', SECRET_A);
  await page.click('#confirm-account-deletion-password');
  await page.waitFor(`${STANDING} === 'anonymous' && ${deletionResultFocus} && (${contains('đã được xóa vĩnh viễn')} || ${contains('đã được tiếp nhận')})`,
    'AC-05 signed-out two-field password deletion completes');
  await openAccount(page, base, 'anonymous');

  const email = 'xoa-tai-khoan@example.test';
  const seen = new Set();
  // In native mode, email OTP for a brand-new email routes to Stage 3 (password only)
  // instead of auto-creating a passwordless account.
  await page.click('#use-email-code');
  await page.waitFor(q('#sign-in-address'), 'email sign-in entry for new email');
  await checkEmailSignInIme(page, check, email, { submitWith: 'enter' });
  await mailedCode(args.outbox, email, seen);
  // Step-switch reset check: an interrupted composition on #sign-in-digits must not survive
  // switching back to #sign-in-email or re-entering #sign-in-digits.
  await page.eval(`(() => {
    const code = ${q('#sign-in-digits')};
    code.focus();
    code.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true }));
  })()`);
  await page.click('#sign-in-complete');
  await page.waitFor(`${contains('Bộ gõ chưa xác nhận')}`, 'code field blocks submit while composing');
  await checkOtpUnderline(page, check, '#sign-in-digits');
  await page.click('#sign-in-change');
  await page.waitFor(q('#sign-in-address'), 'changing email returns to address step');
  check(await page.eval(`!${contains('Bộ gõ chưa xác nhận')} && ${q('#sign-in-address')}.getAttribute('aria-invalid') !== 'true'`),
    '#1092 changing email clears prior IME warning');
  await fill(page, '#sign-in-address', email);
  await page.click('#sign-in-send');
  await page.waitFor(q('#sign-in-digits'), 're-entered code step');
  await checkOtpUnderline(page, check, '#sign-in-digits');
  check(await page.eval(`!${contains('Bộ gõ chưa xác nhận')} && ${q('#sign-in-digits')}.getAttribute('aria-invalid') !== 'true' && ${q('#sign-in-digits')}.value === ''`),
    '#1092 InputValue::clear resets composing/blocked across step transitions');
  await fill(page, '#sign-in-digits', await mailedCode(args.outbox, email, seen));
  await page.click('#sign-in-complete');
  await page.waitFor(q(REGISTER), 'new email OTP sign-in transitions to Stage 3 password setup');
  check(await page.eval(`${q('#registration-from-sign-in')}?.innerText.includes('Đặt mật khẩu để tạo tài khoản.') &&
    ${q('.vk-auth-heading h2')}?.textContent.trim() === 'Tạo mật khẩu' &&
    ${q(REGISTER + ' strong')}.textContent === ${JSON.stringify(email)}`),
    'AC-03 setup from email OTP shows Tạo mật khẩu copy and retains its address for re-verification');
  await registrationPassword(page, 'password123');
  await page.click(REGISTER + '-submit');
  await page.waitFor(`${q(REGISTER + '-password')}.getAttribute('aria-invalid') === 'true' &&
    ${contains('quá phổ biến hoặc dễ đoán')}`, 'blocked password has specific guidance after length validation');
  await registrationPassword(page, SECRET_B);
  await page.click(REGISTER + '-submit');
  await setPenName(page, 'Tác giả dùng mã');
  const suspended = (await read(page, '/api/v1/auth/session')).data.principal_id;
  db(`INSERT INTO principal_suspensions (id, principal_id, reason)
        VALUES ('${randomUUID()}', '${suspended}', 'Đình chỉ trong kiểm thử')`);
  await openAccount(page, base, 'suspended');
  await ordinary('Suspended Account has an account support link only');
  await goToDeletion('#account-management-help');
  await page.click('#open-account-deletion');
  await page.click('#account-delete-with-email');
  await fill(page, '#account-delete-email', email);
  await page.eval(`${q('#account-delete-email')}.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true }))`);
  await page.click('#send-account-deletion-code');
  await page.waitFor(contains('Bộ gõ chưa xác nhận'), 'deletion email blocks an interrupted composition');
  await page.click('#account-delete-with-email');
  check(await page.eval(`${q('#account-delete-email')}.value === ${JSON.stringify(email)}
    && ${q('#account-delete-email')}.getAttribute('aria-invalid') === 'true'`),
    '#1092 selecting the current method preserves the address and IME warning');
  await fill(page, '#account-delete-email', email);
  await page.click('#send-account-deletion-code');
  await page.waitFor(q('#account-delete-code'), 'dedicated email OTP step');
  check(await page.eval(`Boolean(${q('#account-delete-code')}.closest('.vk-ui-field--underline')) &&
    ${q('#confirm-account-deletion-code')}.classList.contains('vk-ui-button--danger') &&
    ${q('#delete-account-form form button[type=button]')}.classList.contains('vk-ui-button--text')`),
    'OTP uses Underline with a danger confirmation and text resend');
  await fill(page, '#account-delete-code', await mailedCode(args.outbox, email, seen));
  const answer = await holdAnswer(page, 'POST', deletionConfirm);
  await page.click('#confirm-account-deletion-code');
  check([200, 202].includes(await answer.held()), 'real email OTP was accepted for the suspended account');
  await answer.finish(true);
  await page.waitFor(`${STANDING} === 'anonymous' && ${contains('Chưa nhận được kết quả xóa tài khoản')}`,
    'lost confirmation ACK keeps a status receipt on the dedicated page after sign-out');
  await page.click('#check-account-deletion');
  await page.waitFor(contains('Tài khoản đã được xóa vĩnh viễn'), 'status resolves the real OTP deletion without issuing a session');
  check((await read(page, '/api/v1/auth/session')).data.state === 'anonymous', 'status check did not mint a session');
  await page.click('#page-account-deletion .vk-ui-back-link');
  await page.waitFor(q(LOGIN), 'return to ordinary Auth to register a new principal');
  await page.click('#use-email-code');
  await page.waitFor(q('#sign-in-address'), 'email sign-in after deletion');
  await fill(page, '#sign-in-address', email);
  await page.click('#sign-in-send');
  await page.waitFor(q('#sign-in-digits'), 'email sign-in OTP after deletion');
  await fill(page, '#sign-in-digits', await mailedCode(args.outbox, email, seen));
  await page.click('#sign-in-complete');
  await page.waitFor(q(REGISTER), 'deleted email routes to Stage 3 for a fresh account');
  await registrationPassword(page, SECRET_B);
  await page.click(REGISTER + '-submit');
  await setPenName(page, 'Người dùng email mới');
  check((await read(page, '/api/v1/auth/session')).data.principal_id !== suspended,
    'the same email proves a different principal after deletion');
}

// Same Chrome driver and real password/editor journeys against the standalone host.
export async function standalone(page, {args, check, openPage}) {
  const base = args.base;
  await guestLanguage(page, {base, check, openPage});
  await canonicalUrlRedirectsAndNav(page, { base, check, ssr: false });
  await page.goto(base + '/settings/account/delete');
  await page.waitFor(`${STANDING} === 'anonymous' && ${q('#open-account-deletion')}`,
    'CSR resolves the dedicated deletion deep link as a guest');
  check(await page.eval(`!${q('.vk-auth-entry')} && !${q('#delete-account-form')}`),
    'CSR dedicated entry waits for explicit consent before showing the form');
  await page.click('#page-account-deletion .vk-ui-back-link');
  await page.waitFor(`${q(LOGIN)} && !location.search`, 'CSR Back reaches ordinary Auth');
  check(await page.eval(`!${q('#open-account-deletion')} && !${q('#delete-account-form')}`),
    'CSR ordinary Auth contains no deletion UI');
  const work = '33333333-3333-4333-8333-333333333333';
  const reader = base + '/tac-pham/' + work;
  // A fresh document provides its own Resource Timing buffer, including cache hits.
  const publicCore = async label => {
    const code = await page.eval(`performance.getEntriesByType('resource')
      .map(e=>new URL(e.name).pathname.split('/').pop())
      .filter(name=>name.endsWith('.wasm') || name==='vink-editor.js')`);
    check(code.length === 1 && code[0] === 'vink_bg.wasm',
      label + ' loads only the core WASM (' + code.join(', ') + ')');
  };
  await page.goto(base + '/');
  await page.waitFor(q('.vk-public-row__link'), 'guest Explore first work');
  await publicCore('guest Explore');
  const line = 'Phố cũ mưa giăng sợi mỏng,';
  const expectedPath = '/w/' + work + '/mau-mua-tren-pho-cu';
  for (const method of ['GET', 'HEAD']) {
    for (const url of [reader, base + '/w/' + work, base + '/w/' + work + '/ten-cu/']) {
      const redirect = await fetch(url, {method, redirect: 'manual', headers: {accept: 'text/html'}});
      check(redirect.status === 301 && redirect.headers.get('location') === expectedPath &&
        redirect.headers.get('cache-control') === 'no-store', method + ' standalone resolves to current public slug once');
    }
  }
  const documentResponse = await fetch(reader, {headers: {accept:'text/html'}});
  const html = await documentResponse.text();
  const canonical = base + expectedPath;
  check(documentResponse.url === canonical && html.split('rel="canonical"').length === 2 &&
    html.includes('rel="canonical" href="' + canonical + '"') &&
    html.includes('property="og:url" content="' + canonical + '"'), 'standalone metadata before JavaScript');
  const verifyReaderHead = async () => check(await page.eval(`
    document.querySelectorAll('link[rel=canonical]').length === 1 &&
    document.querySelector('link[rel=canonical]').href === ${JSON.stringify(canonical)} &&
    document.querySelectorAll('meta[property="og:url"]').length === 1 &&
    document.querySelector('meta[property="og:url"]').content === ${JSON.stringify(canonical)}
  `), 'one verified Reader URL after CSR navigation');
  check(documentResponse.ok && html.includes('<noscript>') && !html.includes(line),
    'direct Reader response is the static shell with the no-JS notice');
  await page.send('Emulation.setTimezoneOverride',{timezoneId:'Pacific/Kiritimati'});
  const pinned = await page.send('Page.addScriptToEvaluateOnNewDocument',{source:"Date.now = () => Date.parse('2099-01-01T00:00:00Z')"});
  await page.goto(reader, canonical);
  await page.waitFor(`document.querySelector('.vk-work-byline__date time')?.title.includes('GMT+14:00')`, 'standalone viewer-local time');
  check(await page.eval(`(() => {
    const t=document.querySelector('.vk-work-byline__date time');
    return t.textContent===new Intl.DateTimeFormat('vi-VN',{timeZone:'Pacific/Kiritimati'}).format(new Date(t.dateTime));
  })()`), 'CSR renders the Reader publication instant in the pinned viewer calendar');
  await page.send('Page.removeScriptToEvaluateOnNewDocument',{identifier:pinned.identifier});
  await page.send('Emulation.setTimezoneOverride',{timezoneId:''});
  await page.waitFor(`document.querySelector('.vk-document')?.textContent.includes(${JSON.stringify(line)})`,
    'Reader text from the scratch publication API');
  check(await page.eval(`performance.getEntriesByType('resource').some(e => new URL(e.name).pathname === '/api/v1/works/${work}/reader')`),
    'Reader loaded the authorized HTTP projection');
  await verifyReaderHead();
  await publicCore('guest Reader deep link');
  const authorSplit = await splitJourney(page);
  const sampleAuthor = '.vk-work-byline a[href^="/@"]';
  await page.waitFor(q(sampleAuthor), 'sample Reader byline opens its author');
  await page.click(sampleAuthor);
  await page.waitFor(q('#author-profile-heading'), 'public author from Reader');
  await authorSplit.expect('Reader to author', 'author');
  await page.eval('history.back()');
  await page.waitFor(q('.vk-document'), 'Reader after returning from author');
  await page.eval('history.forward()');
  await page.waitFor(q('#author-profile-heading'), 'author reopened from history');
  await authorSplit.expect('Reader to author repeated', 'author');
  await page.goto(base + '/?q=' + encodeURIComponent('mưa'));
  await page.waitFor(q('.vk-public-row__link'), 'search results');
  await page.click('.vk-public-row__link');
  await page.waitFor(q('.vk-document'), 'client navigation to Reader');
  await page.eval('history.back()');
  await page.waitFor(q('.vk-public-row__link'), 'Back to search');
  await page.eval('history.forward()');
  await page.waitFor(q('.vk-document'), 'Forward to Reader');
  await verifyReaderHead();

  // A revisited work must wait for the current authority even if its earlier body was cached.
  await page.eval('history.back()');
  await page.waitFor(q('.vk-public-row__link'), 'cached search on Back');
  const outage = await fabricate(page, 'GET', '/api/v1/works/' + work + '/reader', 503,
    {error:{code:'dependency_unavailable'}});
  await page.click('.vk-public-row__link');
  await page.waitFor(q('[data-testid=public-unavailable]'), 'Reader API outage');
  await outage();
  check(!await page.eval(`document.body.textContent.includes(${JSON.stringify(line)})`),
    'failed revalidation keeps the old publication body out of the Reader');
  const readerDocument = await page.eval('performance.timeOrigin');
  await page.click('#retry-public');
  await page.waitFor(q('.vk-document'), 'retry obtains the current publication');
  check(await page.eval('performance.timeOrigin') === readerDocument, 'Reader recovery refetches without replacing the document');

  await taxonomyRequestLedger(page, { args, check, ssr: false });
  const catalogTags = await (await fetch(base + '/api/v1/tags')).json();
  const memoryTag = catalogTags.tags.find(t => t.slug === 'ký-ức');
  await page.goto(base + '/the/' + encodeURIComponent('ký-ức'), base + '/tags/' + memoryTag.tag_id + '/ky-uc');
  await page.waitFor(`document.querySelector('main h1')?.textContent.includes('Ký ức')`, 'public tag deep link');
  await page.goto(base + '/@nguoi-chua-co');
  await page.waitFor(q('main [data-panel="error:not-found"]'), 'unknown author uses shared NotFound in CSR');

  await page.goto(base + '/notifications');
  await page.waitFor(`${q('main [data-panel="error:not-found"]')} && document.title === 'Không tìm thấy — Vink'`,
    'confirmed guest Inbox uses shared NotFound in CSR');
  check(await page.eval(`location.pathname === '/notifications' && document.querySelectorAll('main h1').length === 1
    && !document.querySelector('main a[href="/me"], #notification-page-title')`),
    'CSR Inbox keeps its URL and has no guest-only account prompt');
  await (await splitJourney(page)).expect('guest Inbox', 'notifications');

  await page.goto(base + '/desk');
  await page.waitFor(q('.vk-desk-access--guest'), '#612 standalone resolves the guest Desk');
  check(await page.eval(`Boolean(document.querySelector('#desk-sign-in.vk-ui-button--filled')) &&
    Boolean(document.querySelector('.vk-desk-access--guest a.vk-ui-button--tonal > svg[data-icon=explore-outline]:first-child')) &&
    !performance.getEntriesByType('resource').some(e =>
      ['/api/v1/author/works', '/api/v1/drafts'].includes(new URL(e.name).pathname))`),
    '#612 standalone guest actions render without any private list request');
  await (await splitJourney(page)).expect('guest Desk', 'desk');
  await page.click('#desk-sign-in');
  await page.waitFor(`location.pathname === '/me' && new URLSearchParams(location.search).get('next') === '/desk' && ${q(LOGIN)}`,
    '#612 standalone guest sign-in preserves the Desk return target');

  await seedLegacyAppearance(page);
  await firstPaintAppearance(page, base, check, 'csr');
  await page.goto(base + '/me');
  await page.waitFor(q('#use-registration'), 'anonymous password form');
  await expectDefaultAppearance(page, check, 'CSR guest after mount');
  const guestViewport = await page.eval('({width:innerWidth,height:innerHeight})');
  await page.eval("window.resizeLogin = document.getElementById('password-login-email'); resizeLogin.focus()");
  for (const [width, rail, expanded] of [[759, 0, false], [760, 96, false], [1099, 96, false], [1100, 220, true]]) {
    await page.viewport(width, guestViewport.height);
    await page.waitFor(`Math.round(document.getElementById('navigation').getBoundingClientRect().width) === ${rail}
      && document.getElementById('navigation-toggle').getAttribute('aria-expanded') === '${expanded}'
      && document.getElementById('navigation-toggle').getAttribute('aria-label') === '${expanded ? "Thu gọn điều hướng" : "Mở rộng điều hướng"}'`,
      `CSR mounted rail agrees with its toggle at ${width}px`);
    check(await page.eval("resizeLogin === document.getElementById('password-login-email') && document.activeElement === resizeLogin"),
      `CSR resize at ${width}px preserves the login input and focus`);
  }
  await page.viewport(guestViewport.width, guestViewport.height);
  await page.eval('delete window.resizeLogin');
  await checkAuthR31(page, check, 'standalone /toi');
  await checkModeSwitches(page, check, 'standalone /toi');
  await pinGuestLanguage(page, check);
  await page.click('#use-registration');
  // Hold a real resend after the server queues it. Going back keeps the new address step
  // even when the previous mailbox's response reaches the still-mounted registration form.
  await registrationChallenge(page, args.outbox, randomUUID() + '@example.test');
  await page.waitFor("document.querySelector('#registration-resend')?.getAttribute('aria-disabled') !== 'true' && !document.querySelector('#registration-resend')?.disabled",
    'registration resend cooldown elapsed', 75000);
  const resend = await holdAnswer(page, 'POST', API + '/register/challenges');
  await page.click('#registration-resend');
  check(await resend.held() === 202, 'Identity accepted a second registration mail request');
  await page.click('#registration-back');
  await page.waitFor(q('#registration-address'), 'choose another mailbox while resend is pending');
  await resend.finish();
  await page.eval('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');
  check(await page.eval("document.querySelector('#registration-address')?.value === '' && !document.querySelector('#registration-code')"),
    'the delayed answer cannot reopen the abandoned mailbox');
  await page.goto(base + '/me');
  await page.waitFor(q('#use-registration'), 'guest after late registration resend');
  await page.click('#use-registration');
  const resendAddress = randomUUID() + '@example.test';
  await registrationChallenge(page, args.outbox, resendAddress);
  await page.eval(`window.resendClock = Date.now; window.resendOffset = 61_000;
    Date.now = () => window.resendClock() + window.resendOffset`);
  try {
    for (const drop of [false, true]) {
      await page.waitFor(`${q('#registration-resend')}?.dataset.state === 'enabled'`, 'local resend hint elapsed');
      const response = await holdAnswer(page, 'POST', API + '/register/challenges');
      await page.click('#registration-resend');
      check(await response.held() === 202, '#848 Identity queued a real registration resend');
      await response.finish(drop);
      await page.waitFor(`${q('#registration-code')}.value === '' &&
        ${q('#registration-resend')}?.getAttribute('aria-busy') !== 'true'`, '#848 old code cleared after resend settles');
      if (drop) {
        await page.waitFor(contains('Chưa xác nhận được yêu cầu gửi mã'), '#848 lost resend ACK asks for a new proof');
        check(await page.eval(`${q(REGISTER_VERIFY + '-submit')}.getAttribute('aria-disabled') === 'true'`),
          '#848 lost resend ACK blocks verification with an ambiguous proof');
      } else {
        await fill(page, '#registration-code', '000000');
        await page.eval('window.resendOffset += 61_000');
      }
    }
  } finally {
    await page.eval('Date.now = window.resendClock; delete window.resendClock; delete window.resendOffset');
  }
  await page.goto(base + '/me');
  await page.waitFor(q('#use-registration'), 'guest before the equal-expiry client regression');
  await page.click('#use-registration');
  // The timestamp is display data. This client fixture deliberately replies with the
  // same expiry twice and never submits a registration or fabricates server authority.
  const challengePath = API + '/register/challenges';
  const sameExpiry = { expires_at: new Date(Date.now() + 600_000).toISOString() };
  const requestCode = async (button) => {
    const answered = await fabricate(page, 'POST', challengePath, 202, sameExpiry);
    await page.click(button);
    await answered();
  };
  await fill(page, '#registration-address', randomUUID() + '@example.test');
  await requestCode('#registration-send');
  await page.waitFor(q('#registration-code'), 'first client proof with fixed expiry');
  await fill(page, '#registration-code', '000000');
  await page.eval(`window.sameExpiryClock = Date.now; Date.now = () => window.sameExpiryClock() + 61_000`);
  try {
    await page.waitFor(`${q('#registration-resend')}?.dataset.state === 'enabled'`, 'fixed-expiry resend enabled');
    await requestCode('#registration-resend');
    await page.waitFor(`${q('#registration-resend')}?.getAttribute('aria-busy') !== 'true' &&
      ${q('#registration-code')}?.value === ''`, '#848 distinct local proof clears the code even when expiry is identical');
    await page.click('#registration-back');
    await page.waitFor(q('#registration-address'), 'back abandons the fixed-expiry proof');
    await page.eval('Date.now = () => window.sameExpiryClock() + 122_000');
    await page.waitFor(`${q('#registration-send')}?.dataset.state === 'enabled'`, 'new address can request a proof');
    await fill(page, '#registration-address', randomUUID() + '@example.test');
    await requestCode('#registration-send');
    await page.waitFor(q('#registration-code'), 'client proof for the new address');
    check(await page.eval(`${q('#registration-code')}.value === ''`),
      '#848 changing the mailbox starts with an empty code');
  } finally {
    await page.eval('Date.now = window.sameExpiryClock; delete window.sameExpiryClock');
  }
  await page.goto(base + '/me');
  await page.waitFor(q('#use-registration'), 'reload leaves the unverified browser a guest');
  await page.click('#use-registration');
  const username = 'spa' + Date.now().toString(36);
  const authorEmail = `${username}@example.test`;
  await registrationProof(page, args.outbox, authorEmail);
  // This App scratch has its own registration budget. Keep the Password lost-ACK
  // journey below the same real per-network limit it exercises.
  await registrationPassword(page, '𐐷'.repeat(1025));
  await page.click(REGISTER + '-submit');
  await page.waitFor(`${q(REGISTER + '-password')}.getAttribute('aria-invalid') === 'true'`, 'local raw limit on registration');
  check(await page.eval(`[...${q(REGISTER + '-password')}.value].length === 1025`),
    'browser rejects oversized input locally without truncating the value');
  await registrationPassword(page, SECRET_A);
  await page.click(REGISTER + '-submit');
  await setPenName(page, 'Người viết SPA');
  await avatarPicker(page, {base, mode:'csr', check, openPage});
  await page.goto(base + '/me');
  await page.waitFor(`${STANDING} === 'active'`, 'CSR account confirmation');
  await openSettings(page);
  await page.waitFor(q('#page-appearance'), 'CSR native member settings');
  await memberLanguage(page, check);
  const memberViewport = await page.eval('({ width: innerWidth, height: innerHeight })');
  await page.viewport(834, 1112);
  await chooseAppearance(page, 'theme', 'light');
  await page.waitFor("document.documentElement.dataset.theme === 'light' && " + APPEARANCE_SETTLED,
    'CSR member settings tablet layout is settled');
  await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 1, y: 1 });
  await checkRetiredSettings(page, check);
  await checkAccountSettingsGeometry(page, check, 'CSR 834px/100% light');
  await page.capture('account-tablet-csr-light-100', { requiredTargets: ['#me', '#account-settings-title'] });
  await page.viewport(memberViewport.width, memberViewport.height);
  await chooseAppearance(page, 'theme', 'dark');
  await chooseAppearance(page, 'text', 125);
  await page.waitFor(`document.documentElement.dataset.theme === 'dark' &&
    document.documentElement.dataset.text === '125'`, 'native member applies CSR choices');
  await page.capture('appearance-csr-native-active', {textScale: 125, textScaleLane: 'app-appearance-control'});
  await firstPaintAppearance(page, base, check, 'csr', 'active');
  await page.goto(base + '/me');
  await page.waitFor(`${STANDING} === 'active'`, 'CSR account confirmation');
  await page.waitFor(`document.documentElement.dataset.theme === 'dark' &&
    document.documentElement.dataset.text === '125'`, 'CSR applies saved choices after mount and confirmation');
  const author = await read(page, '/api/v1/me/profile');
  check(author.status === 200 && Boolean(author.data?.handle), 'new author has a public handle');
  await privacyNavigation(page, { base, check, mode: 'csr' });
  await page.click('#profile-privacy-link');
  await page.waitFor(q('#profile-bio-policy-everyone[type=radio]'), 'CSR Privacy mounts the shared segmented radios');
  await page.eval("document.querySelector('#profile-following-visibility-self').focus()");
  await page.key('ArrowUp');
  await page.waitFor("document.activeElement?.id==='profile-following-visibility-cancel'", 'CSR Cancel receives focus');
  const ax=await page.send('Accessibility.getFullAXTree');
  check(ax.nodes.some(node=>node.role?.value==='alertdialog' &&
    node.description?.value?.includes('cả số lượng và danh sách')), 'AX exposes both facts in the dialog');
  await page.key('Escape');
  check((await read(page,'/api/v1/me/profile')).data.profile_version===author.data.profile_version,
    'Escape sends no privacy change in CSR');
  await page.click('#privacy-back');
  await page.waitFor(q('#profile-privacy-link'), 'CSR Privacy returns to Settings');
  await page.click('#library-back');
  await page.waitFor(q('#edit-profile-link'), 'CSR Settings returns to Account');
  await page.click('#edit-profile-link');
  await page.waitFor(q('#profile-bio'), 'CSR edit page still owns the inline bio');
  await fill(page, '#profile-bio', 'Giới thiệu viết trên CSR');
  check((await read(page,'/api/v1/me/profile')).data.bio===author.data.bio &&
    !await page.eval("Boolean(document.querySelector('#profile-save'))"),
    '#609 standalone keeps unfinished bio local');
  await page.key('Enter', 2);
  await page.waitFor("document.querySelector('#profile-bio-feedback')?.textContent.includes('Đã lưu')",
    'CSR confirms the inline bio');
  const savedProfile=(await read(page,'/api/v1/me/profile')).data;
  check(savedProfile.bio==='Giới thiệu viết trên CSR' && savedProfile.profile_version===author.data.profile_version+1 &&
    savedProfile.pen_name===author.data.pen_name, '#609 standalone commits only bio with the next version');
  const heldBio=await holdAnswer(page,'PUT','/api/v1/me/profile');
  await fill(page,'#profile-bio','Giữ phản hồi');
  await page.key('Enter',2);
  check(await heldBio.held()===200,'CSR holds the actual bio ACK');
  const peer=await openPage();
  await peer.goto(base+'/me/edit');
  await peer.waitFor(`${q('#profile-bio')}?.value==='Giữ phản hồi'`,'peer reads committed bio');
  await fill(peer,'#profile-pen-name','Bút danh ở tab khác');
  await peer.key('Enter');
  await peer.waitFor(`${q('#profile-pen-name-feedback')}?.textContent.includes('Đã lưu')`,'peer committed its name while bio ACK was delayed');
  await heldBio.finish();
  await page.waitFor(`${q('#profile-pen-name')}?.value==='Bút danh ở tab khác' && ${q('#profile-bio')}?.value==='Giữ phản hồi'`,
    'broadcast received before a late ACK still refreshes the untouched field');
  const awayAck=await holdAnswer(page,'PUT','/api/v1/me/profile');
  await fill(page,'#profile-bio','Bản ghi khi rời trang');
  await page.key('Enter',2);
  check(await awayAck.held()===200,'CSR holds the second ACK before leaving the route');
  await page.click('#profile-back');
  await page.waitFor(q('#profile-leave[open]'),'pending bio is protected on Back');
  await page.click('#profile-leave-keep');
  await page.waitFor(q('#edit-profile-link'),'same session keeps the pending editor off route');
  await peer.eval("window.dispatchEvent(new FocusEvent('focus'))");
  await fill(peer,'#profile-pen-name','Đổi khi rời trang');
  await peer.key('Enter');
  await peer.waitFor(`${q('#profile-pen-name-feedback')}?.textContent.includes('Đã lưu')`,'peer saved the name with no mounted editor on the first tab');
  await page.click('#edit-profile-link');
  await page.waitFor(`${q('#profile-bio-feedback')}?.textContent.includes('Đang lưu')`,
    're-entry retains the pending command even after the peer committed');
  await awayAck.finish();
  await page.waitFor(`${q('#profile-pen-name')}?.value==='Đổi khi rời trang' && ${q('#profile-bio')}?.value==='Bản ghi khi rời trang'`,
    're-entry sees the peer change made off route after the delayed ACK settles');
  await page.eval("document.querySelector('#profile-bio-policy-everyone').focus()");
  await page.key('ArrowDown');
  await page.waitFor("document.querySelector('#profile-bio-policy-self:checked:enabled') && !document.querySelector('#profile-bio-policy-dialog[open]')",
    'hiding saves immediately and the setting remains editable');
  await page.eval("document.querySelector('#profile-bio-policy-self').focus()");
  await page.key('ArrowUp');
  await page.waitFor(q('#profile-bio-policy-dialog[open]'), 'CSR confirms only the public direction');
  await page.click('#profile-bio-policy-confirm');
  // The radio is already checked behind the dialog. Focus returns to the row one frame after the
  // confirmation, and would take the next key from a field filled before that.
  await page.waitFor(`document.activeElement?.id === 'profile-bio-policy-row' && ${q('#profile-bio-policy-everyone:checked:enabled')}`,
    'CSR publishes the bio after confirmation and returns focus to the row');
  await fill(page,'#profile-pen-name',author.data.pen_name);
  await page.key('Enter');
  await page.waitFor(`${q('#profile-pen-name-feedback')}?.textContent.includes('Đã lưu')`,
    'restore the fixture author name before the second-account public profile journey');
  check((await read(page,'/api/v1/me/profile')).data.pen_name===author.data.pen_name,
    'original public author fixture restored through the inline UI');
  await page.click('#profile-back');
  await page.waitFor("document.activeElement?.id === 'edit-profile-link'", 'CSR Back restores the account entry');
  const authorPath = '/@' + author.data.handle;
  const followingPath = authorPath + '/following';
  await page.goto(base + followingPath);
  await page.waitFor(`${q('#relationship-empty svg[data-illustration=following][aria-hidden=true]')} && ${q('#relationship-count')}?.textContent === '0'`,
    'CSR deep link loads the confirmed owner empty list from the App');
  check(await page.eval(`${q('#rel-back-profile')}?.getAttribute('href') === ${JSON.stringify(authorPath)} &&
    ${q('#rel-other-direction')}?.getAttribute('href') === ${JSON.stringify(authorPath + '/followers')}`),
    'CSR owner projection shows the two canonical destinations');
  await page.click('#rel-back-profile');
  await page.waitFor(`location.pathname === ${JSON.stringify(authorPath)} &&
    document.activeElement?.id === 'author-profile-heading'`, 'CSR shared Back focuses the canonical profile');
  await page.goto(base + '/?mode=following');
  const discoveryLink = q('[data-feed-state="no-follows"] a[href="/?search=authors"]');
  await page.waitFor(`${discoveryLink}?.textContent.trim() === 'Khám phá tác giả'`, 'signed-in CSR shows the empty Following CTA');
  const documentStart = await page.eval('performance.timeOrigin');
  await page.eval(`${discoveryLink}.focus()`);
  await page.key('Enter');
  await page.waitFor(`location.search === '?search=authors' &&
    ${q('#search-scope-authors')}?.getAttribute('aria-current') === 'page' &&
    ${q('#explore')}?.dataset.search === 'open'`, 'CSR Enter opens the Authors scope with the Search dock');
  check(await page.eval(`performance.timeOrigin === ${documentStart}`), 'the Following CTA uses CSR navigation');
  await page.eval('history.back()');
  await page.waitFor(`location.search === '?mode=following' && ${discoveryLink}`, 'CSR Back returns to the no-follows state');
  const id = await createDraft(page, 'Bản thảo trên Vink');
  check((await page.body()).endsWith(DRAFT_TEXT), 'saved Vietnamese draft reopens after a full document reload');
  await (await splitJourney(page)).expect('author Editor direct reload', 'editor');
  // Exercise manual Save after Stay even when the exit dialog outlasts the
  // autosave debounce. The editor-autosave journey covers the real timer.
  await holdEditorDebounce(page);
  try {
    await page.typeInBody(' Chưa lưu.');
    await page.click('#navigation-primary a[href="/desk"]');
    await page.waitFor(`document.querySelector('[data-testid=leave-editor]')?.open`, 'unsaved exit guard');
    await page.click('#leave-close');
    check((await page.body()).endsWith(' Chưa lưu.'), 'staying in the editor keeps the unsaved text');
    await saveDraft(page);
    await page.waitStatus('saved');
  } finally {
    await page.eval('window.__restoreEditorClock?.()');
  }
  const savedDraft = await read(page, '/api/v1/drafts/' + id);
  check(savedDraft.status === 200 && savedDraft.data.document.source === await page.body(),
    'manual save after Stay persists the exact editor text before submission');
  await chooseAudience(page, 'public');
  await sendToReview(page, 'request review of the saved revision');
  // #1153: an acknowledged submission returns to Bàn viết. The editor was reloaded, so the
  // return opens the default tab; a never-public work waiting for review lists under “Bản nháp”.
  await page.waitFor(`location.pathname === '/desk' && ${q('#desk-tab-drafts')}`, 'submission returns to Bàn viết');
  await page.click('#desk-tab-drafts');
  await page.waitFor(`document.querySelector('#draft-row-${id} .vk-author-work__status')?.innerText.includes('chờ duyệt')`, 'pending review');
  const publication = await read(page, '/api/v1/works/' + id + '/publication/state');
  check(publication.data?.revisions.length === 1 && publication.data.revisions[0].moderation === 'pending' && publication.data.intent?.revision_id === publication.data.revisions[0].revision_id && !publication.data.pointer,
    'author submission records one pending revision without publishing it');
  await page.goto(reader, canonical);
  await page.waitFor(q('#root-composer'), 'signed-in discussion composer');
  const comment = 'Lời nhận xét đang chờ duyệt.';
  await page.typeAtEnd('#root-composer', comment);
  await composingLanguage(page, check, '#root-composer', 'vi');
  await page.click('#root-composer-send');
  await page.waitFor(`document.querySelector('#own-comments')?.textContent.includes(${JSON.stringify(comment)})`, 'own pending comment');
  const discussion = await read(page, '/api/v1/works/' + work + '/discussion/public');
  check(discussion.status === 200 && !JSON.stringify(discussion.data).includes(comment),
    'a submitted comment appears only in its author’s overlay before approval');
  await page.goto(base + '/kiem-duyet');
  await page.waitFor(q('[data-panel="error:not-found"]'), 'retired moderation deep link');
  check((await read(page, '/api/v1/moderation/automation')).status === 404,
    'the ordinary account cannot read the administrator’s automation controls');
  await page.goto(base + '/me');
  await page.waitFor(q('#settings-link'), 'signed-in account');
  await signOut(page, base);
  const result = await read(page, '/api/v1/drafts/' + id);
  check(result.status === 401, 'logout revokes the private draft read on the same origin');
  await expectDefaultAppearance(page, check, 'CSR logout');
  await retainedLanguage(page, check, false);
  await page.waitFor(q('#use-registration'), 'account switch');
  await page.click('#use-registration');
  const readerEmail = `${username}b@example.test`;
  await registrationProof(page, args.outbox, readerEmail);
  await registrationPassword(page, SECRET_B);
  await page.click(REGISTER + '-submit');
  await setPenName(page, 'Bạn đọc SPA');
  await openSettings(page);
  await page.waitFor(`${q('#page-appearance')} && ${ROOT_DEFAULTS}`, 'CSR second native member gets its own defaults');
  await retainedLanguage(page, check, true);
  check((await read(page, '/api/v1/drafts/' + id)).status === 404,
    'the second account cannot read the first account’s private draft');
  await page.goto(base + '/@' + encodeURIComponent(author.data.handle));
  await page.waitFor(`document.querySelector('#author-profile-heading')?.textContent.includes('Người viết SPA')`,
    'the second account can open the public author profile');
  check(!await page.eval("document.body.textContent.includes('Bản thảo trên Vink')"),
    'a pending work stays off the public author profile');
  const followersPath = authorPath + '/followers';
  const ownerId = author.data.principal_id;
  // Scope the second private direction to the disposable standalone fixture.
  standaloneFixtureSql(`UPDATE author_profiles SET policies = policies ||
    '{"followers_list":"self","followers_count":"self"}'::jsonb WHERE principal_id = '${ownerId}'`);
  for (const route of [followersPath, followingPath]) {
    await page.goto(base + route);
    await checkPrivateRelationship(page, authorPath, check, 'CSR second member ' + route);
    await page.eval("document.getElementById('relationship-title').focus()");
    await page.key('Tab');
    await page.waitFor("document.activeElement?.id === 'rel-back-profile'", 'CSR Tab reaches the private guard Back link');
    await page.key('Enter');
    await page.waitFor(`location.pathname === ${JSON.stringify(authorPath)} &&
      document.activeElement?.id === 'author-profile-heading'`, 'CSR guard Back focuses the canonical profile');
  }
  const { browserContextId } = await page.cdp.send('Target.createBrowserContext');
  try {
    const owner = await openPage(browserContextId);
    for (const route of [followersPath, followingPath]) {
      await owner.goto(base + route);
      await checkPrivateRelationship(owner, authorPath, check, 'CSR guest ' + route);
    }
    await owner.goto(base + '/me');
    await owner.waitFor(q(LOGIN + '-email'), 'native author sign-in');
    await loginCredentials(owner, authorEmail, SECRET_A);
    await owner.click(LOGIN + '-submit');
    await owner.waitFor(`${STANDING} === 'active'`, 'independent native author session');
    for (const route of [followersPath, followingPath]) {
      await owner.goto(base + route);
      await owner.waitFor(q('#relationship-empty'), 'CSR owner can open its own private direction ' + route);
    }
    standaloneFixtureSql(`UPDATE author_profiles SET policies = policies ||
      '{"followers_list":"everyone","followers_count":"everyone"}'::jsonb WHERE principal_id = '${ownerId}'`);

    await page.send('Page.bringToFront');
    await nativeAuthorMetrics(owner, page, {base, check});
  } finally {
    await page.cdp.send('Target.disposeBrowserContext', { browserContextId });
  }
  await page.send('Page.bringToFront');
  await standaloneWorkViewCheck(page, { args, check });
  // #388 starts signed out and measures baseline text in this disposable Chrome profile.
  // The appearance checks above deliberately saved settings for one of its readers.
  await page.eval(`for (const key of Object.keys(localStorage)) {
    if (key.startsWith('vink.ui.member.')) localStorage.removeItem(key);
  }`);
  await readerSave(page, { args, check, openPage,
    reader: { email: readerEmail, password: SECRET_B },
    other: { email: authorEmail, password: SECRET_A } });
}
