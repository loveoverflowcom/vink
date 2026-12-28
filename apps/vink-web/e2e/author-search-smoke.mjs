import { confirmTwice, checkPending } from './confirm-dialog.mjs';
import { captureRequest, holdAnswer } from './auth-browser-network.mjs';
import { ledger, burst } from './profile-wake.mjs';
// #295, #354, #566, #621, #622 and #704: real SSR, Chrome and native Identity against disposable PostgreSQL databases.
import { writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { checkExploreModesTabAndAx, searchR5 } from './discovery-smoke.mjs';
import { fill, HYDRATED, mailedCode, q, registrationProof, STANDING } from './auth-smoke.mjs';
import { authorFixtureSql } from './author-fixtures.mjs';

const MODE = '/?search=authors';
const SEARCH = '/api/v1/authors';
const INPUT = '#public-query';
const HEADING = '#author-search-results-heading';
const NOTE = '#author-search-note';
const EMPTY = '#author-search-empty';
const CLEAR = '#clear-public-search';
const ERROR = '#author-search-error';
const LOADING = '#author-search-loading';
const NOTICE = '#author-search-notice';
const SELF = '.vk-author-search__self';
const SHIFT = 8; // CDP Input modifier bit
const COPY = {
  suggestions: 'Tác giả đề xuất',
  matches: query => `Tác giả khớp “${query}”`,
  empty: 'Không tìm thấy tác giả',
  emptySuggestions: 'Chưa có tác giả đề xuất.',
  hint: 'Thử một từ khóa khác.',
  unavailable: 'Chưa tải được danh sách tác giả',
  retry: 'Thử lại',
  loading: 'Đang tìm tác giả…',
  notice: 'Một hồ sơ không còn truy cập được; danh sách đã cập nhật.',
  self: 'Bạn',
};
const textOf = selector => `${q(selector)}?.textContent.trim()`;
const hasCopy = (selector, copy) => `${textOf(selector)} === ${JSON.stringify(copy)}`;
const searchParam = key => `new URL(location.href).searchParams.get(${JSON.stringify(key)})`;
const HAS_ROWS = 'document.querySelectorAll("#author-search-list > li").length';
const row = handle => '#search-author-' + handle;
const currentAuthor = 'tac-gia-thu-01';
const secondPageAuthor = 'tac-gia-thu-15';
const pen = 'Đặng Minh Hòa';
const absentQuery = 'Không có bút danh này';
const queryUrl = (query) => MODE + '&q=' + encodeURIComponent(query);
const ENDPOINTS = {
  register: '/api/v1/auth/password/register',
  principal: '/api/v1/auth/principal',
  session: '/api/v1/auth/session',
  ownProfile: '/api/v1/me/profile',
};

function seed() {
  authorFixtureSql(`BEGIN;
    CREATE TEMP TABLE author_lookup ON COMMIT DROP AS
     SELECT md5('author-search-web-' || i)::uuid AS id,
            'tac-gia-thu-' || lpad(i::text, 2, '0') AS handle
       FROM generate_series(1, 16) i;
    INSERT INTO principals (id, display_name)
      SELECT id, 'Đặng Minh Hòa' FROM author_lookup;
    INSERT INTO principal_bindings (principal_id, authority, subject_id)
      SELECT id, 'vink-identity', id::text FROM author_lookup;
    INSERT INTO author_handle_names (principal_id, handle)
      SELECT id, handle FROM author_lookup;
    INSERT INTO author_handle_names (principal_id, handle)
      SELECT id, 'ten-cu-rieng' FROM author_lookup WHERE handle = 'tac-gia-thu-01';
    INSERT INTO author_profiles (principal_id, current_handle)
      SELECT id, handle FROM author_lookup;
    UPDATE author_handle_rollout SET ready = true;
   COMMIT;`);
}

async function enter(page) {
  // A native GET can remove the current CDP execution context within this key press.
  for (const type of ['keyDown', 'keyUp']) {
    await page.send('Input.dispatchKeyEvent', {
      type, key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13, nativeVirtualKeyCode: 13,
      ...(type === 'keyDown' ? { text: '\r' } : {}),
    });
  }
}

async function back(page) {
  const { entries, currentIndex } = await page.send('Page.getNavigationHistory', {});
  await page.send('Page.navigateToHistoryEntry', { entryId: entries[currentIndex - 1].id });
}

async function intercept(page, pattern, handler) {
  const listener = message => {
    if (message.sessionId !== page.sessionId || message.method !== 'Fetch.requestPaused') return;
    handler(message.params);
  };
  page.cdp.listeners.push(listener);
  await page.send('Fetch.enable', { patterns: [{ urlPattern: pattern, requestStage: 'Request' }] });
  return async () => {
    page.cdp.listeners.splice(page.cdp.listeners.indexOf(listener), 1);
    await page.send('Fetch.disable');
  };
}

async function discoveryModeStability(page, base, check) {
  const works = '#search-scope-works';
  const authors = '#search-scope-authors';
  const selected = selector => `${q(selector)}?.getAttribute('aria-current') === 'page'`;
  for (const [width, scale] of [[1280, 100], [390, 100], [390, 150], [320, 150], [320, 200]]) {
    await page.viewport(width, 850);
    await page.goto(base + '/?search=all');
    await page.waitFor(`${HYDRATED} && ${q(authors)}`, 'shared Discovery shell and Search scopes');
    await page.eval(`document.documentElement.style.fontSize = '${scale}%'; document.fonts.ready`);
    await page.send('Emulation.setEmulatedMedia', { features: [
      { name: 'prefers-reduced-motion', value: 'reduce' },
    ] });
    await page.eval(`window.discoverySnapshot = {
      field: ${q(INPUT)},
      scopes: ${q('.vk-search-scopes')}, origin: performance.timeOrigin,
    }`);
    const stable = async label => check(await page.eval(`(() => {
      const b = window.discoverySnapshot;
      return b.field === ${q(INPUT)} && !${q('#open-public-search, .vk-explore-modes')}
        && b.scopes === ${q('.vk-search-scopes')} && b.origin === performance.timeOrigin
        && document.documentElement.scrollWidth <= innerWidth + 1;
    })()`), `#677 ${width}px/${scale}% ${label} keeps the shell and scope navigation stable`);
    await page.eval(`${q(works)}.focus()`);
    await page.key('Tab');
    check(await page.eval(`document.activeElement === ${q(authors)} && ${q(authors)}.matches(':focus-visible')
      && !${q('#explore-mode-following')}`), '#677 guest keyboard reaches the Authors scope');
    const held = [];
    const release = await intercept(page, base + SEARCH + '*', params => held.push(params.requestId));
    try {
      await page.key('Enter');
      try {
        await page.waitFor(`${selected(authors)} && ${q(LOADING)}`, 'Authors selected while its response is pending');
      } catch (error) {
        const state = await page.eval(`({url: location.href, selected: ${selected(authors)}, loading: !!${q(LOADING)}, rows: ${HAS_ROWS}, active: document.activeElement?.id, input: !!${q(INPUT)}})`);
        process.stderr.write('#717 held Authors timeout ' + JSON.stringify({width, scale, held: held.length, ...state}) + '\n');
        throw error;
      }
      await stable('Authors loading');
      if (width === 390) {
        await page.capture('discover-shell-authors-loading-' + scale, {
          requiredTargets: [INPUT, authors, LOADING],
        });
      }
      await page.eval(`${q(works)}.focus()`);
      await page.key('Enter');
      await page.waitFor(`${selected(works)} && ${q('#public-results')}`, 'Works selected before Authors resolves');
      for (const requestId of held.splice(0)) {
        await page.send('Fetch.continueRequest', { requestId }).catch(() => {});
      }
      check(await page.eval(`!${q(HEADING)} && ${selected(works)}`), '#677 late Authors result stays outside Works');
      await stable('Works after switching while loading');
    } finally {
      for (const requestId of held) await page.send('Fetch.continueRequest', { requestId }).catch(() => {});
      await release();
    }
    await page.eval('history.back()');
    await page.waitFor(`${selected(authors)} && ${HAS_ROWS} === 12`, 'Back restores the Authors URL and suggestions');
    await stable('Back to Authors');
    await page.eval('history.forward()');
    await page.waitFor(selected(works), 'Forward restores Works scope');
    await stable('Forward to Works');
  }
  await page.send('Emulation.setEmulatedMedia', { features: [] });
  await page.viewport(1280);
}

// #704 supersedes the #566/#621 direct-URL gate: a Following URL gives every non-member the
// public Tất cả. Only a confirmed member enters the mode; unconfirmed authority keeps the URL.
async function followingGuest(page, base, check, outbox, openSibling) {
  const feed = '/?mode=following';
  const username = 'following_guest_704';
  const password = 'synthetic following browser fixture';
  const account = '/me?next=' + encodeURIComponent(feed);
  const publicView = `${q('#explore-mode-works')}?.getAttribute('aria-current') === 'page'
    && ${q('#community-stream')}?.getAttribute('aria-label') === 'Tác phẩm khám phá'
    && !!${q('#community-stream .vk-public-row, #community-stream .vk-empty-state, #community-stream [role=status]')}`;
  const canonical = `location.pathname === '/' && !${searchParam('mode')} && !location.hash`;
  const noGate = `!${q('#explore-mode-following, #following-feed-heading, [data-feed-state], #feed-sign-in, #following-cards, dialog[open]')}
    && !document.body.textContent.includes('Gần hơn với tác giả')`;
  const railSignIn = `[...document.querySelectorAll('a[href="/me"]')].some(link =>
    !link.closest('#explore') && link.textContent.includes('Đăng nhập'))`;
  const memberFeed = `location.search === '?mode=following' && ${q('[data-feed-state="no-follows"]')}
    && ${q('#explore-mode-following[aria-current="page"]')}`;
  // The own-profile read adds the address row above this link and moves it down on a phone: point
  // at the link only once that read has settled.
  const returnLink = `${STANDING} === 'active' && ${q('#me-return-link')}
    && ${q('#account-profile-address[aria-busy="false"]')}`;
  let privateReads = 0;
  const watchFeed = ({sessionId, method, params}) => {
    if (sessionId === page.sessionId && method === 'Network.requestWillBeSent' &&
        new URL(params.request.url).pathname === '/api/v1/me/following-feed') privateReads++;
  };
  page.cdp.listeners.push(watchFeed);
  try {
    const response = await fetch(base + feed);
    const ssr = {cache: response.headers.get('cache-control'), html: await response.text()};
    check(ssr.cache?.includes('no-store') && /id="explore-mode-works"[^>]*aria-current="page"/.test(ssr.html)
      && ssr.html.includes('aria-label="Tác phẩm khám phá"') && !ssr.html.includes('data-feed-state')
      && !ssr.html.includes('explore-mode-following') && !ssr.html.includes('Gần hơn với tác giả')
      && !ssr.html.includes('feed-sign-in'), '#704 SSR of a Following URL is the public Tất cả');

    await page.goto(base + '/?search=all');
    await page.waitFor(HYDRATED, 'prior Discovery entry hydrates');
    const entries = await page.eval('history.length');
    await page.eval(`location.assign(${JSON.stringify(feed + '#work-legacy-anchor')})`);
    await page.waitFor(`${HYDRATED} && ${canonical} && ${publicView}`,
      '#704 confirmed guest is replaced onto the public Tất cả');
    check(await page.eval(`${noGate} && ${railSignIn} && history.length === ${entries + 1}
      && !document.title.includes('Đang theo dõi')`) && privateReads === 0,
      '#704 guest direct link: no gate, no private read, one history entry and a public title');
    await checkExploreModesTabAndAx(page, {check, label: '#704 guest after a Following URL', member: false});
    await page.eval('history.back()');
    await page.waitFor(`${searchParam('search')} === 'all' && !${searchParam('mode')}`,
      '#704 Back leaves the canonical entry without returning to Following');
    await page.eval('history.forward()');
    await page.waitFor(`${HYDRATED} && ${canonical} && ${publicView} && ${noGate}`, '#704 Forward restores public Tất cả');

    const query = 'mưa thu';
    await page.send('Page.navigate', {url: base + `${feed}&search=works&q=${encodeURIComponent(query)}&cursor=feed-private`});
    await page.waitFor(`${HYDRATED} && !${searchParam('mode')}
      && ${searchParam('search')} === 'works' && ${searchParam('q')} === ${JSON.stringify(query)}
      && !${searchParam('cursor')} && ${q('#explore')}?.dataset.search === 'open'
      && ${q('#search-scope-works')}?.getAttribute('aria-current') === 'page'`,
      '#704 public search scope and query survive, the feed cursor does not');
    check(await page.eval(noGate) && privateReads === 0, '#704 public search fallback mounts no Following state');

    await page.goto(base + feed, base + '/');
    await page.waitFor(`${HYDRATED} && ${canonical} && ${publicView}`, 'p0016 scene settles on public Tất cả');
    for (const [width, height, theme] of [[1440, 900, 'dark'], [390, 844, 'light']]) {
      await page.viewport(width, height);
      const scene = `${width}x${height}-${theme}-100`;
      const facts = await page.eval(`(async () => {
        const root = document.documentElement;
        root.dataset.theme = '${theme}';
        root.dataset.text = '100';
        await document.fonts.ready;
        await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
        scrollTo(0, 0);
        return {
          xOverflow: root.scrollWidth - root.clientWidth,
          modes: [...document.querySelectorAll('.vk-explore-modes a')].map(link => link.id),
          current: document.querySelector('.vk-explore-modes [aria-current=page]')?.id,
          gate: !(${noGate}),
          rail: ${railSignIn},
        };
      })()`);
      check(facts.xOverflow <= 1 && facts.current === 'explore-mode-works' && !facts.gate && facts.rail
        && !facts.modes.includes('explore-mode-following'), `#704 p0016 guest Following URL ${scene} (${JSON.stringify(facts)})`);
      await page.capture('explore-following-guest-704-' + scene, {
        boundary: 'Chrome + Identity + scratch App PostgreSQL', scenario: 'following-guest',
        requiredTargets: ['#explore-mode-works', '#community-stream'],
      });
    }
  } finally {
    page.cdp.listeners = page.cdp.listeners.filter(listener => listener !== watchFeed);
  }

  await page.viewport(390, 844);
  await page.eval('delete document.documentElement.dataset.text');
  await page.goto(base + account);
  await page.waitFor(q('#password-login'), 'guest reaches real Auth R3 with the Following return');
  await page.click('#use-registration');
  await registrationProof(page, outbox, username + '@example.test');
  await fill(page, '#password-register-username', username);
  await fill(page, '#password-register-password', password);
  await page.click('#password-register-submit');
  await page.waitFor(`${STANDING} === 'needs_principal' && ${q('#pen-name-form')}`, 'Identity registration needs a principal');
  await page.goto(base + feed, base + '/');
  await page.waitFor(`${HYDRATED} && ${canonical} && ${publicView} && ${noGate}`,
    '#704 a session without a pen name reads public Tất cả, no completion gate in Explore');
  await page.goto(base + account);
  await page.waitFor(q('#pen-name'), 'Account still owns pen-name completion with the Following return');
  await fill(page, '#pen-name', 'Độc giả thử luồng theo dõi');
  await page.click('#pen-name-save');
  await page.waitFor(returnLink, 'real principal and safe return link');
  await page.click('#me-return-link');
  await page.waitFor(memberFeed, 'confirmed account returns to its own Following results and gets the selected tab');
  check(await page.eval(`fetch(location.href).then(response => response.text()).then(html =>
    !html.includes('id="explore-mode-following"') && !html.includes('data-feed-state')
    && /id="explore-mode-works"[^>]*aria-current="page"/.test(html))`),
    '#704 a member cookie still gets the actor-free public SSR before hydration');

  // Unconfirmed authority is not a guest: the URL stays until the held session answer arrives.
  const held = [];
  const release = await intercept(page, base + '/api/v1/auth/session', ({requestId}) => held.push(requestId));
  try {
    await page.goto(base + feed);
    await page.waitFor(`${HYDRATED} && location.search === '?mode=following' && ${publicView}`,
      'unconfirmed member sees public Tất cả while the session answer is held');
    check(held.length > 0 && await page.eval(`${noGate} && location.search === '?mode=following'`),
      '#704 an unconfirmed session is neither redirected nor shown a gate');
    for (const requestId of held.splice(0)) await page.send('Fetch.continueRequest', {requestId}).catch(() => {});
  } finally {
    for (const requestId of held) await page.send('Fetch.continueRequest', {requestId}).catch(() => {});
    await release();
  }
  await page.waitFor(memberFeed, '#704 the confirmed member keeps the requested Following mode');

  const sibling = await openSibling();
  await sibling.goto(base + '/me');
  await sibling.waitFor(q('#settings-link'), 'signed in');
  await sibling.click('#settings-link');
  await sibling.waitFor(q('#sign-out'), 'registered account can sign out');
  await sibling.click('#sign-out');
  await sibling.waitFor(`${STANDING} === 'anonymous'`, 'Identity confirms sign-out');
  await page.waitFor(`${canonical} && ${publicView} && ${noGate}`,
    '#704 cross-tab sign-out replaces the mounted Following with public Tất cả, no gate');
  await page.send('Page.bringToFront');
  await page.goto(base + account);
  await page.waitFor(q('#password-login'), 'password sign-in retains Following return context');
  await fill(page, '#password-login-username', username);
  await fill(page, '#password-login-password', password);
  await page.click('#password-login-submit');
  await page.waitFor(returnLink, 'password sign-in confirms a new session');
  await page.click('#me-return-link');
  await page.waitFor(memberFeed, 'existing account reads its Following results after password sign-in');
}

async function backThroughUnhydratedProfile(page, base, path, selector, query) {
  await page.send('Network.setCacheDisabled', { cacheDisabled: true });
  const heldWasm = [];
  const releaseWasm = await intercept(page, base + '/pkg/vink_bg.wasm*', ({ requestId }) => heldWasm.push(requestId));
  try {
    await back(page);
    await page.waitFor(`location.pathname === ${JSON.stringify(path)} && ${q(selector)} && !(${HYDRATED})`,
      'first Back reaches profile HTML before hydration at ' + path);
    await back(page);
    await page.waitFor(`location.pathname === '/' && new URL(location.href).searchParams.get('q') === ${JSON.stringify(query)}`,
      'second Back reaches the original author-search URL');
  } finally {
    for (const requestId of heldWasm) await page.send('Fetch.continueRequest', { requestId }).catch(() => {});
    await releaseWasm();
    await page.send('Network.setCacheDisabled', { cacheDisabled: false });
  }
}

function fetchInPage(page, path, options = {}) {
  return page.eval(`(async () => {
    const response = await fetch(${JSON.stringify(path)}, ${JSON.stringify(options)});
    return { status: response.status, body: await response.text() };
  })()`);
}

async function provision(page, name, outbox) {
  const post = (path, payload) => fetchInPage(page, path, {
    method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(payload),
  });
  const email = name + '.lookup@example.test';
  const challenge = await post(ENDPOINTS.register + '/challenges', {email});
  if (challenge.status !== 202) throw new Error('registration challenge: ' + challenge.status);
  const code = await mailedCode(outbox, email, new Set());
  const register = await post(ENDPOINTS.register, {
    email, code,
    username: 'author_lookup_' + name,
    password: 'synthetic-browser-password-for-' + name,
  });
  if (register.status !== 200) throw new Error('password fixture registration: ' + register.status);
  const principal = await post(ENDPOINTS.principal, { pen_name: 'Độc giả thử nghiệm ' + name });
  if (principal.status !== 201) throw new Error('password fixture binding: ' + principal.status);
}

async function waitForPresentation(page, expression, label, presentation) {
  try {
    await page.waitFor(expression, label, 8000);
  } catch (error) {
    if (error.message !== `timed out waiting for ${label}`) throw error;
    presentation(false, error.message);
    return;
  }
  presentation(true, label);
}

async function emptyPresentation(page, presentation) {
  await fill(page, INPUT, absentQuery);
  await enter(page);
  await page.waitFor(`${searchParam('q')} === ${JSON.stringify(absentQuery)}
    && ${q(EMPTY)} && ${HAS_ROWS} === 0`, 'search succeeds with zero matching authors');
  presentation(await page.eval(`${hasCopy(EMPTY + ' .vk-empty-state__title', COPY.empty)}
    && ${hasCopy(EMPTY + ' .vk-empty-state__message', COPY.hint)}
    && ${q(EMPTY + ' [role=status]')} && !${q(EMPTY + ' a')}
    && ${q(EMPTY + ' img')}.getAttribute('alt') === ''`),
    '#713 empty author search has one concise status, decorative artwork and no local actions');

  await page.click('#search-scope-works');
  await waitForPresentation(page, `location.pathname === '/' && ${searchParam('search')} === 'works'
    && ${searchParam('q')} === ${JSON.stringify(absentQuery)}
    && ${q('#public-query')}?.value === ${JSON.stringify(absentQuery)}`,
    '#713 Works chip receives the same query', presentation);
  await page.click('#search-scope-authors');
  await page.waitFor(q(EMPTY), 'return to the empty author query before clearing');

  await page.click(CLEAR);
  await waitForPresentation(page, `location.search === '?search=authors' && ${hasCopy(HEADING, COPY.suggestions)}
    && ${HAS_ROWS} === 12 && ${q(INPUT)}?.value === '' && document.activeElement === ${q(INPUT)}`,
    '#713 dock X returns to suggestions and focuses the author search field', presentation);
}

function unavailableAnswer(page, requestId) {
  return page.send('Fetch.fulfillRequest', {
    requestId, responseCode: 503,
    responseHeaders: [{ name: 'Content-Type', value: 'application/json' }],
    body: Buffer.from('{"error":{"code":"dependency_unavailable"}}').toString('base64'),
  });
}

async function initialOutage(page, base, check, presentation) {
  const query = '@' + secondPageAuthor;
  const release = await intercept(page, base + SEARCH + '?*', ({ requestId, request }) => {
    if (new URL(request.url).searchParams.get('q') === query) {
      unavailableAnswer(page, requestId).catch(() => {});
    } else {
      page.send('Fetch.continueRequest', { requestId }).catch(() => {});
    }
  });
  try {
    await fill(page, INPUT, query);
    await enter(page);
    await page.waitFor(q(ERROR), 'first author search page receives the injected 503');
    check(await page.eval(`!${q(EMPTY)} && ${HAS_ROWS} === 0`),
      'initial author search outage is distinct from a successful empty result');
    const error = await page.eval(textOf(ERROR));
    presentation(await page.eval(`${q(ERROR)}.getAttribute('role') === 'alert'`)
      && error.includes(COPY.unavailable),
      `S3 initial outage explains that results are unavailable (found ${JSON.stringify(error)})`);
  } finally {
    await release();
  }

  // The previous SSR view rendered its retry as a sibling of the alert.
  const retry = `${ERROR} a, ${ERROR} + a`;
  check(await page.eval(hasCopy(retry, COPY.retry)), 'initial outage offers a Thử lại link');
  await page.click(retry);
  await waitForPresentation(page, `${q(row(secondPageAuthor))} && ${HAS_ROWS} === 1 && !${q(ERROR)}`,
    'S3 Thử lại restores the exact Handle result after the injected 503', presentation);
}

function assertNotice(page, presentation) {
  return waitForPresentation(page, `(() => {
    const notices = document.querySelectorAll(${JSON.stringify(NOTICE)});
    return notices.length === 1 && notices[0].matches('p[role="status"]')
      && notices[0].textContent.trim() === ${JSON.stringify(COPY.notice)};
  })()`, 'S5 Back announces the removed profile exactly once', presentation);
}

async function openOwnRow(page, base) {
  const profile = await fetchInPage(page, ENDPOINTS.ownProfile);
  if (profile.status !== 200) throw new Error('own Profile fixture read: ' + profile.status);
  const { handle } = JSON.parse(profile.body);
  if (!handle) throw new Error('own Profile fixture has no public Handle');
  const url = base + queryUrl('@' + handle);
  await page.goto(url);
  await page.waitFor(`${HYDRATED} && ${q(row(handle))} && ${HAS_ROWS} === 1`, 'exact provisioned Handle result is hydrated');
  return { url, handle };
}

async function authorRowInteraction(page, theme, check) {
  const link = q(row(currentAuthor));
  const follow = q('#search-follow-' + currentAuthor);
  await page.eval(`${link}.scrollIntoView({ block: 'center' }); ${link}.focus()`);
  await page.key('Tab');
  check(await page.eval(`document.activeElement === ${follow}`), 'R5 Tab reaches the separate Follow action');
  await page.key('Tab', SHIFT);
  const focus = await page.eval(`(() => {
    const link = ${link};
    const style = getComputedStyle(link);
    const [r, g, b] = style.outlineColor.match(/[0-9.]+/g).map(Number);
    const luminance = channels => channels.map(value => value / 255)
      .map(value => value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4)
      .reduce((sum, value, i) => sum + value * [0.2126, 0.7152, 0.0722][i], 0);
    let bg = link.parentElement;
    while (bg && getComputedStyle(bg).backgroundColor === 'rgba(0, 0, 0, 0)') bg = bg.parentElement;
    const color = getComputedStyle(bg).backgroundColor.match(/[0-9.]+/g).map(Number).slice(0, 3);
    const values = [luminance([r, g, b]), luminance(color)].sort((a, b) => b - a);
    const {left, right} = link.getBoundingClientRect();
    const outset = parseFloat(style.outlineWidth) + parseFloat(style.outlineOffset);
    return {
      shown: document.activeElement === link && link.matches(':focus-visible') && style.outlineStyle === 'solid',
      ratio: (values[0] + 0.05) / (values[1] + 0.05),
      fits: left >= outset && right + outset <= document.documentElement.clientWidth,
    };
  })()`);
  check(focus.shown && focus.fits && focus.ratio >= 3, `R5 ${theme} focus stays visible at 3:1 or higher (${JSON.stringify(focus)})`);
  const point = await page.eval(`(() => {
    const { x, y, height } = ${link}.getBoundingClientRect();
    return { x: x + 22, y: y + height / 2 };
  })()`);
  const state = () => page.eval(`(async () => {
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    const link = ${link};
    const style = getComputedStyle(link);
    return {
      color: style.backgroundColor,
      hovered: link.matches(':hover'),
      pressed: link.matches(':active'),
      motion: style.transitionDuration,
    };
  })()`);
  const outside = { x: 0, y: 0 };
  let idle, hover, pressed;
  await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'reduce' }] });
  try {
    check(await page.eval("matchMedia('(hover: hover)').matches && matchMedia('(prefers-reduced-motion: reduce)').matches"),
      'R5 pointer probe uses a hover-capable pointer and reduced motion');
    await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', ...outside });
    idle = await state();
    await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', ...point });
    hover = await state();
    await page.send('Input.dispatchMouseEvent', { type: 'mousePressed', button: 'left', clickCount: 1, ...point });
    pressed = await state();
  } finally {
    // Release outside the link so navigation remains covered by the profile round trips.
    await page.send('Input.dispatchMouseEvent', { type: 'mouseReleased', button: 'left', clickCount: 1, ...outside });
    await page.send('Emulation.setEmulatedMedia', { features: [] });
  }
  check(!idle.hovered && hover.hovered && !hover.pressed && pressed.pressed
    && new Set([idle.color, hover.color, pressed.color]).size === 3
    && idle.motion.split(',').every(duration => parseFloat(duration) <= 0.001),
    `R5 ${theme} idle, hover and pressed are distinct under reduced motion (${JSON.stringify({ idle, hover, pressed })})`);
  return { theme, focus, idle, hover, pressed };
}

async function longHandleReflow(page, base, args, presentation) {
  const handle = 'zzztacgiakiemthudongtieudevaketqua0123';
  const id = 'f211b8b0-31d4-4393-8203-25c1c4bd08cf';
  const name = 'Người viết những lá thư dài qua bốn mùa và những đêm mưa trên cửa sổ';
  // Add this author after pagination and retirement checks so their fixture counts stay stable.
  authorFixtureSql(`BEGIN;
    INSERT INTO principals (id, display_name) VALUES ('${id}', '${name}');
    INSERT INTO principal_bindings (principal_id, authority, subject_id)
      VALUES ('${id}', 'vink-identity', '${id}');
    INSERT INTO author_handle_names (principal_id, handle) VALUES ('${id}', '${handle}');
    INSERT INTO author_profiles (principal_id, current_handle) VALUES ('${id}', '${handle}');
    COMMIT;`);

  const query = '@' + handle;
  const link = q(row(handle));
  await page.goto(base + queryUrl(query));
  await page.waitFor(`${HYDRATED} && ${link} && ${HAS_ROWS} === 1`, 'exact unbroken Handle fixture');
  const evidence = [];
  for (const [width, theme, scale] of [[320, 'dark', 200], [390, 'light', 100], [390, 'light', 200]]) {
    await page.viewport(width);
    const layout = await page.eval(`(async () => {
      const root = document.documentElement;
      root.dataset.theme = '${theme}';
      root.style.fontSize = '${scale}%';
      await document.fonts.ready;
      await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
      const heading = ${q(HEADING)};
      const row = ${link}.closest('li');
      const handle = row.querySelector('.vk-ui-byline__handle');
      const name = row.querySelector('.vk-ui-identity-name');
      const nameStyle = getComputedStyle(name);
      const handleStyle = getComputedStyle(handle);
      const edges = ({ left, right }) => [left, right];
      const textEdges = node => {
        const range = document.createRange();
        range.selectNodeContents(node);
        return Array.from(range.getClientRects(), edges);
      };
      return {
        clientWidth: root.clientWidth, scrollWidth: root.scrollWidth,
        heading: edges(heading.getBoundingClientRect()),
        headingText: textEdges(heading),
        row: edges(row.getBoundingClientRect()),
        handleBounds: edges(handle.getBoundingClientRect()),
        singleHandleLine: handleStyle.textOverflow === 'ellipsis' && handleStyle.whiteSpace === 'nowrap'
          && handle.clientHeight <= parseFloat(handleStyle.lineHeight) + 1,
        twoNameLines: nameStyle.webkitLineClamp === '2'
          && name.clientHeight <= 2 * parseFloat(nameStyle.lineHeight) + 1,
        fullName: name.textContent.trim() === ${JSON.stringify(name)}
          && ${link}.getAttribute('aria-label') === ${JSON.stringify('Mở hồ sơ ' + name + ' (' + query + ')')},
        exactMark: handle.querySelector('mark')?.textContent === ${JSON.stringify(query)},
        fullText: heading.textContent.includes(${JSON.stringify(query)})
          && handle.textContent.trim() === ${JSON.stringify(query)}
          && ${link}.getAttribute('aria-label').includes(${JSON.stringify(query)}),
      };
    })()`);
    const inside = ([left, right]) => right > left && left >= -1 && right <= layout.clientWidth + 1;
    const bounds = [layout.heading, layout.row, ...layout.headingText, layout.handleBounds];
    evidence.push({ width, theme, scale, ...layout });
    presentation(layout.fullText && layout.fullName && layout.exactMark && layout.twoNameLines
      && layout.singleHandleLine && layout.scrollWidth <= layout.clientWidth + 1 && bounds.every(inside),
      `S6 exact long @handle fits the heading and row at ${width}px/${theme}/${scale}% (${JSON.stringify(layout)})`);
    if (width === 320) {
      await page.capture('author-search-exact-long-320-dark-200', {
        boundary: 'Chrome + native Identity + scratch App PG', scenario: 'authors-exact', textScale: scale,
        requiredTargets: [HEADING, row(handle)],
      });
      await page.eval(`${link}.scrollIntoView({block: 'center'})`);
      await page.capture('author-search-exact-row-320-dark-200', {
        boundary: 'Chrome + native Identity + scratch App PG', scenario: 'authors-exact', textScale: scale,
        requiredTargets: [row(handle)],
      });
    }
  }
  const { nodes } = await page.send('Accessibility.getFullAXTree');
  const profile = nodes.find(node => node.role?.value === 'link' && node.name?.value === `Mở hồ sơ ${name} (${query})`);
  const listed = nodes.filter(node => ['list', 'listitem'].includes(node.role?.value));
  writeFileSync(join(dirname(args.state), 'author-search-exact-evidence.json'), JSON.stringify({
    geometry: evidence, profile, listed,
  }, null, 2));
  presentation(profile && listed.some(node => node.role.value === 'listitem'),
    'R5 AX retains list semantics and the complete accessible identity for a clipped name');
}

export async function authorSearch(page, { args, check, openPage, textContrast }) {
  // Run every presentation contract against both baseline and candidate using the same scenario.
  // Collect only presentation failures so the legacy fixture and interaction checks stay fail-fast.
  const failures = [];
  const presentation = (condition, label) => {
    if (condition) check(condition, label);
    else {
      console.error(`  FAIL ${label}`);
      failures.push(label);
    }
  };
  seed();
  const base = args.base;
  const exact = await fetch(base + queryUrl('@' + currentAuthor));
  const html = await exact.text();
  check(exact.status === 200 && exact.headers.get('cache-control') === 'no-store'
    && html.includes('href="/@' + currentAuthor + '"') && html.includes(pen)
    && !html.includes('href="/@tac-gia-thu-02"'), 'SSR exact Handle is a standalone public row');
  const alias = await fetch(base + '/@ten-cu-rieng', { redirect: 'manual' });
  const aliasSearch = await fetch(base + SEARCH + '?q=%40ten-cu-rieng').then(r => r.json());
  check(alias.status === 301 && alias.headers.get('location') === '/@' + currentAuthor
    && aliasSearch.authors.length === 0, 'historical Handle resolves from its URL and stays outside search');

  await page.send('Network.setBlockedURLs', { urls: [base + '/pkg/vink.js*', base + '/pkg/vink_bg.wasm*'] });
  await page.send('Emulation.setScriptExecutionDisabled', { value: true });
  try {
    await page.goto(base + '/');
    check(await page.eval(`!${q('#explore-mode-following, #explore-mode-ranking')}
      && document.querySelectorAll('.vk-explore-modes a').length === 1
      && ${q('#explore-mode-works[aria-current="page"]')} && !(${HYDRATED})`),
      '#677 guest SSR exposes only Tất cả with Reputation disabled');
    check(await page.eval(`document.querySelectorAll('#open-public-search').length === 1
      && ${q('#open-public-search')}?.getClientRects().length > 0 && !${q('[role=search]')}`),
      '#717 bare SSR root exposes one usable Search entry');
    await page.eval(`${q('#open-public-search')}.focus()`);
    await enter(page);
    await page.waitFor(`${q('#search-scope-authors')} && !(${HYDRATED})`, 'native Search entry opens canonical server mode');
    await page.eval(`${q('#search-scope-authors')}.focus()`);
    await enter(page);
    await page.waitFor(`${q(INPUT)} && new URL(location.href).searchParams.get('search') === 'authors'`, 'native keyboard selects Authors');
    await fill(page, INPUT, pen);
    await enter(page);
    await page.waitFor(`new URL(location.href).searchParams.get('search') === 'authors' && new URL(location.href).searchParams.get('q') === ${JSON.stringify(pen)} && ${HAS_ROWS} === 12`, 'native root entry submits canonical author GET');
    check(await page.eval(`!(${HYDRATED}) && ${q('#author-search-more')}?.href.includes('cursor=')`), '#717 root keyboard journey works without hydration');
    await page.goto(base + '/?mode=following');
    check(await page.eval(`location.search === '?mode=following'
      && ${q('#explore-mode-works[aria-current="page"]')} && !${q('#explore-mode-following')}
      && ${q('#community-stream')}?.getAttribute('aria-label') === 'Tác phẩm khám phá'
      && !${q('[data-feed-state], #feed-sign-in, #following-cards')} && !(${HYDRATED})
      && [...document.querySelectorAll('a[href="/me"]')].some(link => link.textContent.includes('Đăng nhập'))`),
      '#704 before JavaScript confirms the session, a Following URL is the public Tất cả; the rail keeps Đăng nhập');
    await page.goto(base + MODE);
    await page.waitFor(q(INPUT), 'SSR author search form before Web bundle');
    await fill(page, INPUT, pen);
    await enter(page);
    await page.waitFor(`new URL(location.href).searchParams.get('q') === ${JSON.stringify(pen)} && ${HAS_ROWS} === 12`, 'native GET without hydration');
    check(await page.eval(`!(${HYDRATED}) && ${q('#author-search-more')}.href.includes('cursor=')`),
      'native form and paginated link usable without JavaScript');
  } finally {
    await page.send('Emulation.setScriptExecutionDisabled', { value: false });
    await page.send('Network.setBlockedURLs', { urls: [] });
  }

  // The native launcher is the same element after a delayed bootstrap; hydration must not steal focus.
  const delayedBootstrap = [];
  const releaseBootstrap = await intercept(page, base + '/pkg/vink.js*', params => delayedBootstrap.push(params.requestId));
  try {
    await page.send('Page.navigate', {url: base + '/'});
    await page.waitFor(`${q('#open-public-search')} && !(${HYDRATED})`, '#717 root before delayed hydration');
    const deadline = Date.now() + 10000;
    while (!delayedBootstrap.length && Date.now() < deadline) await new Promise(resolve => setTimeout(resolve, 20));
    check(delayedBootstrap.length > 0, '#717 bootstrap actually held');
    await page.eval(`window.nativeSearchEntry = ${q('#open-public-search')}; nativeSearchEntry.focus()`);
  } finally {
    await releaseBootstrap();
  }
  await page.waitFor(HYDRATED, '#717 root after delayed hydration');
  check(await page.eval(`nativeSearchEntry === ${q('#open-public-search')} && document.activeElement === nativeSearchEntry`),
    '#717 delayed hydration retains native launcher and focus');
  await page.goto(base + MODE);
  await page.waitFor(HYDRATED, 'hydrate Author search before legacy history check');
  await page.eval("history.replaceState({...history.state, unrelated:'kept', vinkProfileReturn:{source:location.pathname + location.search, id:42, cursor:'old'}}, '')");
  await page.reload();
  await page.waitFor(`${HYDRATED} && ${q(INPUT)} && history.state.unrelated === 'kept'`, 'Author search accepts an older malformed locator and keeps sibling history');
  await searchR5(page, {base, check, textContrast});
  await discoveryModeStability(page, base, check);
  const { browserContextId } = await page.cdp.send('Target.createBrowserContext');
  try {
    await followingGuest(await openPage(browserContextId), base, check, args.outbox,
      () => openPage(browserContextId));
  } finally {
    await page.cdp.send('Target.disposeBrowserContext', { browserContextId });
  }
  await page.goto(base + '/');
  const entry = '#search-scope-authors';
  await page.waitFor(HYDRATED, 'Khám phá is interactive');
  await page.click('#open-public-search');
  await page.waitFor(q(entry), 'Authors is reachable in the Search dock');
  check(await page.eval(`!${q('.vk-explore-modes, #open-public-search')} && !!${q(entry)}`), 'guest Search replaces browse navigation');
  await page.click(entry);
  await page.waitFor(`${HYDRATED} && ${HAS_ROWS} === 12`, 'guest author suggestions');
  presentation(await page.eval(`${hasCopy(HEADING, COPY.suggestions)}
    && !${q(NOTE)} && !${textOf('.vk-author-search')}.includes('Ai cũng thấy')`),
    'S1 suggestions use the exact heading without a public-list note');
  check(await page.eval(`!${q('#author-search-list button, #author-search-list ' + SELF)}`),
    'R5 guest suggestions read public identities without viewer membership controls');
  for (const [width, height, theme] of [[390, 844, 'light'], [834, 1112, 'light'], [834, 1112, 'dark']]) {
    await page.viewport(width, height);
    await page.eval(`document.documentElement.dataset.theme = '${theme}'`);
    await page.capture(`author-suggestions-guest-${width}x${height}-${theme}-100`, {
      boundary: 'Chrome guest + scratch App PG', scenario: 'authors-suggestions', textScale: 100,
      requiredTargets: [HEADING, row(currentAuthor)],
    });
  }
  await page.viewport(1280);
  await page.eval("delete document.documentElement.dataset.theme");
  const guest = await fetch(base + SEARCH + '?q=' + encodeURIComponent(pen)).then(r => r.text());
  await page.eval(`${q(INPUT)}.focus()`);
  await page.waitFor(`document.activeElement === ${q(INPUT)}`, 'author search field receives focus');
  await page.send('Input.imeSetComposition', { text: 'Đặng', selectionStart: 4, selectionEnd: 4 });
  await page.eval(`${q(INPUT)}.dispatchEvent(new KeyboardEvent('keydown', {
    key: 'Enter', isComposing: true, bubbles: true, cancelable: true
  })); ${q('#public-search')}.requestSubmit()`);
  check(await page.eval(`!new URL(location.href).searchParams.has('q') && ${HAS_ROWS} === 12`),
    'IME keeps the current view and ignores submit before commit');
  await page.send('Input.insertText', { text: pen });
  await fill(page, INPUT, pen);
  await enter(page);
  await page.waitFor(`new URL(location.href).searchParams.get('q') === ${JSON.stringify(pen)} && ${HAS_ROWS} === 12`,
    'Vietnamese query after IME commit');
  await page.waitFor(`document.activeElement?.id === 'author-search-results-heading'`, 'focus after submitting search');

  const heading = await page.eval(textOf(HEADING));
  presentation(heading === COPY.matches(pen),
    `S1 heading includes the committed Vietnamese query (found ${JSON.stringify(heading)})`);

  let held;
  let oldNetworkId;
  let resolveOldFinished;
  const old = new Promise(resolve => { held = resolve; });
  const oldFinished = new Promise(resolve => { resolveOldFinished = resolve; });
  const observeOld = message => {
    if (message.sessionId === page.sessionId && message.params?.requestId === oldNetworkId
        && ['Network.loadingFinished', 'Network.loadingFailed'].includes(message.method)) {
      resolveOldFinished();
    }
  };
  page.cdp.listeners.push(observeOld);
  const releaseOld = await intercept(page, base + SEARCH + '?*', ({ requestId, networkId, request }) => {
    if (new URL(request.url).searchParams.get('q') === 'truy van cu') {
      oldNetworkId = networkId;
      held(requestId);
    } else page.send('Fetch.continueRequest', { requestId }).catch(() => {});
  });
  await fill(page, INPUT, 'truy van cu');
  await enter(page);
  const oldRequest = await Promise.race([old, new Promise((_, reject) =>
    setTimeout(() => reject(new Error('old query was not intercepted')), 5000))]);
  await page.waitFor(`${q('[inert][aria-busy=true] #author-search-list li')} && ${q('#search-results > .vk-refresh-progress')}`,
    '#1250 delayed query retains the previous authors');
  check(await page.eval(`${HAS_ROWS} === 12 && !${q(LOADING)} && ${textOf(HEADING)} === ${JSON.stringify(heading)}
    && ${q(HEADING)}.closest('[aria-hidden=true]') && document.activeElement.id === 'search-results'`),
    '#1250 AC-07 the retained group keeps its own heading outside the accessibility tree and focus');
  await fill(page, INPUT, '@' + currentAuthor);
  await enter(page);
  await page.waitFor(`${q(row(currentAuthor))} && ${HAS_ROWS} === 1`, 'new query resolves while old transport waits');
  await page.send('Fetch.continueRequest', { requestId: oldRequest }).catch(() => {});
  await Promise.race([oldFinished, new Promise((_, reject) =>
    setTimeout(() => reject(new Error('delayed query did not finish or cancel')), 5000))]);
  page.cdp.listeners.splice(page.cdp.listeners.indexOf(observeOld), 1);
  await releaseOld();
  check(await page.eval(`(async () => {
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    return new URL(location.href).searchParams.get('q') === '@${currentAuthor}'
      && ${HAS_ROWS} === 1 && ${q(row(currentAuthor))};
  })()`),
    'a delayed old response cannot change the committed scope');

  const handleSelector = row(currentAuthor) + ' .vk-ui-byline__handle';
  const nameSelector = row(currentAuthor) + ' .vk-ui-byline__name';
  presentation(await page.eval(`${hasCopy(handleSelector, '@' + currentAuthor)}
    && ${textOf(handleSelector + ' mark')}?.replace(/^@/, '') === ${JSON.stringify(currentAuthor)}
    && ${hasCopy(nameSelector, pen)} && !${q(nameSelector + ' mark')}`),
    'S6 exact @ query highlights the Handle and keeps the pen name plain');

  const grouped = await fetch(base + '/?search=all&q=' + encodeURIComponent(pen));
  const groupedHtml = await grouped.text();
  check(grouped.status === 200 && (groupedHtml.match(/class="vk-author-search__row"/g) || []).length === 4
    && groupedHtml.includes('id="search-more-authors"'),
    '#713 grouped author SSR offers continuation when the real source returns more');
  await emptyPresentation(page, presentation);
  await initialOutage(page, base, check, presentation);

  await fill(page, INPUT, pen);
  await enter(page);
  await page.waitFor(`${HAS_ROWS} === 12 && ${q('#author-search-more')}`, 'fresh query resets cursor');
  const failAppend = await intercept(page, base + SEARCH + '?*', ({ requestId, request }) => {
    if (new URL(request.url).searchParams.has('cursor')) {
      unavailableAnswer(page, requestId).catch(() => {});
    } else page.send('Fetch.continueRequest', { requestId }).catch(() => {});
  });
  await page.eval(`${q('#author-search-more')}.focus()`);
  await enter(page);
  await page.waitFor(`document.querySelector('[role=alert]')?.textContent.includes('Chưa tải thêm')`, 'append outage has recovery');
  check(await page.eval(`${HAS_ROWS} === 12 && document.activeElement.id === 'author-search-more'`),
    'append outage preserves the prior page and keeps the retry focused');
  await failAppend();
  await enter(page);
  // The last page takes “Tải thêm” away, and the app moves its focus to the first new row a frame
  // later. Choose another row only after that move.
  await page.waitFor(`${HAS_ROWS} === 16 && ${q(row(secondPageAuthor))}
    && document.querySelectorAll('#author-search-list > li')[12].contains(document.activeElement)`,
    'real second page after retry, with focus on its first row');
  await page.eval(`${q(row(secondPageAuthor))}.focus()`);
  await enter(page);
  await page.waitFor(`location.pathname === '/@${secondPageAuthor}' && ${q('#author-profile-heading')}`,
    'profile of second-page author without works');
  await back(page);
  await page.waitFor(`location.search.includes('search=authors') && ${q(row(secondPageAuthor))}
    && document.activeElement?.id === 'search-author-${secondPageAuthor}'`, 'Back restores mode, query, appended row and keyboard focus');
  check(await page.eval(`new URL(location.href).searchParams.get('q') === ${JSON.stringify(pen)}`),
    'Back keeps exact Vietnamese search query');
  check(await page.eval(`!document.querySelector('#author-search-first')`),
    '#804 valid restored cursor page omits permanent Về trang đầu');

  await page.goto(base + queryUrl(pen) + '&cursor=stale-author-cursor');
  await page.waitFor(`${HYDRATED} && ${q('#author-search-first')}`, 'stale author cursor offers Về trang đầu recovery');
  await page.eval(`${q('#author-search-first')}.focus()`);
  await enter(page);
  await page.waitFor(`${HAS_ROWS} === 12 && ${q(row(currentAuthor))}`, 'first page recovery action clears stale cursor');

  await page.goto(base + queryUrl(pen));
  await page.waitFor(`${HYDRATED} && ${HAS_ROWS} === 12`, 'restore first page before auth');
  await provision(page, 'alpha', args.outbox);
  await page.goto(base + queryUrl(pen));
  const action = `document.querySelector(${JSON.stringify(row(currentAuthor))})?.closest('li').querySelector('button')`;
  await page.waitFor(`${action}?.textContent.trim() === 'Theo dõi'`, 'first real session gets the Follow button');
  check(await page.eval(`(() => {
    const paths = performance.getEntriesByType('resource').map(entry => new URL(entry.name).pathname);
    return paths.filter(path => path === '/api/v1/me/follows/membership').length === 1
      && !paths.some(path => path.endsWith('/relationship/me'));
  })()`), 'the visible author page uses one membership batch and no per-row reads');
  const membershipReads = '(' + ledger + ').filter(r => r.handles)';
  await page.eval(burst);
  await new Promise(resolve => setTimeout(resolve, 300));
  const wake = await page.eval(ledger);
  console.log('1121 search wake', JSON.stringify(wake));
  check(wake.filter(r => r.handles).length === 1 && !wake.some(r => r.endpoint === 'authors'),
    'ordinary wake does not repeat search or membership');
  const mirror = await openPage();
  await mirror.goto(base + queryUrl(pen));
  await mirror.waitFor(action, 'same session in another tab');
  await page.send('Page.bringToFront');
  await page.eval(`${q('#author-search-more')}.focus()`);
  await enter(page);
  await page.waitFor(membershipReads + '.length === 2', 'membership after append');
  const followGeometry = `(() => {
    const button = ${action};
    const {x, y, width, height} = button.getBoundingClientRect();
    const row = button.closest('li').getBoundingClientRect();
    const status = button.closest('.vk-author-search__follow').querySelector('[role="status"]');
    return {x, y, width, height, row: row.height, status: status?.getBoundingClientRect().height ?? -1,
      statuses: [...button.closest('.vk-author-search__follow').querySelectorAll('[role="status"]')]
        .map(node => node.className + ':' + node.textContent.trim())};
  })()`;
  await page.eval(`${action}.scrollIntoView({block:'center'}); ${action}.focus()`);
  const idleGeometry = await page.eval(followGeometry);
  await page.eval(`${action}.focus()`);
  await enter(page);
  await page.waitFor(`${action}?.textContent.trim() === 'Đang theo dõi'`,
    'Follow writes through the Graph owner and reflects committed membership');
  // The row's own invalidation reloads membership; the ACK must survive that reload (#851).
  await page.waitFor(`performance.getEntriesByType('resource').filter(entry =>
    new URL(entry.name).pathname === '/api/v1/me/follows/membership').length >= 3`,
    '#851 Follow invalidation reloads the membership batch');
  await new Promise(resolve => setTimeout(resolve, 300));
  await mirror.waitFor(`${action}?.textContent.trim() === 'Đang theo dõi'`, 'other tab reconciles Follow');
  const local = await page.eval(membershipReads);
  const remote = await mirror.eval(membershipReads);
  console.log('1121 membership', JSON.stringify({local, remote}));
  check(local.length === 3 && local[0].handles === 12 && local[1].handles === await page.eval(HAS_ROWS) - 12 &&
    local[2].handles === 1 && remote.length === 2 && remote.every(r => r.handles === 12),
    'append checks new rows, local Follow checks its target and a null broadcast rechecks all visible rows');
  const ackGeometry = await page.eval(followGeometry);
  check(['x', 'y', 'width', 'height', 'row'].every(key => Math.abs(idleGeometry[key] - ackGeometry[key]) <= 1)
      && ackGeometry.status <= 1 && await page.eval(`${action}.closest('.vk-author-search__follow')
        .querySelector('[role="status"]')?.textContent.trim() === 'Đã theo dõi tác giả.'`),
    `#851 Follow keeps its action geometry and announces the ACK without visible copy (${JSON.stringify({idleGeometry, ackGeometry})})`);
  const relationship = await fetchInPage(page, SEARCH + '/' + currentAuthor + '/relationship/me');
  check(relationship.status === 200 && JSON.parse(relationship.body).following,
    'the first viewer’s confirmed membership is persisted by Graph');
  check((await fetchInPage(page, SEARCH + '?q=' + encodeURIComponent(pen))).body === guest,
    'first viewer gets the same public JSON bytes, order and cursor as the guest');

  // Hold a real full reply from before a second tab changes this edge.
  const heldMembership = await holdAnswer(page, 'GET', '/api/v1/me/follows/membership');
  await mirror.eval("const hint = new BroadcastChannel('vink-follow-changes'); hint.postMessage(null); hint.close()");
  check(await heldMembership.held() === 200, 'unkeyed signal holds a real membership response');
  const writes = captureRequest(mirror, 'PUT', SEARCH + '/' + currentAuthor + '/relationship/me');
  const changeInMirror = async label => {
    await mirror.send('Page.bringToFront');
    await mirror.eval(`${action}.focus()`);
    await enter(mirror);
    if (label === 'Theo dõi') {
      const dialog = "document.querySelector('.vk-author-search__follow dialog[open]')";
      await mirror.waitFor(`${dialog}?.contains(document.activeElement) && document.activeElement.textContent.trim() === 'Hủy'`, 'Unfollow asks first and focuses Cancel');
      await enter(mirror);
      await mirror.waitFor(`!${dialog} && document.activeElement === ${action} && ${action}.textContent.trim() === 'Đang theo dõi'`, 'Cancel preserves membership and returns focus');
      check(writes.count() === 0, 'opening and canceling Unfollow sends no mutation');
      await enter(mirror);
      await mirror.waitFor(dialog, 'reopen Unfollow confirmation');
      const id = 'search-unfollow-' + currentAuthor;
      const ack = await holdAnswer(mirror, 'PUT', SEARCH + '/' + currentAuthor + '/relationship/me');
      await confirmTwice(mirror, id, check);
      check(await ack.held() === 200, 'the App commits the search Unfollow');
      await checkPending(mirror, id, check);
      await ack.finish();
      await mirror.waitFor(`!${dialog} && document.activeElement === ${action}`, 'Unfollow returns focus to the search row');
    }
    await page.waitFor(`${action}?.textContent.trim() === '${label}'`, 'other tab updates this edge to ' + label);
  };
  try {
    await changeInMirror('Theo dõi');
    check(writes.count() === 1, 'only confirmation sends exactly one Unfollow command');
  } finally {
    writes.close();
    await heldMembership.finish(false, true);
  }
  check(await page.eval(`${action}?.textContent.trim() === 'Theo dõi'`), 'late membership cannot undo the newer Unfollow');
  await changeInMirror('Đang theo dõi');
  await mirror.send('Page.close');
  await page.send('Page.bringToFront');
  const batches = await page.eval(membershipReads + '.length');
  await page.eval("window.dispatchEvent(new PageTransitionEvent('pageshow',{persisted:true}))");
  await page.waitFor(membershipReads + '.length === ' + (batches + 1) + ' && ' + HAS_ROWS + ' === 12 && ' + action + "?.textContent.trim() === 'Đang theo dõi'",
    'simulated persisted pageshow renews the first page and membership');
  const own = await openOwnRow(page, base);
  const ownLink = q(row(own.handle));
  const selfInRow = `${ownLink}?.closest('li').querySelector(${JSON.stringify(SELF)})`;
  const ssrIsPublic = await page.eval(`(async () => {
    const response = await fetch(${JSON.stringify(own.url)});
    if (!response.ok) return false;
    const document = new DOMParser().parseFromString(await response.text(), 'text/html');
    const row = ${ownLink}?.closest('li');
    return Boolean(row && !row.querySelector(${JSON.stringify(SELF + ', button')}));
  })()`);
  presentation(ssrIsPublic, 'S7 signed-in SSR shows the public row without viewer text or Follow');
  await waitForPresentation(page, `${selfInRow}?.textContent.trim() === ${JSON.stringify(COPY.self)}
    && !${ownLink}.contains(${selfInRow}) && !${ownLink}.closest('li').querySelector('button')
    && performance.getEntriesByType('resource').filter(entry =>
      new URL(entry.name).pathname === ${JSON.stringify(ENDPOINTS.ownProfile)}).length === 1`,
    'S7 owner sees Bạn outside the profile link, has no Follow button and uses one own-profile read', presentation);

  const pending = await holdAnswer(page, 'GET', SEARCH, url => url.searchParams.get('q') === pen);
  await fill(page, INPUT, pen);
  await enter(page);
  check(await pending.held() === 200, '#1250 held another real author search');
  await page.waitFor(`${selfInRow} && ${ownLink}.closest('[inert]')`, 'own row is retained before sign-out');
  check((await fetchInPage(page, ENDPOINTS.session, { method: 'DELETE' })).status === 204, 'first session signs out');
  await page.eval("const channel = new BroadcastChannel('vink-session'); channel.postMessage('changed'); channel.close()");
  await page.waitFor(`!${ownLink} && !${q(SELF)} && !${q('#search-results [inert]')} && ${q(LOADING)}`,
    '#1250 the cross-tab cookie change clears the retained identity before the held response');
  check(await page.eval(`${textOf(LOADING)} === ${JSON.stringify(COPY.loading)}`),
    'S4 search after the session change says Đang tìm tác giả…');
  await pending.finish(false, true);
  await page.waitFor(`${HAS_ROWS} === 12 && !${q(SELF)}`, 'the new public page has no signed-out identity');
  await page.goto(own.url);
  await page.waitFor(`${HYDRATED} && ${ownLink}`, 'guest opens the same exact Handle result');
  const guestFollow = q('#search-follow-' + own.handle);
  await page.waitFor(`${guestFollow}?.textContent.trim() === 'Theo dõi' && !${selfInRow}`, 'guest sees the natural Follow action on an author result');
  await page.capture('809-search-guest-follow', {boundary: 'real-app-guest-author-search'});
  const followHref = await page.eval(`new URL(${guestFollow}.href).searchParams.get('next')`);
  check(followHref === '/@' + own.handle, 'Follow carries only the public author target');
  await page.eval(`${guestFollow}.focus()`);
  await enter(page);
  await page.waitFor(`location.pathname === '/me' && ${q('#password-login')}`, 'explicit keyboard Follow opens real Auth');
  await back(page);
  await page.waitFor(`${guestFollow} && location.href === ${JSON.stringify(own.url)}`, 'Back returns to the same author search');
  await provision(page, 'beta', args.outbox);
  await page.goto(own.url);
  await page.waitFor(`${ownLink}?.closest('li').querySelector('button')?.textContent.trim() === 'Theo dõi'`,
    'second session can follow the first viewer as an author');
  presentation(await page.eval(`!${selfInRow}`), 'S7 a different account does not inherit Bạn');
  await page.goto(base + queryUrl(pen));
  await page.waitFor(`${action}?.textContent.trim() === 'Theo dõi'`, 'second real session sees only its own Follow state');
  check((await fetchInPage(page, SEARCH + '?q=' + encodeURIComponent(pen))).body === guest,
    'second viewer gets identical public search bytes after a private Follow');

  await page.viewport(390, 844);
  await page.goto(base + '/?search=all&q=' + encodeURIComponent('@' + currentAuthor));
  await page.waitFor(`${HYDRATED} && ${q('#community-stream')}
    && ${q('#author-search-results-heading')} && ${action}?.textContent.trim() === 'Theo dõi'`,
    '#713 signed-in Search All keeps the author action when works are empty');
  await page.eval(`document.documentElement.dataset.theme = 'dark';
    document.documentElement.style.fontSize = '200%'; document.fonts.ready`);
  await page.send('Emulation.setTouchEmulationEnabled', { enabled: true });
  try {
    for (const following of [true, false]) {
      const point = await page.eval(`(() => {
        const target = ${action};
        target.scrollIntoView({block: 'center'});
        const rect = target.getBoundingClientRect();
        const x = rect.x + rect.width / 2, y = rect.y + rect.height / 2;
        return target.contains(document.elementFromPoint(x, y)) ? {x, y, id: 1} : null;
      })()`);
      check(Boolean(point), '#677 Search All Follow is a reachable touch target at 390px and 200%');
      await page.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [point] });
      await page.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
      if (!following) {
        const confirm = '.vk-author-search__follow dialog[open] .vk-ui-button--filled';
        await page.waitFor(q(confirm), 'touch asks for confirmation before Unfollow');
        await page.click(confirm);
      }
      const label = following ? 'Đang theo dõi' : 'Theo dõi';
      await page.waitFor(`${action}?.textContent.trim() === ${JSON.stringify(label)}`,
        '#677 touch updates the Follow action in Search All');
      const status = await fetchInPage(page, SEARCH + '/' + currentAuthor + '/relationship/me');
      check(status.status === 200 && JSON.parse(status.body).following === following,
        '#677 touch writes the expected relationship to Graph');
    }
  } finally {
    await page.send('Emulation.setTouchEmulationEnabled', { enabled: false });
    await page.viewport(1280, 900);
  }
  await page.goto(base + queryUrl(pen));
  await page.waitFor(`${action}?.textContent.trim() === 'Theo dõi'`, 'Authors scope shows the updated relationship');
  check(await page.eval(`!document.querySelector(${JSON.stringify(row(currentAuthor))}).contains(${action})`),
    'profile link and Follow remain distinct keyboard targets');
  const { nodes } = await page.send('Accessibility.getFullAXTree');
  check([currentAuthor, 'tac-gia-thu-02'].every(handle => nodes.some(node =>
    node.role?.value === 'link' && node.name?.value === `Mở hồ sơ ${pen} (@${handle})`)),
    'AX names distinguish identical pen names by Handle');
  check(nodes.some(node => node.role?.value === 'button' && node.name?.value === 'Theo dõi'
      && node.description?.value?.includes('@' + currentAuthor)),
    'AX describes Follow in the context of its author');

  const rowGeometry = [];
  const rowInteractions = [];
  for (const width of [320, 390, 834, 1440]) {
    for (const theme of ['light', 'dark']) {
      for (const scale of width <= 390 ? [100, 150, 200] : [100, 150]) {
        await page.viewport(width);
        await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 0, y: 0 });
        const layout = await page.eval(`(async () => {
          const root = document.documentElement;
          root.dataset.theme = '${theme}';
          root.style.fontSize = '${scale}%';
          await document.fonts.ready;
          await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
          await Promise.all(document.getAnimations().filter(animation =>
            Number.isFinite(animation.effect?.getComputedTiming().endTime))
            .map(animation => animation.finished.catch(() => {})));
          const link = ${q(row(currentAuthor))};
          const list = document.querySelector('#author-search-list');
          const rowEl = link.closest('li');
          const avatar = link.querySelector('.vk-ui-avatar');
          const name = link.querySelector('.vk-ui-identity-name');
          const handle = link.querySelector('.vk-ui-identity-handle');
          const heading = ${q(HEADING)};
          const button = ${action};
          const rect = element => {
            const {x, y, width, height} = element.getBoundingClientRect();
            return {x, y, width, height};
          };
          const listStyle = getComputedStyle(list);
          const rowStyle = getComputedStyle(rowEl);
          const linkRect = rect(link);
          const buttonRect = rect(button);
          const nameStyle = getComputedStyle(name);
          return {
            width: root.clientWidth, scrollWidth: root.scrollWidth,
            heading: rect(heading), list: rect(list), row: rect(rowEl), avatar: rect(avatar),
            link: linkRect, button: buttonRect, name: rect(name), handle: rect(handle),
            separation: buttonRect.y >= linkRect.y + linkRect.height - 1
              || buttonRect.x >= linkRect.x + linkRect.width - 1,
            flat: list.matches('ul[role="list"]') && rowEl.parentElement === list
              && listStyle.paddingInlineStart === '0px' && listStyle.marginBlockStart === '0px'
              && rowStyle.listStyleType === 'none' && rowStyle.borderTopLeftRadius === '0px'
              && [rowStyle.borderTopWidth, rowStyle.borderRightWidth, rowStyle.borderBottomWidth,
                rowStyle.borderLeftWidth].every(width => width === '0px')
              && rowStyle.backgroundColor === 'rgba(0, 0, 0, 0)' && rowStyle.boxShadow === 'none'
              && getComputedStyle(link).backgroundColor === 'rgba(0, 0, 0, 0)',
            type: { clamp: nameStyle.webkitLineClamp, weight: nameStyle.fontWeight,
              name: nameStyle.fontSize, handle: getComputedStyle(handle).fontSize },
          };
        })()`);
        rowGeometry.push({ viewport: width, theme, scale, ...layout });
        const inside = rect => rect.width > 0 && rect.x >= -1 && rect.x + rect.width <= layout.width + 1;
        check(layout.flat && layout.scrollWidth <= layout.width + 1 && layout.separation
          && [layout.row, layout.link, layout.button, layout.name, layout.handle].every(inside)
          && Math.abs(layout.heading.x - layout.avatar.x) <= 1
          && layout.avatar.width === 44 && layout.avatar.height === 44 && layout.row.height >= 68
          && layout.link.height >= 44 && layout.button.height >= 44 && layout.button.width >= 44
          && layout.type.clamp === '2' && Number(layout.type.weight) >= 600,
          `R5 flat rows and targets ${width}px / ${theme} / ${scale}% (${JSON.stringify(layout)})`);
        if (width === 390 && scale === 100) {
          await textContrast(page, theme, 'author-search', [INPUT, HEADING,
            row(currentAuthor) + ' .vk-ui-byline__name', row(currentAuthor) + ' .vk-ui-byline__handle',
            '#search-follow-' + currentAuthor]);
          rowInteractions.push(await authorRowInteraction(page, theme, check));
        }
        if ((width === 320 && theme === 'dark' && scale === 200)
            || (width === 1440 && theme === 'light' && scale === 100)) {
          await page.capture(`author-search-${width}-${theme}-${scale}`, {
            boundary: 'Chrome + native Identity + scratch App PG', scenario: 'authors', textScale: scale,
            requiredTargets: [HEADING, row(currentAuthor), '#search-follow-' + currentAuthor],
          });
        }
      }
    }
  }
  writeFileSync(join(dirname(args.state), 'author-search-r5-evidence.json'), JSON.stringify({
    geometry: rowGeometry, interactions: rowInteractions, ax: nodes.filter(node => ['list', 'listitem', 'link', 'button'].includes(node.role?.value)),
  }, null, 2));
  await page.viewport(1280);
  await page.click('#close-public-search');
  await page.waitFor(q('#explore-mode-following'), 'browse modes return after closing Search');
  await page.click('#explore-mode-following');
  const emptyFeedLink = '[data-feed-state=no-follows] a[href="/?search=authors"]';
  await page.waitFor(q(emptyFeedLink), 'empty Following Feed offers author search');
  await page.click(emptyFeedLink);
  await page.waitFor(`${q(INPUT)} && ${HAS_ROWS} === 12 && location.search === '?search=authors'`,
    'Feed’s author link opens the public suggestions in the shared route');

  // Revisit a native profile document, then traverse again before its WASM can hydrate.
  // This reproduces the two-document history timing reported on #293.
  const rapidQuery = "dang minh hoa";
  await page.goto(base + queryUrl(rapidQuery));
  await page.waitFor(`${HYDRATED} && ${q(row(currentAuthor))}`, 'first search document is ready');
  await page.eval(`${q(row(currentAuthor))}.focus()`);
  await enter(page);
  await page.waitFor(`location.pathname === '/@${currentAuthor}' && ${q('#author-profile-heading')}`, 'profile in history');
  check(await page.eval(`(() => {
    const avatar = document.querySelector('.vk-author-seal .vk-ui-avatar[data-tone="neutral"]');
    if (!avatar) return false;
    const css = getComputedStyle(avatar);
    const matches = (paint, token) => {
      const expected = css.getPropertyValue(token).trim();
      return expected !== '' && css.getPropertyValue(paint).trim() === expected;
    };
    return matches('--vk-ui-avatar-bg', '--vk-avatar-neutral')
      && matches('--vk-ui-avatar-fg', '--vk-on-avatar-neutral');
  })()`), 'the Product author seal keeps the neutral avatar palette');
  await page.goto(base + queryUrl('khong co but danh nay'));
  await page.waitFor(q('#author-search-empty'), 'second search document is ready');
  await backThroughUnhydratedProfile(page, base, '/@' + currentAuthor, '#author-profile-heading', rapidQuery);
  await page.waitFor(`${HYDRATED} && !${q('#author-profile-heading')} && ${q(row(currentAuthor))}
    && document.activeElement?.id === 'search-author-${currentAuthor}'`, 'rapid Back restores author mode, DOM and focus');
  presentation(await page.eval(`!${q(NOTICE)}`), 'S5 Back to a surviving author does not announce a missing profile');

  await page.viewport(1280);
  await page.goto(base + queryUrl(pen));
  await page.waitFor(`${HYDRATED} && ${q(row(currentAuthor))}`, 'search before profile retirement fixture');
  await page.eval(`${q(row(currentAuthor))}.focus()`);
  await enter(page);
  await page.waitFor(`location.pathname === '/@${currentAuthor}' && ${q('#author-profile-heading')}`, 'open current Handle before retirement');
  // Commit the browser fixture at the Social fence before cleanup. The Rust adapter and its
  // retry are exercised by the PostgreSQL suite.
  authorFixtureSql(`BEGIN;
    INSERT INTO social_retirements (principal_id, operation_id)
      SELECT principal_id, 'f720c1fb-5548-4d54-95de-15278fdddd81'
        FROM author_profiles WHERE current_handle = 'tac-gia-thu-01';
    UPDATE author_profiles SET current_handle = NULL WHERE current_handle = 'tac-gia-thu-01';
    COMMIT;`);
  const oldPath = '/@ten-cu-rieng';
  const retired = await fetch(base + oldPath, { redirect: 'manual' });
  check(retired.status === 410 && retired.headers.get('cache-control') === 'no-store'
    && !retired.headers.has('location') && !(await retired.text()).includes(pen),
    'an old URL has a retirement page and drops identity and redirect');
  await page.eval(`setTimeout(() => location.replace(${JSON.stringify(oldPath)}), 0); true`);
  await page.waitFor(`${HYDRATED} && location.pathname === ${JSON.stringify(oldPath)} && ${q('#profile-unavailable')}`,
    'the old Handle renders a retirement profile document in Chrome');
  await page.goto(base + queryUrl('khong co but danh nay'));
  await page.waitFor(q('#author-search-empty'), 'second search document after the retirement profile is ready');
  await backThroughUnhydratedProfile(page, base, oldPath, '#profile-unavailable', pen);
  await page.waitFor(`${HYDRATED} && new URL(location.href).searchParams.get('search') === 'authors'
    && !${q('#profile-unavailable')} && ${q('#author-search-list')} && !${q(row(currentAuthor))}
    && document.activeElement?.id === 'author-search-results-heading'`, 'rapid Back from the retired alias restores author results and fallback focus');
  // A forward traversal must still land on the 410 document, with the alias reserved.
  const { entries, currentIndex } = await page.send('Page.getNavigationHistory', {});
  await page.send('Page.navigateToHistoryEntry', { entryId: entries[currentIndex + 1].id });
  await page.waitFor(`${HYDRATED} && location.pathname === ${JSON.stringify(oldPath)} && ${q('#profile-unavailable')}`,
    'Forward from search keeps the historical URL on the retirement page');
  await back(page);
  await page.waitFor(`new URL(location.href).searchParams.get('q') === ${JSON.stringify(pen)}
    && ${q('#author-search-list')} && !${q(row(currentAuthor))}
    && document.activeElement?.id === 'author-search-results-heading'`, 'Back excludes retired author and focuses results');
  await assertNotice(page, presentation);
  const freshResults = await fetch(base + queryUrl(pen));
  presentation(freshResults.ok && !(await freshResults.text()).includes(COPY.notice),
    'S5 fresh SSR never contains the Back notice');
  authorFixtureSql('UPDATE author_handle_rollout SET ready = false');
  const unavailable = await fetch(base + MODE);
  const unavailableHtml = await unavailable.text();
  check(unavailable.status === 503 && !unavailableHtml.includes(COPY.emptySuggestions),
    'SSR unavailable and legitimate empty stay distinct');
  presentation(unavailableHtml.includes(COPY.unavailable),
    'S3 SSR unavailable uses the same heading and explanation as hydrated search');
  authorFixtureSql('UPDATE author_handle_rollout SET ready = true');

  await longHandleReflow(page, base, args, presentation);
  if (failures.length) {
    check(page.errors.length === 0, `no console errors or exceptions: ${page.errors.join(' | ')}`);
    throw new Error(`author search presentation: ${failures.length} failed assertions (see S1–S7 above)`);
  }
}
