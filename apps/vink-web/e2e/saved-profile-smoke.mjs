import { STANDING, cookies, fabricate, fill, q, signOut } from './auth-smoke.mjs';
import { captureRequest, hasPrivateNoStore, holdAnswer } from './auth-browser-network.mjs';
import { matchesAXButton } from './visual-evidence.mjs';

const WORK = '33333333-3333-4333-8333-333333333333';
const READER = '/w/' + WORK + '/mau-mua-tren-pho-cu';
const LIST = '/api/v1/me/saved-works';
const PAIR = LIST + '/' + WORK;
const NOT_FOUND = '[data-panel="error:not-found"]';
const ownLink = '#save-work-list a';
const open = '#saved-open-' + WORK;
const remove = '#saved-remove-' + WORK;

async function read(page, path) {
  return page.eval(`fetch(${JSON.stringify(path)}, {cache:'no-store'}).then(async r => ({
    status:r.status, cache:r.headers.get('cache-control'), body:r.ok ? await r.json() : null
  }))`);
}

async function documentFacts(page, path) {
  return page.eval(`fetch(${JSON.stringify(path)}).then(async r => {
    const html = await r.text();
    const dom = new DOMParser().parseFromString(html, 'text/html');
    return {status:r.status, privateMarkup:!!dom.querySelector('#profile-modes,#saved-list,#profile-saved-privacy')
      || /href="[^"]*\\/da-luu"/.test(html), notFound:dom.querySelector('${NOT_FOUND}')?.textContent.trim() ?? null};
  })`);
}

export async function savedProfileJourney(page, { args, check, ssr = false, lost = false }) {
  const { base } = args;
  await page.viewport(1024, 900);
  await page.send('Page.bringToFront');
  await page.goto(base + READER);
  await page.waitFor(`${q('#save-work')}?.hasAttribute('aria-pressed') &&
    ${q('#save-work')}?.getAttribute('aria-busy') !== 'true'`, '#389 real Reader membership loaded');
  if (await page.eval(`${q('#save-work')}?.getAttribute('aria-pressed') === 'true'`)) {
    await page.click('#save-work');
    await page.waitFor(`${q('#save-work')}?.getAttribute('aria-pressed') === 'false'`, '#389 prepare a fresh Reader save');
  }
  await page.click('#save-work');
  await page.waitFor(q(ownLink), '#389 Reader ACK opens the private destination');
  const path = await page.eval(`${q(ownLink)}.getAttribute('href')`);
  check(path === '/me/saved', 'Reader opens the account list directly');
  const publicPath = '/@' + (await read(page, '/api/v1/me/profile')).body.handle;
  const legacy = publicPath + '/da-luu';
  const [pub, saved, unknown] = await Promise.all([
    documentFacts(page, publicPath), documentFacts(page, legacy), documentFacts(page, '/khong/co/trang-nay'),
  ]);
  check(!pub.privateMarkup && !saved.privateMarkup &&
    (!ssr || (saved.status === 404 && unknown.status === 404 && saved.notFound === unknown.notFound)),
    '#389 documents omit private markup; SSR saved route has the ordinary 404 status and presentation');
  if (ssr) {
    const guest = await fetch(base + legacy);
    const html = await guest.text();
    check(guest.status === 404 && guest.headers.get('cache-control')?.includes('no-store')
      && guest.headers.get('x-robots-tag')?.includes('noindex')
      && !html.includes('id="saved-list"') && html.includes('Không tìm thấy trang này.'),
      '#389 SSR direct request without a session renders the same generic page');
  }
  await page.click(ownLink);
  await page.waitFor(q(open), '#389 real Reader → Mở Đã lưu → matching row');
  const title = await page.eval(`${q(open)}.textContent.trim()`);
  check(await matchesAXButton(page, remove, {name:'Bỏ lưu: ' + title}),
    '#389 Chrome AX identifies a separate unsave button with the readable title');
  const list = await read(page, LIST);
  check(list.status === 200 && hasPrivateNoStore(list.cache) && list.body.items.some(row => row.work_id === WORK)
    && !('total' in list.body) && await page.eval(`!${q('#profile-modes')} && ${q('#saved-heading')}?.textContent.trim() === 'Đã lưu'
      && document.querySelector('#saved-tail').textContent.trim()==='' && !document.querySelector('#saved-privacy-note')`),
    '#389 owner list response is no-store and has no total, and navigation marks the current page');

  // Replace only saved_at on the real membership response to distinguish calendar zones.
  const sample = structuredClone(list.body);
  sample.items.find(r => r.work_id === WORK).saved_at = '2026-11-27T18:30:00Z';
  const release = await fabricate(page, 'GET', LIST, 200, sample);
  const frozen = await page.send('Page.addScriptToEvaluateOnNewDocument',{source:"Date.now = () => Date.parse('2026-11-28T08:00:00Z')"});
  try {
    for (const [zone, label] of [['Asia/Ho_Chi_Minh','13 giờ trước'],['America/Los_Angeles','Hôm qua']]) {
      await page.send('Emulation.setTimezoneOverride',{timezoneId:zone});
      await page.goto(base + path);
      const time = `document.querySelector('#saved-row-${WORK} time')`;
      await page.waitFor(`${time}?.textContent === ${JSON.stringify(label)}`, 'saved_at in viewer calendar');
      check(await page.eval(`${time}.dateTime==='2026-11-27T18:30:00Z' && !${time}.closest('a')`), zone + ' Saved keeps its own authoritative instant');
    }
  } finally {
    await release();
    await page.send('Page.removeScriptToEvaluateOnNewDocument',{identifier:frozen.identifier});
    await page.send('Emulation.setTimezoneOverride',{timezoneId:''});
    const resumeRecent = await fabricate(page, 'GET', '/api/v1/me/recent-reads', 503,
      { error: {code:'dependency_unavailable', message:'test fixture'} });
    await page.goto(base + '/me');
    const section = 'section[aria-labelledby="recent-heading"]';
    await page.waitFor(q('#saved-profile-link') + ' && ' + q(section + ' [role=alert]'),
      '#1117 Saved stays available while Recent is unavailable');
    await resumeRecent();
    await page.click('#recent-retry');
    await page.waitFor(q('#recent-open-' + WORK), '#1117 retry loads the real foreground visit');
    check(await page.eval(`document.querySelectorAll('#recent-works li').length <= 15 &&
      document.querySelectorAll('#saved-preview li').length <= 3 &&
      document.querySelectorAll('#recent-open-${WORK}').length === 1 &&
      ${q('#recent-open-' + WORK)}.getAttribute('href') === '${READER}'`),
      '#1117 distinct visits link to Reader, independently of saved membership');
    for (const [width, theme, scale] of [[390,'dark',100], [320,'light',200], [1280,'light',100]]) {
      await page.viewport(width, 920);
      await page.eval(`document.documentElement.dataset.theme = '${theme}';
        document.documentElement.style.fontSize = '${scale}%';
        new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))`);
      check(await page.eval('document.scrollingElement.scrollWidth <= innerWidth + 1'),
        `#1117 library fits ${width}px at ${scale}%`);
      if (scale === 100) await page.capture(`account-library-${width}-${theme}`, {
        boundary:'real-reader-library', requiredTargets:['#settings-link','#recent-works','#saved-preview'],
      });
    }
    await page.eval("document.documentElement.style.fontSize = ''; delete document.documentElement.dataset.theme");
    await page.viewport(1024, 900);
    check(await page.eval(`${q('#saved-profile-link')}.getAttribute('href') === ${JSON.stringify(path)}
      && !!${q('#preview-open-' + WORK)} && !${q('#page-appearance,#sign-out')}`),
      'Account and Reader use the same private destination, including before handle setup');
    await page.eval(`${q('#recent-open-' + WORK)}.focus()`);
    await page.key('Enter');
    await page.waitFor(q('#reader-paper'), 'Recent opens Reader from the keyboard');
    await page.eval('history.back()');
    await page.waitFor(`document.activeElement?.id === 'recent-open-${WORK}'`,
      'Recent rechecks order and restores the opened work on Back');
    await page.click('#settings-link');
    await page.waitFor(`document.activeElement?.id === 'account-settings-title' && ${q('#page-appearance')}`,
      'Settings opens at the heading');
    await page.capture('account-settings', {boundary:'real-reader-library',
      requiredTargets:['#account-settings-title','#profile-privacy-link','#page-appearance','#sign-out']});
    await page.click('#library-back');
    await page.waitFor(`document.activeElement?.id === 'settings-link' && ${q('#saved-profile-link')}`,
      'Back from Settings restores its entry');
    await page.click('#saved-profile-link');
    await page.waitFor(q(open), 'Account opens the actual membership');
  }

  await page.goto(base + publicPath);
  await page.waitFor(q('#own-profile-edit-link svg[data-icon=edit-outline]'), 'owner has the pencil on Profile');
  await page.waitFor(q('a[href="/me"][aria-current=page]'), 'own profile selects Tài khoản');
  check(await page.eval(`!${q('#profile-modes,#saved-list')} && !!${q('#author-works-heading')}`),
    'public profile keeps Works and has no private tabs');
  await page.capture('account-public-profile', {boundary:'real-reader-library',
    requiredTargets:['#author-works-heading','#own-profile-edit-link']});
  // After verification the app can replace the legacy URL before the
  // first complete-document sample. Wait for the owner's final address.
  await page.goto(base + legacy, base + path);
  await page.waitFor(`location.pathname + location.search === ${JSON.stringify(path)} && ${q(open)}`,
    'verified legacy link replaces the address with the private list');
  check(await page.eval(`!${q('.vk-author-public')}`), 'no private copy of the author profile');
  if (!ssr) await geometry(page, check);

  const beforeTop = await page.eval(`${q(open)}.focus(); ${q(open)}.getBoundingClientRect().top`);
  await page.key('Enter');
  await page.waitFor(`location.pathname === '${READER}' && ${q('#reader-paper')}`, '#389 real keyboard opening to Reader');
  await page.eval('history.back()');
  await page.waitFor(`location.pathname + location.search === ${JSON.stringify(path)} && document.activeElement?.id === 'saved-open-${WORK}'`,
    '#389 Back verifies the list and restores focus by WorkId');
  check(Math.abs(await page.eval(`${q(open)}.getBoundingClientRect().top`) - beforeTop) <= 8,
    '#389 Back preserves the row viewport position where the page allows it');
  await page.key('Tab');
  await page.waitFor(`document.activeElement?.id === 'saved-remove-${WORK}'`, '#389 Tab moves from the Reader link to Bỏ lưu');
  const deletes = captureRequest(page, 'DELETE', PAIR);
  const hold = await holdAnswer(page, 'DELETE', PAIR);
  await page.key('Space');
  check(await hold.held() === 200 && await page.eval(`${q(remove)}?.getAttribute('aria-busy') === 'true' &&
    document.activeElement?.id === 'saved-remove-${WORK}' && ${q(open)} &&
    ${q(remove)}.closest('.vk-saved-row__action').querySelector('.vk-ui-arc[aria-hidden=true]')`),
    '#389 keeps the row and focus until the real unsave ACK');
  await page.key('Enter');
  await hold.finish(lost, true);
  if (lost) {
    await page.waitFor(`${q(open)} && ${q('#saved-list')}?.textContent.includes('Chưa xác nhận được.')`, '#389 lost ACK keeps the confirmed row');
    await page.click('#saved-list li .vk-saved-row__error button');
  }
  await page.waitFor(`!${q(open)} && ${q('#saved-snack')}?.textContent.includes('Đã bỏ lưu')`, '#389 unsave confirmed and announced');
  check(deletes.count() === 1 && (await read(page, PAIR)).body?.saved === false,
    '#389 exactly one DELETE, and pair readback confirms NotSaved');
  deletes.close();
  await page.waitFor(`${q('#saved-empty-heading')} && document.activeElement === ${q('#saved-empty-heading')}`,
    '#389 when the final focused row disappears, focus goes to the empty heading');
  return { path, publicPath, legacy };
}

async function geometry(page, check) {
  const bad = [];
  for (const width of [320, 390, 834, 1440]) {
    for (const theme of ['light', 'dark']) {
      for (const scale of [100, 150, 200]) {
        await page.viewport(width, width === 834 ? 1112 : 900);
        const facts = await page.eval(`(async () => {
          document.documentElement.dataset.theme = '${theme}';
          document.documentElement.style.fontSize = ${scale === 200 ? "'200%'" : "''"};
          if (${scale} === 150) document.documentElement.dataset.text = '150';
          else delete document.documentElement.dataset.text;
          await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
          const a = ${q(open)}.getBoundingClientRect(), b = ${q(remove)}.getBoundingClientRect();
          const row = ${q(open)}.closest('li');
          const title = row.querySelector('h3'), author = row.querySelector('.vk-saved-byline');
          const time = row.querySelector('time'), label = row.querySelector('.vk-saved-row__event-label');
          const modes = document.querySelector('#saved-heading').getBoundingClientRect();
          const timeBox = time.getBoundingClientRect(), eventBox = label?.getBoundingClientRect();
          const authorBox = author.getBoundingClientRect();
          const handle = author.querySelector('.vk-saved-byline__handle');
          const handleFits = !handle || (handle.clientHeight <= parseFloat(getComputedStyle(handle).lineHeight) + 1
            && handle.getBoundingClientRect().right <= authorBox.right + 1);
          const timeStyle = getComputedStyle(time), titleStyle = getComputedStyle(title);
          const separated = eventBox && (timeBox.left >= eventBox.right + 4 || timeBox.top >= eventBox.bottom);
          return {fits:document.scrollingElement.scrollWidth <= innerWidth + 1 && b.right <= innerWidth + 1,
            sizing:a.height >= 43.5 && Math.abs(b.height - 48) < 0.5 && Math.abs(b.width - 48) < 0.5,
            avatar:author.querySelector('.vk-ui-avatar').getBoundingClientRect().width <= 36,
            groupGap:row.getBoundingClientRect().top - modes.bottom,
            readingOrder:title.getBoundingClientRect().bottom <= authorBox.top && timeBox.top > authorBox.bottom,
            handleFits,
            titleLarger:parseFloat(titleStyle.fontSize) > parseFloat(timeStyle.fontSize),
            metadataColors:{foreground:timeStyle.color, background:getComputedStyle(time.closest('.vk-saved-card')).backgroundColor},
            metadataSplit:!!separated && label.textContent === 'Đã lưu' &&
              Number(getComputedStyle(label).fontWeight) > Number(timeStyle.fontWeight),
            eventContext:time.getAttribute('aria-description')?.startsWith('Đã lưu: ') &&
              !time.closest('a, button') && !time.hasAttribute('tabindex')};
        })()`);
        if (!(facts.fits && facts.sizing && facts.avatar && facts.groupGap >= 16 &&
            facts.readingOrder && facts.handleFits && facts.titleLarger && facts.metadataSplit && facts.eventContext)) {
          bad.push([width, theme, scale, facts]);
        }
        if ((width === 1440 && theme === 'light' && scale === 100) || (width === 390 && scale === 100) || (width === 320 && theme === 'dark' && scale === 200) ||
            (width === 834 && theme === 'light' && scale === 100)) {
          if (width === 320) {
            await page.eval("document.querySelector('#saved-list').scrollIntoView({block:'center',behavior:'instant'})");
          }
          console.log('#815 Saved geometry', width, theme, scale, JSON.stringify(facts));
          await page.capture(`saved-profile-${width}-${theme}-${scale}`, {
            requiredTargets:['#saved-heading', '#saved-list'], textScale:scale,
            requestedScene:{width,height:width===834 ? 1112 : 900,theme,scale}, geometry:facts,
          });
        }
      }
    }
  }
  check(bad.length === 0, '#389 responsive geometry across 24 viewport, theme and text-size combinations ' + JSON.stringify(bad));
  await page.eval("document.documentElement.style.fontSize = ''; document.documentElement.dataset.theme = 'light'");
  await page.viewport(1024, 900);
}

export async function savedProfilePrivacy(page, { args, check, openPage, paths, other }) {
  const { base } = args;
  const { legacy, path, publicPath } = paths;
  const { browserContextId } = await page.cdp.send('Target.createBrowserContext');
  const outsider = await openPage(browserContextId);
  try {
    const outsiderCalls = captureRequest(outsider, 'GET', LIST);
    await outsider.goto(base + publicPath);
    await outsider.waitFor(q('#author-works-heading'), '#389 guest public profile');
    check(await outsider.eval(`!${q('#profile-modes')}`), '#389 guest public profile has no saved navigation');
    check(await outsider.eval(`${q('#author-works-heading')}.textContent.trim() === 'Tác phẩm'
      && ${q('#author-works-heading')}.closest('section')?.getAttribute('aria-labelledby') === 'author-works-heading'`),
      '#585 public works retain a named section with the shorter heading');
    await outsider.goto(base + legacy);
    await outsider.waitFor(q(NOT_FOUND), '#389 guest direct destination returns ordinary NotFound');
    check(await outsider.eval(`${q(NOT_FOUND)}.querySelector('a[href="/"].vk-ui-button--tonal')
      ?.firstElementChild.matches('svg[data-icon=explore][aria-hidden=true]') &&
      !${q('#profile-saved-privacy')}`), '#612 denied Saved uses the shared leading Explore icon');
    check(outsiderCalls.count() === 0, '#389 guest never requests the private list');
    await outsider.goto(base + '/me');
    await outsider.waitFor(`${STANDING} === 'anonymous'`, '#389 CSR guest account form');
    await fill(outsider, '#password-login-username', other.username);
    await fill(outsider, '#password-login-password', other.password);
    await outsider.click('#password-login-submit');
    await outsider.waitFor(q('#settings-link'), '#389 second real account signed in');
    const outsiderProfile = await read(outsider, '/api/v1/me/profile');
    check(outsiderProfile.status === 200 && '/@' + outsiderProfile.body.handle !== publicPath,
      '#389 the second session is a different verified profile');
    const prior = outsiderCalls.count();
    await outsider.goto(base + publicPath);
    await outsider.waitFor(q('#author-works-heading'), '#389 another account can see the public works');
    await outsider.goto(base + legacy);
    await outsider.waitFor(q(NOT_FOUND), '#389 another account cannot open the private destination');
    check(outsiderCalls.count() === prior && await outsider.eval(`!${q('#saved-list')} && !${q('#profile-modes')}`),
      '#389 another account has the generic page and no private list request');
    outsiderCalls.close();

    await page.goto(base + legacy, base + path);
    await page.waitFor(q('#saved-empty-heading'), '#389 current owner sees only its own empty state');
    await page.goto(base + READER);
    await page.waitFor(`${q('#save-work')}?.getAttribute('aria-pressed') === 'false'`, '#389 prepare a populated answer for the stale-response check');
    await page.click('#save-work');
    await page.waitFor(q(ownLink), '#389 new confirmed save for the stale-response check');
    await page.goto(base + '/me');
    await page.waitFor(`${STANDING} === 'active'`, '#389 current owner can sign out in the other tab');
    const watcher = await openPage();
    await watcher.goto(base + '/me');
    await watcher.waitFor(q('#preview-open-' + WORK), '#389 same account has finished loading the preview');
    const stale = await holdAnswer(watcher, 'GET', LIST);
    await watcher.goto(base + legacy, base + path);
    check(await stale.held() === 200, '#389 real old-owner list response held in a second tab');
    await signOut(page, base);
    await watcher.waitFor(`${STANDING} === 'anonymous' && !${q('#saved-list')}`, '#389 logout in another tab fences the old saved projection');
    const cookie = (await cookies(outsider, base))['__Host-vink_session'];
    await watcher.send('Network.setCookie', {
      name:cookie.name, value:cookie.value, url:base, path:'/', secure:true, httpOnly:true, sameSite:cookie.sameSite,
    });
    await watcher.eval("window.dispatchEvent(new Event('focus'))");
    await stale.finish(false, true);
    check(await watcher.eval(`!${q(open)} && !${q('#saved-list')} && !${q('#profile-modes')}`),
      '#389 old response cannot render after logout and replacement with another real session');
  } finally {
    await page.cdp.send('Target.disposeBrowserContext', {browserContextId});
  }
}
