import { confirmTwice, checkPending } from './confirm-dialog.mjs';
import { appearanceValue } from './appearance-menu.mjs';
import { pagedWake } from './paged-wake.mjs';
import { collectElementAccessibility } from './visual-evidence.mjs';
import { profileWake } from './profile-wake.mjs';
// #294 Social Follow Graph E2E: real Chrome, password sessions, App and scratch PostgreSQL.
import { randomUUID } from 'node:crypto';
import { authorFixtureSql } from './author-fixtures.mjs';
import { cookies, q } from './auth-smoke.mjs';
import { captureRequest } from './auth-browser-network.mjs';

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const literal = (text) => "'" + String(text).replaceAll("'", "''") + "'";
const ownFollowing = '/api/v1/me/relationships/following';
const sessionCookie = '__Host-vink_session';
const ownProfile = (p) => p.eval("fetch('/api/v1/me/profile').then(r => r.json())");

const relationshipArtwork = '#relationship-empty svg[data-illustration=following][aria-hidden=true]';
const privateState = '#relationship-private';
const privateBack = privateState + ' a';
const privateHeading = 'relationship-title';

export async function checkPrivateRelationship(page, profilePath, check, label) {
  // A signed-in page checks the session after hydration and mounts the guard again. Find and read
  // it in one evaluation, or the guard can be gone between the two.
  let facts = null;
  while (!facts) {
    await page.waitFor(q(privateState), label + ' renders the privacy guard');
    facts = await page.eval(`(() => {
      const panel = ${q(privateState)}, h1 = ${q('#' + privateHeading)}, back = ${q(privateBack)};
      return panel && {
        heading: h1?.tagName === 'H1' && h1.textContent === 'Danh sách riêng tư',
        message: panel.querySelector('p')?.textContent,
        lock: panel.querySelector('[data-icon=lock-outline]')?.getAttribute('aria-hidden'),
        links: panel.querySelectorAll('a').length,
        href: back?.getAttribute('href'),
        label: back?.textContent.trim(),
        backName: back?.getAttribute('aria-label'),
        icon: back?.firstElementChild?.getAttribute('data-icon'),
        noList: !${q('#relationship-count, #relationship-empty, #rel-other-direction, .vk-rel-item, #rel-retry')},
      };
    })()`);
  }
  check(facts.heading && facts.message === 'Chỉ tác giả có thể xem danh sách này.' &&
    facts.lock === 'true' && facts.links === 1 && facts.href === profilePath &&
    facts.label === 'Về hồ sơ' && facts.backName === facts.label &&
    facts.icon === 'arrow-back' && facts.noList, label + ': private copy, one named Back and no relationship data');
}

async function privateRelationshipLayouts(guest, nonOwner, base, handle, { check, textContrast }) {
  const profile = '/@' + handle;
  const matrix = [
    [390, 900, 'light', 100], [390, 900, 'dark', 100],
    [320, 320, 'light', 125], [320, 320, 'dark', 200],
    [834, 900, 'dark', 125], [1440, 900, 'light', 200], [1440, 900, 'dark', 100],
  ];
  await guest.send('Page.bringToFront');
  try {
    for (const segment of ['followers', 'following']) {
      const route = profile + '/' + segment, url = base + route;
      for (const method of ['GET', 'HEAD']) {
        const response = await fetch(url, {method, redirect: 'manual'});
        check(response.status === 403 && response.headers.get('cache-control') === 'no-store' &&
          !response.headers.has('location'), method + ' ' + segment + ' is private, no-store and has no redirect');
      }
      await nonOwner.goto(url);
      await checkPrivateRelationship(nonOwner, profile, check, 'Signed-in non-owner ' + segment);

      await guest.send('Emulation.setScriptExecutionDisabled', {value: true});
      try {
        await guest.viewport(390, 900);
        await guest.goto(url);
        await checkPrivateRelationship(guest, profile, check, 'SSR without JS ' + segment);
        check(await guest.eval(`!document.documentElement.dataset.hydrated &&
          document.title === 'Danh sách riêng tư · Vink' && ${q('meta[name=robots][content=noindex]')}`),
          segment + ' preserves the SSR title and noindex');
        await guest.eval(`document.getElementById('${privateHeading}').focus()`);
        await guest.key('Tab', 0, {settle: false});
        await guest.waitFor(`document.activeElement === ${q(privateBack)}`, 'native Tab reaches Back');
        await guest.key('Enter', 0, {settle: false});
        // Keep scripts disabled through the last SSR chunk. Re-enabling them at URL
        // commit can run a resource assignment without its earlier initializer.
        await guest.waitFor(`location.pathname === ${JSON.stringify(profile)} && document.readyState === 'complete'`,
          'native Back returns to the right profile');
      } finally {
        await guest.send('Emulation.setScriptExecutionDisabled', {value: false});
      }

      for (const [width, height, theme, scale] of matrix) {
        const label = `guest ${segment} ${width}x${height} ${theme} ${scale}%`;
        await guest.viewport(width, height);
        await guest.send('Emulation.setEmulatedMedia', {features: [{name: 'prefers-color-scheme', value: theme}]});
        await guest.goto(url);
        await guest.waitFor("document.documentElement.dataset.hydrated === 'true'", label + ' hydrates');
        await checkPrivateRelationship(guest, profile, check, label);
        const geometry = await guest.eval(`(async () => {
          const root = document.documentElement;
          root.dataset.text = '${scale}';
          await document.fonts.ready;
          scrollTo(0, 0);
          await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
          const section = ${q('#relationship-list')}, panel = section.querySelector('.vk-empty-state');
          const heading = document.getElementById('${privateHeading}'), back = ${q(privateBack)};
          const frame = section.getBoundingClientRect(), group = panel.getBoundingClientRect();
          const action = back.getBoundingClientRect(), label = back.querySelector('span').getBoundingClientRect();
          return {
            overflow: root.scrollWidth - innerWidth,
            centered: Math.abs(group.top + group.bottom - frame.top - frame.bottom) <= 2 &&
              Math.abs(group.left + group.right - frame.left - frame.right) <= 2,
            filled: frame.height > innerHeight * .7,
            sans: !getComputedStyle(heading).fontFamily.includes('Literata'),
            size: parseFloat(getComputedStyle(heading).fontSize) / (parseFloat(getComputedStyle(root).fontSize) / 16),
            fits: action.width >= 48 && action.height >= 48 && label.width > 0 &&
              label.left >= action.left && label.right <= action.right && action.left >= 0 && action.right <= innerWidth,
          };
        })()`);
        check(geometry.overflow <= 1 && geometry.fits && geometry.sans && geometry.size >= 20 && geometry.size <= 24 &&
          (height < 900 || (geometry.centered && geometry.filled)), label + ' geometry ' + JSON.stringify(geometry));
        await guest.eval(`document.getElementById('${privateHeading}').focus()`);
        await guest.key('Tab');
        await guest.waitFor(`(() => {
          const back = ${q(privateBack)}, box = back.getBoundingClientRect();
          const bar = document.getElementById('bottom-navigation')?.getBoundingClientRect();
          const style = getComputedStyle(back);
          return document.activeElement === back && style.outlineStyle !== 'none' &&
            (box.bottom + 2 <= (bar?.height ? bar.top : innerHeight)) && box.top >= 0;
        })()`, label + ' keyboard focus is visible above the bottom bar');
        if (width === 390) await textContrast(guest, theme, label, ['#' + privateHeading, privateState + ' p', privateBack]);
        await guest.capture(`r5-private-${segment}-${width}-${theme}-${scale}`, {
          scenario: '#610 guest ' + segment, textScale: scale, requiredTargets: [privateBack],
        });
        if (width === 390 && theme === 'light') {
          const {root} = await guest.send('DOM.getDocument');
          const {nodeId} = await guest.send('DOM.querySelector', {nodeId: root.nodeId, selector: privateBack});
          const {nodes} = await guest.send('Accessibility.getPartialAXTree', {nodeId, fetchRelatives: false});
          check(nodes.some(node => node.role?.value === 'link' && node.name?.value === 'Về hồ sơ'),
            segment + ' exposes the correct accessible link name');
          const documentStart = await guest.eval('performance.timeOrigin');
          await guest.key('Enter');
          await guest.waitFor('location.pathname === ' + JSON.stringify(profile) +
            " && document.activeElement?.id === 'author-profile-heading' && performance.timeOrigin === " + documentStart,
            segment + ' app Back opens the canonical profile and focuses H1 in the same document');
          await guest.eval('history.back()');
          await guest.waitFor(`document.activeElement === ${q(privateBack)}`, segment + ' history restores the guard Back link');
        }
      }
    }
  } finally {
    await guest.send('Emulation.setEmulatedMedia', {features: []});
    await guest.viewport(1280);
  }
}

async function checkLayoutAndA11y(page, check, textContrast, url, contrastSelectors, label) {
  // Audits switch between the guest and signed-in targets. Focus emulation lets
  // DOM checks run in a background tab, but PNG capture needs its compositor surface.
  await page.send('Page.bringToFront');
  await page.goto(url);
  await page.waitFor(`document.visibilityState === 'visible' && document.documentElement.dataset.hydrated === 'true' &&
    ${contrastSelectors.map(q).join(' && ')}`,
    `${label} visible with required targets`);
  const profile = label === 'follow-profile' || label === 'follow-profile-guest';
  const widths = [320, 390, 834, 1024, 1440];
  const scales = profile ? [100, 150, 200] : [100, 200];
  for (const width of widths) {
    for (const theme of ['light', 'dark']) {
      for (const scale of scales) {
        await page.viewport(width);
        const facts = await page.eval(`(async () => {
          const root = document.documentElement;
          root.dataset.theme = '${theme}';
          root.style.fontSize = '${scale}%';
          await document.fonts.ready;
          await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
          const overflow = document.documentElement.scrollWidth - window.innerWidth;
          const nestedLinks = document.querySelectorAll('a a').length;
          const targets = ${JSON.stringify(contrastSelectors)}
            .map((sel) => {
              const el = document.querySelector(sel);
              if (!el) return null;
              const r = el.getBoundingClientRect();
              return { sel, width: r.width, height: r.height };
            })
            .filter(Boolean);
          // #606: one leading edge for the identity, relationship facts and works.
          const heading = document.querySelector('.vk-author-identity h1');
          let header = null;
          if (heading) {
            const css = getComputedStyle(heading), rootPx = parseFloat(getComputedStyle(root).fontSize);
            const handle = heading.closest('.vk-author-identity__name')?.querySelector('.vk-ui-identity-handle');
            const count = document.querySelector('.vk-author-social :is(#profile-followers-link, #profile-followers-count)');
            const action = document.querySelector('.vk-author-social :is(#follow-action, #follow-sign-in)');
            const box = (el) => el?.getBoundingClientRect().toJSON();
            header = {
              ratio: parseFloat(css.fontSize) / rootPx, weight: Number(css.fontWeight),
              serif: css.fontFamily.includes('Literata'),
              clipped: heading.scrollWidth > heading.clientWidth + 1,
              handleRatio: handle ? parseFloat(getComputedStyle(handle).fontSize) / rootPx : null,
              wide: parseFloat(getComputedStyle(heading.closest('article')).width) -
                parseFloat(getComputedStyle(heading.closest('article')).paddingInlineStart) -
                parseFloat(getComputedStyle(heading.closest('article')).paddingInlineEnd) >= 40 * rootPx,
              count: box(count), action: box(action),
              social: box(document.querySelector('.vk-author-social')),
              seal: box(document.querySelector('.vk-author-seal')),
              works: box(document.querySelector('#author-works-tab')),
              handleClipped: handle && (handle.scrollWidth > handle.clientWidth + 1),
              nameBox: box(heading), top: box(heading.closest('header').querySelector('.vk-author-identity__top')),
              number: box(count?.querySelector('.vk-rel-num')),
              label: box(count?.querySelector('.vk-rel-label')),
              edge: parseFloat(getComputedStyle(heading.closest('header')).paddingLeft),
              surface: getComputedStyle(heading.closest('header')).backgroundColor,
              border: getComputedStyle(heading.closest('header')).borderTopWidth,
              shadow: getComputedStyle(heading.closest('header')).boxShadow,
            };
          }
          return { overflow, nestedLinks, targets, header };
        })()`);
        if (facts.header) {
          const h = facts.header, at = `${label} header at ${width}px ${theme} ${scale}%`;
          const expected = h.wide ? 1.375 : 1.25;
          check(Math.abs(h.ratio - expected) < 0.01 && h.weight >= 700 && h.serif && !h.clipped,
            `${at}: name is bold Literata at ${expected}rem and wraps unclipped ${JSON.stringify(h)}`);
          check(h.handleRatio !== null && h.handleRatio <= 0.875 + 0.01 && h.handleRatio >= 0.8125 - 0.01,
            `${at}: handle stays secondary at 13–14px-equivalent (${h.handleRatio})`);
          check(!h.handleClipped && (!h.works || Math.abs(h.works.left - h.social.left) <= 1) &&
            Math.abs(h.social.left + h.edge - h.seal.left) <= 1 && h.seal.width === 80 &&
            h.nameBox.top >= h.top.bottom && h.border === '0px' && h.shadow === 'none',
            `${at}: one flat tonal surface with the 80px avatar above the uncut identity`);
          if (h.action) {
            check(Math.abs(h.action.right - h.top.right) <= 1 && h.action.height >= 48 && h.action.height <= scale * .66,
              `${at}: Follow aligns at the end of the row and has a 48px target`);
          }
          if (h.count && h.action) {
            check(h.count.top >= h.nameBox.bottom && Math.abs(h.count.left - h.seal.left) <= 1,
              `${at}: metric follows the identity on the same leading edge`);
            if (h.number) check(h.label.top >= h.number.bottom,
              `${at}: number occupies a separate row above its label`);
            check(h.action.right <= width + 1 && h.count.right <= width + 1,
              `${at}: count and Follow stay inside the viewport ${JSON.stringify(h)}`);
          }
        }
        check(facts.overflow <= 1, `${label} zero overflow at ${width}px ${theme} ${scale}% (got ${facts.overflow})`);
        check(facts.nestedLinks === 0, `${label} zero nested links at ${width}px ${theme} ${scale}%`);
        for (const t of facts.targets) {
          check(
            t.width >= 44 && t.height >= 44,
            `${label} touch target ${t.sel} >= 44 × 44px at ${width}px ${theme} ${scale}% (got ${t.width}×${t.height})`
          );
        }
        if (width === 390 && scale === 100) {
          await page.waitFor(
            `!document.getAnimations().some(a => a.playState === 'running' &&
              a.effect?.target?.checkVisibility?.() && Number.isFinite(a.effect.getComputedTiming().endTime))`,
            `${label} ${theme} settled`
          );
          const text = label === 'follow-list' ? ['.vk-ui-byline__name', '.vk-ui-byline__handle'] :
            label === 'profile-read-unavailable' ? ['#author-profile-heading', '#profile-unavailable p'] : [];
          await textContrast(page, theme, label, [...contrastSelectors, ...text]);
          await page.key('Tab');
          const focus = await page.eval(`(() => {
            const luma = (raw) => {
              const rgb = raw.match(/[\\d.]+/g).map(Number).slice(0, 3);
              return rgb.reduce((v, x, i) => {
                const n = x / 255;
                return v + (n <= 0.04045 ? n / 12.92 : ((n + 0.055) / 1.055) ** 2.4) * [0.2126, 0.7152, 0.0722][i];
              }, 0);
            };
            const el = ${q(contrastSelectors[0])};
            el.focus();
            const css = getComputedStyle(el);
            let outside = el.parentElement;
            while (outside && ['transparent', 'rgba(0, 0, 0, 0)'].includes(getComputedStyle(outside).backgroundColor)) outside = outside.parentElement;
            const a = luma(css.outlineColor), b = luma(getComputedStyle(outside ?? document.documentElement).backgroundColor);
            return {visible: document.activeElement === el && css.outlineStyle !== 'none' && parseFloat(css.outlineWidth) > 0,
              contrast: (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05)};
          })()`);
          check(focus.visible && focus.contrast >= 3, `${label} focus ring at ${theme} has contrast >= 3:1 (${focus.contrast.toFixed(2)})`);
        }
        if (width <= 390 && ['follow-list', 'profile-read-unavailable'].includes(label)) {
          const last = label === 'follow-list' ? '#rel-load-more' : '#profile-retry';
          const clearance = await page.eval(`(async () => {
            const target = ${q(last)};
            target.scrollIntoView({block: 'end'});
            await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
            const rect = target.getBoundingClientRect();
            const barTop = ${q('.vk-ui-bottom-nav')}.getBoundingClientRect().top;
            const hit = target.contains(document.elementFromPoint(rect.x + rect.width / 2, rect.y + rect.height / 2));
            return {bottom: rect.bottom, barTop, hit};
          })()`);
          check(clearance.hit && clearance.bottom <= clearance.barTop + 1,
            `${label} final action clears bottom bar at ${width}px ${theme}/${scale}% ${JSON.stringify(clearance)}`);
        }
        if ((width === 320 && scale === 200) ||
            (width === 390 && scale === 100) ||
            (profile && width === 834 && scale === 100) ||
            (width === widths.at(-1) && theme === 'light' && scale === 100)) {
          const name = `${label}-${width}-${theme}-${scale}`;
          // Let the foreground target frame the new scroll position before CDP snapshots it.
          const context = await page.eval(`(async () => {
            ${q(contrastSelectors[0])}.scrollIntoView({block:'start', behavior:'instant'});
            await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
            const root = document.documentElement;
            return {
              path: location.pathname, visibility: document.visibilityState,
              focused: document.hasFocus(), readyState: document.readyState,
              hydrated: root.dataset.hydrated === 'true',
              width: innerWidth, height: innerHeight, dpr: devicePixelRatio,
              theme: root.dataset.theme, fontSize: getComputedStyle(root).fontSize, scrollY,
              wasmBytes: performance.getEntriesByType('resource')
                .find(entry => new URL(entry.name).pathname.endsWith('/vink_bg.wasm'))?.decodedBodySize,
            };
          })()`);
          try {
            await page.capture(name, {
              scenario: label, textScale: scale, requiredTargets: contrastSelectors,
              requestedScene: {width, height: 900, theme, scale},
            });
          } catch (error) {
            throw new Error(`${name} capture failed (${JSON.stringify(context)}): ${error.message}`, {cause: error});
          }
        }
      }
    }
  }
  await page.eval("document.documentElement.style.fontSize = ''; delete document.documentElement.dataset.theme");
  await page.viewport(1280);
}

async function relationshipR6Layouts(page, base, handle, {check, chooseAppearance}) {
  const openAppearance = async () => {
    await page.goto(base + '/settings');
    await page.waitFor(q('#page-appearance'), 'member appearance controls ready');
  };
  await page.send('Page.bringToFront');
  await openAppearance();
  const previous = await page.eval(`[${appearanceValue('theme')}, ${appearanceValue('text')}]`);

  const capture = async (width, theme, scale, state, direction, target) => {
    await page.viewport(width, 900);
    await page.goto(`${base}/@${handle}/${direction}`);
    const actualScale = scale === 200 ? 125 : scale;
    await page.waitFor(`${q('#rel-back-profile')} && ${q(target)} && ${q('.vk-rel-directions [aria-current=page]')} &&
      document.documentElement.dataset.hydrated === 'true' &&
      document.documentElement.dataset.theme === '${theme}' &&
      (document.documentElement.dataset.text || '100') === '${actualScale}'`, 'R5 state with active member appearance');
    if (scale === 200) await page.eval("document.documentElement.dataset.text = '200'");
    const facts = await page.eval(`(async () => {
      const root = document.documentElement;
      const back = ${q('#rel-back-profile')};
      const heading = ${q('#relationship-title')};
      const directions = ${q('.vk-rel-directions')};
      const current = directions.querySelector('[aria-current=page]');
      const artwork = ${q(relationshipArtwork)};
      scrollTo({top: 0, behavior: 'instant'});
      await document.fonts.ready;
      await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
      const title = heading.getBoundingClientRect();
      const link = back.getBoundingClientRect();
      const header = heading.closest('header');
      const selected = getComputedStyle(current);
      const empty = artwork?.closest('#relationship-empty')?.getBoundingClientRect();
      const slot = artwork?.closest('.vk-state-slot')?.getBoundingClientRect();
      const body = ${q('#relationship-list')};
      const wholeWords = element => {
        // Test natural wrapping at the same measure. Range rects on the clamped element
        // also describe the ellipsis and can omit the remaining characters altogether.
        const probe = element.cloneNode(true);
        probe.removeAttribute('id');
        Object.assign(probe.style, {
          position: 'absolute', visibility: 'hidden', display: 'block',
          inlineSize: element.getBoundingClientRect().width + 'px',
        });
        element.after(probe);
        const text = [...probe.childNodes].find(node => node.nodeType === Node.TEXT_NODE && node.textContent.trim());
        const intact = text && [...text.textContent.matchAll(/\\S+/g)].every(word => {
          const range = new Range();
          range.setStart(text, word.index);
          range.setEnd(text, word.index + word[0].length);
          return range.getClientRects().length === 1;
        });
        probe.remove();
        return Boolean(intact);
      };
      const names = [heading, ...body.querySelectorAll('.vk-ui-byline__name')];
      const handles = [...body.querySelectorAll('.vk-ui-identity-handle')];
      const fits = element => element.scrollWidth <= element.clientWidth + 1;
      return {
        overflow: root.scrollWidth - innerWidth,
        namesFit: names.every(fits),
        handlesFit: handles.every(fits),
        avatars: header.querySelector('.vk-author-seal').getBoundingClientRect().width === 64 &&
          [...body.querySelectorAll('.vk-rel-item .vk-ui-avatar')].every(el => el.getBoundingClientRect().width === 48),
        compactBack: back.textContent.trim() === 'Hồ sơ' && back.getAttribute('aria-label') === 'Về Hồ sơ',
        fullHeading: heading.getAttribute('aria-label').startsWith(heading.textContent.trim() + ' · '),
        oneHeading: body.querySelectorAll('h1').length === 1 && heading.tagName === 'H1',
        useUiFont: getComputedStyle(heading).fontFamily.includes('Be Vietnam Pro'),
        wholeWords: wholeWords(heading) && [...body.querySelectorAll('.vk-ui-byline__name')].every(wholeWords),
        backShape: link.width >= 48 && link.height >= 48 &&
          getComputedStyle(back).textDecorationLine === 'none' &&
          link.bottom <= header.getBoundingClientRect().top && link.bottom <= title.top,
        leftAligned: Math.abs(directions.firstElementChild.getBoundingClientRect().left -
          header.querySelector('.vk-author-seal').getBoundingClientRect().left) <= 1,
        indicator: selected.backgroundColor !== getComputedStyle(header).backgroundColor &&
          selected.borderTopWidth === '0px' && selected.boxShadow === 'none',
        centered: !artwork || (artwork.getAttribute('focusable') === 'false' &&
          artwork.getBoundingClientRect().width > 0 && slot && empty &&
          Math.abs(slot.top + slot.bottom - empty.top - empty.bottom) <= 2),
      };
    })()`);
    check(facts.overflow <= 1 && facts.oneHeading && facts.useUiFont && facts.wholeWords && facts.backShape &&
      facts.namesFit && facts.handlesFit && facts.avatars && facts.compactBack && facts.fullHeading &&
      facts.leftAligned && facts.indicator && facts.centered,
      `#714 ${state} ${width}/${theme}/${scale}% ${JSON.stringify(facts)}`);
    await page.capture(`r6-relationship-${state}-${width}-${theme}-${scale}`, {
      textScale: scale,
      textScaleLane: scale === 200 ? 'dom-override-geometry-only' : 'app-appearance-control',
      requiredTargets: ['#rel-back-profile', '#relationship-title', '.vk-rel-directions [aria-current=page]', target],
    });
  };
  try {
    const states = [
      ['populated', 'followers', '.vk-rel-item a'],
      ['empty', 'following', relationshipArtwork],
    ];
    for (const theme of ['light', 'dark']) {
      await chooseAppearance(page, 'theme', theme);
      for (const scale of [100, 125]) {
        await chooseAppearance(page, 'text', scale);
        for (const width of [390, 1440]) {
          for (const state of states) await capture(width, theme, scale, ...state);
        }
        await openAppearance();
      }
      for (const width of [320, 834]) {
        for (const state of states) await capture(width, theme, 200, ...state);
      }
      await openAppearance();
    }
  } finally {
    await openAppearance();
    await chooseAppearance(page, 'theme', previous[0]);
    await chooseAppearance(page, 'text', previous[1]);
    await page.viewport(1280);
  }
}

export async function profileUnavailablePlacement(page, check, url, action) {
  await page.send('Page.bringToFront');
  for (const [width, height, theme, scale] of [
    [1280, 900, 'light', 100], [390, 900, 'light', 100],
    [834, 900, 'dark', 125], [320, 360, 'dark', 200],
  ]) {
    await page.viewport(width, height);
    await page.goto(url);
    await page.waitFor(`document.documentElement.dataset.hydrated === 'true' && ${q(action)}`,
      'settled unavailable profile');
    const facts = await page.eval(`(async () => {
      const root = document.documentElement;
      root.dataset.theme = '${theme}';
      root.dataset.text = '${scale}';
      await document.fonts.ready;
      await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
      const heading = document.querySelector('#author-profile-heading');
      const recovery = ${q(action)};
      const main = heading.closest('main');
      const mainBox = main.getBoundingClientRect();
      const style = getComputedStyle(main);
      const left = mainBox.left + parseFloat(style.paddingLeft);
      const right = mainBox.right - parseFloat(style.paddingRight);
      const top = mainBox.top + parseFloat(style.paddingTop);
      const bottom = mainBox.bottom - parseFloat(style.paddingBottom);
      const nav = document.querySelector('#bottom-navigation').getBoundingClientRect();
      const headingBox = heading.getBoundingClientRect();
      const detail = heading.closest('#profile-unavailable').querySelector('p');
      const range = document.createRange();
      const textBox = element => {
        range.selectNodeContents(element);
        return range.getBoundingClientRect();
      };
      const actionBox = recovery.getBoundingClientRect();
      const centers = [textBox(heading), textBox(detail), actionBox]
        .map(box => (box.left + box.right - left - right) / 2);
      return {
        dx: Math.max(...centers.map(Math.abs)),
        dy: (headingBox.top + actionBox.bottom - top - bottom) / 2,
        content: {left, right, top, bottom}, scrollY,
        headingTop: headingBox.top, headingHeight: headingBox.height,
        navigationTop: nav.height ? nav.top : innerHeight,
        overflow: root.scrollWidth - innerWidth,
        scrollable: document.scrollingElement.scrollHeight > innerHeight,
      };
    })()`);
    const scene = [action.slice(1), width, height, theme, scale].join('-');
    console.log('#815 profile placement', scene, JSON.stringify(facts));
    check(facts.scrollY <= 1 && facts.overflow <= 1 && facts.headingTop >= facts.content.top - 1 &&
      facts.headingTop < facts.navigationTop,
      `${scene} starts in normal reachable flow: ${JSON.stringify(facts)}`);
    if (height === 900) {
      check(Math.abs(facts.dx) <= 2 && Math.abs(facts.dy) <= 2 && facts.content.bottom <= facts.navigationTop + 1,
        `${scene} centers the complete group in the shell's content box: ${JSON.stringify(facts)}`);
    }
    await page.capture(`815-${scene}`, {
      scenario: 'profile-unavailable', textScale: scale,
      requestedScene: {width, height, theme, scale}, requiredTargets: ['#author-profile-heading', action],
    });
    if (height < 900) {
      await page.eval("document.querySelector('#author-profile-heading').focus({preventScroll: true})");
      await page.key('Tab');
      await page.waitFor(`(() => {
        const button = ${q(action)};
        const box = button.getBoundingClientRect();
        const nav = document.querySelector('#bottom-navigation').getBoundingClientRect();
        return document.activeElement === button && box.top >= 0 &&
          box.bottom <= (nav.height ? nav.top : innerHeight) + 1;
      })()`, 'short unavailable profile scrolls and reveals the focused recovery control');
    }
  }
  await page.viewport(1280, 900);
}

async function profileRecovery(guest, base, handle, { check, textContrast }) {
  const missing = `${base}/@chu-chua-co-nguoi-o`;
  const lookup = `${base}/@${handle}?cursor=tiep`;
  const heading = '#author-profile-heading';
  const retry = '#profile-retry';
  const missingExplore = '[data-panel="error:not-found"] a[href="/"]';
  const response = (url, method) => fetch(url, {method, redirect: 'manual'});
  for (const method of ['GET', 'HEAD']) {
    const missingPage = await response(missing, method);
    check(missingPage.status === 404 && missingPage.headers.get('cache-control') === 'no-store',
      `${method} to unknown profile returns 404 and no-store`);
    for (const path of ['followers', 'following']) {
      const missingList = await response(`${missing}/${path}`, method);
      check(missingList.status === 404, `${method} to unknown profile ${path} returns 404`);
      if (method === 'GET') check((await missingList.text()).includes('data-panel="error:not-found"'),
        `unknown profile ${path} uses the same missing presentation`);
    }
  }
  await guest.send('Emulation.setScriptExecutionDisabled', {value: true});
  try {
    await guest.viewport(390);
    await guest.goto(missing);
    check(await guest.eval(`${q(heading)}?.textContent === 'Không tìm thấy trang này.' &&
      ${q(missingExplore)}?.textContent === 'Về Khám phá' &&
      document.querySelector('meta[name=robots][content=noindex]') &&
      !document.documentElement.dataset.hydrated`), '404 uses shared NotFound and offers Khám phá with JavaScript disabled');
    await guest.eval(`${q(heading)}.focus()`);
    await guest.key('Tab', 0, {settle: false});
    await guest.waitFor(`document.activeElement?.matches(${JSON.stringify(missingExplore)})`, '404 Tab reaches the recovery link');
    await guest.capture('profile-missing-390-light-100', {scenario: 'profile-missing', textScale: 100, boundary: 'real SSR, JS disabled'});
    await guest.key('Enter', 0, {settle: false});
    await guest.waitFor("location.pathname === '/' && document.readyState === 'complete'", '404 recovery link opens Khám phá by keyboard');
  } finally {
    await guest.send('Emulation.setScriptExecutionDisabled', {value: false});
    await guest.viewport(1280);
  }

  // Real SSR failure from the documented resolver gate, in the disposable #331 database.
  authorFixtureSql("UPDATE author_handle_rollout SET ready=false WHERE singleton");
  try {
    const probe = await fetch(lookup, {method: 'HEAD', headers: {'X-Vink-Document': '1'}, redirect: 'manual'});
    check(probe.status === 503 && probe.headers.get('cache-control') === 'no-store' &&
      probe.headers.get('x-robots-tag') === 'noindex, nofollow' && !probe.headers.has('x-vink-public-path'),
      'Edge probe cannot certify an unavailable handle');
    for (const method of ['GET', 'HEAD']) {
      const result = await response(lookup, method);
      check(result.status === 503 && result.headers.get('cache-control') === 'no-store' &&
        result.headers.get('x-robots-tag') === 'noindex, nofollow',
        `${method} to temporarily unavailable profile returns 503, no-store and noindex`);
      if (method === 'GET') {
        const html = await result.text();
        check(await guest.eval(`(() => {
          const doc = new DOMParser().parseFromString(${JSON.stringify(html)}, 'text/html');
          const robots = doc.head.querySelector('meta[name=robots]')?.content ?? '';
          return robots.split(',').some(rule => rule.trim().toLowerCase() === 'noindex') &&
            !doc.head.querySelector('link[rel=canonical], meta[property="og:url"]') &&
            doc.querySelector('#profile-retry')?.form.elements.cursor.value === 'tiep';
        })()`), '503 profile SSR keeps noindex and offers retry at the original cursor');
      }
    }
    for (const [segment, apiDirection] of [['followers', 'followers'], ['following', 'following']]) {
      const route = `${base}/@${handle}/${segment}?cursor=tiep`;
      check((await response(route, 'GET')).status === 503, `${apiDirection} list read error is 503`);
      await guest.goto(route);
      check(await guest.eval(`document.head.querySelector('meta[name=robots][content=noindex]') &&
        ${q('#rel-retry')}?.form.elements.cursor.value === 'tiep' &&
        !${q('#relationship-empty')} && !${q('#relationship-count')}`), `${apiDirection} read error offers retry and is distinct from zero or empty`);
      await guest.send('Page.bringToFront');
      await guest.capture(`r5-relationship-read-error-${apiDirection}`, {
        textScale: 100, requiredTargets: ['#relationship-title', '#rel-retry'],
      });
    }

    const firstPage = '/@' + handle + '/followers';
    const continuedList = base + firstPage + '?cursor=tiep';
    await guest.send('Emulation.setScriptExecutionDisabled', {value: true});
    try {
      await guest.viewport(390);
      await guest.goto(continuedList);
      check(await guest.eval(`${q('#rel-retry')}?.form.getAttribute('action') === ${JSON.stringify(firstPage)} &&
        ${q('#rel-retry')}?.form.elements.cursor.value === 'tiep'`), 'relationship SSR retry uses a native GET with the same cursor');
      authorFixtureSql("UPDATE author_handle_rollout SET ready=true WHERE singleton");
      await guest.eval(`${q('#rel-retry')}.focus()`);
      await guest.key('Enter', 0, {settle: false});
      await guest.waitFor(`document.readyState === 'complete' &&
        ${q('#rel-first-page')}?.getAttribute('href') === ${JSON.stringify(firstPage)} &&
        location.href === ${JSON.stringify(continuedList)} &&
        ${q('#relationship-title')}?.textContent === 'Danh sách đã thay đổi'`,
        'native retry reaches Restart at the original cursor');
      await guest.capture('r5-relationship-restart', {
        scenario: '#610 Restart after native retry', textScale: 100, requiredTargets: ['#rel-first-page'],
      });
      await guest.eval(`${q('#rel-first-page')}.focus()`);
      await guest.key('Enter', 0, {settle: false});
      // Earlier Follow assertions deactivate all fixture edges before running this recovery.
      await guest.waitFor(`document.readyState === 'complete' && location.href === ${JSON.stringify(base + firstPage)} &&
        ${q(relationshipArtwork)} && ${q('#relationship-count')}?.textContent === '0' &&
        ${q('link[rel=canonical]')}?.href === ${JSON.stringify(base + firstPage)} &&
        !${q('#rel-first-page')}`, 'native Restart opens the canonical empty first page and drops the cursor');
      check(await guest.eval("!document.documentElement.dataset.hydrated"),
        'relationship 503 → Restart → first page completes without JavaScript');
    } finally {
      await guest.send('Emulation.setScriptExecutionDisabled', {value: false});
      authorFixtureSql("UPDATE author_handle_rollout SET ready=false WHERE singleton");
    }
    await profileUnavailablePlacement(guest, check, lookup, retry);
    await checkLayoutAndA11y(guest, check, textContrast, lookup, [retry], 'profile-read-unavailable');

    await guest.goto(base + '/');
    await guest.waitFor("document.documentElement.dataset.hydrated === 'true'", 'app entry hydrated');
    await guest.eval(`(() => {
      const saved = document.createElement('a');
      saved.id = 'scenario-profile-unavailable';
      saved.setAttribute('data-profile-return', 'true');
      saved.href = '/@${handle}?cursor=tiep';
      saved.textContent = 'Hồ sơ đã lưu';
      document.querySelector('main').prepend(saved);
    })()`);
    await guest.click('#scenario-profile-unavailable');
    await guest.waitFor(`document.activeElement?.id === 'author-profile-heading' &&
      ${q(retry)}`, 'in-app 503 puts focus on the recovery heading');
    authorFixtureSql("UPDATE author_handle_rollout SET ready=true WHERE singleton");
    await guest.eval(`${q(retry)}.focus()`);
    await guest.key('Space');
    await guest.waitFor(`document.activeElement?.id === 'author-profile-heading' &&
      !${q(retry)} && location.href === ${JSON.stringify(lookup)}`, 'hydrated retry keeps its resource and recovers heading focus');
    authorFixtureSql("UPDATE author_handle_rollout SET ready=false WHERE singleton");

    await guest.send('Emulation.setScriptExecutionDisabled', {value: true});
    try {
      await guest.goto(lookup);
      check(await guest.eval(`document.documentElement.dataset.hydrated !== 'true' &&
        ${q(heading)}?.textContent === 'Chưa tải được hồ sơ' &&
        ${q(retry)}?.form.elements.cursor.value === 'tiep'`), '503 SSR exposes a native retry of the same profile and cursor without JavaScript');
      authorFixtureSql("UPDATE author_handle_rollout SET ready=true WHERE singleton");
      await guest.eval(`${q(retry)}.focus()`);
      await guest.key('Enter', 0, {settle: false});
      await guest.waitFor(`document.readyState === 'complete' && location.href === ${JSON.stringify(lookup)} &&
        !${q(retry)} && ${q(heading)} && !document.documentElement.dataset.hydrated`, 'native retry restores the requested profile without JavaScript');
    } finally {
      await guest.send('Emulation.setScriptExecutionDisabled', {value: false});
    }
  } finally {
    authorFixtureSql("UPDATE author_handle_rollout SET ready=true WHERE singleton");
  }
}

async function graphReadUnavailable(page, url, writeUrl) {
  let requests = 0;
  let heldWrite;
  const listener = (event) => {
    if (event.sessionId !== page.sessionId || event.method !== 'Fetch.requestPaused') return;
    const {requestId, request} = event.params;
    if (request.url === writeUrl && request.method === 'PUT' && !heldWrite) {
      heldWrite = {requestId, status: event.params.responseStatusCode};
      return;
    }
    if (request.url !== url || request.method !== 'GET') {
      page.send('Fetch.continueRequest', {requestId}).catch(() => {});
      return;
    }
    requests++;
    page.send('Fetch.fulfillRequest', {
      requestId,
      responseCode: 503,
      responseHeaders: [{name: 'content-type', value: 'application/json'}],
      body: Buffer.from(JSON.stringify({error: {code: 'unavailable'}})).toString('base64'),
    }).catch(() => {});
  };
  page.cdp.listeners.push(listener);
  const patterns = [{urlPattern: url}];
  if (writeUrl) patterns.push({urlPattern: writeUrl, requestStage: 'Response'});
  await page.send('Fetch.enable', {patterns});
  return {
    requests: () => requests,
    async dropWrite() {
      for (let i = 0; !heldWrite && i < 160; i++) await sleep(50);
      if (!heldWrite) throw new Error('timed out holding the real Follow write');
      await page.send('Fetch.failRequest', {requestId: heldWrite.requestId, errorReason: 'ConnectionClosed'});
      return heldWrite.status;
    },
    async finish() {
      page.cdp.listeners = page.cdp.listeners.filter(item => item !== listener);
      await page.send('Fetch.disable');
    },
  };
}

async function followingVisibility(page, other, guest, guestSibling, handle, {base, check, holdAnswer, openPage}) {
  const api = '/api/v1/me/profile';
  const profile = '/@' + handle;
  const list = profile + '/following';
  const select = '#profile-following-visibility';
  const control = q(select);
  const indicator = '#profile-following-visibility-indicator';
  const option = value => `${q(select + '-' + value)}?.checked === true`;
  const choose = async (key) => {
    await page.eval(`(${control}.querySelector('input:checked') ?? ${control}.querySelector('input')).scrollIntoView({block:'center'});
      ${control}.querySelector('input:checked').focus()`);
    await page.key(key);
    if (key === 'ArrowUp') await page.waitFor(q(select + '-dialog[open]'), '#714 an arrow key on the segmented radios shows a separate confirmation');
  };
  const assertPrivate = async (tab, label) => {
    await tab.goto(base + profile);
    await tab.waitFor(q('#author-profile-heading'), label + ' loads the public profile');
    check(await tab.eval(`!${q('#profile-following-link, #profile-following-count, ' + indicator)}`),
      label + ' sees no Following facts or policy icon');
  };

  await assertPrivate(guest, 'Guest before opening');
  await assertPrivate(other, 'Member before opening');
  await page.goto(base + profile);
  await page.waitFor(q(indicator + '[data-visibility=self] [data-icon=lock-outline]'), 'owner sees the confirmed lock');
  await page.goto(base + '/me/edit#quyen-rieng-tu');
  await page.send('Page.bringToFront');
  await page.waitFor(option('self'), '#714 settings starts private');
  const before = await ownProfile(page);
  await choose('ArrowUp');
  check(await page.eval(option('self')) &&
    (await ownProfile(page)).profile_version === before.profile_version,
    'opening the confirmation keeps the committed selection and sends no write');
  await page.eval(`${q(select + '-confirm')}.scrollIntoView({block:'center'})`);
  await page.capture('r6-following-visibility-confirm', {
    scenario: '#714 profile privacy explicit confirmation before a real write',
    requiredTargets: [select, select + '-cancel', select + '-confirm'],
  });
  await page.click(select + '-cancel');
  await page.waitFor(option('self') + ' && !' + q(select + '-dialog[open]') +
    ' && document.activeElement?.id === ' + JSON.stringify(select.slice(1) + '-self'),
    'Cancel keeps Privacy and restores focus to the stored choice');

  await choose('ArrowUp');
  const change = await holdAnswer(page, 'PUT', api);
  try {
    await page.click(select + '-confirm');
    check(await change.held() === 200 && await page.eval(option('self')),
      'a real committed Public write leaves settings Private until the ACK arrives');
  } finally {
    await change.finish();
  }
  await page.waitFor(option('everyone') + ' && ' + q(select + '-feedback') + "?.textContent.includes('Đã lưu')",
    'the versioned ACK updates the setting');
  await page.reload();
  await page.waitFor(option('everyone'), 'the public choice survives reload');
  const viewing = await openPage();
  await viewing.goto(base + profile);
  await viewing.waitFor(q(indicator + '[data-visibility=everyone] [data-icon=public-outline]'),
    'owner profile uses the confirmed globe from a session-private projection');
  for (const tab of [guest, other]) {
    await tab.goto(base + profile);
    await tab.waitFor(q('#profile-following-link .vk-rel-num'), 'public count and link appear together');
    check(await tab.eval(`!${q(indicator)} && ${q('#profile-following-link')}.getAttribute('href') === ${JSON.stringify(list)}`),
      'public profile carries its list link without advertising owner policy');
  }
  await guest.click('#profile-following-link');
  await guest.waitFor(q('#relationship-count'), 'public list settles');
  await guest.click('#rel-back-profile');
  await guest.send('Page.bringToFront');
  await guest.waitFor(`${q('#profile-following-link')} &&
    document.visibilityState === 'visible' && document.documentElement.dataset.hydrated === 'true'`,
    'returns to the authorized, hydrated, visible public profile');
  await guest.send('Network.setCacheDisabled', {cacheDisabled: true});
  // openPage normally forces focus even while another tab is active.
  // Observe the real hide/show boundary in the guest's isolated context.
  await guest.send('Emulation.setFocusEmulationEnabled', {enabled:false});
  await guest.waitFor('document.hasFocus() && !document.hidden', 'guest is in the foreground');
  const delayed = await holdAnswer(guest, 'GET', '/api/v1/authors/' + handle);
  await guest.eval("window.dispatchEvent(new FocusEvent('focus'))");
  check(await delayed.held() === 200, 'old public Profile response has already read the granted pair');

  await guestSibling.send('Page.bringToFront');
  await guest.waitFor('document.hidden', 'guest leaves with an outstanding grant');
  await page.send('Page.bringToFront');
  const lost = await holdAnswer(page, 'PUT', api);
  await choose('ArrowDown');
  check(await lost.held() === 200, 'real revocation commits before its ACK is lost');
  await lost.finish(true);
  await page.waitFor(option('self'), 'the profile CAS reconciles the lost acknowledgment');
  await viewing.send('Page.bringToFront');
  await viewing.waitFor(q(indicator + '[data-visibility=self] [data-icon=lock-outline]'),
    'a second owner tab rechecks the confirmed icon');
  const {targetInfo} = await viewing.send('Target.getTargetInfo');
  await page.cdp.send('Target.closeTarget', {targetId: targetInfo.targetId});
  await guest.send('Page.bringToFront');
  await guest.waitFor('document.hasFocus() && !document.hidden', 'guest returns after revocation');
  await guest.eval("window.dispatchEvent(new FocusEvent('focus'))");
  await guest.waitFor(`${q('#author-profile-heading')} && !${q('#profile-following-link')}`,
    'guest focus obtains the fresh public projection');
  check(await guest.eval(`!${q('#profile-following-count')}`), 'the count is gone before releasing the old grant');
  await delayed.finish(false, true);
  await guest.send('Emulation.setFocusEmulationEnabled', {enabled:true});
  check(await guest.eval(`!${q('#profile-following-link, #profile-following-count, ' + indicator)}`),
    'late public response cannot restore the revoked pair');
  await guest.eval('history.back()');
  await checkPrivateRelationship(guest, profile, check, 'Back after revoking Following');
  await assertPrivate(guest, 'Guest after revoking');
  await assertPrivate(other, 'Member after revoking');
  await page.goto(base + profile);
}

export async function authorFollows(page, other, { base, openPage, check, holdAnswer, textContrast, switchActor, chooseAppearance, loginFromFollow }) {
  console.log('Social Follow Graph (#294):');
  const profA = await ownProfile(page);
  const profB = await ownProfile(other);
  const handleA = profA.handle;
  const handleB = profB.handle;
  check(Boolean(handleA && handleB && handleA !== handleB), 'distinct initial author handles for A and B');

  // 1. SSR HTML & Guest CTA -> /me?next= return + open-redirect rejection.
  const {browserContextId: guestContext} = await page.cdp.send('Target.createBrowserContext');
  const guest = await openPage(guestContext);
  await guest.goto(`${base}/@${handleB}`);
  const ssrCheck = await guest.eval(`fetch(${JSON.stringify(`/@${handleB}`)}).then(async r => ({ status: r.status, text: await r.text() }))`);
  check(ssrCheck.status === 200 && ssrCheck.text.includes('profile-followers-link') && !ssrCheck.text.includes('Theo dõi lẫn nhau'),
    'SSR public profile renders followers link without mutual/viewer secrets');

  await guest.waitFor(q('#follow-sign-in'), 'guest sees follow sign-in CTA');
  check(await guest.eval(`${q('#follow-sign-in')}.textContent.trim() === 'Theo dõi' &&
    ${q('#follow-sign-in svg[data-icon=person-add][aria-hidden=true]')} &&
    !document.querySelector('main').textContent.includes('Đăng nhập để theo dõi') &&
    ${q('.vk-author-social')}.contains(${q('#follow-sign-in')})`),
    'guest sees only the compact Theo dõi action in the header social row');
  const guestSibling = await openPage(guestContext);
  await profileWake(guest, guestSibling, '#follow-sign-in', check);
  // The same visible visit can deliver more hints after the first frame.
  const profilePath = '/api/v1/authors/' + handleB;
  const pendingProfile = await holdAnswer(guest, 'GET', profilePath);
  const profileReads = captureRequest(guest, 'GET', profilePath);
  await guest.eval("dispatchEvent(new Event('focus'))");
  check(await pendingProfile.held() === 200, 'profile revalidation waits at the real response');
  try {
    for (const type of ['online', 'focus', 'pageshow']) {
      await guest.eval(`dispatchEvent(new Event('${type}'));
        new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))`);
    }
  } finally {
    await pendingProfile.finish(false, true);
    profileReads.close();
  }
  console.log('#1121 same visit with a pending profile', profileReads.count());
  check(profileReads.count() === 1, 'visible hints in later frames join the outstanding profile read');
  const signInHref = await guest.eval(`${q('#follow-sign-in')}.getAttribute('href')`);
  const signIn = new URL(signInHref, base);
  check(signIn.origin === new URL(base).origin && signIn.pathname === '/me' &&
    signIn.searchParams.get('next') === `/@${handleB}`, `guest CTA points to /me?next=... (${signInHref})`);

  // The link behaves as a native GET without hydration. No authenticated intent is queued.
  await guest.send('Emulation.setScriptExecutionDisabled', {value: true});
  try {
    await guest.goto(`${base}/@${handleB}`);
    await guest.eval(`${q('#follow-sign-in')}.focus()`);
    await guest.key('Enter', 0, {settle: false});
    await guest.waitFor(`document.readyState === 'complete' && location.pathname === '/me' &&
      new URLSearchParams(location.search).get('next') === '/@${handleB}'`, 'no-JS Follow activates the same Auth destination');
  } finally {
    await guest.send('Emulation.setScriptExecutionDisabled', {value: false});
  }

  const {browserContextId: authContext} = await page.cdp.send('Target.createBrowserContext');
  const authorizing = await openPage(authContext);
  await authorizing.goto(`${base}/@${handleB}`);
  await authorizing.waitFor(`document.documentElement.dataset.hydrated === 'true' && ${q('#follow-sign-in')}`,
    'hydrated guest CTA remains interactive at the original path');
  const authorizationWrites = captureRequest(authorizing, 'PUT', `/api/v1/authors/${handleB}/relationship/me`);
  try {
    await authorizing.viewport(390);
    await authorizing.click('#follow-sign-in');
    await authorizing.waitFor(q('#password-login'), 'activation reaches the open native Identity entry');
    await loginFromFollow(authorizing);
    await authorizing.waitFor(`location.pathname === '/@${handleB}' &&
      ${q('#follow-action')}?.getAttribute('aria-pressed') === 'false'`,
      'successful auth returns to the same profile without automatically following');
    check(authorizationWrites.count() === 0, 'the guest action and Auth return issue no Follow write');
  } finally {
    authorizationWrites.close();
    await page.cdp.send('Target.disposeBrowserContext', {browserContextId: authContext});
  }

  await page.goto(`${base}/me?next=${encodeURIComponent(`/@${handleB}`)}`);
  await page.waitFor(q('#me-return-link'), 'active session shows validated internal return link on /me');
  check((await page.eval(`${q('#me-return-link')}.getAttribute('href')`)) === `/@${handleB}`, 'return link targets canonical author profile');

  await page.goto(`${base}/me?next=https://evil.example/%40${handleB}`);
  await page.waitFor(q('#me-title'), 'Me loads with rejected external next');
  check(await page.eval(`!${q('#me-return-link')}`), 'open redirect next URL is rejected');

  // 2. Owner profile: no self-follow button; own Following link/count & /following accessible even with following_list=self.
  const ownerGraphUrl = `${base}/api/v1/authors/${handleA}/relationship/me`;
  const ownerGraphDown = await graphReadUnavailable(page, ownerGraphUrl);
  try {
    await page.goto(`${base}/@${handleA}`);
    // The profile and Graph reads run independently. The edit link can appear
    // before the browser even starts the failing Graph read.
    await page.waitFor(`performance.getEntriesByName(${JSON.stringify(ownerGraphUrl)}, 'resource')
      .some(entry => entry.responseStatus === 503) && ${q('#own-profile-edit-link')}`,
      'own profile proves ownership after the Graph 503 reaches the browser');
    console.log('1121 graph503',ownerGraphDown.requests(),await page.eval("!!document.querySelector('#follow-retry')"));
    check(ownerGraphDown.requests() === 1 && await page.eval(`!${q('#follow-action')} && !${q('#follow-retry')} &&
      ${q('#own-profile-edit-link')}.getAttribute('href') === '/me/edit'`),
      'Graph-only 503 preserves Chỉnh hồ sơ and hides viewer-only controls');
  } finally {
    await ownerGraphDown.finish();
  }
  await page.goto(`${base}/@${handleA}`);
  await page.waitFor(q('#profile-following-link'), 'owner sees Following link despite default self policy');
  await page.waitFor(q('#own-profile-edit-link'), 'owner sees the Edit Profile action');
  check(await page.eval(`!${q('#follow-action')} && ${q('#own-profile-edit-link')}.getAttribute('href') === '/me/edit'`),
    'owner can edit the profile and sees no self-follow action');
  await page.click('#profile-following-link');
  await page.waitFor(q('#relationship-title'), 'owner navigates to own following list');
  check(await page.eval(`${q('#relationship-title')}.textContent.trim() === ${JSON.stringify(profA.pen_name)} &&
    ${q('#relationship-title')}.getAttribute('aria-label').endsWith('Đang theo dõi')`),
    'own Following has a concise identity and the accessible direction');
  await page.waitFor("document.activeElement?.id === 'relationship-title'", 'following list navigation focuses its heading');
  await page.eval('history.back()');
  await page.waitFor("document.activeElement?.id === 'profile-following-link'", 'Back restores the profile Following link');

  await followingVisibility(page, other, guest, guestSibling, handleA, {base, check, holdAnswer, openPage});

  const suspensionId = literal(randomUUID());
  authorFixtureSql(`INSERT INTO principal_suspensions (id, principal_id, reason)
    VALUES (${suspensionId}, ${literal(profA.principal_id)}, 'Kiểm thử quyền đọc quan hệ')`);
  try {
    await page.goto(`${base}/@${handleA}/following`);
    await page.waitFor(q('#relationship-private'), 'suspended owner sees the public denial of a private list');
    const authority = await page.eval(`(async () => {
      const standing = await fetch('/api/v1/auth/session').then(r => r.json());
      const relationship = await fetch(${JSON.stringify(ownFollowing)});
      const body = await relationship.json();
      return {standing: standing.state, status: relationship.status, code: body.error?.code,
        projectionHidden: !${q('#relationship-count, #relationship-empty, #rel-other-direction')}};
    })()`);
    check(authority.standing === 'suspended' && authority.status === 401 &&
      authority.code === 'unauthenticated' && authority.projectionHidden,
    `real App suspension fences the own endpoint and private UI projection (${JSON.stringify(authority)})`);
  } finally {
    authorFixtureSql(`UPDATE principal_suspensions SET lifted_at=now() WHERE id=${suspensionId}`);
  }

  // 3. Keyboard Follow/Unfollow keeping focus + Mutual matrix across A, B and Guest.
  await page.goto(`${base}/@${handleB}`);
  await page.waitFor(q('#follow-action'), 'member sees #follow-action on other profile');
  await profileWake(page, await openPage(), '#follow-action', check);
  const followButton = q('#follow-action');
  check(await page.eval(`!!${followButton}.querySelector('svg[data-icon=person-add][aria-hidden=true]')`),
    'member Follow uses the same decorative person-add as guest Follow');
  const actionPath = `/api/v1/authors/${handleB}/relationship/me`;
  const confirm = '#follow-confirm[open]';
  let ax = await page.send('Accessibility.getFullAXTree');
  check(ax.nodes.some(node => node.role?.value === 'button' && node.name?.value === 'Theo dõi' &&
    node.properties?.some(prop => prop.name === 'pressed' && prop.value.value === 'false')),
    'Follow exposes its accessible name and unpressed state');
  const oldProfile = await holdAnswer(page, 'GET', '/api/v1/authors/' + handleB);
  await page.eval(`${followButton}.focus(); window.dispatchEvent(new Event('focus'))`);
  check(await oldProfile.held() === 200, 'old Profile response held before keyboard Follow');
  await page.key('Enter');
  await page.waitFor(`${q('#follow-action')}?.getAttribute('aria-pressed') === 'true' &&
    ${q('#follow-status')}?.textContent?.trim() === 'Đã theo dõi tác giả.'`, 'keyboard Follow commits and announces once');
  check(await page.eval(`!!${followButton}.querySelector('.vk-follow-label__state [data-icon=check]') &&
    !!${followButton}.querySelector('.vk-follow-label__unfollow [data-icon=person-remove]')`),
    'confirmed state retains the check and provides the Unfollow glyph on focus');
  await oldProfile.finish(false, true);
  check(await page.eval(`${q('#profile-followers-link .vk-rel-num')}?.textContent === '1'`),
    'late pre-Follow response cannot roll back the confirmed count');
  check(await page.eval(`document.activeElement?.id === 'follow-action'`), 'focus stays on #follow-action after keyboard Follow');
  ax = await page.send('Accessibility.getFullAXTree');
  check(ax.nodes.some(node => node.role?.value === 'button' && node.name?.value === 'Bỏ theo dõi' &&
    node.properties?.some(prop => prop.name === 'pressed' && prop.value.value === 'true')),
    'keyboard focus exposes the pressed state and the visible Unfollow label');
  const cancelWrites = captureRequest(page, 'PUT', actionPath);
  await page.key('Space');
  await page.waitFor(`${q(confirm)}?.getAttribute('role') === 'alertdialog' &&
    document.activeElement?.id === 'follow-cancel'`, 'Space opens unfollow confirmation with focus on Hủy');
  await page.key('Tab');
  check(await page.eval("document.activeElement?.id === 'follow-confirm-unfollow'"), 'Tab reaches confirm');
  await page.key('Tab');
  check(await page.eval("document.activeElement?.id === 'follow-cancel'"), 'forward Tab cycles to Hủy');
  await page.key('Tab', 8);
  check(await page.eval("document.activeElement?.id === 'follow-confirm-unfollow'"), 'Shift+Tab cycles to confirm');
  await page.key('Escape');
  await page.waitFor(`!${q(confirm)} && document.activeElement?.id === 'follow-action'`, 'Escape cancels and restores focus');
  await page.key('Enter');
  await page.waitFor(q(confirm), 'confirm can reopen from restored focus');
  await page.click('#follow-cancel');
  await page.waitFor(`!${q(confirm)} && document.activeElement?.id === 'follow-action'`, 'Hủy returns focus');
  await page.click('#follow-action');
  await page.waitFor(q(confirm), 'pointer also opens confirmation');
  for (const type of ['mousePressed', 'mouseReleased']) {
    await page.send('Input.dispatchMouseEvent', {type, x: 2, y: 2, button: 'left', clickCount: 1});
  }
  await page.waitFor(`!${q(confirm)} && document.activeElement?.id === 'follow-action'`, 'backdrop cancels and restores focus');
  check(cancelWrites.count() === 0 && await page.eval(`${followButton}.getAttribute('aria-pressed') === 'true'`),
    'open and cancel never dispatch a write or clear the confirmed edge');
  cancelWrites.close();
  check(await page.eval(`${q('#profile-followers-link .vk-rel-num')}?.textContent === '1'`), 'followers count updates in-place to 1');

  await other.goto(`${base}/@${handleA}`);
  await other.waitFor(q('#follow-action'), 'B sees #follow-action on A');
  await other.click('#follow-action');
  await other.waitFor(q('#follow-mutual'), 'B sees Mutual badge when B follows A back');
  check(await other.eval(`${q('#follow-mutual')}.textContent.includes('Theo dõi lẫn nhau')`), 'Mutual badge text on B');

  await page.reload();
  await page.waitFor(q('.vk-author-social > #follow-mutual'), 'A sees Mutual on its own row in B’s header');
  check(await page.eval(`(() => {
    const badge = ${q('#follow-mutual')}, metrics = ${q('.vk-author-social__facts')};
    return badge.getBoundingClientRect().top >= metrics.getBoundingClientRect().bottom;
  })()`), 'Mutual stays below the metrics without splitting the counters');
  await guest.goto(`${base}/@${handleB}`);
  await guest.waitFor(q('#follow-sign-in'), 'guest profile settles');
  check(await guest.eval(`!${q('#follow-mutual')}`), 'guest never sees Mutual badge');
  await other.goto(`${base}/@${handleB}/followers`);
  await other.waitFor(q('.vk-rel-item .vk-follow-mutual'), 'owner sees Mutual in their private list overlay');
  await guest.goto(`${base}/@${handleB}/followers`);
  check(await guest.eval(`Boolean(${q('.vk-rel-item')}) && !${q('.vk-rel-item .vk-follow-mutual')}`),
    'the same public list has no Mutual badge');
  await other.goto(`${base}/@${handleA}`);
  await other.waitFor(q('#follow-mutual'), 'second member has their authorized Mutual state again');

  // A touch Unfollow and a pointer Unfollow reset the active edges before the late-ACK case.
  await page.viewport(390);
  const tap = await page.eval(`(() => {
    const el = ${q('#follow-action')};
    el.scrollIntoView({block:'center'});
    const r = el.getBoundingClientRect();
    return {x:r.x + r.width / 2, y:r.y + r.height / 2};
  })()`);
  await page.send('Input.dispatchTouchEvent', {type:'touchStart', touchPoints:[tap]});
  await page.send('Input.dispatchTouchEvent', {type:'touchEnd', touchPoints:[]});
  await page.waitFor(q(confirm), 'touch opens confirmation');
  await page.viewport(1280);
  const refused = event => {
    if (event.sessionId !== page.sessionId || event.method !== 'Fetch.requestPaused') return;
    const {requestId, request} = event.params;
    if (request.method !== 'PUT') {
      page.send('Fetch.continueRequest', {requestId}).catch(() => {});
      return;
    }
    page.send('Fetch.fulfillRequest', {
      requestId, responseCode: 422,
      responseHeaders: [{name: 'content-type', value: 'application/json'}],
      body: Buffer.from(JSON.stringify({error: {code: 'follow_key_reused', message: 'CDP refusal fixture'}})).toString('base64'),
    }).catch(() => {});
  };
  page.cdp.listeners.push(refused);
  await page.send('Fetch.enable', {patterns: [{urlPattern: base + actionPath}]});
  try {
    await page.click('#follow-confirm-unfollow');
    await page.waitFor(`${followButton}.getAttribute('aria-pressed') === 'true' &&
      !${followButton}.hasAttribute('aria-busy') && ${q('#follow-status')}?.dataset.error === 'true' &&
      ${q('#follow-mutual')} && document.activeElement?.id === 'follow-action'`,
      'simulated definitive error preserves the prior edge and mutual badge, announces failure and restores focus');
  } finally {
    page.cdp.listeners = page.cdp.listeners.filter(listener => listener !== refused);
    await page.send('Fetch.disable');
  }
  await page.key('Enter');
  await page.waitFor(q(confirm), 'retry opens a new confirmation after the refused request');
  const unfollowWrites = captureRequest(page, 'PUT', actionPath);
  const heldUnfollow = await holdAnswer(page, 'PUT', actionPath);
  await confirmTwice(page, 'follow-confirm', check);
  check(await heldUnfollow.held() === 200, 'server committed the confirmed Unfollow');
  await checkPending(page, 'follow-confirm', check);
  await page.waitFor("document.querySelector('#follow-confirm:modal #follow-reconcile')?.checkVisibility()",
    'the slow Unfollow still offers receipt recovery inside the modal');
  await page.waitFor(`${followButton}.getAttribute('aria-busy') === 'true' &&
    ${followButton}.getAttribute('aria-pressed') === 'true'`,
    'Unfollow pending preserves the confirmed state');
  await page.key('Space');
  check(unfollowWrites.count() === 1 && await page.eval(q(confirm)), 'pending rejects duplicate confirmation');
  await heldUnfollow.finish();
  await page.waitFor(`!${q(confirm)} && document.activeElement?.id === 'follow-action'`, 'Unfollow restores focus after the response');
  unfollowWrites.close();
  await page.waitFor(`${q('#follow-action')}?.getAttribute('aria-pressed') === 'false' && !${q('#follow-mutual')}`, 'A unfollows B cleanly');
  await other.click('#follow-action');
  await other.click('#follow-confirm-unfollow');
  await other.waitFor(`${q('#follow-action')}?.getAttribute('aria-pressed') === 'false' && !${q('#follow-mutual')}`, 'B unfollows A cleanly');

  // 4. CDP holdAnswer ABA lost-ACK -> reconcile -> Unfollow -> late v1 ACK ignored + event timing.
  await page.reload();
  await page.waitFor(q('#follow-action'), 'ready for ABA lost-ACK test');
  await page.eval(`(() => {
    window.__followEvents = [];
    window.addEventListener('vink:follow-changed', (e) => window.__followEvents.push(e.detail));
  })()`);

  const writes = captureRequest(page, 'PUT', actionPath);
  const heldFirst = await holdAnswer(page, 'PUT', actionPath);
  await page.viewport(320);
  await page.eval(`(async () => {
    document.documentElement.style.fontSize = '200%';
    await document.fonts.ready;
    const node = ${q('#follow-action')};
    node.focus();
    window.__followGeometry = {node, rect: node.getBoundingClientRect().toJSON(), live: ${q('#follow-status')}};
  })()`);
  await page.key('Space');
  check((await heldFirst.held()) === 200, 'real server committed the first PUT of the ABA case before ACK was held');
  await page.waitFor(`${q('#follow-action')}?.getAttribute('aria-busy') === 'true'`, 'held Follow exposes busy state');
  const pending = await page.eval(`(() => {
    const node = ${q('#follow-action')}, rect = node.getBoundingClientRect().toJSON();
    const before = window.__followGeometry;
    const moved = ['x','y','width','height'].some(dim => Math.abs(rect[dim] - before.rect[dim]) > 0.5);
    return {same: node === before.node && document.activeElement === node,
      live: ${q('#follow-status')} === before.live, moved, rect, before: before.rect};
  })()`);
  check(pending.same && pending.live && !pending.moved, `320px/200% pending keeps the node, focus, live region and rect ${JSON.stringify(pending)}`);
  await page.key('Enter');
  check(writes.count() === 1, 'keyboard reactivation while pending sends no second write');
  check((await page.eval('window.__followEvents.length')) === 0, 'vink:follow-changed does NOT fire while ACK is pending');

  // Slow pending reveals #follow-reconcile after ~1s; clicking duplicate #follow-action does not double-send.
  await page.waitFor(q('#follow-reconcile'), 'reconcile control appears during slow/lost ACK');
  await page.click('#follow-reconcile');
  await page.waitFor(
    `${q('#follow-action')}?.getAttribute('aria-pressed') === 'true' && window.__followEvents.length === 1`,
    'reconciliation updates state cleanly and dispatches one invalidation event'
  );
  await page.waitFor(`${q('#profile-followers-link .vk-rel-num')}?.textContent === '1'`, 'reconcile updated followers count to 1');
  await page.waitFor("document.activeElement?.id === 'follow-action'", 'focus returns from the dismissed reconciliation action');
  await page.eval("document.documentElement.style.fontSize = ''");
  await page.viewport(1280);

  // Unfollow as the newer intent while the original ACK remains delayed.
  await page.click('#follow-action');
  check(writes.count() === 1, 'opening the newer intent still sends nothing');
  await page.click('#follow-confirm-unfollow');
  await page.waitFor(
    `${q('#follow-action')}?.getAttribute('aria-pressed') === 'false' && window.__followEvents.length === 2`,
    'newer Unfollow settles and dispatches second invalidation event'
  );
  check(await page.eval(`${q('#profile-followers-link .vk-rel-num')}?.textContent === '0'`), 'count decremented to 0 after Unfollow');

  // Release the older delayed ACK; the newer accepted intent must remain visible.
  await heldFirst.finish(false, true);
  await sleep(150);
  check(await page.eval(`${q('#follow-action')}?.getAttribute('aria-pressed') === 'false'`), 'stale late v1 ACK ignored; button remains Theo dõi');
  check(await page.eval(`${q('#profile-followers-link .vk-rel-num')}?.textContent === '0'`), 'stale late v1 ACK ignored; count remains 0');
  check((await page.eval('window.__followEvents.length')) === 2, 'stale late v1 ACK does not emit extra invalidation');
  check(await page.eval(`${q('#follow-status')}?.textContent.trim() === 'Đã bỏ theo dõi tác giả.'`),
    'stale late v1 ACK cannot replace the announcement for the latest action');
  writes.close();

  await page.eval(`(() => {
    const live = ${q('#follow-status')};
    window.__followNotices = [];
    const observe = new MutationObserver(() => window.__followNotices.push(live.textContent.trim()));
    observe.observe(live, {subtree: true, characterData: true, childList: true});
  })()`);
  const lostAck = await holdAnswer(page, 'PUT', actionPath);
  await page.click('#follow-action');
  check((await lostAck.held()) === 200, 'real Follow succeeds before the ACK is dropped');
  await lostAck.finish(true);
  await page.waitFor(`${q('#follow-action')}?.getAttribute('aria-pressed') === 'true' &&
    window.__followEvents.length === 3`, 'lost ACK reconciles automatically from the real receipt');
  check(await page.eval(`window.__followNotices.some(text => text.startsWith('Chưa nhận')) &&
    window.__followNotices.filter(text => text === 'Đã đối chiếu trạng thái mới nhất từ máy chủ.').length === 1`),
    'lost ACK exposes reconciliation and announces its new result once');
  await page.click('#follow-action');
  await page.click('#follow-confirm-unfollow');
  await page.waitFor(`${q('#follow-action')}?.getAttribute('aria-pressed') === 'false' && window.__followEvents.length === 4`,
    'reset edge after the dropped-ACK test');

  // A confirmed PUT can intentionally return an empty projection for all four read fields.
  const setPolicies = (changes) => authorFixtureSql(`UPDATE author_profiles SET policies = policies ||
    ${literal(JSON.stringify(changes))}::jsonb WHERE principal_id = ${literal(profB.principal_id)}`);
  const allHidden = {followers_list: 'self', followers_count: 'self', following_list: 'self', following_count: 'self'};
  const mixedGrants = {followers_list: 'everyone', followers_count: 'self', following_list: 'self', following_count: 'everyone'};
  const profileApi = `${base}/api/v1/authors/${handleB}`;
  const noFacts = "!document.querySelector('#profile-followers-link, #profile-following-link, #profile-followers-count, #profile-following-count')";
  check(await page.eval(`Boolean(${q('#profile-followers-link')})`), 'old public link is present before all four grants are revoked');
  setPolicies(allHidden);
  const unexpectedRead = captureRequest(page, 'GET', new URL(profileApi).pathname);
  await page.click('#follow-action');
  await page.waitFor(`${noFacts} && ${q('#follow-action')}?.getAttribute('aria-pressed') === 'true'`,
    'authoritative empty PUT removes both directions without a second read');
  check(unexpectedRead.count() === 0 && await page.eval(`!${q('#profile-relationships-retry')}`),
    'confirmed hidden fields produce neither stale facts nor a retry');
  unexpectedRead.close();

  // A lost ACK confirms the edge from its receipt. Its separate public summary can fail.
  setPolicies(mixedGrants);
  await page.reload();
  await page.waitFor(`${q('#follow-action')}?.getAttribute('aria-pressed') === 'true' &&
    ${q('#profile-followers-link')} && !${q('#profile-following-link')} && !${q('#profile-following-count')}`,
    'independent Followers link remains visible, and mixed Following emits no public facts');
  const summaryDown = await graphReadUnavailable(page, profileApi, base + actionPath);
  try {
    await page.click('#follow-action');
    await page.click('#follow-confirm-unfollow');
    check(await summaryDown.dropWrite() === 200, 'receipt fixture commits before only summary transport fails');
    await page.waitFor(`${q('#follow-action')}?.getAttribute('aria-pressed') === 'false' &&
      ${q('#profile-relationships-retry')} && ${noFacts}`, 'summary failure hides old facts separately from the confirmed edge');
    check(summaryDown.requests() > 0, 'only the public summary is refused after the lost ACK');
  } finally {
    await summaryDown.finish();
  }
  await page.eval(`window.__summaryProfile = ${q('.vk-author-public')}`);
  const sessionControls = await openPage();
  await switchActor('guest', sessionControls);
  await page.waitFor(`${q('#follow-sign-in')} && ${q('#profile-relationships-retry')} && ${noFacts}`,
    'same profile gives the signed-out visitor a public summary retry');
  check(await page.eval(`window.__summaryProfile === ${q('.vk-author-public')}`),
    'the page displaying the summary stayed mounted during sign-out');
  const guestRetry = await holdAnswer(page, 'GET', new URL(profileApi).pathname);
  await page.click('#profile-relationships-retry');
  check(await guestRetry.held() === 200, 'guest retry reads a real public summary');
  await switchActor('a', sessionControls, 'anonymous');
  await page.waitFor(q('#follow-action'), 'a replacement viewer session appears during the public read');
  await guestRetry.finish(false, true);
  await page.waitFor(`${q('#profile-followers-link')}?.textContent.trim() === 'Người theo dõi' &&
    !${q('#profile-followers-count')} && !${q('#profile-following-count')} && !${q('#profile-following-link')}`,
    'retry restores a Followers list without count and withholds the mixed Following pair');
  console.log('  ok  verified empty PUT, public summary retry as guest and separate fields after a viewer change');

  // 5. 15 followers + independent 4-policy matrix + append retry + mid-list live permission loss.
  const followerSql = [];
  const lastFollowers = [];
  for (let i = 0; i < 15; i++) {
    const uid = randomUUID();
    const h = `ban-theo-doi-${i.toString().padStart(2, '0')}-${randomUUID().slice(0, 6)}`;
    const name = i === 0 ? 'Bạn đọc Bên Thềm Hiên Nhà Qua Những Mùa Mưa Tháng Mười Một' : `Bạn đọc ${i + 1}`;
    if (i >= 12) lastFollowers.push(literal(uid));
    followerSql.push(`
      INSERT INTO principals (id, display_name) VALUES (${literal(uid)}, ${literal(name)});
      INSERT INTO principal_bindings (principal_id, authority, subject_id) VALUES (${literal(uid)}, 'vink-identity', ${literal(`e2e-f-${uid}`)});
      INSERT INTO author_handle_names (principal_id, handle) VALUES (${literal(uid)}, ${literal(h)});
      INSERT INTO author_profiles (principal_id, current_handle, setup_complete) VALUES (${literal(uid)}, ${literal(h)}, true);
      INSERT INTO author_follows (follower_id, followee_id, active, version, accepted_order, active_since)
      VALUES (${literal(uid)}, ${literal(profB.principal_id)}, true, 1, 1, clock_timestamp() - interval '${i} seconds');
    `);
  }
  authorFixtureSql(`BEGIN;
    ${followerSql.join('\n')}
    UPDATE author_profiles SET policies = '{
      "pen_name":"everyone","avatar":"everyone","bio":"everyone","date_of_birth":"self",
      "followers_list":"everyone","followers_count":"self",
      "following_list":"self","following_count":"self"
    }'::jsonb WHERE principal_id = ${literal(profB.principal_id)};
  COMMIT;`);

  // Check list=everyone, count=self: profile link shows "Người theo dõi" (no count), list page shows 12 rows without #relationship-count.
  await guest.goto(`${base}/@${handleB}`);
  await guest.waitFor(q('#profile-followers-link'), 'guest sees list link when followers_list=everyone and count=self');
  check(await guest.eval(`${q('#profile-followers-link')}.textContent.trim() === 'Người theo dõi'`), 'profile hides count when followers_count=self');

  await guest.click('#profile-followers-link');
  await guest.waitFor(`document.querySelectorAll('.vk-rel-item').length === 12 && ${q('#rel-load-more')}`, 'hydrated page 1 shows 12 followers and can append');
  check(await guest.eval(`!${q('#relationship-count')} && !${q('.vk-rel-directions[aria-label]')} &&
    !${q('#rel-other-direction')} && ${q('#relationship-list')}.textContent.includes('Người theo dõi')`),
    'one permitted direction reads as a label and the private count and direction are absent');

  await guest.eval("history.replaceState({...history.state, unrelated:'kept', vinkProfileReturn:{source:location.pathname, cursor:'old'}}, '')");
  await guest.reload();
  await guest.waitFor("document.documentElement.dataset.hydrated === 'true' && document.querySelectorAll('.vk-rel-item').length === 12 && history.state.unrelated === 'kept'", 'relationship list reads page one when a legacy entry lacks an id');

  const firstPerson = '.vk-rel-item a[id^="rel-person-"]';
  await guest.eval(`${q(firstPerson)}.focus()`);
  await guest.key('Enter');
  await guest.waitFor("document.activeElement?.id === 'author-profile-heading'", 'person link opens the correct profile and focuses H1');
  await guest.eval('history.back()');
  await guest.waitFor(`document.activeElement === ${q(firstPerson)}`, 'Back restores the person link on the list');
  check(await guest.eval(`${q(firstPerson)}.getAttribute('aria-label')?.includes('@') &&
    ${q(firstPerson)}.querySelector('.vk-ui-byline__handle')`), 'person link exposes the handle in its byline and accessible name');

  const listAPI = `/api/v1/authors/${handleB}/followers`;
  const latePage = await holdAnswer(guest, 'GET', listAPI, url => url.searchParams.has('cursor'));
  await guest.click('#rel-load-more');
  check(await latePage.held() === 200, 'relationship continuation is held before wake');
  await guest.eval(`performance.clearResourceTimings(); ${q(firstPerson)}.focus(); window.dispatchEvent(new Event('online'))`);
  await guest.waitFor(`performance.getEntriesByType('resource').some(e => new URL(e.name).pathname === '${listAPI}' && !new URL(e.name).searchParams.has('cursor'))`, 'new head commits before obsolete page');
  await latePage.finish(false, true);
  check(await guest.eval(`document.activeElement===${q(firstPerson)} && document.querySelectorAll('.vk-rel-item').length===12`), 'late relationship append cannot replace fresh rows or move focus');
  const heldHead = await holdAnswer(guest, 'GET', listAPI);
  await guest.eval("window.dispatchEvent(new Event('online'))");
  check(await heldHead.held() === 200, 'relationship refresh is pending');
  await guest.eval(`${q('#rel-load-more')}.click()`);
  await heldHead.finish(false, true);
  check(await guest.eval(`document.activeElement===${q(firstPerson)} && document.querySelectorAll('.vk-rel-item').length===12`), 'relationship append yields to refresh without loading takeover');

  // A transport failure leaves the rows and the focused pagination button mounted.
  const dropAppend = await holdAnswer(guest, 'GET', `/api/v1/authors/${handleB}/followers`);
  await guest.eval(`window.__append = ${q('#rel-load-more')}; window.__person = ${q(firstPerson)}; window.__append.focus()`);
  await guest.key('Enter');
  check((await dropAppend.held()) === 200, 'real page 2 held before network failure injection');
  await dropAppend.finish(true);
  await guest.waitFor(`${q('#rel-load-more')}?.textContent.trim() === 'Thử lại tải thêm'`, 'same pagination action becomes Retry');
  check(await guest.eval(`document.querySelectorAll('.vk-rel-item').length === 12 &&
    window.__person === ${q(firstPerson)} && window.__append === document.activeElement`),
    'append error preserves existing rows, the button and keyboard focus');
  await guest.key('Space');
  await guest.waitFor(`document.querySelectorAll('.vk-rel-item').length === 15 && !${q('#rel-load-more')}`, 'append retry loads remaining 3 rows (total 15)');
  await guest.waitFor("document.activeElement === document.querySelectorAll('.vk-rel-item a')[12]", 'successful retry brings focus to the first new row');

  const appendedId = await guest.eval("document.activeElement.id");
  const appendedLink = q('#' + appendedId);
  const listPath = `/@${handleB}/followers`;
  await pagedWake(guest, check, 'relationship', '#' + appendedId, "document.querySelectorAll('.vk-rel-item').length", 15);
  await guest.key('Enter');
  await guest.waitFor("document.activeElement?.id === 'author-profile-heading'", 'open a profile from appended page 2');
  await guest.eval('history.back()');
  await guest.waitFor(`document.activeElement === ${appendedLink}`, 'Back freshly reads page 2 and restores the appended anchor');
  check(await guest.eval(`(() => {
    const entry = history.state.vinkProfileReturn;
    return entry.source === ${JSON.stringify(listPath)} && typeof entry.cursor === 'string' &&
      Object.keys(entry).sort().join(',') === 'cursor,href,id,source';
  })()`), 'Back stores only a cursor and navigation locators in history');

  check(await guest.eval(`${q('#rel-first-page')}?.getAttribute('href') === ${JSON.stringify(listPath)} &&
    ${q('#rel-first-page')}.textContent.trim() === 'Về trang đầu'`),
    'the restored page has a native first-page link');
  await guest.eval(`${q('#rel-first-page')}.focus()`);
  await guest.key('Enter');
  await guest.waitFor(`document.activeElement?.id === 'relationship-title' &&
    document.querySelectorAll('.vk-rel-item').length === 12 && ${q('#rel-load-more')} &&
    !${q('#rel-first-page')} && !history.state?.vinkProfileReturn`,
    'keyboard first-page recovery clears the saved cursor and focuses the fresh heading');
  console.log('  ok  restored page offers first-page recovery by keyboard');

  await guest.eval(`${q('#rel-load-more')}.focus()`);
  await guest.key('Enter');
  await guest.waitFor(`document.activeElement === ${appendedLink}`, 'page 2 can be appended again after first-page recovery');

  const appendedEdge = `followee_id = ${literal(profB.principal_id)} AND follower_id =
    (SELECT principal_id FROM author_profiles WHERE current_handle = ${literal(appendedId.slice('rel-person-'.length))})`;
  const activeSince = authorFixtureSql(`SELECT active_since FROM author_follows WHERE ${appendedEdge}`);
  await guest.key('Enter');
  await guest.waitFor("document.activeElement?.id === 'author-profile-heading'", 'open the same appended profile before revocation');
  authorFixtureSql(`UPDATE author_follows SET active=false, version=version+1, accepted_order=accepted_order+1,
    active_since=NULL WHERE ${appendedEdge}`);
  try {
    await guest.eval('history.back()');
    await guest.waitFor(`document.activeElement?.id === 'relationship-title' && !${appendedLink}`, 'Back focuses H1 if the saved row disappears from the fresh page');
    console.log('  ok  verified page 2 anchor and H1 fallback from freshly read rows');
  } finally {
    authorFixtureSql(`UPDATE author_follows SET active=true, version=version+1, accepted_order=accepted_order+1,
      active_since=${literal(activeSince)} WHERE ${appendedEdge}`);
  }

  setPolicies({following_list: 'everyone', following_count: 'everyone'});
  await guest.goto(`${base}/@${handleB}`);
  await guest.goto(base + listPath);
  await guest.waitFor(`${q('#rel-load-more')} && ${q('#rel-other-direction')}`, 'opposite direction is initially allowed');
  setPolicies({following_list: 'self', following_count: 'self'});
  const otherDirection = await holdAnswer(guest, 'GET', new URL(profileApi).pathname);
  await guest.click('#rel-load-more');
  check(await otherDirection.held() === 200 && await guest.eval(`!${q('#rel-other-direction')}`),
    'append reads the opposite permission and withholds the previous link while checking');
  await otherDirection.finish(false, true);
  await guest.waitFor(`!${q('#rel-other-direction')} && !${q('#rel-direction-retry')} &&
    document.querySelectorAll('.vk-rel-item').length === 15`, 'append revalidates and removes a newly hidden opposite direction');
  console.log('  ok  append revalidates the opposite direction independently');

  setPolicies({following_list: 'everyone', following_count: 'everyone'});
  await guest.goto(`${base}/@${handleB}`);
  await guest.goto(base + listPath);
  await guest.waitFor(`${q('#rel-load-more')} && ${q('#rel-other-direction')}`, 'opposite direction restored from fresh reads');
  const directionDown = await graphReadUnavailable(guest, profileApi);
  try {
    await guest.click('#rel-load-more');
    await guest.waitFor(`${q('#rel-direction-retry')} && !${q('#rel-other-direction')} &&
      document.querySelectorAll('.vk-rel-item').length === 15`, 'opposite-direction failure is retryable while the current list remains readable');
    check(directionDown.requests() > 0, 'only the opposite permission read receives 503');
  } finally {
    await directionDown.finish();
  }
  await guest.click('#rel-direction-retry');
  await guest.waitFor(q('#rel-other-direction'), 'retry uses the current grants of the opposite direction');
  setPolicies({following_list: 'self', following_count: 'self'});


  await guest.goto(`${base}/@${handleB}/followers`);
  await guest.waitFor(q('#rel-load-more'), 'first page offers an append cursor');
  const expiredAnchor = await guest.eval("document.querySelector('.vk-rel-item:last-child a').getAttribute('href').slice(2)");
  const edge = `followee_id = ${literal(profB.principal_id)} AND follower_id =
    (SELECT principal_id FROM author_profiles WHERE current_handle = ${literal(expiredAnchor)})`;
  authorFixtureSql(`UPDATE author_follows SET active=false, version=version+1, accepted_order=accepted_order+1,
    active_since=NULL WHERE ${edge}`);
  try {
    await guest.eval(`${q('#rel-load-more')}.focus()`);
    await guest.key('Enter');
    await guest.waitFor(`document.activeElement?.id === 'relationship-title' &&
      !${q("#rel-person-" + expiredAnchor)} && document.querySelectorAll(".vk-rel-item").length === 12`,
      'expired cursor replaces the chain and returns focus to the heading');
  } finally {
    authorFixtureSql(`UPDATE author_follows SET active=true, version=version+1, accepted_order=accepted_order+1,
      active_since=clock_timestamp() WHERE ${edge}`);
  }

  // Mid-list permission revocation: reload page 1 (12 rows), flip policy to followers_list=self, followers_count=everyone,
  // then click Load More -> MUST immediately clear ALL rows and render private notice!
  await guest.goto(`${base}/@${handleB}/followers`);
  await guest.waitFor(`document.querySelectorAll('.vk-rel-item').length === 12 && ${q('#rel-load-more')}`, 'fresh page 1 before permission revocation');

  authorFixtureSql(`UPDATE author_profiles SET policies = '{
    "pen_name":"everyone","avatar":"everyone","bio":"everyone","date_of_birth":"self",
    "followers_list":"self","followers_count":"everyone",
    "following_list":"self","following_count":"self"
  }'::jsonb WHERE principal_id = ${literal(profB.principal_id)}`);

  await guest.click('#rel-load-more');
  await guest.waitFor(q('#relationship-private'), 'mid-list revocation switches page to private state');
  await guest.waitFor("document.activeElement?.id === 'relationship-title'", 'revocation restores focus to the list heading');
  check((await guest.eval(`document.querySelectorAll('.vk-rel-item').length`)) === 0, 'mid-list revocation clears all previously loaded rows');
  await guest.send('Page.bringToFront');
  await guest.viewport(390);
  await guest.capture('r5-relationship-denied', {textScale: 100, requiredTargets: ['#relationship-title', '#relationship-private']});
  await privateRelationshipLayouts(guest, page, base, handleB, {check, textContrast});
  await other.goto(base + '/@' + handleB + '/followers');
  await other.waitFor(q('.vk-rel-item'), 'owner opens own private Followers');
  await other.goto(base + '/@' + handleB + '/following');
  await other.waitFor(q('#relationship-empty'), 'owner opens own private Following and gets the true empty state');
  await guest.send('Page.bringToFront');

  await guest.goto(`${base}/@${handleB}`);
  await guest.waitFor(q('#profile-followers-count'), 'profile renders count span when list=self and count=everyone');
  check(await guest.eval(`!${q('#profile-followers-link')} && ${q('#profile-followers-count .vk-rel-num')}?.textContent === '15' &&
    ${q('#profile-followers-count .vk-rel-label')}?.textContent === 'Người theo dõi'`),
    'profile renders count without link when list=self and count=everyone');

  const directionPolicies = [['everyone', 'everyone'], ['everyone', 'self'], ['self', 'everyone'], ['self', 'self']];
  for (const [list, count] of directionPolicies) {
    authorFixtureSql(`UPDATE author_profiles SET policies = policies ||
      '{"followers_list":"${list}","followers_count":"${count}","following_list":"${list}","following_count":"${count}"}'::jsonb
      WHERE principal_id = ${literal(profB.principal_id)};`);
    await guest.goto(`${base}/@${handleB}`);
    for (const [direction, allowedCount] of [['followers', 15], ['following', 0]]) {
      const link = q(`#profile-${direction}-link`), stat = q(`#profile-${direction}-count`);
      const shown = await guest.eval(`({link: ${link}?.textContent.trim(), stat: ${stat}?.textContent.trim()})`);
      const pairPublic = list === 'everyone' && count === 'everyone';
      const showsList = direction === 'following' ? pairPublic : list === 'everyone';
      const showsCount = direction === 'following' ? pairPublic : count === 'everyone';
      check(Boolean(shown.link) === showsList &&
        Boolean(shown.stat) === (!showsList && showsCount) &&
        /^\d/.test(shown.link ?? shown.stat ?? '') === showsCount &&
        (!showsCount || (shown.link ?? shown.stat).startsWith(String(allowedCount))),
        `${direction}: list=${list}, count=${count} (${JSON.stringify(shown)})`);
    }
    if (list === 'everyone' && count === 'everyone') {
      await guest.waitFor("document.documentElement.dataset.hydrated === 'true'", 'profile navigation has hydrated');
      await guest.click('#profile-followers-link');
      await guest.waitFor("document.activeElement?.id === 'relationship-title'", 'followers heading receives app navigation focus');
      await guest.waitFor(q('#rel-other-direction'), 'permitted Following direction is available from the list');
      await guest.eval(`${q('#rel-other-direction')}.focus()`);
      await guest.key('Enter');
      await guest.waitFor(`document.activeElement?.id === 'relationship-title' && location.pathname.endsWith('/following')`,
        'direction link moves keyboard focus to Following H1');
      check(await guest.eval(`${q('#relationship-count')}?.textContent === '0' &&
        ${q('#relationship-empty h2')}?.textContent === 'Chưa theo dõi tác giả nào.'`),
        'public empty Following shows authorized zero');
      await guest.eval('history.back()');
      await guest.waitFor("document.activeElement?.id === 'rel-other-direction'", 'Back returns to the authorized direction link');
    }
  }
  authorFixtureSql(`UPDATE author_profiles SET policies = policies ||
    '{"followers_list":"everyone","followers_count":"self"}'::jsonb
    WHERE principal_id = ${literal(profB.principal_id)};`);
  await checkLayoutAndA11y(guest, check, textContrast, `${base}/@${handleB}`, ['#profile-followers-link', '#follow-sign-in'], 'follow-list-without-count');

  // Keep an anchor when the rows beyond it disappear. The new 12 count is the full
  // authorized count, independent of the empty continuation.
  setPolicies({followers_count: 'everyone', following_list: 'everyone', following_count: 'everyone'});
  let nextHref;
  await guest.send('Emulation.setScriptExecutionDisabled', {value: true});
  try {
    await guest.goto(base + listPath);
    nextHref = await guest.eval(`${q('#rel-next-link')}.getAttribute('href')`);
    const {nodes} = await guest.send('Accessibility.getFullAXTree');
    check(nodes.some(node => !node.ignored && node.role?.value === 'heading' &&
      node.name?.value === `${profB.pen_name} · Người theo dõi`), 'SSR heading exposes the author and direction to accessibility APIs');
    check(await guest.eval(`!document.documentElement.dataset.hydrated &&
      ${q('#rel-back-profile')}.getAttribute('href') === '/@${handleB}' &&
      ${q('#rel-other-direction')}.getAttribute('href') === '/@${handleB}/following' &&
      ${q('[aria-current=page] #relationship-count')}?.textContent === '15' &&
      document.querySelectorAll('.vk-rel-item').length === 12`),
      'SSR emits canonical links and the authorized total independently of rendered rows');
    await guest.eval(`${q('#rel-back-profile')}.focus()`);
    await guest.key('Enter', 0, {settle: false});
    await guest.waitFor(`document.readyState === 'complete' && location.pathname === '/@${handleB}' && ${q('#author-profile-heading')}`,
      'the shared Back activates its canonical href by keyboard without JavaScript');
  } finally {
    await guest.send('Emulation.setScriptExecutionDisabled', {value: false});
  }

  const edgeTail = `followee_id=${literal(profB.principal_id)} AND follower_id IN (${lastFollowers.join(',')})`;
  const removed = JSON.parse(authorFixtureSql(`SELECT json_agg(f) FROM
    (SELECT follower_id, active_since FROM author_follows WHERE ${edgeTail}) f`));
  authorFixtureSql(`UPDATE author_follows SET active=false, version=version+1,
    accepted_order=accepted_order+1, active_since=NULL WHERE ${edgeTail}`);
  try {
    await guest.goto(base + nextHref);
    await guest.waitFor(q('#rel-first-page'), 'empty continuation is recoverable at its real cursor URL');
    check(await guest.eval(`${q('#relationship-empty')}.textContent.trim() === 'Trang này không còn người nào.' &&
      !${q('#relationship-empty img, #relationship-empty svg')} && ${q('#relationship-count')}?.textContent === '12'`),
      'empty continuation preserves the independent total and uses continued-page copy');
    await guest.click('#rel-first-page');
    await guest.waitFor(`location.search === '' && ${q('.vk-rel-item')}`, 'first-page link returns to the populated list');
  } finally {
    authorFixtureSql(removed.map(({follower_id, active_since}) => `UPDATE author_follows SET active=true,
      version=version+1, accepted_order=accepted_order+1, active_since=${literal(active_since)}
      WHERE followee_id=${literal(profB.principal_id)} AND follower_id=${literal(follower_id)};`).join('\n'));
  }

  await guest.goto(base + listPath);
  await guest.waitFor(`document.documentElement.dataset.hydrated === 'true' && ${q('#rel-back-profile')}`, 'direct list entry is hydrated');
  await guest.eval(`${q('#relationship-title')}.focus()`);
  await guest.key('Tab', 8);
  await guest.waitFor("document.activeElement?.id === 'rel-back-profile'", 'Shift-Tab from the list heading reaches Back');
  await guest.key('Enter');
  await guest.waitFor("document.activeElement?.id === 'author-profile-heading'", 'BackLink reaches the profile and focuses its H1');
  await guest.eval('history.back()');
  await guest.waitFor("document.activeElement?.id === 'rel-back-profile'", 'browser Back returns focus to BackLink');

  const longName = 'Người Đi Qua Những Mùa Mưa Bên Hiên Nhà Tháng Mười Một';
  const rename = name => authorFixtureSql(`UPDATE principals SET display_name=${literal(name)}
    WHERE id=${literal(profB.principal_id)}`);
  rename(longName);
  try {
    await relationshipR6Layouts(page, base, handleB, {check, chooseAppearance});
    const unbroken = 'Nguyễn'.repeat(12);
    rename(unbroken);
    await page.viewport(320, 900);
    await page.goto(base + listPath);
    await page.waitFor(q('#relationship-title'), 'long unbroken bút danh from Product SSR');
    // Once the session resolves, ListSyncHost replaces SSR with Loading and
    // fetches the first page. Measure the live H1 after that read completes.
    await page.waitFor(`performance.getEntriesByType('resource').some(entry => {
      const url = new URL(entry.name);
      return url.pathname === '${listAPI}' && !url.searchParams.has('cursor') && entry.responseStatus === 200;
    })`, '#714 signed-in list refresh completes');
    await page.waitFor(`document.documentElement.dataset.hydrated === 'true' &&
      ${q('#relationship-title')}?.textContent.trim() === ${JSON.stringify(unbroken)}`,
      '#714 the hydrated H1 keeps the complete pen name');
    await page.eval('document.fonts.ready.then(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))))');
    const identity = await page.eval(`(() => {
      const heading = ${q('#relationship-title')};
      const lineHeight = parseFloat(getComputedStyle(heading).lineHeight);
      return { name: heading.textContent.trim(), label: heading.getAttribute('aria-label'),
        lineHeight, height: heading.clientHeight, contentHeight: heading.scrollHeight,
        overflow: document.documentElement.scrollWidth - innerWidth };
    })()`);
    check(identity.name === unbroken && identity.label.startsWith(unbroken + ' · ') &&
      identity.height >= identity.lineHeight * 2 && identity.contentHeight <= identity.height + 1 && identity.overflow <= 1,
      '#714 long unbroken Vietnamese name wraps in full without page overflow');
    await page.send('Accessibility.enable');
    const {present, ax} = await collectElementAccessibility(page, '#relationship-title');
    const { nodes } = await page.send('Accessibility.getFullAXTree');
    check(present && !ax.ignored && ax.role === 'heading' && ax.states.level === 1 && ax.name === identity.label &&
      nodes.some(node => node.nodeId === ax.nodeId && !node.ignored &&
        node.role?.value === 'heading' && node.name?.value === identity.label),
      `#714 the wrapped name remains complete in the accessibility tree (${JSON.stringify(ax)})`);
  } finally {
    rename(profB.pen_name);
  }

  // 6. Restore list=everyone temporarily to run 5-viewport / 2-theme / 100-200% layout + contrast audit on both profile & list.
  authorFixtureSql(`UPDATE author_profiles SET policies = '{
    "pen_name":"everyone","avatar":"everyone","bio":"everyone","date_of_birth":"self",
    "followers_list":"everyone","followers_count":"everyone",
    "following_list":"self","following_count":"self"
  }'::jsonb WHERE principal_id = ${literal(profB.principal_id)}`);
  await checkLayoutAndA11y(page, check, textContrast, `${base}/@${handleB}`, ['#follow-action', '#profile-followers-link'], 'follow-profile');
  await checkLayoutAndA11y(guest, check, textContrast, `${base}/@${handleB}/followers`, ['#rel-back-profile', '#rel-load-more', '.vk-rel-item a'], 'follow-list');

  // Create 15 edges for A so its real own cursor can be sent with B's cookie.
  const fixtureMembers = `SELECT follower_id FROM author_follows
    WHERE followee_id=${literal(profB.principal_id)} AND follower_id IN
      (SELECT principal_id FROM author_profiles WHERE current_handle LIKE 'ban-theo-doi-%')`;
  authorFixtureSql(`INSERT INTO author_follows
    (follower_id, followee_id, active, version, accepted_order, active_since)
    SELECT ${literal(profA.principal_id)}, follower_id, true, 1, 1, active_since
    FROM author_follows WHERE followee_id=${literal(profB.principal_id)} AND follower_id IN (${fixtureMembers})`);
  const raceTab = await openPage();
  const ownListUrl = `${base}/@${handleA}/following`;
  const cookieA = (await cookies(page, base))[sessionCookie];
  const cookieB = (await cookies(other, base))[sessionCookie];
  check(cookieA && cookieB && cookieA.value !== cookieB.value, 'race fixture has two real browser sessions');
  const useCookie = async ({name, value, sameSite}) => {
    const {success} = await raceTab.send('Network.setCookie',
      {name, value, url: base, path: '/', secure: true, httpOnly: true, sameSite});
    check(success, 'scratch browser session cookie installed');
  };
  const ownFirst = await page.eval(`fetch(${JSON.stringify(ownFollowing)}).then(r => r.json())`);
  const cursorPath = `${ownFollowing}?cursor=${encodeURIComponent(ownFirst.next_cursor)}`;
  const bPage = await other.eval(`fetch(${JSON.stringify(ownFollowing)}).then(r => r.json())`);
  const bRestart = await other.eval(`fetch(${JSON.stringify(cursorPath)}).then(r => r.json())`);
  check(ownFirst.author?.handle === handleA && ownFirst.next_cursor &&
    bPage.state === 'page' && bPage.author.handle === handleB &&
    bRestart.state === 'restart' && bRestart.author.handle === handleB,
    'scratch App returns B Page and B Restart with A’s cursor');
  const checkPrivateFallback = async (label) => {
    await raceTab.waitFor(`${q('#relationship-private')} && !${q('#relationship-count')} &&
      !${q('.vk-rel-item')} && !${q('#rel-load-more')}`, label);
    check(await raceTab.eval(`location.pathname === ${JSON.stringify(new URL(ownListUrl).pathname)} &&
      !Array.from(document.querySelectorAll('h1')).some(h => h.textContent.includes(${JSON.stringify(bPage.author.pen_name)}))`),
      'private fallback still belongs to requested A URL');
  };
  try {
    const owner = await holdAnswer(raceTab, 'GET', `/api/v1/authors/${handleA}/relationship/me`);
    await raceTab.goto(ownListUrl);
    check(await owner.held() === 200, 'real Graph ownership read held before switching the cookie');
    const privateRead = captureRequest(raceTab, 'GET', ownFollowing);
    await useCookie(cookieB);
    await owner.finish(false, true);
    await checkPrivateFallback('B private Page cannot replace a list at A URL');
    check(privateRead.count() > 0, 'initial list attempted the private endpoint after A’s Graph answer');
    privateRead.close();

    await useCookie(cookieA);
    await raceTab.reload();
    await raceTab.waitFor(`${q('#rel-load-more')} && ${q('#relationship-count')}`,
      'A own Following offers its own append cursor again');
    const append = await holdAnswer(raceTab, 'GET', ownFollowing);
    await useCookie(cookieB);
    await raceTab.click('#rel-load-more');
    check(await append.held() === 200, 'private append gets a real reply after the cookie changes');
    await append.finish(false, true);
    await checkPrivateFallback('B private Restart cannot preserve or replace A’s private page');
    console.log('  ok  verified real scratch A/B Page and Restart across a cookie race');
  } finally {
    await useCookie(cookieA);
    authorFixtureSql(`UPDATE author_follows SET active=false, version=version+1,
      accepted_order=accepted_order+1, active_since=NULL
      WHERE follower_id=${literal(profA.principal_id)} AND followee_id IN (${fixtureMembers})`);
  }

  // 7. Hold a nonempty page from A. After B and a different A session, the fixture's
  // now-inactive edge is absent. Releasing the old successful response must not reinsert it.
  authorFixtureSql(`UPDATE author_follows SET active=true, version=version+1,
    accepted_order=accepted_order+1, active_since=clock_timestamp()
    WHERE follower_id=${literal(profA.principal_id)} AND followee_id=${literal(profB.principal_id)};`);
  const tab = await openPage();
  await tab.goto(`${base}/@${handleA}/following`);
  const staleRow = `.vk-rel-item a[href="/@${handleB}"]`;
  await tab.waitFor(q(staleRow), 'A own following initially contains B');
  const heldOwn = await holdAnswer(tab, 'GET', '/api/v1/me/relationships/following', () => true, { nextDocument: true });
  await tab.reload();
  check((await heldOwn.held()) === 200, 'A nonempty own-following read held before session switch');
  await switchActor('b');
  await tab.waitFor(q('#relationship-private'), 'B session cannot display A own Following');
  authorFixtureSql(`UPDATE author_follows SET active=false, version=version+1,
    accepted_order=accepted_order+1, active_since=NULL
    WHERE follower_id=${literal(profA.principal_id)} AND followee_id=${literal(profB.principal_id)};`);
  await switchActor('a');
  const currentEmpty = `${q('#relationship-count')}?.textContent?.trim() === '0' &&
    ${q('#relationship-empty h2')}?.textContent === 'Chưa theo dõi tác giả nào.' && !${q(staleRow)}`;
  await tab.waitFor(currentEmpty, 'new A session reads current empty own Following');
  await heldOwn.finish(false, true);
  check(await tab.eval(currentEmpty), 'late nonempty own-list ACK cannot restore a prior session’s edge');

  await page.goto(`${base}/@${handleB}`);
  await page.waitFor(`${q('#follow-action')}?.getAttribute('aria-pressed') === 'false'`, 'new A session can act on B again');
  await page.click('#follow-action');
  await page.waitFor(`${q('#profile-followers-link .vk-rel-num')}?.textContent === '16'`, 'write overlays an updated public list and count');
  authorFixtureSql(`UPDATE author_profiles SET policies = policies ||
    '{"followers_list":"self","followers_count":"self"}'::jsonb
    WHERE principal_id = ${literal(profB.principal_id)};`);
  await page.eval("window.dispatchEvent(new Event('focus'))");
  await page.waitFor(`${q('#author-profile-heading')} && !${q('#profile-followers-link')} && !${q('#profile-followers-count')}`,
    'focus refresh removes revoked link and count even after a confirmed Follow write');

  check(guest.errors.length === 0 && page.errors.length === 0 && other.errors.length === 0 && tab.errors.length === 0,
    `zero console/page errors during follow flows (${[...guest.errors, ...page.errors, ...other.errors, ...tab.errors].join(' | ')})`);

  // Clean up test edges (deactivating rather than deleting to satisfy retained-edge trigger)
  // and restore default profile policies so existing authorProfiles / authorHandles tests start clean.
  authorFixtureSql(`BEGIN;
    UPDATE author_follows
       SET active = false,
           version = version + 1,
           accepted_order = accepted_order + 1,
           active_since = NULL
     WHERE active;
    UPDATE author_profiles
       SET policies = '{
         "pen_name":"everyone","avatar":"everyone","bio":"everyone","date_of_birth":"self",
         "followers_list":"everyone","followers_count":"everyone",
         "following_list":"self","following_count":"self"
       }'::jsonb
     WHERE principal_id IN (${literal(profA.principal_id)}, ${literal(profB.principal_id)});
  COMMIT;`);
  await profileRecovery(guest, base, handleB, {check, textContrast});
}
