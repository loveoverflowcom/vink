// HANDLE-03/04. One real account, two owner tabs and an isolated guest in Chrome.
import { captureRequest } from './auth-browser-network.mjs';
import { authorFixtureSql } from './author-fixtures.mjs';
import { profileUnavailablePlacement } from './author-follow-smoke.mjs';
import { fabricate, fill, openAccount, openSettings } from './auth-smoke.mjs';

const field = '#author-handle';
const submit = '#author-handle-submit';
const edit = '#author-handle-open';
const dialog = '#author-handle-dialog';
const saved = '#handle-saved[data-setup="true"]';
const canonical = '/me/edit#dia-chi-tac-gia';
const has = (s) => 'document.querySelector(' + JSON.stringify(s) + ')';
const enabled = (s) => has(s + ':not([aria-disabled="true"])');
const own = (page) => page.eval('fetch("/api/v1/me/handle").then(r=>r.json())');

const link = '#own-handle-public-link';
const longHandle = 'nguyen-thi-hoang-anh-mua-thu-ha-noi-2f3d';

async function visitFromDraft(page, check, url, keyboard) {
  const prior = (await page.cdp.send('Target.getTargets')).targetInfos.map(t => t.targetId);
  if (keyboard) {
    await page.eval(`${has('#profile-bio')}.focus()`);
    for (let i = 0; i < 4 && !await page.eval(`document.activeElement === ${has(link)}`); i++)
      await page.key('Tab');
    check(await page.eval(`document.activeElement === ${has(link)}`), 'Tab reaches the public link');
    await page.key('Enter', 0, { settle: false });
  } else {
    await page.click(link);
  }
  let opened;
  for (let i = 0; i < 80 && !opened; i++) {
    const { targetInfos } = await page.cdp.send('Target.getTargets');
    opened = targetInfos.find(t => t.type === 'page' && t.url === url && !prior.includes(t.targetId));
    if (!opened) await new Promise(resolve => setTimeout(resolve, 100));
  }
  check(opened, `${keyboard ? 'Enter' : 'pointer'} opens ${url} in a new tab`);
  try {
    const { sessionId } = await page.cdp.send('Target.attachToTarget', { targetId: opened.targetId, flatten: true });
    // A target can advertise its final URL before the public profile has mounted.
    let state;
    for (let i = 0; i < 100; i++) {
      const { result } = await page.cdp.send('Runtime.evaluate', {
        expression: `({ url: location.href, opener: !!window.opener,
          profile: !!document.querySelector('.vk-author-public #author-profile-heading'),
          hydrated: document.documentElement?.dataset.hydrated })`, returnByValue: true,
      }, sessionId);
      state = result.value;
      if (state?.profile && state.url === url) break;
      await new Promise(resolve => setTimeout(resolve, 100));
    }
    check(state?.profile && state.url === url, `new tab renders the public author profile ${JSON.stringify(state)}`);
    check(!state.opener, 'public profile tab has no opener');
  } finally {
    await page.cdp.send('Target.closeTarget', { targetId: opened.targetId });
    await page.send('Page.bringToFront');
  }
}

async function longLink(page, check) {
  await page.viewport(320);
  for (const theme of ['light', 'dark']) {
    const facts = await page.eval(`(async () => {
      const root = document.documentElement;
      root.dataset.theme = '${theme}';
      root.style.fontSize = '200%';
      await document.fonts.ready;
      ${has(link)}.scrollIntoView({block:'center', behavior:'instant'});
      await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
      const a = ${has(link)}, b = ${has(edit)}.getBoundingClientRect();
      const r = a.getBoundingClientRect();
      return {left:r.left, end:r.right, pencil:b.left, width:b.width, right:b.right,
        clipped:a.scrollWidth > a.clientWidth + 1, overflow:root.scrollWidth - root.clientWidth};
    })()`);
    check(facts.left >= 0 && facts.end <= facts.pencil && facts.width >= 44 && facts.right <= 321 &&
      !facts.clipped && facts.overflow <= 1, `long public link and pencil at 320/200% ${theme} ${JSON.stringify(facts)}`);
    await page.capture(`handle-long-320-${theme}-200`, {
      scenario: 'handle-long', textScale: 200, requiredTargets: [link, edit],
    });
  }
  await page.eval("document.documentElement.style.fontSize='';delete document.documentElement.dataset.theme");
  await page.viewport(1280);
}

async function matrix(page, check, textContrast) {
  for (const width of [320, 390, 834, 1024, 1440])
    for (const theme of ['light', 'dark'])
      for (const scale of [100, 150, 200]) {
        await page.viewport(width);
        const facts = await page.eval(`(async ()=>{
      const root=document.documentElement;
      root.dataset.theme='${theme}';root.style.fontSize='${scale}%';await document.fonts.ready;
      await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));
      const targets=[...document.querySelectorAll("#author-handle-dialog input,#author-handle-dialog button,#author-handle-proposed")];
      return {width:root.clientWidth,scroll:root.scrollWidth,inside:targets.every(el=>{const r=el.getBoundingClientRect();return r.left>=0 && r.right<=root.clientWidth+1}),
        named:document.querySelector("#author-handle").labels.length===1,
        primaryHeight:document.querySelector("#author-handle-submit").getBoundingClientRect().height};
    })()`);
        check(
          facts.inside &&
            facts.scroll <= facts.width + 1 &&
            facts.named &&
            facts.primaryHeight >= 44,
          `handle reflow at ${width}px, ${theme}, root text ${scale}% ${JSON.stringify(facts)}`,
        );
        if (width === 1440 && scale === 100) {
          await page.waitFor(`!document.getAnimations().some(a => a.playState === 'running' &&
            a.effect.target?.checkVisibility() && Number.isFinite(a.effect.getComputedTiming().endTime))`,
            'Handle colors settled after changing theme');
          await textContrast(page, theme, 'handle', [
            '#author-handle',
            '#author-handle-help',
            '#author-handle-submit',
            '#author-handle-proposed',
          ]);
        }
        if (
          (width === 1440 && theme === 'light' && scale === 100) ||
          (width === 320 && theme === 'dark' && scale === 200)
        )
          await page.capture(`handle-setup-${width}-${theme}-${scale}`, {
            scenario: 'handle-setup',
            textScale: scale,
            boundary: 'Chrome + native account + scratch PG',
          });
      }
  await page.eval(
    "document.documentElement.style.fontSize='';delete document.documentElement.dataset.theme",
  );
  await page.viewport(1280);
}

/** The new-tab mark and the pencil centre on the address at every width and text size. */
async function linkRowLayouts(page, check) {
  const original = await page.eval('({ width: innerWidth, height: innerHeight, font: document.documentElement.style.fontSize })');
  try {
    for (const width of [320, 390, 1280]) {
      for (const scale of [100, 200]) {
        await page.viewport(width);
        await page.eval(`document.documentElement.style.fontSize = '${scale}%';
          new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)))`);
        const row = await page.eval(`(() => {
          const mid = node => { const r = node.getBoundingClientRect(); return (r.top + r.bottom) / 2; };
          const link = ${has(link)}, address = mid(link.querySelector('#handle-saved'));
          return { mark: mid(link.querySelector('svg')) - address, pencil: mid(${has(edit)}) - address,
            overflow: document.documentElement.scrollWidth - innerWidth };
        })()`);
        check(Math.abs(row.mark) <= 1 && Math.abs(row.pencil) <= 1 && row.overflow <= 1,
          `the link row centres its mark and pencil on the address at ${width}px/${scale}% (${JSON.stringify(row)})`);
        await page.capture(`handle-link-${width}-${scale}`, {
          textScale: scale, textScaleLane: scale === 100 ? 'default-100' : 'dom-override-geometry-only', requiredTargets: [link, edit],
        });
      }
    }
  } finally {
    await page.eval(`document.documentElement.style.fontSize = ${JSON.stringify(original.font)}`);
    await page.viewport(original.width, original.height);
  }
}

export async function authorHandles(page, { base, openPage, check, holdAnswer, textContrast }) {
  await page.waitFor(has('#edit-profile-link'), 'owner profile entry');
  check(await page.eval("!document.querySelector('a[href=\"/toi/dia-chi\"]')"), 'Tôi has one entry to edit identity');
  await page.waitFor("!document.querySelector('.vk-account-hero .vk-pending-read')", 'own profile address read settled');
  const suggested = (await own(page)).handle;
  check(await page.eval(`${has('#view-profile-link')}?.getAttribute('href') === ${JSON.stringify('/@' + suggested)}
    && document.querySelectorAll('#edit-profile-link').length === 1 && !document.querySelector('.vk-account-profile-note')`),
    '#521/#718 before setup: one edit entry, the suggested address is already linked and no address reminder');
  await page.click('#view-profile-link');
  await page.waitFor(`location.pathname === ${JSON.stringify('/@' + suggested)} && ${has('#author-profile-heading')}`,
    'View profile opens the suggested address before setup');
  await page.eval('history.back()');
  await page.waitFor(`location.pathname === '/me' && ${has('#edit-profile-link')}`, 'Back to account before setup');
  await openSettings(page);
  await page.click('#profile-privacy-link');
  await page.waitFor("location.pathname === '/settings/privacy' && !location.hash && document.activeElement?.id === 'privacy-heading'",
    '#858 the privacy row focuses its screen heading');
  await page.eval('history.back()');
  await page.waitFor("location.pathname === '/settings' && document.activeElement?.id === 'profile-privacy-link'",
    '#521 Back restores focus to the settings row');
  await page.click('#library-back');
  await page.waitFor("document.activeElement?.id === 'settings-link'", 'return from Settings restores its entry');
  const unavailable = await holdAnswer(page, 'GET', '/api/v1/me/handle');
  await page.click('#edit-profile-link');
  check(await unavailable.held() === 200, 'the initial Handle read reached the real app');
  await unavailable.finish(true);
  await page.waitFor(has('#author-handle-refresh'), 'Handle read failure offers a local retry');
  const beforeProfile = await page.eval("fetch('/api/v1/me/profile').then(r => r.json())");
  const bio = 'Bản nháp Bio trong khi đổi địa chỉ';
  const name = 'Bút danh chưa lưu';
  const writes = captureRequest(page, 'PUT', '/api/v1/me/profile');
  await fill(page, '#profile-pen-name', name);
  await fill(page, '#profile-bio', bio);
  await page.click('#author-handle-refresh');
  await page.waitFor(enabled(edit), 'retry loads the Handle row');
  check(await page.eval(`(() => {
    const row = document.getElementById('dia-chi-tac-gia');
    const link = row.querySelector('#own-handle-public-link');
    const pencil = ${has(edit)};
    return row.querySelector('h2').textContent === 'Liên kết' && !row.textContent.includes('Chưa thiết lập')
      && link.getAttribute('href') === ${JSON.stringify('/@' + suggested)} && link.target === '_blank'
      && pencil.getAttribute('aria-label') === 'Đổi liên kết' && pencil.textContent.trim() === ''
      && row.querySelector('h2').getBoundingClientRect().bottom <= link.getBoundingClientRect().top + 1;
  })()`), 'before setup the row shows its title above a working public link and a named pencil');
  await page.capture('handle-suggested', {
    scenario: 'handle-suggested', textScale: 100, requiredTargets: [link, edit, '#profile-pen-name-save', '#profile-bio-save'],
  });
  await linkRowLayouts(page, check);
  const bothDirty = `location.pathname === '/me/edit' && !${has('#profile-leave[open]')}
    && ${has('#profile-pen-name')}.value === ${JSON.stringify(name)} && ${has('#profile-pen-name-save')}
    && ${has('#profile-bio')}.value === ${JSON.stringify(bio)} && ${has('#profile-bio-save')}`;
  await page.eval(`${has('#profile-bio')}.focus()`);
  await visitFromDraft(page, check, base + '/@' + suggested, false);
  check(writes.count() === 0 && await page.eval(`Boolean(${bothDirty})`),
    'pointer blur and opening a suggested handle keep both drafts without a profile write');
  await visitFromDraft(page, check, base + '/@' + suggested, true);
  check(writes.count() === 0 && await page.eval(`Boolean(${bothDirty})`),
    'keyboard blur and opening a suggested handle keep both drafts without a profile write');
  await page.key('Tab');
  await page.waitFor(`document.activeElement === ${has(edit)}`, 'Tab from link to pencil');
  await page.key('Enter');
  await page.waitFor(has(dialog + '[open] ' + field), 'setup dialog with the suggested handle');
  const initial = (await own(page)).handle;
  check(await page.eval(`${has(submit)}.textContent.trim() === 'Dùng tên này' &&
    ${has(dialog)}.textContent.includes('Lần đầu không tính vào 2 lượt đổi.')`), 'setup explains the free confirmation');
  await matrix(page, check, textContrast);
  const { nodes } = await page.send('Accessibility.getFullAXTree');
  check(nodes.some(n => n.role?.value === 'textbox' && n.name?.value === 'Tên trong liên kết'),
    'Chrome accessibility tree exposes the named Handle field');
  await page.eval(`(() => {
    const input = ${has(field)};
    input.focus();
    input.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true }));
    input.form.requestSubmit();
  })()`);
  check(!(await own(page)).setup_complete, 'Enter during composition cannot confirm setup');
  await page.eval(`${has(field)}.dispatchEvent(new CompositionEvent('compositionend', { bubbles: true }))`);
  await page.eval(`window.handleFirst = ${has(field)}`);
  await fill(page, field, 'Chữ');
  await page.key('Enter');
  await page.waitFor(
    "document.activeElement === window.handleFirst && window.handleFirst.getAttribute('aria-invalid') === 'true' && window.handleFirst.value === 'Chữ'",
    'validation keeps input, focus and the same field',
  );
  await page.key('Escape');
  await page.waitFor(`!${has(dialog + '[open]')} && document.activeElement === ${has(edit)}`, 'Escape restores the row action');
  check(!(await own(page)).setup_complete &&
    await page.eval(`document.querySelector('#profile-bio').value === ${JSON.stringify(bio)}`), 'cancel leaves both drafts and quota alone');
  await page.click(edit);
  await page.waitFor(has(dialog + '[open] ' + field), 'reopened setup');
  await page.eval('history.back()');
  await page.waitFor(`location.pathname === '/me/edit' && !${has(dialog + '[open]')}
    && document.activeElement === ${has(edit)}`, 'Back closes the dialog without leaving the form');
  await page.click(edit);
  await page.waitFor(has(dialog + '[open] ' + field), 'setup opens again after Back');
  await fill(page, field, initial);
  await page.click(submit);
  await page.waitFor(`${has(saved)} && !${has(dialog + '[open]')}`, 'suggestion accepted');
  const afterSetup = await own(page);
  await visitFromDraft(page, check, base + '/@' + initial, false);
  const unchangedProfile = await page.eval("fetch('/api/v1/me/profile').then(r => r.json())");
  check(afterSetup.remaining_changes === 2 && unchangedProfile.profile_version === beforeProfile.profile_version
    && writes.count() === 0 && await page.eval(`Boolean(${bothDirty})`),
    'setup and a visit to the public profile leave the draft, version and both turns intact');
  await page.eval("document.querySelector('#profile-bio').focus()");
  await page.key('Enter', 2);
  await page.waitFor("document.querySelector('#profile-bio-feedback')?.textContent.includes('Đã lưu')", 'separate inline bio commit');
  check(await page.eval(`${has(saved)}?.textContent === ${JSON.stringify('@' + initial)}`) &&
    (await own(page)).version === afterSetup.version, 'profile save runs independently and keeps the confirmed address');

  await page.waitFor(enabled(edit), 'profile save revalidation settles');
  const committed = await page.eval("fetch('/api/v1/me/profile').then(r => r.json())");
  check(writes.count() === 1 && committed.bio === bio && committed.pen_name === beforeProfile.pen_name &&
    committed.profile_version === beforeProfile.profile_version + 1 &&
    await page.eval(`${has('#profile-pen-name')}.value === ${JSON.stringify(name)} &&
      ${has('#profile-pen-name-save')} && !${has('#profile-bio-save')}`),
    'Ctrl+Enter sends exactly one profile write for Bio and leaves Pen name dirty');
  writes.close();
  await page.click('#profile-pen-name-cancel');
  await page.click(edit);
  await page.waitFor(has(dialog + '[open]'), 'open an edit before the address becomes unavailable');
  await fill(page, field, 'can-doi-chieu');
  // Inject one definitive refusal. The real tombstone is terminal and covered at the end.
  const declined = await fabricate(page, 'POST', '/api/v1/me/handle', 404, { error: { code: 'not_found' } });
  await page.click(submit);
  await declined();
  await page.waitFor(`${has('#author-handle-dialog-status')}?.textContent.includes('Không tìm thấy')
    && !${has('#author-handle-receipt')}`, 'a missing address declines the write without entering receipt recovery');
  check(await page.eval(`!sessionStorage.getItem(${JSON.stringify('vink.handle.pending.' + afterSetup.principal_id)})`),
    'a definite 404 clears the stored command');
  await page.key('Escape');
  await page.waitFor(has('#author-handle-refresh'), 'the unavailable row stays recoverable');
  await page.click('#author-handle-refresh');
  await page.waitFor(enabled(edit), 'reload after a definitive refusal');

  const legacy = await fetch(base + '/toi/dia-chi', { redirect: 'manual' });
  check(legacy.status === 301 && legacy.headers.get('location') === canonical
    && legacy.headers.get('cache-control')?.includes('no-store')
    && legacy.headers.get('x-robots-tag')?.includes('noindex'), 'old private URL redirects 301 to the canonical row');
  const tab = await openPage();
  // goto waits for the exact source URL. Here the destination must change.
  await tab.send('Page.navigate', { url: base + '/toi/dia-chi' });
  await tab.waitFor(`location.pathname + location.hash === ${JSON.stringify(canonical)}
    && document.activeElement?.id === 'dia-chi-tac-gia' && ${enabled(edit)}`, 'legacy link focuses the owner row');
  await tab.click(edit);
  await tab.waitFor(has(dialog + '[open]'), 'second owner dialog');
  const refresh = await holdAnswer(tab, 'GET', '/api/v1/me/handle');
  await page.eval(`(() => {
    const channel = new BroadcastChannel('vink-profile-changes');
    channel.postMessage(null);
    channel.close();
  })()`);
  check(await refresh.held() === 200, 'a profile change starts a Handle refresh in the open dialog');
  await tab.waitFor(has(submit + '[aria-disabled="true"]'), 'submission waits for the Handle refresh');
  await fill(tab, field, 'mua-ngo');
  check(await tab.eval(`!${has(field)}.readOnly && ${has(field)}.value === 'mua-ngo'`),
    'the background read leaves the field editable');
  await refresh.finish(false, true);
  const hub = await openPage();
  await openAccount(hub, base, 'active');
  const hubHref = "document.getElementById('view-profile-link')?.getAttribute('href')";
  await hub.waitFor(hubHref + ' === ' + JSON.stringify('/@' + initial), '#521 hub links to the confirmed canonical address');
  await page.click(edit);
  await page.waitFor(has(dialog + '[open]'), 'rename dialog');
  await fill(page, field, initial);
  await page.click(submit);
  await page.waitFor(`${has('#author-handle-error')}?.textContent.includes('địa chỉ hiện tại')`, 'no-op does not start a rename');
  check((await own(page)).remaining_changes === 2, 'no-op keeps both turns');
  await fill(page, field, 'admin');
  await page.click(submit);
  await page.waitFor(`${has('#author-handle-error')}?.textContent.includes('dành riêng') && ${enabled(submit)}`,
    'reserved name is rejected with a useful explanation');
  check((await own(page)).remaining_changes === 2, 'reserved name keeps both turns');
  await fill(page, field, longHandle);
  const held = await holdAnswer(page, 'POST', '/api/v1/me/handle');
  await page.click(submit);
  check((await held.held()) === 200, 'rename committed before lost ACK');
  await held.finish(true);
  await page.waitFor(`${has('#author-handle-dialog-status')}?.textContent.includes('Chưa nhận')`, 'uncertain response');
  await page.reload();
  await page.waitFor(`${enabled(edit)}?.textContent.includes('Kiểm tra kết quả')`,
    'pending command survives reload');
  await page.click(edit);
  await page.waitFor(has(dialog + '[open] input[readonly]'), 'pending command keeps its original payload');
  await page.key('Escape');
  await page.waitFor(`document.activeElement === ${has(edit)} && ${has(edit)}.textContent.includes('Kiểm tra kết quả')`,
    'Escape returns focus to the recovery action');
  await page.key('Enter');
  await page.waitFor(has(dialog + '[open] input[readonly]'), 'reopen recovery by keyboard');
  await page.click('#author-handle-receipt');
  await page.waitFor(`${has(saved)}?.textContent === '@${longHandle}' && !${has(dialog + '[open]')}`, 'receipt and current state settle');
  await page.waitFor(`document.activeElement === ${has(edit)}`, 'receipt returns focus to the pencil');
  await longLink(page, check);
  check((await own(page)).remaining_changes === 1, 'receipt recovery spends exactly one change');
  await hub.waitFor(hubHref + ` === '/@${longHandle}'`, '#521 hub rereads the canonical address after a rename in another tab');
  await tab.waitFor(enabled(submit), 'other tab can attempt the stale command');
  await tab.click(submit);
  await tab.waitFor(`${has('#author-handle-error')}?.textContent.includes('phiên khác')`,
    'stale tab reconciles the current version');
  // The field error renders before the scheduled focus recovery.
  await tab.waitFor(`${has(field)}?.value === 'mua-ngo' && document.activeElement === ${has(field)}`,
    'stale tab preserves input and focus');
  const context = await page.cdp.send('Target.createBrowserContext', { disposeOnDetach: false });
  const guest = await openPage(context.browserContextId);
  await openAccount(guest, base, 'anonymous');
  await guest.send('Page.navigate', { url: base + '/toi/dia-chi' });
  await guest.waitFor(`location.pathname + location.hash === ${JSON.stringify(canonical)}
    && ${has('.vk-profile-edit a[href="/me"]')}?.textContent.includes('Mở Tài khoản') && !${has(edit)} && !${has(field)}`,
    'guest redirect exposes no own Handle controls');
  async function visit(alias, target) {
    await guest.send('Page.navigate', { url: base + '/@' + alias + '?next=elsewhere#doc' });
    await guest.waitFor(
      `location.pathname==='/@${target}' && location.search==='' && location.hash==='#doc' && ${has('.vk-author-public')}`,
      'direct canonical navigation, fragment preserved',
    );
  }
  await visit(initial, longHandle);
  check(
    await guest.eval(
      `!${has(field)} && ${has('.vk-author-public')}?.textContent.includes('Chưa có tác phẩm công khai')`,
    ),
    'public zero-work profile without owner controls',
  );
  // #587: the true empty carries an illustration inside the works region, with no action,
  // and stays in the region's flow instead of turning the page into a centring column.
  check(
    await guest.eval(`(() => {
      const state = ${has('section[aria-labelledby="author-works-tab"] .vk-author-works-empty.vk-empty-state--region')};
      const art = state?.querySelector('svg[data-illustration=works]');
      return !!art && art.getAttribute('aria-hidden') === 'true' && !state.querySelector('img')
        && !state.querySelector('a, button') && !getComputedStyle(${has('.vk-main')}).display.includes('flex');
    })()`),
    '#587 zero-work profile shows the region illustration without a CTA or page-wide centring',
  );
  await fill(tab, field, initial);
  await tab.click(submit);
  await tab.waitFor(`${has('#author-handle-error')}?.textContent.includes('địa chỉ cũ')`, 'cannot rename back to an own alias');
  check((await own(tab)).remaining_changes === 1, 'alias rejection keeps the last turn');
  await fill(tab, field, 'mua-ngo');
  await tab.viewport(390);
  await tab.waitFor(has(dialog + '[open]'), 'last rename confirmation');
  await tab.capture('handle-final-confirm-390', { scenario: 'handle-last-rename', textScale: 100 });
  await tab.click(submit);
  await tab.waitFor(`${has(saved)}?.textContent === '@mua-ngo' && !${has(dialog + '[open]')}
    && document.activeElement?.id === 'dia-chi-tac-gia'`, 'final rename restores focus to the row');
  check(
    (await own(tab)).remaining_changes === 0 && !(await tab.eval(`Boolean(${has(edit)})`)),
    'exhaustion removes rename action',
  );
  check(await tab.eval(`${has('#author-handle-exhausted')}?.textContent === 'Đã hết lượt đổi.'`), 'exhaustion says why the pencil is gone');
  await hub.waitFor(hubHref + " === '/@mua-ngo'", '#521 the hub link follows the final confirmed address');
  await hub.click('#view-profile-link');
  await hub.waitFor("location.pathname === '/@mua-ngo' && " + has('#author-profile-heading'),
    '#521 View profile opens the canonical author route');
  await visit(initial, 'mua-ngo');
  await visit(longHandle, 'mua-ngo');
  for (const [segment, current] of [['nguoi-theo-doi','followers'], ['dang-theo-doi','following']]) {
    const aliasList = await fetch(`${base}/@${initial}/${segment}?cursor=tiep`, {redirect: 'manual'});
    check(aliasList.status === 301 && aliasList.headers.get('location') === '/@mua-ngo/' + current + '?cursor=tiep' &&
      aliasList.headers.get('cache-control') === 'no-store',
      segment + ' alias keeps its direction and resolves to the canonical handle with the same cursor');
  }
  for (const method of ['GET', 'HEAD']) {
    for (const alias of [initial, longHandle]) {
      const result = await fetch(`${base}/@${alias}?next=elsewhere`, {method, redirect: 'manual'});
      check(result.status === 301 && result.headers.get('location') === '/@mua-ngo' &&
        result.headers.get('cache-control')?.includes('no-store'), `${method} on ${alias} redirects directly to the canonical profile`);
    }
  }
  // A saved author link can have been built before the rename. Hold the real Alias DTO
  // beyond the old 10s deadline, then abandon the same request in a separate navigation.
  async function openAliasSource() {
    await guest.goto(base + '/');
    await guest.waitFor("document.documentElement.dataset.hydrated === 'true'", 'alias source has hydrated');
    await guest.eval(`(() => {
      const saved = document.createElement('a');
      saved.id = 'scenario-saved-author';
      saved.setAttribute('data-profile-return', 'true');
      saved.href = '/@${initial}';
      saved.textContent = 'Địa chỉ tác giả đã lưu';
      const next = document.createElement('a');
      next.id = 'scenario-next-destination';
      next.href = '/me';
      next.textContent = 'Tôi';
      document.querySelector('main').prepend(saved, next);
    })()`);
  }
  const aliasApi = '/api/v1/authors/' + initial;
  await openAliasSource();
  const slowAlias = await holdAnswer(guest, 'GET', aliasApi);
  await guest.click('#scenario-saved-author');
  check(await slowAlias.held() === 200, 'real Alias DTO held before delivery');
  await new Promise(resolve => setTimeout(resolve, 11000));
  await slowAlias.finish(false, true);
  await guest.waitFor(`location.pathname === '/@mua-ngo' &&
    document.activeElement?.id === 'author-profile-heading'`,
    'slow alias activation hands focus to canonical H1 after 11 seconds');
  console.log('  ok  slow alias preserves canonical H1 focus after an 11 second wait');

  await openAliasSource();
  const abandonedAlias = await holdAnswer(guest, 'GET', aliasApi);
  await guest.click('#scenario-saved-author');
  check(await abandonedAlias.held() === 200, 'second Alias DTO held before choosing another destination');
  await guest.click('#scenario-next-destination');
  await guest.waitFor("location.pathname === '/me' && document.querySelector('#me-title')", 'new destination commits first');
  await abandonedAlias.finish(false, true);
  check(await guest.eval("location.pathname === '/me' && !sessionStorage.getItem('vinkProfileAliasFocus')"),
    'abandoned alias cannot replace the newer destination or queue stale focus');
  await guest.goto(base + '/@mua-ngo');
  await guest.waitFor("document.documentElement.dataset.hydrated === 'true'",
    'the profile has registered its lifecycle observer before testing Back from another document');
  const formerName = await guest.eval(`${has('#author-profile-heading')}.textContent`);
  await guest.capture('handle-public-guest', { scenario: 'handle-public', textScale: 100 });
  await guest.goto(base + '/me');
  // Account orchestration belongs to #297. Fence the profile in this exact disposable
  // database only, then revisit the URLs in the SAME guest browser with its cache enabled.
  const retired = authorFixtureSql(
    "UPDATE author_profiles SET current_handle=NULL,version=version+1 WHERE current_handle='mua-ngo' RETURNING 1;",
  );
  check(retired === '1', 'retired exactly the scenario profile');
  for (const segment of ['nguoi-theo-doi', 'dang-theo-doi']) {
    const retiredList = await fetch(`${base}/@${initial}/${segment}`, {redirect: 'manual'});
    const html = await retiredList.text();
    check(retiredList.status === 410 && !retiredList.headers.has('location') &&
      retiredList.headers.get('cache-control') === 'no-store' && !html.includes(formerName) &&
      !html.includes('id="relationship-count"') && !html.includes('id="relationship-empty"') &&
      html.includes('data-icon="explore-outline"') && html.includes('Về Khám phá'),
      segment + ' retired list returns Gone with Explore and omits relationship data');
  }
  await guest.eval('history.back()');
  await guest.waitFor(
    "document.querySelector('main h1')?.textContent==='Hồ sơ không còn trên Vink'",
    'Back after retirement rechecks the profile',
  );
  for (const name of [initial, longHandle, 'mua-ngo']) {
    await guest.goto(base + '/@' + name);
    await guest.waitFor(
      "document.querySelector('main h1')?.textContent==='Hồ sơ không còn trên Vink'",
      'previously visited URL now gone',
    );
  }
  for (const method of ['GET', 'HEAD']) {
    const result = await fetch(`${base}/@${initial}`, {method, redirect:'manual'});
    check(result.status === 410 && !result.headers.has('location') &&
      result.headers.get('cache-control')?.includes('no-store'), `${method} on a retired alias returns 410 with no redirect`);
    const html = await result.text();
    check(!html.includes('mua-ngo') && !html.includes(longHandle) && !html.includes(initial) && !html.includes(formerName) &&
      (method !== 'GET' || (html.includes('Hồ sơ không còn trên Vink') && !html.includes('rel="canonical"'))),
      `${method} on a retired alias omits old byline links, canonical and handles`);
  }
  await profileUnavailablePlacement(guest, check, `${base}/@${initial}`, '#profile-unavailable-explore');
  await guest.send('Emulation.setScriptExecutionDisabled', {value:true});
  try {
    await guest.goto(`${base}/@${initial}`);
    check(await guest.eval(`${has('#profile-unavailable-explore')}?.getAttribute('href') === '/' &&
      !document.documentElement.dataset.hydrated`), '410 offers a real Khám phá link with JavaScript disabled');
    await guest.viewport(390);
    await guest.eval(`${has('#author-profile-heading')}.focus()`);
    await guest.key('Tab', 0, {settle:false});
    await guest.waitFor("document.activeElement?.id === 'profile-unavailable-explore'", '410 Tab reaches the recovery link');
    await guest.capture('profile-gone-390-light-100', {scenario: 'profile-gone', textScale: 100, boundary: 'real SSR; scratch profile retired; JS disabled'});
    await guest.key('Enter', 0, {settle:false});
    await guest.waitFor("location.pathname === '/'", '410 recovery link opens Khám phá by keyboard');
    await guest.goto(base + '/@' + initial + '/dang-theo-doi');
    await guest.capture('r5-relationship-gone', {
      scenario: '#610 retired Following', textScale: 100, requiredTargets: ['#relationship-list a[href="/"]'],
    });
  } finally {
    await guest.send('Emulation.setScriptExecutionDisabled', {value:false});
  }
  // The guest checks foregrounded another tab. Restore the owner before password captures.
  await page.send('Page.bringToFront');
  await openAccount(page, base, 'active');
  await page.waitFor(has('#library-retry') + ' && ' + has('#settings-link'),
    'a retired profile with a live session keeps access to Settings');
  check(await page.eval(`document.visibilityState === 'visible' &&
    !document.querySelector('#saved-preview,#recent-works') &&
    performance.getEntriesByType('resource').filter(e => new URL(e.name).pathname === '/api/v1/me/recent-reads').length <= 1`),
    'retirement hides private rows without a session refresh loop');
}
