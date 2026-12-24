// #761/#762. Native Identity, Web/App HTTP and PostgreSQL. Transport failures are injected
// explicitly; every successful write goes through the real Profile command.
import { q, fabricate } from './auth-smoke.mjs';
import { holdAnswer } from './auth-browser-network.mjs';
import { collectElementAccessibility } from './visual-evidence.mjs';

const PROFILE = '/api/v1/me/profile';
const COMMAND = PROFILE + '/avatar';
const CATALOGUE = COMMAND + '/catalogue';
const ENTRY = '#avatar-entry';
const DIALOG = '#avatar-picker';
const OPEN = DIALOG + '[open]';
const SAVE = '#avatar-save';
const INFO = '#avatar-public-info';
const INFO_TIP = INFO + '-tooltip';
const infoVisible = `!${q(INFO_TIP)}.hidden && getComputedStyle(${q(INFO_TIP)}).visibility === 'visible'`;
const FIRST = 'literary-fountain-nib';
const SECOND = 'literary-sealed-letter';
const ROBOT = 'robot-but-do';
const ROBOT_COUNT = 13;
const TOTAL = 16 + ROBOT_COUNT;
const tile = id => '#avatar-grid [value="' + id + '"]';
const own = page => page.eval("fetch('" + PROFILE + "').then(r => r.json())");
const current = profile => profile.avatar_picker.current?.id ?? null;
const showsInitials = page => page.eval(`!!${q('#avatar-hero .vk-ui-avatar__initials')}?.textContent.trim() &&
  !${q('#avatar-hero img')}`);
const closed = page => page.waitFor('!' + q(OPEN), 'avatar picker closed');

async function pick(page, id) {
  await page.click(tile(id));
  await page.waitFor(q(tile(id)) + "?.getAttribute('aria-checked') === 'true'", 'avatar preview selected');
}

async function open(page) {
  await page.click(ENTRY);
  await page.waitFor(q(OPEN + ' ' + tile(FIRST)), 'live avatar catalogue');
}

async function trackPicker(page, selector) {
  await page.eval(`document.addEventListener('click', function start(event) {
    if (!event.target.closest(${JSON.stringify(selector)})) return;
    document.removeEventListener('click', start, true);
    const started = performance.now();
    window.__avatarMeasure = {started, firstDecodedMs:null};
    requestAnimationFrame(function inspect() {
      const elapsed = performance.now() - started;
      const decoded = [...document.querySelectorAll('#avatar-grid img')]
        .some(img => img.complete && img.naturalWidth > 0);
      if (decoded) window.__avatarMeasure.firstDecodedMs = Math.round(elapsed);
      else if (elapsed < 10000) requestAnimationFrame(inspect);
    });
  }, true)`);
}

async function pickerMeasures(page) {
  await page.waitFor('window.__avatarMeasure?.firstDecodedMs !== null && !!window.__avatarMeasure', 'first decoded image measured');
  const {started, firstDecodedMs} = await page.eval('window.__avatarMeasure');
  return {...await measured(page, started), firstDecodedMs};
}

function measured(page, start) {
  return page.eval(`(() => {
    const after = performance.getEntriesByType('resource').filter(e => e.startTime >= ${start});
    const entries = after.filter(e => new URL(e.name).pathname.includes('/avatars/'));
    const api = after.filter(e => new URL(e.name).pathname === '${CATALOGUE}');
    return {
      requests: entries.length,
      distinctImages:new Set(entries.map(e => new URL(e.name).pathname)).size,
      catalogueRequests:api.length,
      catalogueTransferBytes:api.reduce((sum,e) => sum+e.transferSize, 0),
      reused: entries.filter(e => e.transferSize === 0).length,
      transferBytes: entries.reduce((sum, e) => sum + e.transferSize, 0),
      encodedBytes: entries.reduce((sum, e) => sum + e.encodedBodySize, 0),
      robotBytes: entries.filter(e => new URL(e.name).pathname.includes('/avatars/robot-'))
        .reduce((sum, e) => sum + e.encodedBodySize, 0),
      firstResponseMs: entries.length ? Math.round(Math.min(...entries.map(e => e.responseEnd)) - ${start}) : null,
    };
  })()`);
}

function waitGridImages(page) {
  return page.waitFor(`document.querySelectorAll('#avatar-grid img').length === ${TOTAL} &&
    [...document.querySelectorAll('#avatar-grid img')].every(img => img.complete && img.naturalWidth === 128)`,
    'all real 128px derivatives decoded');
}

async function layouts(page, check, mode) {
  const reset = await page.eval("({width:innerWidth,height:innerHeight,theme:document.documentElement.dataset.theme})");
  for (const [width, height, theme, scale] of [
    [1280, 820, 'dark', 100], [834, 920, 'light', 100], [390, 844, 'light', 100],
    [390, 844, 'dark', 150], [320, 700, 'light', 200], [320, 700, 'dark', 200],
  ]) {
    await page.viewport(width, height);
    const facts = await page.eval(`(async () => {
      const root = document.documentElement;
      root.dataset.theme = ${JSON.stringify(theme)};
      root.style.fontSize = '${scale}%';
      await document.fonts.ready;
      await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
      const dialog = document.querySelector('${OPEN}'), rect = dialog.getBoundingClientRect();
      const filters = dialog.querySelector('#avatar-filters');
      dialog.querySelector('.vk-ui-dialog__content').scrollTop = 0;
      filters.scrollLeft = 0;
      const actions = [...dialog.querySelectorAll('#avatar-cancel, #avatar-save')];
      const fits = actions.length === 2 && actions.every(el => {
        const b = el.getBoundingClientRect();
        const hit = document.elementFromPoint(b.x + b.width/2, b.y + b.height/2);
        return b.height >= 48 && b.width >= 48 && b.left >= -1 && b.right <= innerWidth+1
          && b.top >= 0 && b.bottom <= innerHeight+1 && el.contains(hit);
      });
      const chips = [...filters.querySelectorAll('button')];
      const chipTop = chips[0].getBoundingClientRect().top;
      const singleRow = filters.scrollWidth > filters.clientWidth &&
        chips.every(chip => Math.abs(chip.getBoundingClientRect().top - chipTop) <= 1);
      const save = actions[1], saveStyle = getComputedStyle(save);
      const singleLineActions = actions.every(action => {
        const label = document.createRange();
        label.selectNodeContents(action.querySelector('.vk-ui-button__label'));
        return label.getClientRects().length === 1;
      });
      const filled = save.classList.contains('vk-ui-button--filled') &&
        save.querySelector('.vk-ui-button__label').textContent.trim() === 'Lưu' &&
        save.querySelector('[data-icon="check"]') &&
        saveStyle.borderStartStartRadius === saveStyle.getPropertyValue('--vk-radius-full').trim();
      const borderless = getComputedStyle(dialog.querySelector('.vk-ui-dialog__actions'))
        .borderBlockStartWidth === '0px';
      return {fits, sheet:Math.abs(rect.bottom-innerHeight)<=1 && Math.abs(rect.left)<=1
          && (Math.abs(rect.right-root.clientWidth)<=1 || Math.abs(rect.right-innerWidth)<=1),
        singleRow, filled:!!filled, singleLineActions, borderless,
        width:rect.width, bottom:rect.bottom, clientWidth:root.clientWidth,
        overflow: dialog.scrollWidth>dialog.clientWidth+1 || root.scrollWidth>root.clientWidth+1};
    })()`);
    check(facts.fits && (facts.sheet === (width < 760)) && facts.singleRow && facts.filled && facts.singleLineActions &&
      facts.borderless && !facts.overflow,
      `avatar ${mode} compact layout ${width}px ${theme} ${scale}% ${JSON.stringify(facts)}`);
    if (scale === 100) {
      const before = await page.eval(`(() => {
        const height = ${q(OPEN)}.offsetHeight;
        [...document.querySelectorAll('#avatar-filters button')]
          .find(chip => chip.textContent.includes('Nghệ thuật')).click();
        return height;
      })()`);
      const art = tile('surreal-sky-door');
      await page.waitFor(q(art) + ' && !' + q(tile(FIRST)), 'art filter narrows the grid');
      const point = await page.eval(`(() => {
        const r = ${q(art)}.getBoundingClientRect();
        return {x:r.x+r.width/2, y:r.y+r.height/2};
      })()`);
      await page.send('Input.dispatchMouseEvent', {type:'mouseMoved', ...point});
      check(await page.eval(`(() => {
        const item = ${q(art)}, tip = getComputedStyle(item, '::after');
        const scroll = ${q(OPEN + ' .vk-ui-dialog__content')};
        const bottom = item.getBoundingClientRect().top + item.clientTop +
          parseFloat(tip.top) + parseFloat(tip.marginTop) + parseFloat(tip.height);
        return item.matches(':hover') && tip.content !== 'none' && ${q(OPEN)}.offsetHeight === ${before} &&
          bottom <= scroll.getBoundingClientRect().bottom && scroll.scrollHeight <= scroll.clientHeight;
      })()`), `art filter keeps dialog height and shows the last label without scrolling at ${width}px`);
      await page.eval(q('#avatar-filters button') + '.click()');
      await page.waitFor(q(tile(FIRST)), 'all samples restored');
    }
    if (width !== 834) await page.capture(`avatar-${mode}-${width}-${theme}-${scale}`, {
      boundary:'Chrome + App + Identity + PostgreSQL',
      textScale:scale, textScaleLane:'dom-override-geometry-only', requiredTargets:[SAVE, '#avatar-cancel'],
    });
  }
  await page.eval(`const root = document.documentElement; root.style.fontSize='';
    ${reset.theme ? 'root.dataset.theme=' + JSON.stringify(reset.theme) : 'delete root.dataset.theme'};`);
  await page.viewport(reset.width, reset.height);
}

export async function avatarPicker(page, { base, mode, check, openPage, guest, work, comment }) {
  await page.send('Page.bringToFront');
  await page.send('Network.setBlockedURLs', { urls: ['https://*'] });
  await page.goto(base + '/me/edit');
  await page.waitFor(q(ENTRY), 'active avatar capability');
  const startProfile = await own(page);
  check(current(startProfile) === null && await showsInitials(page),
    'before choosing an avatar the member sees initials');
  const {principal_id, profile_version, pen_name, bio, policies} = startProfile;
  const legacy = {...policies, avatar:'self'};
  const status = await page.eval(`fetch('${PROFILE}', {
    method:'PUT', headers:{'content-type':'application/json'}, body:JSON.stringify(
      ${JSON.stringify({principal_id, expected_version:profile_version, pen_name, bio, policies:legacy})})
    }).then(r => r.status)`);
  check(status === 200, 'old profile client can preserve its legacy privacy choice');
  await page.reload();
  await page.waitFor(q(ENTRY), 'legacy profile ready');
  check(await page.eval(`!document.querySelector('#profile-avatar-policy') &&
    !performance.getEntriesByType('resource').some(e => new URL(e.name).pathname === '${CATALOGUE}')`),
    'no avatar privacy control or eager catalogue request');
  const blocked = await fabricate(page, 'GET', CATALOGUE, 503, {error:{code:'dependency_unavailable'}});
  await page.eval(q(ENTRY) + '.focus()');
  await page.key('Enter');
  await page.waitFor(q('#avatar-catalogue-retry'), 'failed catalogue offers retry');
  check(await page.eval("document.activeElement.id === 'avatar-picker-title'"), 'opening by keyboard focuses the title');
  check(await page.eval(`${q(INFO_TIP)}.hidden && ${q(INFO + ' [data-icon="info-outline"]')}`),
    'the title shows an outlined info button and the explanation starts hidden');
  const infoCenter = await page.eval(`(() => {
    const r = ${q(INFO)}.getBoundingClientRect();
    return {x:r.x+r.width/2,y:r.y+r.height/2};
  })()`);
  await page.send('Input.dispatchMouseEvent', {type:'mouseMoved', ...infoCenter});
  await page.waitFor(infoVisible, 'hover exposes the public-avatar tooltip');
  await page.send('Input.dispatchMouseEvent', {type:'mouseMoved', x:1, y:1});
  await page.waitFor(q(INFO_TIP) + '.hidden', 'leaving the icon hides its tooltip');
  await page.key('Tab');
  await page.waitFor(infoVisible, 'Tab focus exposes the public-avatar tooltip');
  check(await page.eval(`document.activeElement === ${q(INFO)} &&
    ${q(INFO)}.getAttribute('aria-describedby') === 'avatar-public-info-tooltip' &&
    ${q(INFO_TIP)}.textContent.includes('công khai')`), 'the info button describes the disclosure');
  await page.key('Escape');
  check(await page.eval(`${q(OPEN)} && ${q(INFO_TIP)}.hidden`), 'Escape dismisses the focused tooltip only');
  await page.key('Enter');
  await page.waitFor(infoVisible, 'pressing the info button opens its tooltip');
  await page.key('Escape');
  await blocked();
  await trackPicker(page, '#avatar-catalogue-retry');
  await page.click('#avatar-catalogue-retry');
  await waitGridImages(page);
  const cold = await pickerMeasures(page);
  check(cold.requests === TOTAL && cold.distinctImages === TOTAL && cold.transferBytes > 0 &&
    cold.encodedBytes - cold.robotBytes <= 32000 && cold.robotBytes > 0 && cold.robotBytes <= 44000,
    'cold picker loads only small images within the pilot and robot budgets');
  check((await own(page)).avatar_picker.legacy_notice, 'legacy self remains unacknowledged before saving');
  check(await page.eval(q(SAVE) + "?.getAttribute('aria-disabled') === 'true'"), 'unchanged selection cannot save');
  await page.eval(q(tile(FIRST)) + '.focus()');
  await page.key('ArrowRight');
  check(await page.eval(`document.activeElement.value === '${SECOND}'`), 'arrow moves focus within the radio group');
  await page.key('Space');
  await page.waitFor(q(tile(SECOND)) + "?.getAttribute('aria-checked') === 'true'", 'Space previews the focused sample');
  // The shape morph runs on a short transition; wait for its end state.
  await page.waitFor(`(() => {
    const tile = ${q('#avatar-grid [aria-checked="true"]')}, avatar = tile?.querySelector('.vk-ui-avatar');
    if (!avatar) return false;
    const outer = parseFloat(getComputedStyle(tile).borderTopLeftRadius);
    const border = parseFloat(getComputedStyle(tile).borderTopWidth);
    const inner = parseFloat(getComputedStyle(avatar).borderTopLeftRadius);
    const box = tile.getBoundingClientRect(), art = avatar.getBoundingClientRect();
    const gap = art.left - box.left - border;
    return outer > 0 && outer < box.width / 2 && Math.abs(gap) <= 0.5 && Math.abs(inner - (outer - border)) <= 0.5 &&
      Math.abs((box.left + box.right) - (art.left + art.right)) <= 1 &&
      Math.abs((box.top + box.bottom) - (art.top + art.bottom)) <= 1;
  })()`, 'selected avatar morphs to a rounded square; the ring hugs the artwork with matching corners');
  await page.click('#avatar-filters > :nth-child(3) > button');
  check(await page.eval(`(() => {
    const preview = ${q('.vk-avatar-preview__meta')}.textContent.trim();
    return preview === 'Thư dán xi' && ${q(SAVE)}.getAttribute('aria-disabled') !== 'true';
  })()`), 'filter preserves only the preview name and keeps save enabled');
  await page.key('Escape');
  await closed(page);
  await page.waitFor("document.activeElement.id === 'avatar-entry'", 'Escape restores trigger focus');
  check(current(await own(page)) === null, 'preview and Escape do not write');

  await trackPicker(page, ENTRY);
  await open(page);
  await waitGridImages(page);
  const warm = await pickerMeasures(page);
  check(warm.transferBytes === 0, 'warm picker reuses immutable images');
  // Only Tab should start the scroll; a second animation can race the first one.
  await page.eval(q('#avatar-filters > :nth-last-child(2) button') + '.focus({preventScroll:true})');
  await page.key('Tab');
  await page.waitFor(`document.activeElement === ${q('#avatar-filters > :last-child button')} &&
    ${q('#avatar-filters')}.scrollLeft > 0`, 'Tab reaches the last filter and scrolls it into view');
  await page.waitFor(`(() => {
    const row = ${q('#avatar-filters')};
    return row.lastElementChild.getBoundingClientRect().right <= row.getBoundingClientRect().right + 1 &&
      row.parentElement.dataset.after === 'false';
  })()`, 'keyboard scroll exposes the last chip');
  // Move focus back before testing the pointer. Resetting scrollLeft while the
  // last button still has focus can be undone by Chrome's smooth focus scroll.
  await page.eval(q('#avatar-filters button') + '.focus()');
  await page.waitFor(`(() => {
    const row = ${q('#avatar-filters')};
    return document.activeElement === row.querySelector('button') &&
      row.scrollLeft <= 1 && row.parentElement.dataset.before === 'false';
  })()`, 'keyboard focus returns to the first chip and clears the leading fade');
  const strip = await page.eval(`(async () => {
    const frame = () => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
    const row = ${q('#avatar-filters')}, host = row.parentElement;
    const nudge = side => host.querySelector('.vk-avatar-filters__nudge[data-side="' + side + '"]');
    const shown = side => getComputedStyle(nudge(side)).display !== 'none';
    const native = getComputedStyle(row).scrollbarWidth === 'none' && row.offsetHeight === row.clientHeight;
    row.style.scrollBehavior = 'auto';
    const start = {before: shown('before'), after: shown('after'), fade: getComputedStyle(row).maskImage !== 'none',
      hidden: nudge('after').getAttribute('aria-hidden') === 'true' && nudge('after').tabIndex < 0};
    nudge('after').click(); await frame();
    const nudged = row.scrollLeft > 0 && shown('before');
    row.scrollLeft = 0; await frame();
    const wheel = new WheelEvent('wheel', {deltaY: 120, bubbles: true, cancelable: true});
    row.dispatchEvent(wheel); await frame();
    const wheeled = wheel.defaultPrevented && row.scrollLeft > 0;
    row.scrollLeft = row.scrollWidth; await frame();
    const end = new WheelEvent('wheel', {deltaY: 120, bubbles: true, cancelable: true});
    row.dispatchEvent(end); await frame();
    const released = !end.defaultPrevented && !shown('after') && shown('before');
    row.style.scrollBehavior = ''; row.scrollLeft = 0;
    return {native, ...start, nudged, wheeled, released};
  })()`);
  check(strip.native && !strip.before && strip.after && strip.fade && strip.hidden && strip.nudged &&
    strip.wheeled && strip.released,
    `chip row has no native scrollbar; fade, edge nudge and wheel scroll it, the end returns the wheel (${JSON.stringify(strip)})`);
  const viewport = await page.eval('({width:innerWidth,height:innerHeight})');
  await page.viewport(390, 844);
  await page.send('Emulation.setTouchEmulationEnabled', {enabled:true, maxTouchPoints:1});
  const infoTouch = await page.eval(`(() => {
    const r = ${q(INFO)}.getBoundingClientRect();
    return {x:r.x+r.width/2,y:r.y+r.height/2};
  })()`);
  await page.send('Input.dispatchTouchEvent', {type:'touchStart',touchPoints:[infoTouch]});
  await page.send('Input.dispatchTouchEvent', {type:'touchEnd',touchPoints:[]});
  await page.waitFor(infoVisible, 'touch opens the public-avatar tooltip');
  check(await page.eval(`(() => {
    const tip = ${q(INFO_TIP)}, r = tip.getBoundingClientRect();
    return r.left >= 0 && r.right <= innerWidth && r.bottom <= innerHeight &&
      document.elementFromPoint(r.x + r.width/2, r.y + r.height/2) === tip;
  })()`), 'the mobile tooltip fits and paints inside the sheet');
  await page.send('Input.dispatchTouchEvent', {type:'touchStart',touchPoints:[infoTouch]});
  await page.send('Input.dispatchTouchEvent', {type:'touchEnd',touchPoints:[]});
  await page.waitFor(q(INFO_TIP) + '.hidden', 'touching the icon again dismisses the tooltip');
  const point = await page.eval(`(() => {
    const tile = ${q(tile(ROBOT))}; tile.scrollIntoView({block:'center',behavior:'instant'});
    const rect = tile.getBoundingClientRect();
    return {x:rect.x+rect.width/2,y:rect.y+rect.height/2};
  })()`);
  await page.send('Input.dispatchTouchEvent', {type:'touchStart',touchPoints:[point]});
  await page.send('Input.dispatchTouchEvent', {type:'touchEnd',touchPoints:[]});
  await page.waitFor(q(tile(ROBOT)) + "?.getAttribute('aria-checked') === 'true'", 'touch previews Bút Đỏ');
  await page.send('Emulation.setTouchEmulationEnabled', {enabled:false});
  await page.viewport(viewport.width, viewport.height);
  await layouts(page, check, mode);
  await page.eval('history.back()');
  await closed(page);
  await page.waitFor("document.activeElement.id === 'avatar-entry'", 'Back closes picker and restores trigger focus');
  check(await page.eval("location.pathname === '/me/edit'"), 'Back leaves the profile route in place');

  await open(page);
  const robotFilter = `[...document.querySelectorAll('#avatar-filters button')]
    .find(chip => chip.textContent.trim() === 'Robot văn chương')`;
  await page.eval(robotFilter + '.focus()');
  await page.key('Enter');
  await page.waitFor(`(() => {
    const tiles = [...document.querySelectorAll('#avatar-grid [role="radio"]')];
    return ${robotFilter}.getAttribute('aria-pressed') === 'true' &&
      tiles.length === ${ROBOT_COUNT} && tiles.every(t => t.value.startsWith('robot-'));
  })()`, 'the robot filter shows only the 13 literary robots');
  const robots = await page.eval(`[...document.querySelectorAll('#avatar-grid [role="radio"]')].map(t => t.value)`);
  const names = new Set();
  for (const id of robots) {
    const {ax} = await collectElementAccessibility(page, tile(id));
    if (!ax.ignored && ax.role === 'radio' && ax.name?.trim()) names.add(ax.name);
  }
  check(names.size === ROBOT_COUNT &&
    await page.eval(`document.querySelectorAll('#avatar-grid [tabindex="0"]').length === 1`),
    'robot choices have distinct accessible names in Chrome and a single tab stop');
  const chips = await page.eval("document.querySelectorAll('#avatar-filters button').length");
  for (let i = 0; i < chips && await page.eval("!!document.activeElement.closest('#avatar-filters')"); i++) {
    await page.key('Tab');
  }
  check(await page.eval(`document.activeElement === ${q(tile(ROBOT))} &&
    document.activeElement.getAttribute('aria-label') === 'Robot Bút Đỏ'`), 'Tab enters the filtered grid at Bút Đỏ');
  await page.key('Space');
  await page.waitFor(q(tile(ROBOT)) + "?.getAttribute('aria-checked') === 'true'", 'Space selects Bút Đỏ');
  await page.capture(`avatar-${mode}-robot`, {scenario:'Robot văn chương', requiredTargets:[tile(ROBOT), SAVE]});
  check(await page.eval(`${q('.vk-avatar-preview__meta')}.textContent.trim() === 'Bút Đỏ'`),
    'a member can preview the named robot');
  const refuse = await fabricate(page, 'PUT', COMMAND, 422, {error:{code:'validation_failed',field:'avatar_id'}});
  await page.click(SAVE);
  await refuse();
  await page.waitFor(q('#avatar-picker-actions [role="alert"]') + "?.textContent.includes('Chưa lưu được ảnh')",
    'a save error remains visible next to the footer actions');
  check(await page.eval(`${q(tile(ROBOT))}.getAttribute('aria-checked') === 'true' &&
    ${q(SAVE)}.getAttribute('aria-disabled') !== 'true'`), 'save error preserves the preview for retry');
  // The retry writes to App. Lose its response while the modal is busy.
  const lost = await holdAnswer(page, 'PUT', COMMAND);
  await page.click(SAVE);
  check(await lost.held() === 200, 'avatar committed before ACK was lost');
  check(await page.eval(`${q(SAVE)}.getAttribute('aria-busy') === 'true' &&
    ${q(SAVE + ' [data-slot="leading"] .vk-ui-arc')} && !${q(SAVE + ' [data-icon="check"]')}`),
    'the shared button shows the spinner in place of the check icon');
  await page.key('Escape');
  check(await page.eval(q(OPEN) + ' !== null'), 'Escape is held during the write');
  await lost.finish(true);
  await closed(page);
  await page.waitFor(q('#avatar-saved') + "?.textContent.includes('Đã lưu')", 'receipt settles the lost ACK');
  await page.waitFor("document.activeElement.id === 'avatar-entry'", 'saving the robot restores trigger focus');
  check(current(await own(page)) === ROBOT, 'same command committed the member’s robot exactly once');
  await page.waitFor(q('.vk-nav-account-avatar img') + "?.getAttribute('src')?.endsWith('-128.webp')",
    'the shell consumes the current account preset');

  let reader = null;
  if (guest && work) {
    await guest.send('Network.setBlockedURLs', { urls: ['https://*'] });
    const path = '/w/' + work + '/tac-pham-thu-nhat-cua-rieng-nguoi-viet-a';
    const profile = await own(page);
    const avatar = profile.avatar_picker.current;
    const html = await fetch(base + path).then(r => r.text());
    check(html.includes('src="' + avatar.url_128 + '"') && !html.includes(CATALOGUE),
      'SSR places just the linked author image directly in Reader HTML');
    await guest.goto(base + path);
    await guest.waitFor(q('.vk-work-byline img') + '?.naturalWidth === 128', 'hydrated Reader decodes author image');
    reader = await measured(guest, 0);
    check(reader.distinctImages === 1 && reader.encodedBytes > 0, 'first Reader request loads only the derivative it displays');
    check(!await guest.eval(`performance.getEntriesByType('resource').some(e => new URL(e.name).pathname === '${CATALOGUE}')`),
      'Reader never fetches the catalogue');
    await guest.waitFor(q('#comment-' + comment + '-author img') + '?.naturalWidth === 128',
      'the readable root comment consumes the same author preset');
    await guest.goto(base + '/?q=rieng&tag=' + encodeURIComponent('tản-văn'));
    await guest.waitFor(q('#work-' + work + '-author img') + '?.naturalWidth === 128',
      'a verified discovery card consumes the same author preset');
    await guest.goto(base + '/@' + profile.handle);
    await guest.waitFor(q('.vk-author-seal img') + '?.naturalWidth === 256', 'public profile uses the larger variant');
    const gone = await fabricate(guest, 'GET', avatar.url_256, 404, {});
    await guest.send('Network.setCacheDisabled', {cacheDisabled:true});
    await guest.reload();
    await guest.waitFor(`document.documentElement.dataset.hydrated === 'true' &&
      ${q('.vk-author-seal .vk-ui-avatar[data-initials]')} && !${q('.vk-author-seal img')}`,
      'broken avatar keeps initials after hydration');
    await gone();
    await guest.send('Network.setCacheDisabled', {cacheDisabled:false});
    await guest.send('Network.setBlockedURLs', { urls: [] });

    const tab = await openPage();
    await tab.goto(base + '/@' + profile.handle);
    await tab.waitFor(`${q('#own-profile-edit-link')} && ${q('.vk-author-seal img')}?.naturalWidth === 256`,
      'direct public entry shows the owner portrait');
    check(await tab.eval(`${q('.vk-author-seal img')}.getAttribute('src') === ${JSON.stringify(avatar.url_256)}`),
      'Profile retains the owner avatar');
    await tab.goto(base + '/me/edit');
    await tab.waitFor(q(ENTRY), 'second tab sees the same Profile');
    await open(page);
    await pick(page, SECOND);
    await tab.send('Page.bringToFront');
    await open(tab);
    await tab.click('#avatar-remove');
    await tab.click(SAVE);
    await closed(tab);
    await page.send('Page.bringToFront');
    await page.click(SAVE);
    await page.waitFor(q('#avatar-conflict-current'), 'stale tab compares both selections');
    await page.click('#avatar-conflict-keep');
    await closed(page);
    check(current(await own(page)) === SECOND, 'two tabs require an explicit choice before replacing a newer selection');
  }
  await page.send('Page.bringToFront');
  await open(page);
  check(!(await own(page)).avatar_picker.legacy_notice && await page.eval(q(INFO) + ' !== null'),
    'acknowledgement is recorded and the public-avatar help stays available');
  const applied = (await own(page)).avatar_picker.current;
  check(await page.eval(`${q('.vk-avatar-preview__meta')}.textContent.trim() === ${JSON.stringify(applied.name)} &&
    ${q(SAVE)}.getAttribute('aria-disabled') === 'true'`), 'reopening shows the committed avatar as current');
  await clearOpenPicker(page, check);
  console.log('AVATAR_NETWORK ' + JSON.stringify({mode, reader, pickerCold:cold, pickerWarm:warm}));
  await page.send('Network.setBlockedURLs', { urls: [] });
}

async function clearOpenPicker(page, check) {
  await page.click('#avatar-remove');
  check(await page.eval(`${q('.vk-avatar-preview__meta')}.textContent.trim() === 'Ảnh chữ cái' &&
    ${q(SAVE)}.getAttribute('aria-disabled') !== 'true'`), 'removal is previewed and enables explicit save');
  await page.click(SAVE);
  await closed(page);
  await page.reload();
  await page.waitFor(q(ENTRY), 'profile reloads after clearing');
  check(current(await own(page)) === null && await showsInitials(page),
    'explicit clear survives reload and restores the shared fallback');
}

export async function holdAvatarAccountSwitch(tab, {base, check}) {
  await tab.send('Page.bringToFront');
  await tab.goto(base + '/me/edit');
  await tab.waitFor(q(ENTRY), 'avatar editor is ready before switching accounts');
  await open(tab);
  await pick(tab, FIRST);
  const stale = await holdAnswer(tab, 'PUT', COMMAND);
  await tab.click(SAVE);
  check(await stale.held() === 200, 'hold a real avatar response from the originating session');

  return {
    async checkReplacement(principalId) {
      await closed(tab);
      await tab.waitFor(q(ENTRY) + "?.getAttribute('aria-label') === 'Chọn ảnh đại diện'",
        'new account has its own picker state');
      await stale.finish(false, true);
      const profile = await own(tab);
      check(profile.principal_id === principalId && current(profile) === null
        && !await tab.eval(q('#avatar-saved') + '?.textContent.trim()'),
        'late ACK does not reapply the previous account preview or status');
    },
    async restoreOriginal() {
      await tab.send('Page.bringToFront');
      await tab.waitFor(q('#avatar-hero img') + '?.naturalWidth === 256', 'original account gets its own avatar back');
      await open(tab);
      await clearOpenPicker(tab, check);
    },
  };
}
