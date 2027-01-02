#!/usr/bin/env node
// Browser smoke for Vink SSR, hydration and the desk, driven over the Chrome DevTools Protocol.
// No npm dependencies: Node.js 22+ (global WebSocket/fetch) and a Chrome/Chromium binary.
// Run through `cargo xtask verify web`, which prepares a scratch database and the server.
//
//   node browser-smoke.mjs --base URL --chrome BIN --state FILE --phase main|after-restart|endorsement|review-withdrawn|appearance|first-paint|bottom-navigation|desk-layout|public-search|public-cache|editor-chrome|editor-images|editor-images-first-draft|editor-images-faults|editor-images-read-only|editor-images-cost
//
// Evidence limits: text is entered with Input.insertText / Input.imeSetComposition and keys with
// Input.dispatchKeyEvent, which is programmatic input, not a real OS IME or keyboard layout. One
// headless Chrome is used at desktop/tablet/mobile CSS viewport sizes. Save responses are held or failed with the Fetch domain.

import { onlyForMe, openPanel } from './editor-panel.mjs';
import { appearanceRows, appearanceValue, chooseAppearance } from './appearance-menu.mjs';
import { layoutDrift, layoutShifts, measureLayout, observeLayoutShifts, traceDiscussionRefresh } from './reader-layout.mjs';
import { DIRECT_WRITE, wakeDesk } from './desk-lifecycle.mjs';
import { defaultDocument, paragraphs } from './document.mjs';
import { execFileSync, spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { discoveryReading, discoveryCorpus, publicFilterRecovery, tagRecovery, searchTagHistoryAcrossDocuments } from './discovery-smoke.mjs';
import { authorSearch } from './author-search-smoke.mjs';
import { discoveryChipGeometry } from './discovery-chip-geometry.mjs';
import { endorsementAsAuthor, endorsementAsReader } from './endorsement-smoke.mjs';
import { authWeb, fabricate } from './auth-smoke.mjs';
import { captureRequest } from './auth-browser-network.mjs';
import { notifications } from './notifications-smoke.mjs';
import { readerAuthClosed } from './reader-auth-smoke.mjs';
import { commentFormatState, commentLifecycle, commentKeyboardViewport } from './comment-rich-smoke.mjs';
import { accountDeletion, closedAccountAppearance, passwordAuth, standalone } from './auth-password-smoke.mjs';
import { googleSignInChecks } from './google-sign-in-smoke.mjs';
import { webPushStartup } from './web-push-release.mjs';
import { taxonomyPlayground } from '../../vink-preview/leptos/e2e/taxonomy-playground.mjs';
import { evaluatorMessage } from './evaluator-message.mjs';
import { moderatorReview } from './moderator-review-smoke.mjs';
import { sketches } from './sketches-smoke.mjs';
import { collections } from './collections-smoke.mjs';
import { enter, enterAdmin, publicationAuthor } from './publication-author-smoke.mjs';
import { adminModerationPhase } from './admin-moderation-smoke.mjs';
import { adminFeedbackPhase } from './admin-feedback-smoke.mjs';
import { adminSystemPhase } from './admin-system-smoke.mjs';
import { adminAnalyticsPhase } from './admin-analytics-smoke.mjs';
import { openStaffSession } from './staff-session.mjs';
import { reviewWithdrawnPage } from './review-withdrawn-smoke.mjs';
import { markdownReader } from './markdown-reader-smoke.mjs';
import { publicStorage, storageReopened } from './public-storage-smoke.mjs';
import { deskReturn, draftPagination } from './draft-pagination-smoke.mjs';
import { authorWorks } from './author-works-smoke.mjs';
import { Wire } from './page-wire.mjs';
import { editorAutosave, editorLifetime, holdEditorDebounce } from './editor-autosave.mjs';
import { editorWriting } from './editor-writing-smoke.mjs';
import { editorImages, firstDraftImages, imagesClosed } from './editor-images-smoke.mjs';
import { pictureFaults, pictureJourney, picturesReadOnly } from './image-acceptance-smoke.mjs';
import { pictureCost } from './image-editor-cost.mjs';
import { legalClosed, legalGuest, legalMember, legalStandalone } from './legal-smoke.mjs';
import { editorPaperFirst, writingFocus } from './editor-paper-first-smoke.mjs';
import { editorDeskRegressions, firstDraftFormat } from './editor-desk-regressions.mjs';
import { editorCoreContracts, checkLongDraft } from './editor-core-contracts.mjs';
import { deskBudget, markdownBudget } from './editor-markdown-budget.mjs';
import { documentBudget, readerLongDocumentBudget } from './document-budget.mjs';
import { readerIntentCost } from './reader-intent-cost.mjs';
import { webPerfBaseline } from './web-perf-baseline.mjs';
import { hydrateSplit } from './hydrate-split-smoke.mjs';
import { measureStandalonePair } from './web-split-performance.mjs';
import { readerContainment } from './reader-containment.mjs';
import { discoveryReturnPosition } from './discovery-return-position.mjs';
import { canonicalUrlRedirectsAndNav } from './canonical-urls-smoke.mjs';
import { recordTransport } from './web-request-ledger.mjs';
import { readerBeforeHydration, readerGuestHistory } from './reader-ssr-boundary.mjs';
import { workViewsE2E } from './work-views-smoke.mjs';
import { SCHEMAS, requestBody } from './protobuf-request.mjs';
import { deskEmptyState, deskGuest } from './desk-empty-smoke.mjs';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import {
  MANIFEST_SCHEMA_VERSION,
  createCaptureWriter,
  buildModalInspectionScript,
  buildNavIndicatorInspectionScript,
  buildNavInspectionScript,
  buildOverflowInspectionScript,
  buildTargetGeometryScript,
  APPEARANCE_SETTLED,
  classifyTextScaleLane,
  checkTabs,
  collectElementAccessibility,
  collectSourceIdentity,
  matchesAXButton,
  evaluateAccessibleElement,
  evaluateLeaveModalBranch,
  evaluateNavAlignment,
  evaluateOverflowReport,
  evaluateTargetGeometry,
  parsePngMetadata,
  validateCaptureScene,
  validateManifestRecord,
} from './visual-evidence.mjs';

const SAMPLE_WORK = '33333333-3333-4333-8333-333333333333';
const BUILD_SHA = process.env.GITHUB_SHA ?? execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8' }).trim();
const BUILD_DIRTY = execFileSync('git', ['status', '--porcelain'], { encoding: 'utf8' }).trim();
const SOURCE_IDENTITY = collectSourceIdentity({ buildSha: BUILD_SHA });
const writeCapture = createCaptureWriter();
const EVIDENCE_STATE = {
  lanes: {
    appAppearanceControl: 'NOT_RUN',
    domOverrideGeometryOnly: 'NOT_RUN',
  },
  negativeControls: {},
};
const PUBLISHED_LINE = 'Phố cũ mưa giăng sợi mỏng,';
const INDENTED_LINE = '    đã theo mưa về rất lâu.';
const DRAFT_ONLY_LINE = 'Khổ đang viết dở — chưa công khai.';

const TITLE = 'Thử nghiệm Bàn viết — Những ngày mưa ở khuỷu đường cũ, nơi người trở về vẫn nhớ tiếng Việt và những khổ thơ còn đang viết dở';
const BODY = '# ' + TITLE + '\n\nSáng nay trời đổ mưa rào,\n  ngõ nhỏ ướt mềm từng viên gạch cũ.\n\nNgười về có nhớ hay sao —\nỹ ỷ ữ ợ Đ đ.';
const TAIL = ' (sửa tiếp)';
const STANZA = '\n\nKhổ mới chưa lưu,\n  dòng thụt vào,\nlời cuối ở đây.';
const LAST_LINE = 'lời cuối ở đây.';

// CodeMirror renders one `.cm-line` per line of the document (all of it, for texts this short).
const EDITOR_READY = `document.querySelector('[data-testid=editor-body] .cm-content[contenteditable=true]')`;
const LIGHT_SYSTEM = { name: 'prefers-color-scheme', value: 'light' };
const CTRL = 2;
const META = 4;
const SHIFT = 8;
const KEYS = {
  Backspace: { code: 'Backspace', keyCode: 8 },
  Enter: { code: 'Enter', keyCode: 13, text: '\r' },
  Escape: { code: 'Escape', keyCode: 27 },
  Tab: { code: 'Tab', keyCode: 9 },
  Space: { code: 'Space', keyCode: 32, key: ' ', text: ' ' },
  '/': { code: 'Slash', keyCode: 191, text: '/' },
  End: { code: 'End', keyCode: 35 },
  Home: { code: 'Home', keyCode: 36 },
  ArrowUp: { code: 'ArrowUp', keyCode: 38 },
  ArrowDown: { code: 'ArrowDown', keyCode: 40 },
  ArrowLeft: { code: 'ArrowLeft', keyCode: 37 },
  ArrowRight: { code: 'ArrowRight', keyCode: 39 },
  a: { code: 'KeyA', keyCode: 65 },
  b: { code: 'KeyB', keyCode: 66 },
  f: { code: 'KeyF', keyCode: 70 },
  h: { code: 'KeyH', keyCode: 72 },
  i: { code: 'KeyI', keyCode: 73 },
  k: { code: 'KeyK', keyCode: 75 },
  s: { code: 'KeyS', keyCode: 83 },
  z: { code: 'KeyZ', keyCode: 90 },
  Z: { code: 'KeyZ', keyCode: 90 },
};

const args = Object.fromEntries(
  process.argv.slice(2).reduce((pairs, value, i, all) => {
    if (value.startsWith('--')) pairs.push([value.slice(2), all[i + 1]]);
    return pairs;
  }, []),
);
if (!Object.hasOwn(args, 'capture')) args.capture = 'full';
if (!['full', 'checks'].includes(args.capture)) fail(`unknown --capture ${args.capture}`);
for (const key of ['base', 'chrome', 'state', 'phase']) {
  if (!args[key]) fail(`missing --${key}`);
}

function fail(message) {
  console.error(`browser-smoke: FAIL ${message}`);
  process.exit(1);
}

function check(condition, message) {
  if (!condition) throw new Error(message);
  console.log(`  ok  ${message}`);
}

async function searchBarGeometry(page, selector, scenario) {
  const result = await page.eval(`(() => {
    const input = document.querySelector(${JSON.stringify(selector)}), label = input.labels[0];
    const shell = input.closest('.vk-ui-search__shell'), s = shell.getBoundingClientRect();
    const controls = [...shell.querySelectorAll('button,a[href]')];
    const a = input.getBoundingClientRect(), l = label.getBoundingClientRect();
    const hidden = getComputedStyle(label);
    return { width: s.width, inputWidth: a.width, firstContentTop: document.querySelector('.vk-public-row,#draft-results')?.getBoundingClientRect().top,
      ok: a.width >= 100 && s.height >= ${selector === '#draft-search' ? 48 : 56} && a.left >= s.left && a.right <= s.right &&
        controls.every(el => { const r=el.getBoundingClientRect(); return r.width>=48 && r.height>=48 &&
          r.left>=s.left && r.right<=s.right && r.top>=s.top && r.bottom<=s.bottom && (r.right<=a.left || r.left>=a.right); }) &&
        input.placeholder==='Tìm kiếm' && label.textContent==='Tìm tác phẩm' && l.width<=1 && l.height<=1 && hidden.position==='absolute' && hidden.display!=='none' &&
        input.getAttribute('aria-label')===null && input.getAttribute('aria-hidden')===null &&
        !shell.querySelector('.vk-ui-field__help,details,[aria-haspopup]') &&
        shell.querySelectorAll('input').length===1 && shell.querySelectorAll('button[type=submit]').length===1 &&
        getComputedStyle(shell).boxShadow==='none' && document.documentElement.scrollWidth<=innerWidth };
  })()`);
  check(result.ok, `${scenario}: one-line search with hidden native name, separate >=48px actions and no horizontal overflow (${result.inputWidth}px query)`);
}

async function searchBarFocus(page) {
  for (const forced of [false, true]) {
    await page.send('Emulation.setEmulatedMedia', {features: [LIGHT_SYSTEM,
      {name: 'forced-colors', value: forced ? 'active' : 'none'},
      {name: 'prefers-reduced-motion', value: 'reduce'}]});
    for (const selector of ['#public-query', '#clear-public-search', '#public-search button[type=submit]']) {
      await page.eval(`document.querySelector(${JSON.stringify(selector)}).focus()`);
      await page.eval(`new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))`);
      const focus = await page.eval(`(() => {
        const input=document.querySelector('#public-query'), shell=input.closest('.vk-ui-search__shell'), active=document.activeElement;
        const outline=el=>getComputedStyle(el).outlineStyle==='none' ? 0 : parseFloat(getComputedStyle(el).outlineWidth);
        return {active:active===document.querySelector(${JSON.stringify(selector)}), input:outline(input), shell:outline(shell), target:outline(active)};
      })()`);
      check(focus.active && focus.input===0 && (selector==='#public-query' ? focus.shell===2 : focus.shell===0 && focus.target===2),
        `${forced ? 'forced colors' : 'tonal'} / reduced motion / ${selector}: exactly one focus perimeter ${JSON.stringify(focus)}`);
    }
    await page.capture(`search-focus-${forced ? 'forced-colors' : 'tonal'}-320-200`);
  }
  await page.send('Emulation.setEmulatedMedia', {features: [LIGHT_SYSTEM]});
}

async function draftSearchPill(page, theme) {
  const pill = await page.eval(`(() => {
    const input = document.querySelector('#draft-search');
    const shell = input.closest('.vk-ui-search__shell'), status = document.querySelector('#draft-status-trigger'), sort = document.querySelector('#draft-sort-trigger');
    const shellStyle = getComputedStyle(shell), statusStyle = getComputedStyle(status), sortStyle = getComputedStyle(sort);
    const s = shell.getBoundingClientRect(), t = status.getBoundingClientRect();
    const probe = document.body.appendChild(document.createElement('span'));
    const surface = level => {
      probe.style.backgroundColor = 'var(--vk-surface-container-' + level + ')';
      return getComputedStyle(probe).backgroundColor;
    };
    const dark = ${JSON.stringify(theme)} === 'dark';
    const toolFill = shellStyle.backgroundColor === surface(dark ? 'low' : 'high') &&
      statusStyle.backgroundColor === surface(dark ? 'high' : 'highest') &&
      statusStyle.backgroundColor === sortStyle.backgroundColor;
    probe.remove();
    return {
      focused: document.activeElement === input,
      toolFill,
      pill: parseFloat(shellStyle.borderTopLeftRadius) >= s.height / 2 && Math.abs(s.height - t.height) <= 1,
      perimeter: shellStyle.outlineStyle !== 'none' && parseFloat(shellStyle.outlineWidth) === 2,
      noUnderline: shellStyle.backgroundImage === 'none' &&
        getComputedStyle(input.closest('.vk-ui-search__query')).boxShadow === 'none',
    };
  })()`);
  check(pill.focused && pill.toolFill && pill.pill && pill.perimeter && pill.noUnderline,
    `${theme} Desk search: tonal pill distinct from joined status/sort controls, one 2px focus perimeter ${JSON.stringify(pill)}`);
  await textContrast(page, theme, 'desk-search', ['#draft-search']);
}

// VDR-DESK-TABS@r2 (#1371): flat work rows on the page, one hairline between them.
async function flatDeskRows(page, scenario) {
  check(await page.eval(`(() => {
    const rows = [...document.querySelectorAll('.vk-author-work')];
    return rows.length > 0 && rows.every((el, i) => {
      const s = getComputedStyle(el);
      return s.backgroundColor === 'rgba(0, 0, 0, 0)' && s.backgroundImage === 'none' && s.boxShadow === 'none' && s.borderTopLeftRadius === '0px' &&
        ['Right','Bottom','Left'].every(side => s['border'+side+'Width'] === '0px') && s.borderTopWidth === (i ? '1px' : '0px') &&
        el.getBoundingClientRect().height >= 48 && el.querySelector('.vk-draft-row__link').querySelectorAll('button,input,a').length === 0;
    }) && !document.querySelector('#feed-end');
  })()`), `${scenario}: work rows are text on the page with a 1px hairline between them`);
}

const publicBottomRoutes = ['/', '/desk', '/me'];
const eligibleBottomRoutes = ['/', '/desk', '/notifications', '/me'];

// A signed-in account destination shows the member's own name (from the private session read)
// and keeps "Tài khoản" in its accessible name. Guests keep the generic label.
async function memberName(page) {
  return page.eval(`fetch('/api/v1/auth/session/account', { credentials: 'same-origin' })
    .then(response => response.ok ? response.json() : null).then(body => body?.display_name?.trim() || null).catch(() => null)`);
}
async function accountExpectation(page, label) {
  const signedIn = await page.eval(`!!document.querySelector('a[href="/me"] .vk-nav-account-avatar')`);
  const name = signedIn && await memberName(page);
  return name ? { visible: name, name: `${name}, Tài khoản` } : { visible: label, name: label };
}

async function bottomNavigationGeometry(page, scenario, accountLabel = 'Tài khoản', routes = publicBottomRoutes) {
  const labels = { '/': 'Khám phá', '/desk': 'Bàn viết', '/notifications': 'Thông báo', '/me': (await accountExpectation(page, accountLabel)).visible };
  if (!await page.eval(`document.querySelector('.vk-ui-bottom-nav').getClientRects().length > 0`)) return;
  const hydrated = await page.eval(`document.documentElement.dataset.hydrated === 'true'`);
  if (hydrated) {
    await page.eval(`document.fonts.ready.then(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))))`);
    await page.waitFor(`Math.abs(parseFloat(getComputedStyle(document.querySelector('.vk-ui-scaffold')).getPropertyValue('--vk-ui-bar-height')) - document.querySelector('.vk-ui-bottom-nav').getBoundingClientRect().height) < 1`, 'bottom bar resize clearance');
  } else {
    await page.eval(`document.fonts.ready`);
  }
  const dimensions = await page.eval(`(() => {
    const bar = document.querySelector('.vk-ui-bottom-nav'), b = bar.getBoundingClientRect();
    const links = [...bar.querySelectorAll('a')];
    return links.map(a => {
      const r = a.getBoundingClientRect(), label = a.querySelector('.vk-ui-nav-item__label');
      const l = label.getBoundingClientRect(), range = document.createRange();
      range.selectNodeContents(label);
      const lineHeight = parseFloat(getComputedStyle(label).lineHeight);
      const ls = getComputedStyle(label);
      const truncates = ls.textOverflow === 'ellipsis' && ls.whiteSpace === 'nowrap' && l.height <= lineHeight + 1 &&
        l.left >= r.left - 1 && l.right <= r.right + 1;
      const fits = r.width >= 44 && r.height >= 44 && r.left >= b.left && r.right <= b.right + 1 &&
        r.top >= b.top && r.bottom <= b.bottom && (truncates || label.scrollWidth <= label.clientWidth + 1) &&
        l.height <= lineHeight * 2 + 1 &&
        (truncates || [...range.getClientRects()].every(t => t.left >= r.left - 1 && t.right <= r.right + 1 && t.top >= r.top && t.bottom <= r.bottom));
      return { href: a.getAttribute('href'), label: label.textContent, fits, width: r.width, lines: l.height / lineHeight };
    });
  })()`);
  check(dimensions.map(item => item.href).join('|') === routes.join('|') &&
    dimensions.every(item => item.fits && item.label === labels[item.href]),
    `${scenario}: navigation labels fit in two lines inside targets >=44px (${JSON.stringify(dimensions)})`);
  check(await page.eval(`document.querySelector('.vk-ui-bottom-nav').getBoundingClientRect().height <= innerHeight * 0.18`), `${scenario}: bottom navigation leaves at least 82% of viewport height for the page`);
}

// Compare the icon row and the first rendered text line, never the centre of the
// whole label: one- and two-line labels intentionally have different heights.
async function bottomNavigationAlignment(page, scenario, accountLabel = 'Tài khoản', routes = publicBottomRoutes) {
  if (!await page.eval(`document.querySelector('.vk-ui-bottom-nav').getClientRects().length > 0`)) return;
  await bottomNavigationGeometry(page, scenario, accountLabel, routes);
  const inspected = await page.eval(buildNavInspectionScript('.vk-ui-bottom-nav'));
  const evalResult = evaluateNavAlignment(inspected.items, { tolerancePx: 1, maxLines: 2, checkSameRow: true, expectedCount: routes.length });
  check(evalResult.ok, `${scenario}: equal targets, icon centres, first label lines and label font align within 1px: ${evalResult.reasons.join('; ') || JSON.stringify({ iconDelta: evalResult.maxIconCenterDelta, firstLineDelta: evalResult.maxFirstLineDelta, lineCounts: evalResult.lineCounts })}`);
  const toiAx = await collectElementAccessibility(page, '.vk-ui-bottom-nav a[href="/me"]');
  const routePath = await page.eval(`location.pathname`);
  const toiAxEval = evaluateAccessibleElement(toiAx, {
    role: 'link',
    name: (await accountExpectation(page, accountLabel)).name,
    excludeSubstrings: ['TT', '•'],
    ariaCurrent:
      routePath === '/me' ||
      routePath.startsWith('/me/') ||
      routePath === '/settings' ||
      routePath.startsWith('/settings/')
        ? 'page'
        : null,
  });
  check(toiAxEval.ok, `${scenario}: Tôi AX name excludes decorative initials (${JSON.stringify({ axName: toiAx.ax.name, rawText: toiAx.rawTextContent, ariaCurrent: toiAx.dom.ariaCurrent })})${toiAxEval.reasons.length ? ' -> ' + toiAxEval.reasons.join('; ') : ''}`);
  const overflow = evaluateOverflowReport(await page.eval(buildOverflowInspectionScript({ containers: ['.vk-ui-bottom-nav'] })));
  check(overflow.ok, `${scenario}: bottom bar and page have no unintended/hidden overflow${overflow.reasons.length ? ': ' + overflow.reasons.join('; ') : ''}`);
  return inspected.items.map((item) => ({
    name: item.labelText,
    x: item.x,
    y: item.y,
    width: item.width,
    height: item.height,
    iconCenterY: item.iconCenterY,
    firstLineY: item.firstLineY,
    font: item.labelFont,
    lineHeight: item.labelLineHeight,
    lineCount: item.lineCount,
  }));
}

async function bottomNavigationAnatomy(page, route, scenario, hasAccountAvatar = true, routes = publicBottomRoutes) {
  const items = await page.eval(buildNavIndicatorInspectionScript());
  check(items.map(item => item.href).join('|') === routes.join('|') &&
    items.every(item => item.current === (item.href === route ? 'page' : null)),
  `${scenario}: route order and exactly one matching aria-current`);
  check(items.every(item => item.flatTarget), `${scenario}: selected background must not cover the whole destination`);
  const isolated = items.every(item => item.fill === item.expectedFill && item.leadingInside && item.labelOutside) && items.find(item => item.href === '/me')?.avatar === hasAccountAvatar;
  if (hasAccountAvatar) await accountNavigationGeometry(page, '#bottom-navigation a[href="/me"]', true, scenario);
  check(isolated, `${scenario}: selected Lavender indicator contains only the icon/avatar; labels sit below` +
    (isolated ? '' : ` (${JSON.stringify(items)})`));
}

async function bottomNavigationStates(page) {
  const selected = '.vk-ui-bottom-nav a[aria-current="page"]';
  const styles = () => page.eval(`(async () => {
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    const link = document.querySelector('${selected}'), indicator = link.querySelector('.vk-ui-icon').parentElement;
    const style = getComputedStyle(indicator);
    return { fill: style.backgroundColor, layer: style.boxShadow,
      hovered: link.matches(':hover'), pressed: link.matches(':active'),
      hoverMedia: matchMedia('(hover: hover)').matches,
      hasOutline: style.outlineStyle === 'solid',
      hasFocus: link.matches(':focus-visible') && getComputedStyle(link).outlineStyle === 'solid',
      motion: style.transitionDuration, transition: style.transitionProperty,
      bounds: indicator.getBoundingClientRect().toJSON() };
  })()`);
  const reduce = { name: 'prefers-reduced-motion', value: 'reduce' };
  await page.send('Emulation.setEmulatedMedia', { features: [LIGHT_SYSTEM, reduce] });
  try {
    check(await page.eval(`matchMedia('(hover: hover)').matches`),
      'Chrome reports a hover-capable pointer for the navigation mouse probe');
    await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 1, y: 1 });
    const rest = await styles();
    const point = { x: rest.bounds.x + rest.bounds.width / 2, y: rest.bounds.y + rest.bounds.height / 2 };
    await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', ...point });
    const hover = await styles();
    await page.send('Input.dispatchMouseEvent', { type: 'mousePressed', ...point, button: 'left', clickCount: 1 });
    const press = await styles();
    await page.send('Input.dispatchMouseEvent', { type: 'mouseReleased', x: 1, y: 1, button: 'left', clickCount: 1 });
    check(!rest.hovered && !rest.pressed && hover.hovered && !hover.pressed && press.hovered && press.pressed,
      'real pointer input reaches the selected bottom navigation link');
    const distinctLayers = new Set([rest.layer, hover.layer, press.layer]).size === 3;
    check(distinctLayers, 'rest, hover and pressed use distinct state layers' +
      (distinctLayers ? '' : ` (${JSON.stringify({ rest, hover, press })})`));
    const stableIndicator = [hover, press].every(state =>
      state.fill === rest.fill && JSON.stringify(state.bounds) === JSON.stringify(rest.bounds));
    check(stableIndicator, 'hover and pressed preserve selected fill and geometry' +
      (stableIndicator ? '' : ` (${JSON.stringify({ rest, hover, press })})`));
    check(await page.eval(`matchMedia('(prefers-reduced-motion: reduce)').matches`) &&
      rest.motion.split(',').every(duration => parseFloat(duration) <= 0.001),
    `bottom navigation honors reduced motion (${rest.motion})`);

    await page.send('Emulation.setEmulatedMedia', { features: [LIGHT_SYSTEM, reduce, { name: 'forced-colors', value: 'active' }] });
    await page.eval(`document.querySelector('.vk-ui-bottom-nav a[href="/desk"]').focus()`);
    await page.key('Tab');
    const forced = await styles();
    check(forced.hasOutline && forced.hasFocus, 'forced colors preserves the selected indicator and keyboard focus');
    await page.capture('nav-toi-360x800-200-forced-colors', { requestedScene: { width: 360, height: 800, scale: 200 } });
  } finally {
    await page.send('Emulation.setEmulatedMedia', { features: [LIGHT_SYSTEM] });
  }
}

async function bottomNavigationSafeArea(page, routes = publicBottomRoutes) {
  await waitForPageAccount(page);
  await page.viewport(390);
  const bar = `document.querySelector('.vk-ui-bottom-nav')`;
  const clearInsets = { insets: { bottom: 0, left: 0, right: 0 } };
  try {
    await page.send('Emulation.setSafeAreaInsetsOverride', clearInsets);
  } catch (error) {
    if (!String(error).includes("wasn't found")) throw error;
    console.log('  UNSUPPORTED  Chrome CDP safe-area inset overrides');
    return;
  }
  try {
    await page.eval(`(async () => {
      document.documentElement.style.fontSize = '';
      await document.fonts.ready;
      await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    })()`);
    const before = await page.eval(`({ height: ${bar}.getBoundingClientRect().height, padding: parseFloat(getComputedStyle(${bar}).paddingBottom) })`);
    await page.send('Emulation.setSafeAreaInsetsOverride', { insets: { bottom: 24, left: 20, right: 20 } });
    await page.waitFor(`${bar}.getBoundingClientRect().height > ${before.height} &&
      parseFloat(getComputedStyle(${bar}).paddingBottom) === ${before.padding + 24}`, 'bar grows around the safe area');
    await bottomNavigationAlignment(page, '390px with emulated safe area', 'Tài khoản', routes);
    check(await page.eval(`(() => {
      const bar = ${bar}, links = bar.querySelectorAll('a');
      const lastChoice = document.querySelector('.vk-account-settings a[href="/privacy"], #sign-out') ?? document.querySelector('#page-text-trigger');
      lastChoice.focus();
      scrollTo(0, document.documentElement.scrollHeight);
      const r = bar.getBoundingClientRect();
      return links[0].getBoundingClientRect().left >= r.left + 20 &&
        links[links.length - 1].getBoundingClientRect().right <= r.right - 20 &&
        links[links.length - 1].getBoundingClientRect().bottom <= r.bottom - 24 &&
        document.activeElement === lastChoice &&
        lastChoice.getBoundingClientRect().bottom <= r.top;
    })()`), 'safe-area padding and measured clearance leave the last focused control reachable');
  } finally {
    await page.send('Emulation.setSafeAreaInsetsOverride', clearInsets);
  }
}

async function bottomNavigationLinks(page) {
  const link = href => `.vk-ui-bottom-nav a[href="${href}"]`;
  const selected = href => page.waitFor(
    `location.pathname === '${href}' && document.querySelector('${link(href)}').getAttribute('aria-current') === 'page'`,
    `mobile Router and current destination for ${href}`,
  );
  for (const href of ['/', '/desk', '/me']) {
    await page.click(link(href));
    await selected(href);
  }
  await page.eval('history.back()');
  await selected('/desk');
  await page.eval('history.forward()');
  await selected('/me');
  await page.checkNewTabs(link('/'), args.base + '/');
}

async function bottomNavigationRegression(page) {
  const waitForSavedTheme = async theme => {
    await page.waitFor(`document.documentElement.dataset.theme === '${theme}'`, 'member theme confirmed');
    await page.waitFor(APPEARANCE_SETTLED, 'navigation colors settle after session confirmation');
  };
  for (const theme of ['dark', 'light']) {
    await page.viewport(320);
    await page.goto(`${args.base}/me`);
    await chooseTheme(page, theme);
    for (const width of [320, 360, 390, 480, 759]) {
      await page.viewport(width);
      for (const scale of [100, 200]) {
        let reference;
        for (const route of ['/me', '/', '/desk']) {
          // Exercise the same links as a reader while changing the viewport and text size.
          await page.eval(`if (location.pathname !== ${JSON.stringify(route)}) {
            document.querySelector('.vk-ui-bottom-nav a[href="${route}"]').click();
          }`);
          await page.waitFor(
            `location.pathname === ${JSON.stringify(route)} && document.documentElement.dataset.hydrated === 'true'` +
              (route === '/desk'
                ? ` && Boolean(document.querySelector('#draft-scope')) && document.querySelector('#draft-scope').textContent !== 'Đang tìm tác phẩm…'`
                : ''),
            `bottom navigation ${route} at ${width}px/${scale}%/${theme}`,
          );
          await waitForSavedTheme(theme);
          await page.eval(`document.documentElement.style.fontSize = '${scale}%'; scrollTo(0, 0)`);
          const slug = route === '/' ? 'explore' : route.slice(1);
          const name = `nav-${slug}-${width}-${scale}-${theme}`;
          await page.capture(name, {
            scenario: `bottom-nav-${width}x900`,
            requestedScene: { width, height: 900, scale, theme },
            requiredTargets: ['.vk-ui-bottom-nav', '.vk-ui-bottom-nav a[href="/me"]'],
            boundary: 'Chrome-CDP-dom-override-geometry',
          });
          await bottomNavigationAnatomy(page, route, name);
          const geometry = await bottomNavigationAlignment(page, name);
          // Routes may add/remove the desktop scrollbar; compare their vertical tracks.
          if (reference) check(geometry.every((g, i) => ['y', 'height', 'iconCenterY', 'firstLineY'].every(k => Math.abs(g[k] - reference[i][k]) <= 1)), `${name}: selected route preserves geometry`);
          reference = geometry;
          await page.eval(`document.querySelector('.vk-ui-bottom-nav a').focus()`);
          await page.key('Tab');
          check(await page.eval(`document.activeElement === document.querySelectorAll('.vk-ui-bottom-nav a')[1] && getComputedStyle(document.activeElement).outlineStyle !== 'none'`), `${name}: keyboard order and visible focus`);
          const focused = await bottomNavigationAlignment(page, `${name} focused`);
          check(focused.every((g, i) => ['y', 'width', 'height', 'iconCenterY', 'firstLineY'].every(k => Math.abs(g[k] - geometry[i][k]) <= 1)), `${name}: focus preserves geometry`);
          await page.eval(`scrollTo(0, document.documentElement.scrollHeight)`);
          check(await page.eval(`(() => {
            const content = document.querySelector('.vk-ui-scaffold__content'), bar = document.querySelector('.vk-ui-bottom-nav').getBoundingClientRect();
            return parseFloat(getComputedStyle(content).paddingBottom) >= bar.height + 27 &&
              document.querySelector('#noi-dung').getBoundingClientRect().bottom <= bar.top;
          })()`), `${name}: measured content clearance follows the bar`);
        }
      }
    }
    // Explicit 800-height mobile nav verification: never silently substitute 900-height captures.
    for (const width of [320, 360, 390]) {
      await page.viewport(width, 800);
      await page.goto(`${args.base}/desk`);
      await page.waitFor(
        `document.documentElement.dataset.hydrated === 'true' && Boolean(document.querySelector('#draft-scope')) && document.querySelector('#draft-scope').textContent !== 'Đang tìm tác phẩm…'`,
        `800-height nav hydration (${width})`,
      );
      await waitForSavedTheme(theme);
      await page.eval(`document.documentElement.style.fontSize = '200%'; scrollTo(0, 0)`);
      await page.capture(`nav-ban-viet-${width}x800-200-${theme}`, {
        scenario: `bottom-nav-${width}x800`,
        requestedScene: { width, height: 800, scale: 200, theme },
        requiredTargets: ['.vk-ui-bottom-nav', '.vk-ui-bottom-nav a[href="/me"]'],
        boundary: 'Chrome-CDP-dom-override-geometry',
      });
      await bottomNavigationAlignment(page, `nav-ban-viet-${width}x800-200-${theme}`);
    }
    await page.viewport(390);
    await page.goto(`${args.base}/`);
    await page.waitFor(`document.documentElement.dataset.hydrated === 'true'`, 'navigation contrast hydration');
    await waitForSavedTheme(theme);
    await textContrast(page, theme, 'bottom-navigation', [
      ...['/', '/desk', '/me'].map(href => `.vk-ui-bottom-nav a[href="${href}"] .vk-ui-nav-item__label`),
      '.vk-ui-bottom-nav a[aria-current="page"] .vk-ui-icon',
      '.vk-ui-bottom-nav a[href="/desk"] .vk-ui-icon',
    ]);
  }
  // Before-hydration vs after-hydration check for Tôi AX name and alignment at 360x800.
  const preErrors = page.errors.length;
  await page.viewport(360, 800);
  await page.send('Network.setBlockedURLs', { urls: [`${args.base}/pkg/vink.js*`, `${args.base}/pkg/vink_bg.wasm*`] });
  try {
    await page.goto(`${args.base}/me`);
    await page.eval(`document.documentElement.style.fontSize = '200%'; scrollTo(0, 0)`);
    await page.capture('nav-toi-360x800-200-light-before-hydration', {
      scenario: 'bottom-nav-before-hydration',
      hydrationPhase: 'before-hydration',
      state: 'before-hydration',
      requestedScene: { width: 360, height: 800, scale: 200, hydrationPhase: 'before-hydration' },
      requiredTargets: ['.vk-ui-bottom-nav', '.vk-ui-bottom-nav a[href="/me"]'],
      boundary: 'no-js-bootstrap-pre-hydration',
    });
    const accountLabel = await page.eval(`document.querySelector('meta[name="vink-sign-in"]') ? 'Đăng nhập' : 'Tài khoản'`);
    await bottomNavigationAnatomy(page, '/me', 'before hydration', false);
    await bottomNavigationAlignment(page, 'nav-toi-360x800-200-before-hydration', accountLabel);
  } finally {
    await page.send('Network.setBlockedURLs', { urls: [] });
    for (const deadline = Date.now() + 2000; page.errors.length < preErrors + 1 && Date.now() < deadline;) await sleep(50);
    const blocked = page.errors.splice(preErrors);
    check(blocked.every((e) => /Failed to fetch dynamically imported module|Importing a module script failed|ERR_BLOCKED_BY_CLIENT/.test(e)),
      `before-hydration nav check produces only expected blocked imports: ${JSON.stringify(blocked)}`);
  }
  await page.goto(`${args.base}/me`);
  await page.waitFor(`document.documentElement.dataset.hydrated === 'true'`, 'after-hydration nav check');
  await page.waitFor(`document.querySelector('.vk-ui-bottom-nav a[href="/me"] [data-kind=account]')?.dataset.initials === 'TT'`, 'nav avatar initials hydrated');
  await page.eval(`document.documentElement.style.fontSize = '200%'; scrollTo(0, 0)`);
  await waitForSavedTheme('light');
  await bottomNavigationAnatomy(page, '/me', 'signed-in avatar');
  await bottomNavigationAlignment(page, 'nav-toi-360x800-200-after-hydration');

  // The old failure was painting the whole selected link even though its geometry and AX name pass.
  const selected = '.vk-ui-bottom-nav a[aria-current="page"]';
  try {
    await page.eval(`document.querySelector('${selected}').style.background = 'var(--vk-primary-container)'`);
    const items = await page.eval(buildNavIndicatorInspectionScript());
    check(!items.find(item => item.current === 'page').flatTarget,
      'negative control: anatomy oracle rejects a selected fill on the whole destination');
    EVIDENCE_STATE.negativeControls.wholeDestinationFill = 'PASS';
  } finally {
    await page.eval(`document.querySelector('${selected}').style.background = ''`);
  }

  // Browser negative controls: misaligned first line and exposed decorative initials.
  try {
    await page.eval(`document.querySelector('.vk-ui-bottom-nav a[href="/me"] .vk-ui-nav-item__label').style.paddingTop = '18px'`);
    const badNav = await page.eval(buildNavInspectionScript('.vk-ui-bottom-nav'));
    const badNavEval = evaluateNavAlignment(badNav.items, { tolerancePx: 1 });
    check(!badNavEval.ok && badNavEval.reasons.some(r => r.includes('firstLineY')), 'negative control: browser oracle rejects misaligned nav first line');
    await page.eval(`(() => {
      const link = document.querySelector('.vk-ui-bottom-nav a[href="/me"]');
      window.__meAccessibleName = link.getAttribute('aria-label');
      link.removeAttribute('aria-label');
      const av = link.querySelector('.vk-nav-account-avatar');
      av.removeAttribute('aria-hidden');
      for (const hidden of av.querySelectorAll('[aria-hidden]')) hidden.removeAttribute('aria-hidden');
    })()`);
    const badAx = await collectElementAccessibility(page, '.vk-ui-bottom-nav a[href="/me"]');
    const badAxEval = evaluateAccessibleElement(badAx, { role: 'link', name: 'Tài khoản', excludeSubstrings: ['TT', '•'] });
    check(!badAxEval.ok && String(badAx.ax.name).includes('TT'), `negative control: Chrome AX oracle catches altered accessible name (${badAx.ax.name})`);
    EVIDENCE_STATE.negativeControls.misalignedNavFirstLine = 'PASS';
    EVIDENCE_STATE.negativeControls.alteredAccessibleName = 'PASS';
  } finally {
    await page.eval(`(() => {
      const link = document.querySelector('.vk-ui-bottom-nav a[href="/me"]');
      link.setAttribute('aria-label', window.__meAccessibleName ?? 'Tài khoản');
      link.querySelector('.vk-ui-nav-item__label').style.paddingTop = '';
      const av = document.querySelector('.vk-ui-bottom-nav a[href="/me"] .vk-nav-account-avatar');
      if (av) {
        av.setAttribute('aria-hidden', 'true');
        const inner = av.querySelector('[data-kind=account]');
        if (inner) inner.setAttribute('aria-hidden', 'true');
      }
    })()`);
  }

  // Font-size and viewport changes above exercise ResizeObserver after hydration.
  await bottomNavigationStates(page);
  await bottomNavigationSafeArea(page);
  await bottomNavigationLinks(page);
  await page.eval(`document.documentElement.style.fontSize = ''`);
  await page.goto(`${args.base}/me`);
  await page.waitFor(`document.documentElement.dataset.hydrated === 'true'`, 'rail hydration');
  for (const [width, railWidth] of [[759, 0], [760, 96], [834, 96], [1440, 220]]) {
    await page.viewport(width);
    check(await page.eval(`(() => {
      const rail = document.querySelector('.vk-ui-rail'), bar = document.querySelector('.vk-ui-bottom-nav');
      return rail.getBoundingClientRect().width === ${railWidth} &&
        Boolean(bar.getClientRects().length) === ${railWidth === 0};
    })()`), `${width}px: expected bottom bar or rail (${railWidth}px)`);
    if (railWidth) await page.capture(`nav-rail-${width}`);
  }
  await page.viewport(320);
  await page.goto(`${args.base}/desk/${SAMPLE_WORK}`);
  await page.waitFor(`document.documentElement.dataset.hydrated === 'true'`, 'editor hydration');
  check(await page.eval(`document.querySelector('.vk-ui-scaffold').hasAttribute('data-hide-bar') && document.querySelector('.vk-ui-bottom-nav').getClientRects().length === 0`), 'mobile editor still hides the bottom bar');
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

class Cdp {
  constructor(url) {
    this.ws = new WebSocket(url);
    this.nextId = 0;
    this.pending = new Map();
    this.listeners = [];
  }

  async open() {
    await new Promise((resolve, reject) => {
      this.ws.onopen = resolve;
      this.ws.onerror = () => reject(new Error('cannot open DevTools WebSocket'));
    });
    this.ws.onmessage = (event) => {
      const message = JSON.parse(event.data);
      const waiter = message.id && this.pending.get(message.id);
      if (waiter) {
        this.pending.delete(message.id);
        if (message.error) waiter.reject(new Error(`${waiter.method}: ${message.error.message}`));
        else waiter.resolve(message.result);
      } else if (message.method) {
        for (const listener of this.listeners) listener(message);
      }
    };
  }

  send(method, params = {}, sessionId) {
    const id = ++this.nextId;
    this.ws.send(JSON.stringify({ id, method, params, sessionId }));
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(new Error(`${method}: no DevTools response within 30s`));
      }, 30000);
      this.pending.set(id, {
        resolve: result => { clearTimeout(timer); resolve(result); },
        reject: error => { clearTimeout(timer); reject(error); },
        method,
      });
    });
  }
}

class Page {
  constructor(cdp, sessionId) {
    this.cdp = cdp;
    this.sessionId = sessionId;
    this.errors = [];
    this.mac = false;
    this.mod = CTRL;
    cdp.listeners.push((message) => {
      if (message.sessionId !== sessionId) return;
      if (message.method === 'Runtime.exceptionThrown') {
        const details = message.params.exceptionDetails;
        this.errors.push(details.exception?.description ?? details.text);
      } else if (message.method === 'Runtime.consoleAPICalled' && message.params.type === 'error') {
        this.errors.push(message.params.args.map((a) => a.value ?? a.description).join(' '));
      }
    });
  }

  async send(method, params) {
    // Headless Chrome paints only the front tab: a screenshot of a background one waits for a
    // frame that never comes (CI: "no DevTools response within 30s" after a later tab took the
    // front). A background tab still reports visibilityState 'visible' there, so it cannot be
    // detected, and bringing it forward fires no visibility change in the page.
    if (method === 'Page.captureScreenshot') await this.cdp.send('Page.bringToFront', {}, this.sessionId);
    return this.cdp.send(method, params, this.sessionId);
  }

  async eval(expression) {
    const result = await this.send('Runtime.evaluate', {
      expression,
      returnByValue: true,
      awaitPromise: true,
    });
    if (result.exceptionDetails) {
      throw new Error(`evaluate failed: ${result.exceptionDetails.exception?.description ?? expression}`);
    }
    return result.result.value;
  }

  async waitFor(expression, what, timeout = 35000) {
    const deadline = Date.now() + timeout;
    while (Date.now() < deadline) {
      try {
        if (await this.eval(`Boolean(${expression})`)) return;
      } catch {
        // The document may be navigating; retry.
      }
      await sleep(100);
    }
    throw new Error(`timed out waiting for ${what}`);
  }

  async goto(url, expectedUrl = url) {
    await this.send('Page.navigate', { url });
    await this.waitFor(`location.href === ${JSON.stringify(expectedUrl)} && document.readyState === 'complete'`, `load ${expectedUrl} from ${url}`);
  }

  // Hydration starts when the document is idle (#490), after `load`. Leaving a document whose
  // bundle is blocked before that would skip its rejected import.
  async waitForErrors(count) {
    for (const deadline = Date.now() + 5000; this.errors.length < count && Date.now() < deadline;) await sleep(20);
  }

  async reload() {
    await this.eval(`window.__beforeReload = true`);
    await this.send('Page.reload');
    await this.waitFor(`!window.__beforeReload && (document.documentElement.dataset.hydrated === 'true' ||
      (document.documentElement.dataset.renderMode === 'csr' && document.querySelector('#noi-dung')))`, 'fresh application document');
  }

  viewport(width, height = 900) {
    return this.send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false });
  }

  async capture(name, evidence = {}) {
    await this.eval(`document.fonts.ready`);
    const dir = join(dirname(args.state), 'screenshots');
    const checkPng = args.capture === 'full';
    let pngMeta = null;
    if (checkPng) {
      const { data } = await this.send('Page.captureScreenshot', { format: 'png', captureBeyondViewport: false });
      mkdirSync(dir, { recursive: true });
      const png = Buffer.from(data, 'base64');
      writeFileSync(join(dir, `${name}.png`), png);
      pngMeta = parsePngMetadata(png);
    }
    const requiredTargets = Array.isArray(evidence.requiredTargets)
      ? evidence.requiredTargets
      : typeof evidence.target === 'string'
        ? [evidence.target]
        : [];
    const scrollSelector = typeof evidence.scrollSelector === 'string' ? evidence.scrollSelector : null;
    const context = await this.eval(`(() => {
      const root = document.documentElement;
      const geometry = selector => {
        const el = document.querySelector(selector);
        if (!el || !el.getClientRects().length) return null;
        const r = el.getBoundingClientRect(), style = getComputedStyle(el);
        return { x: r.x, y: r.y, width: r.width, height: r.height, fontSize: style.fontSize, lineHeight: style.lineHeight };
      };
      const rowTitle = document.querySelector('.vk-draft-row__title');
      const titleLines = rowTitle ? (() => {
        const range = document.createRange(); range.selectNodeContents(rowTitle);
        return new Set([...range.getClientRects()].filter(r => r.width > 0).map(r => Math.round(r.top))).size;
      })() : null;
      const explicitOwner = ${JSON.stringify(scrollSelector)} ? document.querySelector(${JSON.stringify(scrollSelector)}) : null;
      const openDialog = document.querySelector('dialog[open]');
      const ownerEl = explicitOwner || (openDialog && openDialog.scrollHeight > openDialog.clientHeight ? openDialog : null) || document.scrollingElement || root;
      const ownerStyle = getComputedStyle(ownerEl);
      const navSnapshot = (containerSelector) => {
        const container = document.querySelector(containerSelector);
        if (!container || !container.getClientRects().length) return [];
        const containerFont = getComputedStyle(container).font;
        return [...container.querySelectorAll('.vk-ui-nav-item')].map(a => {
          const r = a.getBoundingClientRect();
          const iconEl = a.querySelector('.vk-ui-icon');
          const iconR = iconEl ? iconEl.getBoundingClientRect() : null;
          const labelEl = a.querySelector('.vk-ui-nav-item__label') ?? a;
          const labelRect = labelEl.getBoundingClientRect();
          const labelStyle = getComputedStyle(labelEl);
          const range = document.createRange();
          range.selectNodeContents(labelEl);
          const rects = [...range.getClientRects()].filter(q => q.width > 0 && q.height > 0);
          const first = rects[0] ?? null;
          return {
            label: a.textContent,
            labelText: labelEl.textContent,
            rawTextContent: a.textContent,
            href: a.getAttribute('href'),
            ariaCurrent: a.getAttribute('aria-current'),
            target: { x: r.x, y: r.y, width: r.width, height: r.height, fontSize: labelStyle.fontSize, lineHeight: labelStyle.lineHeight },
            icon: iconR ? { x: iconR.x, y: iconR.y, width: iconR.width, height: iconR.height } : null,
            iconCenterY: iconR ? iconR.y + iconR.height / 2 : null,
            text: { x: labelRect.x, y: labelRect.y, width: labelRect.width, height: labelRect.height, fontSize: labelStyle.fontSize, lineHeight: labelStyle.lineHeight },
            firstLine: first ? { x: first.x, y: first.y, width: first.width, height: first.height } : null,
            lineCount: new Set(rects.map(q => Math.round(q.top))).size,
            labelFont: labelStyle.font,
            labelFontSize: labelStyle.fontSize,
            labelLineHeight: labelStyle.lineHeight,
            containerFont,
          };
        });
      };
      const requiredSelectors = ${JSON.stringify(requiredTargets)};
      const requiredResults = requiredSelectors.map((sel) => {
        const el = document.querySelector(sel);
        if (!el) return { selector: sel, present: false, visible: false, full: false, hit: false };
        const visible = Boolean(el.checkVisibility?.({ visibilityProperty: true, opacityProperty: true }));
        const r = el.getBoundingClientRect();
        return { selector: sel, present: true, visible, rect: r.toJSON() };
      });
      const scaffold = document.querySelector('.vk-ui-scaffold');
      const bar = document.querySelector('.vk-ui-bottom-nav');
      const barVar = scaffold ? parseFloat(getComputedStyle(scaffold).getPropertyValue('--vk-ui-bar-height')) : null;
      const barRect = bar && bar.getClientRects().length ? bar.getBoundingClientRect() : null;
      return {
        route: location.pathname,
        width: innerWidth,
        layoutWidth: root.clientWidth,
        clientWidth: root.clientWidth,
        clientHeight: root.clientHeight,
        height: innerHeight,
        dpr: devicePixelRatio,
        scrollX,
        scrollY,
        documentScrollWidth: root.scrollWidth,
        documentScrollHeight: root.scrollHeight,
        hydrated: root.dataset.hydrated === 'true',
        theme: root.dataset.theme || 'system',
        requestedTheme: root.dataset.theme || 'system',
        effectiveTheme: root.dataset.theme || (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light'),
        osTheme: matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light',
        fontSize: getComputedStyle(root).fontSize,
        rootInlineFontSize: root.style.fontSize || '',
        dataText: root.dataset.text || null,
        textScale: Math.round(parseFloat(getComputedStyle(root).fontSize) / 16 * 100),
        media: {
          forcedColors: matchMedia('(forced-colors: active)').matches,
          reducedMotion: matchMedia('(prefers-reduced-motion: reduce)').matches,
          prefersColorScheme: matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light',
        },
        fonts: {
          body: getComputedStyle(document.body).fontFamily,
          required: ['16px "Be Vietnam Pro"', '16px "Literata"'].map(face => ({ face, ready: document.fonts.check(face) })),
        },
        scrollOwner: {
          selector: ownerEl === root ? 'html' : (ownerEl.id ? '#' + ownerEl.id : ownerEl.tagName.toLowerCase()),
          id: ownerEl.id || null,
          tagName: ownerEl.tagName,
          scrollTop: ownerEl.scrollTop,
          scrollLeft: ownerEl.scrollLeft,
          scrollHeight: ownerEl.scrollHeight,
          clientHeight: ownerEl.clientHeight,
          scrollWidth: ownerEl.scrollWidth,
          clientWidth: ownerEl.clientWidth,
          overflowX: ownerStyle.overflowX,
          overflowY: ownerStyle.overflowY,
        },
        userAgent: navigator.userAgent,
        appearance: { effectiveTheme: root.dataset.theme || (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light'), osTheme: matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light', hydrated: root.dataset.hydrated === 'true', rail: geometry('.vk-ui-rail'), railScrollWidth: document.querySelector('.vk-ui-rail')?.scrollWidth, railClientWidth: document.querySelector('.vk-ui-rail')?.clientWidth, pageChoice: document.querySelector('#page-theme-trigger')?.dataset.value, account: geometry('#page-account'), themeGroup: geometry('#page-theme-trigger') },
        mePanel: (() => {
          if (!document.querySelector('#me')) return null;
          const prefix = 'page';
          const bounds = selector => {
            const el = document.querySelector(selector);
            if (!el || !el.getClientRects().length) return null;
            const r = el.getBoundingClientRect(), s = getComputedStyle(el);
            const range = document.createRange(); range.selectNodeContents(el);
            return { ...geometry(selector), clientWidth: el.clientWidth, scrollWidth: el.scrollWidth,
              contentTop: r.top + parseFloat(s.borderTopWidth) + parseFloat(s.paddingTop),
              contentLeft: r.left + parseFloat(s.borderLeftWidth) + parseFloat(s.paddingLeft),
              contentWidth: el.clientWidth - parseFloat(s.paddingLeft) - parseFloat(s.paddingRight),
              paddingLeft: s.paddingLeft, paddingRight: s.paddingRight,
              textLines: new Set([...range.getClientRects()].filter(r => r.width > 0).map(r => Math.round(r.top))).size };
          };
          const preferenceSurface = '#page-appearance .vk-account-settings__list';
          const surface = document.querySelector(preferenceSurface);
          if (!surface) return {
            prefix: 'hub', surface: bounds('#me'), main: bounds('.vk-main'),
            heading: bounds('#me-title'),
            account: bounds('#page-account'), identity: bounds('#page-account .vk-account-hero'),
            avatar: bounds('#page-account .vk-ui-avatar'),
            accountLabel: bounds('#page-account .vk-account-status h1'),
            hasIllustration: Boolean(document.querySelector('#page-account .vk-account-illustration')),
          };
          const rows = [...surface.querySelectorAll('.vk-appearance-row')].filter(row => row.checkVisibility());
          return { prefix, surface: bounds('#me'), main: bounds('.vk-main'),
            pageColumn: getComputedStyle(root).getPropertyValue('--vk-size-page-column').trim(),
            preferences: {
              surface: bounds(preferenceSurface),
              rows: rows.map((row, index) => ({
                row: bounds('.vk-appearance-row[data-preference="' + row.dataset.preference + '"]'),
                before: index ? row.getBoundingClientRect().top - rows[index - 1].getBoundingClientRect().bottom : null,
                divider: parseFloat(getComputedStyle(row).borderBlockStartWidth),
              })),
            } };
        })(),
        desk: { heading: geometry('#heading'), resume: geometry('#resume'), title: geometry('#resume h2'), disclosure: geometry('#resume-title-toggle'), metadata: geometry('#resume .vk-draft-meta'), cta: geometry('[data-testid=resume-draft]'), list: geometry('#drafts'), tools: geometry('#draft-tools'), search: geometry('#draft-search'), sort: geometry('#draft-sort-trigger'), scope: geometry('#draft-scope'), firstRow: geometry('[data-testid=draft-row]'), rowLink: geometry('.vk-draft-row__link'), rowTitle: geometry('.vk-draft-row__title'), rowTitleLines: titleLines, rowMetadata: geometry('.vk-draft-row .vk-draft-meta'), rowOpen: geometry('.vk-draft-row__open'), results: geometry('#draft-results'), listHeading: geometry('#draft-list-title'), searchField: geometry('.vk-draft-search > .vk-ui-field'), sortField: geometry('#draft-tools .vk-ui-menu:has(#draft-sort-trigger)') },
        reader: { title: geometry('#reader-header h1'), header: geometry('#reader-header'), body: geometry('.vk-reader .vk-document') },
        editor: { status: document.querySelector('[data-testid=save-status]')?.dataset.status, textSetting: document.documentElement.dataset.text,
          toolbar: geometry('#editor-toolbar'), statusReadout: geometry('[data-testid=save-status]'), save: geometry('#save'), tools: geometry('#editor-work-actions-toggle'),
          paper: geometry('.vk-editor-paper'), body: geometry('[data-testid=editor-body]'), firstLine: geometry('.cm-line'),
          fonts: { ui: document.fonts.check('16px "Be Vietnam Pro"'), reading: document.fonts.check('16px Literata') },
          colors: Object.fromEntries(['.vk-ui-scaffold','.vk-editor-paper','#editor-toolbar','[data-testid=save-status]','#editor-work-actions-toggle'].flatMap(selector => {
            const el=document.querySelector(selector); if (!el) return []; const s=getComputedStyle(el); return [[selector,{color:s.color,background:s.backgroundColor}]];
          })), conflict: geometry('#editor-text-conflict[open]'), leave: geometry('#leave-editor[open]') },
        explore: { heading: geometry('#explore-heading'), toolbar: geometry('.vk-discovery-toolbar'), tools: geometry('#discovery-tools'), brand: geometry('.vk-brand'), search: geometry('#public-search'), input: geometry('#public-query'), label: geometry('#public-query-label'), shell: geometry('#public-search .vk-ui-search__shell'), clear: geometry('#clear-public-search'), submit: geometry('#public-search button[type=submit]'), stream: geometry('#community-stream'), firstRow: geometry('.vk-public-row'), byline: geometry('.vk-public-row__byline'), author: geometry('.vk-public-row__byline .vk-ui-byline__name'), title: geometry('.vk-public-row__title'), excerpt: geometry('.vk-public-row__excerpt'), context: geometry('#context') },
        navigation: {
          bar: geometry('.vk-ui-bottom-nav'),
          barHeightObserver: Number.isFinite(barVar) && barRect ? { cssVarHeight: barVar, measuredHeight: barRect.height, delta: Math.abs(barVar - barRect.height) } : null,
          labels: navSnapshot('.vk-ui-bottom-nav'),
          rail: navSnapshot('#navigation'),
        },
        targets: { required: requiredResults },
      };
    })()`);
    const missingTargets = (context.targets?.required ?? []).filter((t) => !t.present || !t.visible);
    const captureStatus = missingTargets.length ? 'INCOMPLETE' : 'CAPTURED';
    const targetError = missingTargets.length
      ? `missing or invisible target(s): ${missingTargets.map((t) => t.selector).join(', ')}`
      : null;
    if (!evidence.skipSceneValidation) {
      validateCaptureScene({
        name,
        requestedScene: evidence.requestedScene ?? evidence.scene ?? evidence.viewport,
        editorScene: evidence.editorScene,
        actual: context,
        pngMeta,
        checkPng,
      });
    }
    if (!checkPng) {
      if (targetError && !evidence.allowIncomplete) {
        throw new Error(`capture geometry incomplete for ${name}: ${targetError}`);
      }
      // Callers still consume rendered geometry and every assertion remains active.
      return context;
    }
    const textScaleLane = classifyTextScaleLane({
      rootInlineFontSize: context.rootInlineFontSize,
      dataText: context.dataText,
      explicitLane: evidence.textScaleLane,
    });
    if (textScaleLane === 'dom-override-geometry-only') {
      if (EVIDENCE_STATE.lanes.domOverrideGeometryOnly === 'NOT_RUN') {
        EVIDENCE_STATE.lanes.domOverrideGeometryOnly = 'PASS';
      }
    }
    const record = {
      schemaVersion: MANIFEST_SCHEMA_VERSION,
      scenarioId: evidence.scenario ?? evidence.sceneId ?? name,
      executionPhase: args.phase,
      captureStatus,
      targetError,
      state: evidence.state ?? (context.hydrated ? 'hydrated' : 'before-hydration'),
      viewport: {
        width: context.width,
        height: context.height,
        layoutWidth: context.layoutWidth,
        clientWidth: context.clientWidth,
        clientHeight: context.clientHeight,
        dpr: context.dpr,
      },
      requestedScene: evidence.requestedScene ?? evidence.scene ?? evidence.editorScene ?? evidence.viewport ?? null,
      textScaleLane,
      boundary: evidence.boundary ?? null,
      source: SOURCE_IDENTITY,
      png: pngMeta,
      ...context,
      captured_at: new Date().toISOString(),
      evidence: { build: BUILD_SHA, dirty: BUILD_DIRTY, ...evidence, textScaleLane },
    };
    writeCapture(dir, name, record, { phase: args.phase, ...EVIDENCE_STATE });
    if (captureStatus !== 'CAPTURED' && !evidence.allowIncomplete) {
      throw new Error(`capture incomplete for ${name}: ${targetError}`);
    }
    return record;
  }

  async click(selector, modifiers = 0) {
    // A committed CodeMirror input can still have a queued selection scroll. Resolve a fresh
    // node and hit-test after layout; retry geometry only, never dispatch a second activation.
    let point;
    for (let attempt = 0; attempt < 12; attempt++) {
      point = await this.eval(`(async () => {
        const el = document.querySelector(${JSON.stringify(selector)});
        if (!el) throw new Error('Missing click target: ' + ${JSON.stringify(selector)});
        el.scrollIntoView({ block: 'center', behavior: 'instant' });
        await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
        const current = document.querySelector(${JSON.stringify(selector)});
        if (!current) return null;
        const r = current.getBoundingClientRect();
        const x = r.x + r.width / 2, y = r.y + r.height / 2;
        const hit = document.elementFromPoint(x, y);
        return r.width > 0 && r.height > 0 && hit && current.contains(hit) ? { x, y } : null;
      })()`);
      if (point) break;
    }
    if (!point) throw new Error(`click target stayed outside the pointer hit area: ${selector}`);
    for (const type of ['mousePressed', 'mouseReleased']) {
      await this.send('Input.dispatchMouseEvent', { type, x: point.x, y: point.y, button: 'left', clickCount: 1, modifiers });
    }
  }

  async checkNewTabs(selector, destination) {
    const page = this;
    const origin = await page.eval('location.href');
    await page.eval(`document.querySelector('${selector}').scrollIntoView({block:'center'})`);
    const point = await page.eval(`(() => {
      const r = document.querySelector('${selector}').getBoundingClientRect();
      return { x: r.x + r.width / 2, y: r.y + r.height / 2 };
    })()`);
    for (const button of ['modifier', 'middle']) {
      const prior = (await page.cdp.send('Target.getTargets')).targetInfos.map(target => target.targetId);
      if (button === 'modifier') {
        await page.click(selector, page.mod);
      } else {
        for (const type of ['mousePressed', 'mouseReleased']) {
          await page.send('Input.dispatchMouseEvent', { type, ...point, button, clickCount: 1 });
        }
      }
      let opened;
      for (let attempt = 0; attempt < 50 && !opened; attempt++) {
        const { targetInfos } = await page.cdp.send('Target.getTargets');
        opened = targetInfos.find(target => target.type === 'page' && target.url === destination && !prior.includes(target.targetId));
        if (!opened) await sleep(100);
      }
      check(opened && await page.eval('location.href') === origin, `${button} click opens a native new tab while keeping the current route`);
      await page.cdp.send('Target.closeTarget', { targetId: opened.targetId });
      await page.send('Page.bringToFront');
    }
  }

  /** Focuses a field, puts the caret at the end and inserts text as committed input. */
  async typeAtEnd(selector, text) {
    await this.eval(`(() => {
      const el = document.querySelector(${JSON.stringify(selector)});
      el.focus();
      el.setSelectionRange(el.value.length, el.value.length);
    })()`);
    await this.send('Input.insertText', { text });
  }

  /** A key press as the browser receives it from the keyboard. */
  async key(name, modifiers = 0, { settle = true } = {}) {
    const { code, keyCode, text, key = name } = KEYS[name];
    // A key that types text (Enter) needs `keyDown` with that text to activate links/buttons.
    for (const type of [text ? 'keyDown' : 'rawKeyDown', 'keyUp']) {
      await this.send('Input.dispatchKeyEvent', { type, key, code, modifiers, windowsVirtualKeyCode: keyCode, nativeVirtualKeyCode: keyCode, ...(text && type === 'keyDown' ? { text } : {}) });
    }
    // Give native selectionchange and CodeMirror's focus observer a rendering opportunity
    // before the next synthetic input, as between separate human key/pointer actions.
    // `settle: false` is for a check of what happens inside those frames.
    if (settle) await this.eval(`new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))`);
  }

  /** Native document/line movement differs on macOS; don't edit a selection through the DOM. */
  lineStart(modifiers = 0) {
    return this.key(this.mac ? 'ArrowLeft' : 'Home', (this.mac ? META : 0) | modifiers);
  }

  lineEnd(options) {
    return this.key(this.mac ? 'ArrowRight' : 'End', this.mac ? META : 0, options);
  }

  /** Focuses CodeMirror, uses the platform document-end shortcut and inserts committed text. */
  async typeInBody(text) {
    // Enter through native Tab, whose focus/selection events settle before document-end.
    // Direct DOM focus can leave Chrome's transient caret at zero while CodeMirror is
    // restoring its selection, racing the next synthetic key only a millisecond later.
    if (!await this.eval(`document.activeElement?.classList.contains('cm-content')`)) {
      await this.eval(`(document.querySelector('#md-find'))?.focus()`);
      await this.tabToBody();
    }
    await this.key(this.mac ? 'ArrowDown' : 'End', this.mod);
    if (text) await this.send('Input.insertText', { text });
  }

  /** Return as a keyboard user does, rather than assigning focus to contenteditable directly
   * (which lets Chrome put its DOM caret at the start before CodeMirror restores selection). */
  async tabToBody() {
    for (let i = 0; i < 16; i++) {
      if (await this.eval(`document.activeElement?.classList.contains('cm-content')`)) return;
      await this.key('Tab');
    }
    throw new Error('keyboard traversal did not reach the body editor');
  }

  body() {
    return this.eval("document.querySelector('.cm-content').cmTile.root.view.state.doc.toString()");
  }

  status() {
    return this.eval(`document.querySelector('[data-testid=save-status]')?.dataset.status ?? null`);
  }

  async waitStatus(status, what = status) {
    await this.waitFor(`document.querySelector('[data-testid=save-status]')?.dataset.status === ${JSON.stringify(status)}`, what);
  }

  dialogOpen(testid) {
    return this.eval(`document.querySelector('[data-testid=${testid}]')?.open === true`);
  }

  async draft(workId) {
    return this.eval(`fetch('/api/v1/drafts/${workId}').then((r) => r.json())`);
  }
}

function validateEditorCapture(name, scene, actual, pixels) {
  validateCaptureScene({
    name,
    editorScene: scene,
    actual,
    pngMeta: pixels,
  });
}

/** Holds draft saves (PUT) until released or failed; every other request continues. */
class SaveGate {
  constructor(page, stage = 'Request') {
    this.page = page;
    this.stage = stage;
    this.enabled = false;
    this.held = [];
    page.cdp.listeners.push((message) => {
      if (!this.enabled || message.sessionId !== page.sessionId || message.method !== 'Fetch.requestPaused') return;
      const { requestId, request } = message.params;
      if (['PUT','POST'].includes(request.method) && (stage === 'Request' || message.params.responseStatusCode !== undefined || message.params.responseErrorReason)) this.held.push(requestId);
      else page.send('Fetch.continueRequest', { requestId }).catch(() => {});
    });
  }

  enable() {
    this.enabled = true;
    return this.page.send('Fetch.enable', { patterns: ['*/api/v1/drafts', '*/api/v1/drafts/*'].map(urlPattern => ({urlPattern, requestStage:this.stage})) });
  }

  disable() {
    this.enabled = false;
    return this.page.send('Fetch.disable');
  }

  async next() {
    const deadline = Date.now() + 10000;
    while (!this.held.length) {
      if (Date.now() > deadline) throw new Error('timed out waiting for a save request');
      await sleep(50);
    }
    return this.held.shift();
  }

  release(requestId) {
    return this.page.send('Fetch.continueRequest', { requestId });
  }

  fail(requestId) {
    return this.page.send('Fetch.failRequest', { requestId, errorReason: 'ConnectionRefused' });
  }
}

/** Explicit dashboard fixtures and held POSTs. Real mode lets the server commit a POST,
 * then drops its 201 response: reconciliation must find that draft without replaying it. */
class DraftGate {
  constructor(page) {
    this.page = page;
    this.list = null;
    this.holdGets = false;
    this.gets = [];
    this.getURLs = new Map();
    this.requests = [];
    this.posts = [];
    this.postCount = 0;
    this.dropAck = false;
    this.droppedStatus = null;
    this.finishedPosts = 0;
    this.awaitingFinish = new Set();
    this.listener = message => {
      if (message.sessionId !== page.sessionId) return;
      if (message.method === 'Network.loadingFinished' && this.awaitingFinish.delete(message.params.requestId)) this.finishedPosts++;
      if (message.method !== 'Fetch.requestPaused') return;
      this.handle(message.params).catch(error => { this.error = error; });
    };
    page.cdp.listeners.push(this.listener);
  }

  async handle(params) {
    const { requestId, request, responseStatusCode, networkId } = params;
    if (responseStatusCode !== undefined) {
      if (request.method === 'POST') {
        if (networkId) this.awaitingFinish.add(networkId);
      }
      if (request.method === 'POST' && this.dropAck) {
        this.dropAck = false;
        this.droppedStatus = responseStatusCode;
        await this.page.send('Fetch.failRequest', { requestId, errorReason: 'ConnectionClosed' });
      } else await this.page.send('Fetch.continueRequest', { requestId });
    } else if (request.method === 'POST') {
      this.postCount++;
      this.posts.push(requestId);
    } else {
      this.getURLs.set(requestId, request.url);
      this.requests.push(request.url);
      if (this.holdGets && (!this.holdWhen || this.holdWhen(request.url))) this.gets.push(requestId);
      else await this.answerGet(requestId);
    }
  }

  enable() {
    return this.page.send('Fetch.enable', { patterns: [
      { urlPattern: `${args.base}/api/v1/drafts`, requestStage: 'Request' },
      { urlPattern: `${args.base}/api/v1/drafts`, requestStage: 'Response' },
      { urlPattern: `${args.base}/api/v1/drafts?*`, requestStage: 'Request' },
      { urlPattern: `${args.base}/api/v1/drafts?*`, requestStage: 'Response' },
      { urlPattern: `${args.base}/api/v1/author/works*`, requestStage: 'Request' },
      { urlPattern: `${args.base}/api/v1/author/works*`, requestStage: 'Response' },
    ] });
  }

  async disable() {
    await this.page.send('Fetch.disable');
    this.page.cdp.listeners = this.page.cdp.listeners.filter(listener => listener !== this.listener);
    if (this.error) throw this.error;
  }

  async answerGet(requestId) {
    if (!this.list) return this.page.send('Fetch.continueRequest', { requestId });
    const params = new URL(this.getURLs.get(requestId)).searchParams;
    this.getURLs.delete(requestId);
    let body = this.list.body;
    if ((this.list.status ?? 200) === 200 && !this.list.raw) {
      // This is a transport/geometry fixture, not evidence for PostgreSQL semantics.
      const key = s => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase().replace(/đ/g, 'd').trim().replace(/\s+/g, ' ');
      const q = key(params.get('q') ?? '');
      const name = d => d.title || d.label || 'Bản nháp mới';
      let rows = body.drafts.filter(d => key(name(d)).includes(q));
      // Rows that name a status answer the status filter; rows without one answer every filter.
      const status = params.get('status');
      if (status && status !== 'all') rows = rows.filter(d => d.status === undefined || d.status === status);
      if (params.get('sort') === 'title') rows = [...rows].sort((a,b) => {
        const x = key(name(a)), y = key(name(b));
        return x < y ? -1 : x > y ? 1 : a.work_id.localeCompare(b.work_id);
      });
      const start = Number(params.get('cursor')?.split(':')[1] ?? 0), limit = Number(params.get('limit') ?? 100);
      body = { drafts: rows.slice(start, start + limit), ...(start + limit < rows.length ? { next_cursor: `fixture:${start + limit}` } : {}) };
    }
    return this.fulfill(requestId, this.list.status ?? 200, body);
  }

  fulfill(requestId, status, body) {
    if (body?.drafts) body = { works: body.drafts.map(d => ({ ...d, draft_version: d.version,
      publication: d.publication ?? { audience:'private', lifecycle:'active', generation:1,
        intent_revision_id:null, intent_moderation:null, latest_revision_id:null, latest_moderation:null,
        review_withdrawn:false, has_draft_changes:null, current_public:null },
      views: d.views ?? { state:'never_public', count:null, counted_since:null } })), next_cursor: body.next_cursor ?? null };
    return this.page.send('Fetch.fulfillRequest', {
      requestId, responseCode: status,
      responseHeaders: [{ name: 'Content-Type', value: 'application/json' }, { name: 'Cache-Control', value: 'no-store' }],
      body: Buffer.from(JSON.stringify(body)).toString('base64'),
    });
  }

  async next(queue) {
    const deadline = Date.now() + 10000;
    while (!this[queue].length) {
      if (this.error) throw this.error;
      if (Date.now() > deadline) throw new Error(`timed out waiting for dashboard ${queue}`);
      await sleep(50);
    }
    return this[queue].shift();
  }
}

async function launchChrome(existingProfile) {
  const profile = existingProfile ?? mkdtempSync(join(tmpdir(), 'vink-chrome-'));
  if (existingProfile) rmSync(join(profile, 'DevToolsActivePort'), { force: true });
  const flags = [
    '--headless=new',
    '--remote-debugging-port=0',
    `--user-data-dir=${profile}`,
    '--no-first-run',
    '--no-default-browser-check',
    '--disable-extensions',
    '--disable-gpu',
    '--window-size=1280,900',
    '--lang=vi-VN',
    'about:blank',
  ];
  // CI runners may not allow Chrome's user-namespace sandbox; only our local app is loaded.
  if (process.env.CI || process.env.VINK_CHROME_NO_SANDBOX) flags.push('--no-sandbox');
  // Headless Chrome can report hover:none even when CDP injects mouse events. Mouse probes
  // use Blink's hover-capable fine pointer types (hover = 2, fine = 4).
  // Editor also verifies the mouse-only Enter hint on desktop topic suggestions (#1435).
  if (['main', 'appearance-shell', 'bottom-navigation', 'author-search', 'editor'].includes(args.phase)) {
    flags.push('--blink-settings=primaryHoverType=2,availableHoverTypes=2,primaryPointerType=4,availablePointerTypes=4');
  }
  // #234 measures a new SSR document with back_forward navigation timing, not a BFCache hit.
  if (['perf-baseline','reader-guest-history'].includes(args.phase)) flags.push('--disable-back-forward-cache');
  const child = spawn(args.chrome, flags, { stdio: ['ignore', 'ignore', 'pipe'] });
  let output = '';
  let exited = false;
  let launchError;
  child.on('error', (error) => (launchError = error));
  child.stderr.on('data', (chunk) => (output += chunk));
  child.on('exit', (code, signal) => (exited = `${code ?? signal}`));
  // Chrome writes "<port>\n<browser path>" to DevToolsActivePort once the endpoint is open.
  const deadline = Date.now() + 20000;
  try {
    while (Date.now() < deadline) {
      if (launchError) throw launchError;
      if (exited) throw new Error(`Chrome exited (${exited}): ${output}`);
      try {
        const [port, path] = readFileSync(join(profile, 'DevToolsActivePort'), 'utf8').split('\n');
        if (port && path) return { child, profile, url: `ws://127.0.0.1:${port.trim()}${path.trim()}` };
      } catch {
        // Not written yet.
      }
      await sleep(100);
    }
    throw new Error(`Chrome did not open DevTools within 20s: ${output}`);
  } catch (error) {
    child.kill();
    if (!existingProfile) removeChromeProfile(profile);
    throw error;
  }

}

async function openPage(cdp, browserContextId) {
  // `browserContextId` opens the tab in an isolated context: its own cookie jar, so two real
  // sessions (an author and a moderator) can be signed in at the same moment.
  const { targetId } = await cdp.send('Target.createTarget', { url: 'about:blank', ...(browserContextId ? { browserContextId } : {}) });
  const { sessionId } = await cdp.send('Target.attachToTarget', { targetId, flatten: true });
  const page = new Page(cdp, sessionId);
  await page.send('Page.enable');
  await page.send('Runtime.enable');
  await page.send('Network.enable');
  await page.send('Accessibility.enable');
  // Chrome may open its update/help tab on macOS after this target is created. Keep this
  // headless target visible/focused so keyboard events and animation frames can run.
  await page.send('Page.bringToFront');
  await page.send('Emulation.setFocusEmulationEnabled', { enabled: true });
  // Headless Chrome follows the host appearance (dark on a dark-mode Mac); the checks assume a
  // light system and emulate a dark one explicitly where they need it.
  await page.send('Emulation.setEmulatedMedia', { features: [LIGHT_SYSTEM] });
  page.mac = await page.eval(`/Mac/.test(navigator.platform)`);
  page.mod = page.mac ? META : CTRL;
  return page;
}

/** READ-01: the wire contract of conditional public reads, then the browser's HTTP cache
 * revalidating a real client read (wire 304) while the application still receives a full 200. */
async function conditionalPublicReads(page) {
  console.log('conditional public reads (READ-01): wire contract, then browser cache vs application value:');
  const path = `/api/v1/works/${SAMPLE_WORK}/publication`;
  const first = await fetch(`${args.base}${path}`);
  const body = await first.text();
  const etag = first.headers.get('etag');
  check(first.status === 200 && /^"[0-9a-f]{32}"$/.test(etag ?? '') &&
    first.headers.get('cache-control') === 'private, no-cache' &&
    first.headers.get('vary')?.toLowerCase() === 'accept',
    'public read carries a strong validator, private, no-cache and Vary: Accept');
  const revalidated = await fetch(`${args.base}${path}`, { headers: { 'If-None-Match': `"other", W/${etag}` } });
  check(revalidated.status === 304 && (await revalidated.text()) === '' &&
    revalidated.headers.get('etag') === etag &&
    revalidated.headers.get('cache-control') === 'private, no-cache' &&
    revalidated.headers.get('vary')?.toLowerCase() === 'accept',
    'raw revalidation (weak comparison, tag list) is a 304 without content and varies by Accept');
  const protobuf = await fetch(`${args.base}${path}`, {
    headers: { Accept: 'application/protobuf', 'If-None-Match': etag },
  });
  const protobufEtag = protobuf.headers.get('etag');
  check(protobuf.status === 200 && protobuf.headers.get('content-type') === 'application/protobuf' &&
    /^"[0-9a-f]{32}"$/.test(protobufEtag ?? '') && protobufEtag !== etag &&
    protobuf.headers.get('vary')?.toLowerCase() === 'accept',
    'a JSON validator cannot confirm the Protobuf representation');
  await protobuf.arrayBuffer();
  const jsonAgain = await fetch(`${args.base}${path}`, { headers: { 'If-None-Match': protobufEtag } });
  check(jsonAgain.status === 200 && jsonAgain.headers.get('etag') === etag && (await jsonAgain.text()) === body,
    'a Protobuf validator cannot confirm the JSON representation');
  const malformed = await fetch(`${args.base}${path}`, { headers: { 'If-None-Match': etag.slice(1) } });
  check(malformed.status === 200 && (await malformed.text()) === body, 'a malformed If-None-Match gets the full 200');
  for (const missing of ['00000000-0000-4000-8000-000000000000', 'not-a-uuid']) {
    const response = await fetch(`${args.base}/api/v1/works/${missing}/publication`, { headers: { 'If-None-Match': '*' } });
    check(response.status === 404 && response.headers.get('cache-control') === 'no-store' && !response.headers.has('etag'), `${missing}: still 404 (no-store) with If-None-Match: *`);
  }
  const list = await fetch(`${args.base}/api/v1/works`, {
    headers: { Accept: 'application/protobuf, application/json;q=0.5' },
  });
  const listEtag = list.headers.get('etag');
  check(list.status === 200 && list.headers.get('content-type') === 'application/protobuf' &&
    list.headers.get('vary')?.toLowerCase() === 'accept',
    '/api/v1/works negotiates Protobuf with Vary: Accept');
  await list.arrayBuffer();

  const requests = new Map();
  const entry = id => requests.get(id) ?? requests.set(id, {}).get(id);
  const listener = ({ sessionId, method, params }) => {
    if (sessionId !== page.sessionId) return;
    if (method === 'Network.requestWillBeSent') entry(params.requestId).path = new URL(params.request.url).pathname;
    if (method === 'Network.requestWillBeSentExtraInfo') entry(params.requestId).ifNoneMatch = Object.entries(params.headers).find(([name]) => name.toLowerCase() === 'if-none-match')?.[1] ?? null;
    if (method === 'Network.responseReceivedExtraInfo') entry(params.requestId).wire = params.statusCode;
    if (method === 'Network.responseReceived') entry(params.requestId).reported = params.response.status;
  };
  page.cdp.listeners.push(listener);
  try {
    // The app's own client read (Explore after client navigation), twice.
    for (const round of ['first', 'second']) {
      await page.goto(`${args.base}/me`);
      await page.waitFor(`document.documentElement.dataset.hydrated === 'true'`, `utility hydration before ${round} client read`);
      const nav = await page.eval(`innerWidth < 760`) ? '.vk-ui-bottom-nav a[href="/"]' : '#navigation-primary a[href="/"]';
      await page.click(nav);
      await page.waitFor(`location.pathname === '/' && document.querySelector('.vk-public-row a[href="/w/${SAMPLE_WORK}/mau-mua-tren-pho-cu"]')`, `${round} client read renders the real public row`);
    }
    // What fetch() hands the application on a revalidated read.
    const seen = [];
    for (let read = 0; read < 2; read++) seen.push(await page.eval(`fetch(${JSON.stringify(path)}).then(async r => ({ status: r.status, etag: r.headers.get('etag'), body: await r.text() }))`));
    check(seen.every(read => read.status === 200 && read.etag === etag && read.body === body), 'the application receives a full 200 with the same bytes, never a raw 304');
    await sleep(200);
  } finally {
    page.cdp.listeners = page.cdp.listeners.filter(item => item !== listener);
  }
  const reads = [...requests.values()].filter(read => read.path === '/api/v1/works');
  const details = [...requests.values()].filter(read => read.path === path);
  console.log(`  ..  /api/v1/works wire: ${JSON.stringify(reads)}; publication wire: ${JSON.stringify(details)}`);
  check(reads.length === 2 && reads[1].ifNoneMatch === listEtag && reads[1].wire === 304, 'the second client list read was revalidated on the wire (If-None-Match → 304)');
  check(details.length === 2 && details[0].wire === 200 && !details[0].ifNoneMatch && details[1].ifNoneMatch === etag && details[1].wire === 304, 'stored publication bytes were reused only after the server answered 304');
}

/** READ-02: the tab's public snapshot renders first, lifecycle signals revalidate it through the
 * browser HTTP cache, failures keep the last success and a 404 removes it. The app's monotonic
 * clock (`performance.now`) and the document visibility are driven by the test. */
async function tracePublicReadLifecycle(page) {
  let phase = 'setup';
  const ledger = recordTransport(page, args.base, () => phase);
  const cases = [];
  let status = 'FAIL';
  try {
    await cacheFirstPublicReads(page, (label, injection = null) => {
      phase = label;
      cases.push({ phase, trigger_or_intent: label, injection });
    });
    status = 'PASS';
  } finally {
    ledger.stop();
    writeFileSync(join(dirname(args.state), 'public-read-lifecycle.json'), JSON.stringify({
      source_sha: BUILD_SHA, status, build_profile: args['build-profile'] ?? 'unknown',
      boundary: 'READ-02 main phase; real App/PG reads except tagged controls; browser attempts, not SQL or internal owner counts',
      cases, transport: ledger.rows,
    }, null, 2));
  }
}

async function cacheFirstPublicReads(page, note) {
  console.log('cache-first public reads (READ-02): snapshot first, lifecycle revalidation, failure and removal:');
  const worksPath = '/api/v1/works';
  const publicationPath = `/api/v1/works/${SAMPLE_WORK}/reader`;
  const original = await (await fetch(`${args.base}${publicationPath}`)).json();
  const seen = [];
  const imageRequests = [];
  // ExtraInfo events may arrive before or after requestWillBeSent: merge by request id.
  const byId = new Map();
  const record = id => byId.get(id) ?? byId.set(id, {}).get(id);
  const network = ({ sessionId, method, params }) => {
    if (sessionId !== page.sessionId) return;
    if (method === 'Network.requestWillBeSent') {
      const parsed = new URL(params.request.url);
      const path = parsed.pathname;
      if (path.includes('/images/') || parsed.hostname === 'preview-network.invalid') imageRequests.push(parsed.href);
      if (path === worksPath || path === publicationPath) {
        seen.push(Object.assign(record(params.requestId), { path, href: parsed.pathname + parsed.search }));
      }
    }
    if (method === 'Network.requestWillBeSentExtraInfo') record(params.requestId).ifNoneMatch = Object.entries(params.headers).find(([name]) => name.toLowerCase() === 'if-none-match')?.[1] ?? null;
    if (method === 'Network.responseReceivedExtraInfo') record(params.requestId).wire = params.statusCode;
  };
  const count = path => seen.filter(entry => entry.path === path).length;
  const countHref = href => seen.filter(entry => entry.href === href).length;
  // Fetch-domain fixtures: undefined = continue to the real server, 'hold' = keep pending.
  const fixtures = new Map();
  const held = [];
  const gate = ({ sessionId, method, params }) => {
    if (sessionId !== page.sessionId || method !== 'Fetch.requestPaused') return;
    const parsed = new URL(params.request.url);
    const entry = fixtures.get(parsed.pathname + parsed.search) ?? fixtures.get(parsed.pathname);
    if (entry === 'hold') return held.push(params.requestId);
    const answer = typeof entry === 'function' ? entry(params) : entry;
    if (!answer) {
      page.send('Fetch.continueRequest', { requestId: params.requestId }).catch(() => {});
      return;
    }
    const headers = [
      ...(answer.status === 304 ? [] : [{ name: 'Content-Type', value: answer.contentType ?? 'application/json' }]),
      { name: 'Cache-Control', value: 'no-store' },
      ...(answer.headers ?? []),
    ];
    const req = { requestId: params.requestId, responseCode: answer.status, responseHeaders: headers };
    if (answer.status !== 304) {
      const payload = answer.rawBody !== undefined ? answer.rawBody : JSON.stringify(answer.body);
      req.body = Buffer.from(payload).toString('base64');
    }
    page.send('Fetch.fulfillRequest', req).catch(() => {});
  };
  // Freeze cache time before validation: host scheduling must not turn 119 s into >=120 s.
  // Keep the real clock separately for the time-to-rows measurements below.
  const clock = `(window.__vinkClock ??= (() => { const realNow = performance.now.bind(performance), clock = { now: realNow(), realNow }; performance.now = () => clock.now; return clock; })())`;
  const advance = seconds => page.eval(`${clock}.now += ${seconds * 1000}`);
  const signals = events => page.eval(`${JSON.stringify(events)}.forEach(name => (name === 'visibilitychange' ? document : window).dispatchEvent(new Event(name)))`);
  const setHidden = hidden => page.eval(`Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => ${hidden ? "'hidden'" : "'visible'"} }); document.dispatchEvent(new Event('visibilitychange'))`);
  const settled = (selector, what) => page.waitFor(`document.querySelector('${selector}')?.dataset.refreshing === 'false'`, what);
  page.cdp.listeners.push(network, gate);
  try {
    note('fresh-discovery-ssr');
    await page.goto(`${args.base}/`);
    await page.waitFor(`document.documentElement.dataset.hydrated === 'true' && document.querySelector('.vk-public-row')`, 'hydrated Explore');
    await sleep(400);
    check(count(worksPath) === 0 && await page.eval(`document.querySelector('#public-collection').dataset.refreshing === 'false'`), 'hydrated Explore reuses its SSR snapshot: no client list request after hydration');

    await page.goto(`${args.base}/me`);
    await page.waitFor(`document.documentElement.dataset.hydrated === 'true'`, 'utility hydration before the first client list read');
    await page.eval(`${clock}; true`);
    const nav = await page.eval(`innerWidth < 760`) ? '.vk-ui-bottom-nav a[href="/"]' : '#navigation-primary a[href="/"]';
    const timed = (selector, ready) => page.eval(`(async () => {
      window.__sawLoading = false;
      const watch = new MutationObserver(() => { if (document.querySelector('[data-testid=discovery-loading]')) window.__sawLoading = true; });
      watch.observe(document.body, { subtree: true, childList: true, characterData: true });
      const realNow = window.__vinkClock.realNow;
      const start = realNow();
      document.querySelector(${JSON.stringify(selector)}).click();
      while (!(${ready})) await new Promise(resolve => requestAnimationFrame(resolve));
      watch.disconnect();
      return { ms: Math.round(realNow() - start), loading: window.__sawLoading };
    })()`);
    const ROWS = `location.pathname === '/' && document.querySelector('.vk-public-row a[href="/w/${SAMPLE_WORK}/mau-mua-tren-pho-cu"]')`;
    note('initial-client-discovery');
    const first = await timed(nav, ROWS);
    check(count(worksPath) === 1 && first.loading, `a first client visit fetches once and shows its loading state (${first.ms} ms to rows)`);
    await page.click('.vk-public-row__link');
    await page.waitFor(`document.querySelector('.vk-reader')?.dataset.revision === '${original.revision_id}'`, 'reader by client navigation');
    note('fresh-client-return');
    // A retained row has an ID-only link until the public title is verified again.
    const back = await timed('#reader-return', ROWS.replace('/mau-mua-tren-pho-cu', ''));
    await sleep(300);
    check(count(worksPath) === 1 && !back.loading, `returning within the stale threshold renders the snapshot at once with no request and no loading state (${back.ms} ms to rows)`);
    check(await page.eval("!document.querySelector('.vk-public-row [data-testid=public-work-stats]')"),
      'VIEW-07 hides numbers on retained cards until the server confirms them');
    console.log(`  ..  time to rows: first client visit ${first.ms} ms (network), return ${back.ms} ms (tab snapshot)`);

    await page.eval(`document.querySelector('.vk-public-row').__kept = true; document.querySelector('.vk-public-row__link').focus()`);
    // Deliberately exceed the former one-second timing margin on even a fast host.
    await sleep(1500);
    note('fresh-lifecycle-signal', 'clock +119 seconds');
    await advance(119);
    await signals(['focus']);
    await sleep(300);
    check(count(worksPath) === 1, '119 s after validation a focus does not revalidate');
    note('stale-lifecycle-burst', 'clock +2 seconds; real conditional App response');
    await advance(2);
    await signals(['focus', 'online', 'visibilitychange', 'pageshow']);
    await settled('#public-collection', 'list revalidation');
    await sleep(300);
    const revalidation = seen.filter(entry => entry.path === worksPath).at(-1);
    check(count(worksPath) === 2, `four simultaneous lifecycle signals at 121 s share one request (${count(worksPath) - 1} sent)`);
    check(revalidation.ifNoneMatch && revalidation.wire === 304, `the revalidation used the browser's stored validator and the origin answered 304 (${JSON.stringify(revalidation)})`);
    check(await page.eval(`document.querySelector('.vk-public-row').__kept === true && document.activeElement?.matches('.vk-public-row__link')`), 'an unchanged refresh keeps the same row elements and focus');

    note('hidden-and-stale', 'visibility and clock');
    await setHidden(true);
    await advance(300);
    await signals(['focus', 'online']);
    await sleep(800);
    check(count(worksPath) === 2, 'a hidden document does not revalidate on focus/online and pauses the timer');
    note('becomes-visible');
    await setHidden(false);
    await settled('#public-collection', 'revalidation after becoming visible');
    await sleep(300);
    check(count(worksPath) === 3, 'becoming visible with a stale snapshot sends exactly one request');

    await page.send('Fetch.enable', { patterns: [{ urlPattern: `${args.base}/api/v1/works*`, requestStage: 'Request' }] });
    note('stale-refresh-failure', 'injected list 503 and Retry-After');
    fixtures.set(worksPath, {
      status: 503,
      headers: [{ name: 'Retry-After', value: '30' }],
      body: { error: { code: 'dependency_unavailable' } },
    });
    await advance(121);
    await signals(['focus']);
    await page.waitFor(`document.querySelector('[data-testid=public-refresh-failed]')`, 'refresh failure notice');
    const afterFailureCount = count(worksPath);
    check(await page.eval(`document.querySelector('.vk-public-row').__kept === true && !document.querySelector('[data-testid=public-unavailable], [data-testid=public-empty]') && document.querySelector('#public-collection').getAttribute('aria-busy') === 'false'`), 'a temporary refresh failure keeps the last success on screen, separate from the unavailable/empty states');
    // AC-02: focus/online/visibilitychange before Retry-After deadline sends zero new requests.
    note('retry-after-backoff', 'clock +10 seconds');
    await advance(10);
    await signals(['focus', 'online', 'visibilitychange']);
    await sleep(350);
    check(count(worksPath) === afterFailureCount, 'Retry-After backoff refuses focus/online/visibility revalidation before retry_at');
    // Once retry_at passes, focus revalidates once and clears failure notice without remount.
    fixtures.delete(worksPath);
    note('retry-after-elapses', 'clock +25 seconds, then real App');
    await advance(25);
    await signals(['focus']);
    await page.waitFor(`!document.querySelector('[data-testid=public-refresh-failed]') && document.querySelector('#public-collection').dataset.refreshing === 'false'`, 'post-backoff signal recovers cleanly');
    check(count(worksPath) === afterFailureCount + 1 && await page.eval(`document.querySelector('.vk-public-row').__kept === true`), 'backoff clears after retry_at and preserves mounted rows');

    // Manual retry still bypasses stale/backoff and clears failure notice.
    note('failure-before-manual', 'injected list 503 and Retry-After');
    fixtures.set(worksPath, { status: 503, headers: [{ name: 'Retry-After', value: '60' }], body: { error: { code: 'dependency_unavailable' } } });
    await advance(121);
    await signals(['focus']);
    await page.waitFor(`document.querySelector('[data-testid=public-refresh-failed]')`, 'second refresh failure for manual retry');
    await page.capture('explore-refresh-failed');
    fixtures.delete(worksPath);
    note('manual-list-retry', 'real App after injected failure');
    await page.click('[data-testid=public-refresh-failed] button');
    await page.waitFor(`!document.querySelector('[data-testid=public-refresh-failed]') && document.querySelector('#public-collection').dataset.refreshing === 'false'`, 'manual retry recovers');
    check(await page.eval(`document.querySelector('.vk-public-row').__kept === true`), 'manual retry restores freshness without remounting the list');

    // AC-06: Raw 304 on an uncached route triggers at most one unconditional reload (`200`), and double 304 stops cleanly.
    const clientNavigate = href => page.eval(`(() => { const a = document.createElement('a'); a.href = ${JSON.stringify(href)}; document.body.append(a); a.click(); a.remove(); })()`);
    const raw304Query = '/api/v1/works?q=raw304';
    let raw304Once = true;
    fixtures.set(raw304Query, () => {
      if (!raw304Once) return undefined;
      raw304Once = false;
      return { status: 304 };
    });
    note('raw-304-fallback', 'first request injected 304');
    await clientNavigate('/?q=raw304');
    await page.waitFor(`new URL(location.href).searchParams.get('q') === 'raw304' && document.querySelector('[data-testid=public-no-results]')`, 'raw 304 recovers via single unconditional reload');
    check(countHref(raw304Query) === 2, 'raw 304 triggers at most one unconditional fallback reload');

    const double304Query = '/api/v1/works?q=double304';
    fixtures.set(double304Query, { status: 304 });
    note('double-304-stops', 'two injected 304 responses');
    await clientNavigate('/?q=double304');
    await page.waitFor(`new URL(location.href).searchParams.get('q') === 'double304' && document.querySelector('[data-testid=public-unavailable]')`, 'double raw 304 fails finitely');
    await advance(130);
    await signals(['focus']);
    await sleep(250);
    check(countHref(double304Query) === 2, 'double raw 304 stops at two requests without infinite loop');
    fixtures.delete(raw304Query);
    fixtures.delete(double304Query);
    await clientNavigate('/');
    await page.waitFor(`location.pathname === '/' && location.search === '' && document.querySelector('#public-collection')`, 'return to Explore before reader checks');

    // #202 transport fixture: route ABA and disposal must fence a delayed Published A.
    const raceA = '77777777-7777-4777-8777-777777777701';
    const raceB = '77777777-7777-4777-8777-777777777702';
    const racePathA = `/api/v1/works/${raceA}/reader`;
    const racePathB = `/api/v1/works/${raceB}/reader`;
    fixtures.set(racePathA, 'hold');
    // #1222: a legacy payload has no manifest. Even a syntactically valid ID or
    // a hand-written same-origin Reader URL must remain descriptive text only.
    const revisionB = '77777777-7777-4777-8777-777777777703';
    const legacy = { ...original, status: 'published', work_id: raceB, revision_id: revisionB, title: '[Fixture] B',
      document: { format: 'markdown', source: [
        '![Ảnh cũ](vink-media:' + raceA + ')',
        '![Tùy ý](' + racePathB + '/' + revisionB + '/images/' + raceA + '/content)',
        '![Nguồn ngoài](https://preview-network.invalid/old.webp)',
        '`![Ví dụ](vink-media:' + raceA + ')`',
      ].join('\n\n') } };
    delete legacy.images;
    fixtures.set(racePathB, { status: 200, body: legacy });
    note('late-reader-aba', 'held Published A; injected B and new Hidden A');
    await clientNavigate(`/tac-pham/${raceA}`);
    const raceDeadline = Date.now() + 10000;
    while (!held.length && Date.now() < raceDeadline) await sleep(20);
    check(held.length === 1, 'first A read is deferred');
    const oldA = held.pop();
    await clientNavigate(`/tac-pham/${raceB}`);
    await page.waitFor(`document.querySelector('#reader-paper')?.dataset.revision === '${revisionB}'`, 'B completes before A');
    check(await page.eval(`!document.querySelector('#reader-paper .vk-document img') &&
      document.querySelector('#reader-paper .vk-document').innerText.includes('Ảnh cũ')`) &&
      !imageRequests.some(url => url.includes(raceB) || url.includes('preview-network.invalid')),
      'legacy text, unlinked IDs, arbitrary URLs and examples never fetch an image');
    fixtures.set(racePathA, { status: 200, body: { status: 'hidden', work_id: raceA } });
    await clientNavigate(`/tac-pham/${raceA}`);
    await page.waitFor(`document.querySelector('[data-testid=reader-hidden]')`, 'new A receives authoritative Hidden instead of joining disposed A');
    await page.send('Fetch.fulfillRequest', { requestId: oldA, responseCode: 200,
      responseHeaders: [{ name: 'Content-Type', value: 'application/json' }, { name: 'Cache-Control', value: 'no-store' }],
      body: Buffer.from(JSON.stringify({ ...original, status: 'published', work_id: raceA, revision_id: 'old-a', title: '[Fixture] Obsolete A' })).toString('base64') }).catch(() => {});
    await sleep(150);
    check(await page.eval(`!!document.querySelector('[data-testid=reader-hidden]') && !document.querySelector('.vk-document') && !document.title.includes('Obsolete A') && !document.querySelector('link[rel=canonical]')`), 'late Published after Hidden cannot revive body/title/metadata across A→B→A');
    fixtures.set(racePathA, { status: 200, body: { ...original, status: 'published', work_id: raceA, revision_id: 'new-a', title: '[Fixture] New A' } });
    await clientNavigate(`/tac-pham/${raceB}`);
    await page.waitFor(`document.querySelector('#reader-paper')?.dataset.revision === '${revisionB}'`, 'leave hidden A');
    await clientNavigate(`/tac-pham/${raceA}`);
    await page.waitFor(`document.querySelector('#reader-paper')?.dataset.revision === 'new-a'`, 'new authoritative publication replaces control without retained no-store state');
    fixtures.delete(racePathA); fixtures.delete(racePathB);
    await clientNavigate('/');
    await page.waitFor(`location.pathname === '/' && document.querySelector('.vk-public-row__link')`, 'return after ABA fixture');

    // #202: reopen offline within the mount-age window without a successful /reader gate.
    await page.click('.vk-public-row__link');
    await page.waitFor(`document.querySelector('.vk-reader')?.dataset.revision === '${original.revision_id}'`, 'prime cached Reader');
    await settled('#reader-freshness', 'prime Reader checked');
    await page.click('#reader-return');
    await page.waitFor(`location.pathname === '/' && document.querySelector('.vk-public-row__link')`, 'leave primed Reader');
    await advance(121);
    fixtures.set(publicationPath, 'hold');
    await page.click('.vk-public-row__link');
    await page.waitFor(`document.querySelector('.vk-reader')?.dataset.revision === '${original.revision_id}' && document.querySelector('[data-testid=reader-cached]')`, 'cached Reader opens before control verification');
    await page.capture('reader-cached-unverified', { scenario: '#202-cached-before-network', boundary: 'held-reader-response' });
    const pendingControlDeadline = Date.now() + 10000;
    while (!held.length && Date.now() < pendingControlDeadline) await sleep(20);
    check(held.length === 1, 'cached Reader has one pending control verification');
    await page.send('Fetch.fulfillRequest', { requestId: held.pop(), responseCode: 503,
      responseHeaders: [{ name: 'Content-Type', value: 'application/json' }, { name: 'Cache-Control', value: 'no-store' }],
      body: Buffer.from(JSON.stringify({ error: { code: 'unavailable' } })).toString('base64') });
    fixtures.set(publicationPath, { status: 503, body: { error: { code: 'unavailable' } } });
    check(await page.eval(`!!document.querySelector('.vk-document') && !document.querySelector('[data-testid=public-unavailable]')`), 'offline revisit renders the retained full snapshot before /reader succeeds');
    await page.waitFor(`document.querySelector('[data-testid=reader-refresh-failed]')`, 'cached Reader reports failed verification');
    for (const width of [390, 1440]) for (const text of [100, 200]) {
      await page.send('Emulation.setDeviceMetricsOverride', { width, height: 900, deviceScaleFactor: 1, mobile: false });
      await page.eval(`document.documentElement.style.fontSize = '${text}%'`);
      await page.capture(`reader-cache-${width}-${text}`, { scenario: '#202-cached-unverified', viewport: { width, height: 900 }, textScale: text, boundary: 'Chrome-CDP-delayed-transport' });
      check(await page.eval(`document.documentElement.scrollWidth <= innerWidth + 1`), `cached Reader reflows at ${width}px / text ${text}%`);
    }
    await page.eval(`document.documentElement.style.fontSize = ''`);
    await page.send('Emulation.setDeviceMetricsOverride', { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
    await page.click('#reader-return');
    await page.waitFor(`location.pathname === '/' && document.querySelector('.vk-public-row__link')`, 'leave Reader before true offline revisit');
    note('offline-revisit', 'CDP browser transport offline');
    await page.send('Network.emulateNetworkConditions', { offline: true, latency: 0, downloadThroughput: -1, uploadThroughput: -1 });
    await page.click('.vk-public-row__link');
    await page.waitFor(`document.querySelector('.vk-reader')?.dataset.revision === '${original.revision_id}'`, 'Reader snapshot opens with browser transport offline');
    check(await page.eval(`document.querySelector('.vk-document').textContent.includes(${JSON.stringify(PUBLISHED_LINE)})`), 'browser offline revisit needs no successful /reader response');
    await page.send('Network.emulateNetworkConditions', { offline: false, latency: 0, downloadThroughput: -1, uploadThroughput: -1 });
    fixtures.delete(publicationPath);
    note('online-manual-reader-retry');
    await page.click('[data-testid=reader-refresh-failed] button');
    await settled('#reader-freshness', 'Reader restored online');
    await page.click('#reader-return');
    await page.waitFor(`location.pathname === '/' && document.querySelector('.vk-public-row__link')`, 'back to Explore');
    await settled('#public-collection', 'Explore snapshot confirmed before the removal race');

    // Reader: a changed representation is offered, never swapped mid-reading; a 404 removes it.
    await page.click('.vk-public-row__link');
    await page.waitFor(`document.querySelector('.vk-reader')?.dataset.revision === '${original.revision_id}'`, 'reader again');
    await settled('#reader-freshness', 'reader revalidation on mount');
    const revisedLine = PUBLISHED_LINE.replace(',', '.');
    const updatedSource = original.document.source.replace(PUBLISHED_LINE, revisedLine);
    check(updatedSource !== original.document.source && Buffer.byteLength(updatedSource) === Buffer.byteLength(original.document.source),
      'fixture changes the published text without changing its byte length');
    const updated = { ...original, revision_id: '[mẫu-kiểm-tra]-revision', title: '[Mẫu kiểm tra] Mưa trên phố cũ (bản cập nhật)', document: defaultDocument(updatedSource) };
    fixtures.set(publicationPath, { status: 200, body: { ...updated, status: "published" } });
    await page.waitFor(`document.querySelector('#root-composer')`, 'Reader layout loaded before choosing a reading anchor');
    await page.eval(`window.__readingArticle = document.querySelector('#reader-paper'); window.__readingAnchor = document.querySelector('.vk-document'); const r = document.createRange(); r.selectNodeContents(window.__readingAnchor); const selection = getSelection(); selection.removeAllRanges(); selection.addRange(r); window.__readingSelection = selection.toString(); scrollTo({top:scrollY + window.__readingAnchor.getBoundingClientRect().top - 80, behavior:'instant'})`);
    await page.eval(`new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))`);
    await page.eval(`window.__readingAnchorY = window.__readingAnchor.getBoundingClientRect().top`);
    const anchorStart = await page.eval(`({scroll:scrollY, top:window.__readingAnchorY, height:innerHeight})`);
    check(anchorStart.scroll > 0 && anchorStart.top >= 0 && anchorStart.top < anchorStart.height / 2, `anchor test starts inside the article, away from scroll position zero: ${JSON.stringify(anchorStart)}`);
    await advance(121);
    await signals(['focus']);
    await page.waitFor(`document.querySelector('[data-testid=reader-update]')`, 'new version notice');
    check(await page.eval(`document.querySelector('.vk-reader').dataset.revision === '${original.revision_id}' && document.querySelector('.vk-document').textContent.includes(${JSON.stringify(PUBLISHED_LINE)})`), 'a changed publication is offered without replacing the text being read');
    await page.eval(`new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))`);
    check(await page.eval(`document.querySelector('#reader-paper') === window.__readingArticle && getSelection().toString() === window.__readingSelection && Math.abs(window.__readingAnchor.getBoundingClientRect().top - window.__readingAnchorY) <= 1`), 'background Reader update keeps article identity, selection and the visible paragraph anchor');
    await page.eval(`getSelection().removeAllRanges()`);
    await page.waitFor(`document.querySelector('#root-composer')`, 'composer ready for reconnect');
    await page.typeAtEnd('#root-composer', 'Chữ đang soạn chưa gửi');
    await page.send('Input.imeSetComposition', { text: 'đ', selectionStart: 1, selectionEnd: 1 });
    await page.eval(`window.__keptComposer = document.querySelector('#root-composer')`);
    await advance(121);
    const beforeBurst = count(publicationPath);
    await signals(['online', 'focus', 'visibilitychange', 'pageshow']);
    await settled('#reader-freshness', 'reconnect during simulated composition');
    check(count(publicationPath) === beforeBurst + 1, 'Reader lifecycle burst makes one logical flight');
    check(await page.eval(`document.querySelector('#root-composer') === window.__keptComposer && document.activeElement === window.__keptComposer && window.__keptComposer.value.includes('Chữ đang soạn chưa gửi')`), 'reconnect keeps composer node, focus and unsent Vietnamese input (CDP composition, not OS IME)');
    await page.send('Input.insertText', { text: 'đ' });
    await page.capture('reader-update-available');
    await page.click('[data-testid=reader-update] button');
    await page.waitFor(`document.querySelector('.vk-reader')?.dataset.revision === '${updated.revision_id}' && !document.querySelector('[data-testid=reader-update]')`, 'applied new version');
    check(await page.eval(`document.querySelectorAll('.vk-reader').length === 1 && document.querySelector('.vk-document').textContent.includes(${JSON.stringify(revisedLine)}) && !document.querySelector('.vk-document').textContent.includes(${JSON.stringify(PUBLISHED_LINE)})`), 'the reader applies the new version only on request, replacing the whole text once');
    await page.waitFor(`document.activeElement?.id === 'noi-dung'`, 'focus moves to the content start after applying');

    // The update/composition checks advance more than the 5-minute unobserved retention
    // before the next 404 signal. Confirm a new list snapshot for the separate purge race.
    await page.click('#reader-return');
    await page.waitFor(`location.pathname === '/' && document.querySelector('.vk-public-row__link')`, 'prime list for card revocation');
    await signals(['focus']);
    await settled('#public-collection', 'list confirmed for card revocation');
    await page.click('.vk-public-row__link');
    await page.waitFor(`document.querySelector('.vk-reader')?.dataset.revision === '${updated.revision_id}'`, 'return to updated Reader before revocation');
    fixtures.set(publicationPath, { status: 404, body: { error: { code: 'not_found' } } });
    note('reader-control-removal', 'injected 404 for both public projections');
    // Both public projections must agree while removed. A fresh Published /reader response
    // is authoritative recovery, so do not leave that route serving the real published fixture.
    const readerPath = `/api/v1/works/${SAMPLE_WORK}/reader`;
    fixtures.set(readerPath, { status: 404, body: { error: { code: 'not_found' } } });
    await advance(121);
    await signals(['focus']);
    await page.waitFor(`document.querySelector('h1')?.textContent === 'Không tìm thấy trang này.'`, 'authoritative removal');
    check(await page.eval(`!document.querySelector('.vk-document') && !document.querySelector('.vk-reader')`), 'an authoritative 404 removes the text at once instead of keeping a stale copy');
    fixtures.set(worksPath, 'hold');
    await page.click('[data-panel] a');
    await page.waitFor(`location.pathname === '/' && document.querySelector('#public-collection')`, 'Explore after removal');
    check(await page.eval(`!document.querySelector('a[href^="/w/${SAMPLE_WORK}"]')`), 'the removed work’s card is dropped from the tab snapshot while the list revalidates');
    const deadline = Date.now() + 10000;
    while (!held.length && Date.now() < deadline) await sleep(50);
    check(held.length === 1, 'returning with a stale list sends one revalidation');
    fixtures.delete(worksPath);
    fixtures.delete(publicationPath);
    fixtures.delete(readerPath);
    note('origin-recovers-list', 'release held request to App');
    await page.send('Fetch.continueRequest', { requestId: held.pop() });
    await page.waitFor(`document.querySelector('a[href^="/w/${SAMPLE_WORK}/mau-mua-tren-pho-cu"]')`, 'origin list restores the card');
    check(true, 'the origin’s list, not the derived preview, decides membership once it answers');
    await page.click('.vk-public-row__link');
    await page.waitFor(`document.querySelector('.vk-reader')?.dataset.revision === '${original.revision_id}'`, 're-publication recovers without permanent tombstone');
    check(await page.eval(`document.querySelector('.vk-document').textContent.includes(${JSON.stringify(PUBLISHED_LINE)})`), 'after prior 404 removal a subsequent fresh 200 restores the reader cleanly');

    // AC-01: Typed 422 / malformed error recovery without retrying bad keys or looping on non-cursor errors.
    const cursorQuery = '/api/v1/works?q=cursorerr&cursor=stale';
    fixtures.set(cursorQuery, {
      status: 422,
      body: { error: { code: 'validation_failed', field: 'cursor', message: 'opaque server message ignored' } },
    });
    note('typed-rejection', 'injected 422 and invalid envelope');
    await clientNavigate('/?q=cursorerr&cursor=stale');
    await page.waitFor(`document.querySelector('[data-testid=public-invalid][data-invalid-kind="cursor"]') && document.querySelector('#restart-public')`, '422 cursor recovery view');
    const cCount = countHref(cursorQuery);
    await advance(130);
    await signals(['focus', 'online']);
    await sleep(300);
    check(countHref(cursorQuery) === cCount, '422 cursor stops retrying even across focus/online/130s');
    await page.click('#restart-public');
    await page.waitFor(`new URL(location.href).searchParams.get('q') === 'cursorerr' && !new URL(location.href).searchParams.has('cursor') && document.querySelector('#public-results')`, 'clicking #restart-public drops cursor and recovers');

    const inputQuery = '/api/v1/works?q=!!!';
    fixtures.set(inputQuery, {
      status: 422,
      body: { error: { code: 'validation_failed', field: 'q', message: 'unrelated' } },
    });
    await clientNavigate('/?q=!!!');
    await page.waitFor(`document.querySelector('[data-testid=public-invalid][data-invalid-kind="q"]') && document.querySelector('#clear-invalid-filters') && !document.querySelector('#restart-public')`, '422 q renders input alert without cursor reset');
    const qCount = countHref(inputQuery);
    await advance(130);
    await signals(['focus', 'online']);
    await sleep(300);
    check(countHref(inputQuery) === qCount, '422 q never enters retry or cursor-reset loop');

    const fallbackQuery = '/api/v1/works?q=malformed422';
    fixtures.set(fallbackQuery, { status: 422, contentType: 'text/html', rawBody: '<html>not json</html>' });
    await clientNavigate('/?q=malformed422');
    await page.waitFor(`document.querySelector('[data-testid=public-invalid][data-invalid-kind="fallback"]') && !document.querySelector('#restart-public')`, 'malformed 422 stops in finite fallback');
    const fCount = countHref(fallbackQuery);
    await advance(130);
    await signals(['focus']);
    await sleep(250);
    check(countHref(fallbackQuery) === fCount, 'malformed 422 stops retrying');
    fixtures.clear();
    await page.click('[data-testid=public-invalid] #clear-invalid-filters');
    await page.waitFor(`location.pathname === '/' && location.search === '' && document.querySelector('#public-collection')`, 'return cleanly to unfiltered Explore');
  } finally {
    await page.send('Network.emulateNetworkConditions', { offline: false, latency: 0, downloadThroughput: -1, uploadThroughput: -1 }).catch(() => {});
    await page.eval(`if (window.__vinkClock) { performance.now = window.__vinkClock.realNow; delete window.__vinkClock; }`).catch(() => {});
    await page.send('Fetch.disable').catch(() => {});
    page.cdp.listeners = page.cdp.listeners.filter(item => item !== network && item !== gate);
  }
}

async function serverHtml() {
  console.log('server HTML before any JavaScript:');
  const home = await fetch(args.base);
  const homeHtml = await home.text();
  check(home.status === 200 && homeHtml.includes('<title>Khám phá — Vink</title>') && homeHtml.includes('1 tác phẩm') && homeHtml.includes('vk-public-row__link'), 'Explore HTML contains its finite public collection and actual inventory before JavaScript');
  check(homeHtml.match(/class="vk-brand"/g)?.length === 1 && !homeHtml.includes('vk-ui-top-bar') && !homeHtml.includes('vk-ui-rail__brand'), 'SSR places exactly one brand on Explore and omits empty shell chrome');
  check(homeHtml.includes(`href="/w/${SAMPLE_WORK}/mau-mua-tren-pho-cu"`) && !homeHtml.includes(DRAFT_ONLY_LINE), 'Explore uses real reader links and excludes private draft text');
  for (const query of ['mua tren pho cu', 'TÁC GIẢ MẪU'.normalize('NFD')]) {
    const response = await fetch(`${args.base}/?q=${encodeURIComponent(query)}`);
    const filtered = await response.text();
    check(response.status === 200 && filtered.includes(`href="/w/${SAMPLE_WORK}/mau-mua-tren-pho-cu?q=`) && !filtered.includes(DRAFT_ONLY_LINE), 'SSR finds the public title or author before JavaScript without exposing a draft');
    const canonical = filtered.match(/<link\b(?=[^>]*\brel="canonical")[^>]*>/)?.[0];
    check(canonical?.includes(`href="${args.base}/?q=`), 'Explore canonical carries the public query context');
  }
  const noResults = await fetch(`${args.base}/?q=khong-co-tac-pham-nay`);
  const noResultsHtml = await noResults.text();
  check(noResults.status === 200 && noResultsHtml.includes('data-testid="public-no-results"') && !noResultsHtml.includes('data-testid="public-empty"'), 'SSR distinguishes a filtered miss from an empty public collection');
  const reader = await fetch(`${args.base}/w/${SAMPLE_WORK}/mau-mua-tren-pho-cu`);
  const html = await reader.text();
  check(reader.status === 200, 'reader responds 200');
  check(html.includes(PUBLISHED_LINE) && html.replaceAll('<!>', '').includes(INDENTED_LINE), 'reader HTML contains the published text');
  const canonicalTag = html.match(/<link\b(?=[^>]*\brel="canonical")[^>]*>/)?.[0];
  check(canonicalTag?.includes(`href="${args.base}/w/${SAMPLE_WORK}/mau-mua-tren-pho-cu"`) && html.includes('<title>[Mẫu] Mưa trên phố cũ — Tác giả mẫu (dữ liệu phát triển) | Vink</title>') && html.includes('name="description" content="Phố cũ mưa giăng sợi mỏng, / mái ngói rêu xanh lặng thầm. / Ai để quên chiếc ô vàng / bên hiên quán nước ven sông. Mực loang trên trang giấy trắng,"'), 'reader HTML has exact title, description and canonical link');
  check(!html.includes(DRAFT_ONLY_LINE), 'reader HTML and hydration payload exclude the private draft');
  const desk = await (await fetch(`${args.base}/desk/${SAMPLE_WORK}`)).text();
  check(!desk.includes(DRAFT_ONLY_LINE), 'desk HTML is a shell without draft text');
  const index = await (await fetch(`${args.base}/desk`)).text();
  const meResponse = await fetch(`${args.base}/me`);
  const me = await meResponse.text();
  check([html, desk, index, me].every(text => !text.includes('class="vk-brand"') && !text.includes('vk-ui-top-bar')), 'direct reader, editor, Desk and Tôi HTML has no global brand or empty header');
  const pendingAccount = /<span\b(?=[^>]*\bclass="vk-pending-read")(?=[^>]*\brole="status")[^>]*>\s*<span[^>]*>Đang kiểm tra phiên…<\/span>/;
  check(meResponse.ok && me.includes('data-standing="unknown"') && pendingAccount.test(me.replaceAll('<!>', '')) &&
    !me.includes('vk-account-hero') && !me.includes('vk-account-avatar') && !me.includes('data-initials='),
  '#848 Tôi SSR exposes neutral session loading without an account hero or avatar');
  check(!me.includes('Tác giả mẫu (dữ liệu phát triển)') &&
    ['account-email', 'account-settings-title', 'account-management-link'].every(id => !me.includes(`id="${id}"`)),
  'Tôi SSR excludes the confirmed account name and private account controls');
  const privateList = await (await fetch(`${args.base}/api/v1/drafts`)).json();
  check(!index.includes(DRAFT_ONLY_LINE) && privateList.drafts.every(d => !d.title || !index.includes(d.title)), 'dashboard SSR contains no private title/body or list hydration payload');
  const anonymous = await fetch(`${args.base}/api/v1/drafts`);
  check(anonymous.status === 200, 'loopback identity fixture is active for this local run');

  // The runner creates a scratch database; this writes only that disposable sample draft.
  const draft = await (await fetch(`${args.base}/api/v1/drafts/${SAMPLE_WORK}`)).json();
  const publicBefore = await (await fetch(`${args.base}/api/v1/works/${SAMPLE_WORK}/publication`)).json();
  const privateTitle = 'Tiêu đề riêng sau khi sửa nháp — kiểm tra privacy';
  const updated = await fetch(`${args.base}/api/v1/drafts/${SAMPLE_WORK}`, {
    method: 'PUT', headers: { 'Content-Type': 'application/json', Origin: args.base },
    body: JSON.stringify({ expected_version: draft.version, document: {format:'markdown', source:'# '+privateTitle+'\n\n'+DRAFT_ONLY_LINE} }),
  });
  check(updated.status === 200, 'a private sample draft is really saved in the scratch PostgreSQL database');
  const publicAfter = await (await fetch(`${args.base}/api/v1/works/${SAMPLE_WORK}/publication`)).json();
  const afterHtml = await (await fetch(`${args.base}/w/${SAMPLE_WORK}/mau-mua-tren-pho-cu`)).text();
  const afterHome = await (await fetch(args.base)).text();
  check(JSON.stringify(publicAfter) === JSON.stringify(publicBefore) && afterHtml.includes(PUBLISHED_LINE), 'saving the draft leaves the public API snapshot and SSR text unchanged');
  check([JSON.stringify(publicAfter), afterHtml, afterHome].every(text => !text.includes(privateTitle) && !text.includes(DRAFT_ONLY_LINE)), 'private edits stay out of public DTOs, HTML and hydration data');

  const created = await fetch(`${args.base}/api/v1/drafts`, { method: 'POST', headers: { Origin: args.base, 'Content-Type': 'application/json' }, body: JSON.stringify({work_id: crypto.randomUUID(), document: {format: 'markdown', source: 'Mưa'}}) });
  const privateWork = (await created.json()).work_id;
  check(created.status === 201, 'an unpublished work exists for the public access check');
  for (const id of [privateWork, '00000000-0000-4000-8000-000000000000', 'not-a-uuid']) {
    for (const path of [`/tac-pham/${id}`, `/api/v1/works/${id}/publication`]) {
      const missing = await fetch(`${args.base}${path}`);
      check(missing.status === 404, `${path} returns 404 for missing/unpublished content`);
    }
  }
}

const RAIL_WIDTH = `Math.round(document.querySelector('.vk-ui-rail').getBoundingClientRect().width)`;
const RAIL_MODAL_OPEN = `document.querySelector('#navigation-modal').matches(':modal')`;
const RAIL_ME = '#navigation a[href="/me"]';
/** R4.2 (#402): Khám phá and Bàn viết share one page column and a fixed narrow gutter; the
 * resolved background/text pairs are measured and logged in both themes. Ends on /desk. */
async function r4PageColumns(page) {
  const open = async (path, ready) => {
    await page.goto(`${args.base}${path}`);
    await page.waitFor(`document.documentElement.dataset.hydrated === 'true' && document.querySelector(${JSON.stringify(ready)})`, `R4 column ${path}`);
    await page.eval('document.fonts.ready.then(() => true)');
  };
  const left = selector => page.eval(`document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect().left`);
  for (const width of [834, 1440]) {
    await page.viewport(width);
    await open('/', '#explore-heading h1');
    const explore = await left('#discovery-tools .vk-brand');
    await open('/desk', '#desk-title');
    const desk = await left('#desk-title');
    check(Math.abs(explore - desk) <= 1, `#402 AC-03 ${width}px: the Khám phá logo and Bàn viết title share a left edge (${explore} / ${desk} CSS px)`);
  }
  for (const width of [320, 390]) for (const scale of [100, 125, 200]) {
    await page.viewport(width);

    const gutters = {};
    for (const [path, ready, box] of [['/', '#explore-heading h1', '#explore > .vk-explore__top'], ['/desk', '#desk-title', '#desk']]) {
      await open(path, ready);
      if (scale !== 100) await page.eval(`document.documentElement.dataset.text = '${scale}'`);
      gutters[path] = await page.eval(`(() => {
        const root = document.documentElement;
        const r = document.querySelector(${JSON.stringify(box)}).getBoundingClientRect();
        const layout = root.getBoundingClientRect();
        return { text: root.dataset.text ?? '100', left: r.left - layout.left, right: layout.right - r.right,
          overflow: root.scrollWidth - root.clientWidth };
      })()`);
    }
    check(Object.values(gutters).every(g => g.text === String(scale) && Math.abs(g.left - 16) <= 1 && Math.abs(g.right - 16) <= 1 && g.overflow <= 0),
      `#402 AC-03 ${width}px / ${scale}%: Khám phá and Bàn viết keep a 16px gutter (${JSON.stringify(gutters)})`);
  }
  await page.eval(`delete document.documentElement.dataset.text`);
  await page.viewport(1440);
  await open('/desk', '#create-draft');
  const before = await page.eval('document.documentElement.dataset.theme ?? null');
  for (const theme of ['light', 'dark']) {
    const pairs = await page.eval(`(() => {
      document.documentElement.dataset.theme = ${JSON.stringify(theme)};
      const probe = document.createElement('span'); document.body.append(probe);
      const color = token => { probe.style.color = 'var(' + token + ')'; return getComputedStyle(probe).color.match(/[\\d.]+/g).slice(0, 3).map(Number); };
      const lum = rgb => rgb.map(v => v / 255).map(v => v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4).reduce((sum, v, i) => sum + v * [0.2126, 0.7152, 0.0722][i], 0);
      const ratio = (a, b) => { const [x, y] = [lum(color(a)), lum(color(b))].sort((p, q) => q - p); return Math.round(((x + 0.05) / (y + 0.05)) * 100) / 100; };
      const out = {
        content_page: ratio('--vk-bg-content', '--vk-bg-page'),
        text_page: ratio('--vk-on-surface', '--vk-bg-page'), text_content: ratio('--vk-on-surface', '--vk-bg-content'),
        meta_page: ratio('--vk-on-surface-variant', '--vk-bg-page'), meta_content: ratio('--vk-on-surface-variant', '--vk-bg-content'),
        on_primary: ratio('--vk-on-primary', '--vk-primary'),
        focus_page: ratio('--vk-focus', '--vk-bg-page'), focus_content: ratio('--vk-focus', '--vk-bg-content'),
        nav_page: getComputedStyle(document.querySelector('#navigation')).backgroundColor === getComputedStyle(document.body).backgroundColor,
      };
      probe.remove();
      return out;
    })()`);
    console.log(`  ..  #402 AC-02 resolved contrast ${theme} ${JSON.stringify(pairs)}`);
    check(pairs.content_page >= 1.05 && pairs.content_page <= 1.15 && pairs.text_page >= 4.5 && pairs.text_content >= 4.5 &&
      pairs.meta_page >= 4.5 && pairs.meta_content >= 4.5 && pairs.on_primary >= 4.5 && pairs.focus_page >= 3 && pairs.focus_content >= 3 && pairs.nav_page,
      `#402 AC-02 ${theme}: text >=4.5:1 on bg-page/bg-content, on-primary >=4.5:1, focus >=3:1, content one step above the page`);
  }
  await page.eval(`(() => { const theme = ${JSON.stringify(before)}; if (theme === null) delete document.documentElement.dataset.theme; else document.documentElement.dataset.theme = theme; })()`);
}

/** R4.2 (#403, updated #413): rail = page = bottom-bar background; only the current destination
 * is filled, and no Giao diện utility button/dialog exists on any rail. */
async function railR4Surfaces(page, theme) {
  // The current destination's fill transitions in after navigation; measure settled colours.
  await page.waitFor(APPEARANCE_SETTLED, `${theme} rail colours settled`);
  const facts = await page.eval(`(() => {
    const probe = document.createElement('span'); document.body.append(probe);
    const resolve = token => { probe.style.background = 'var(' + token + ')'; return getComputedStyle(probe).backgroundColor; };
    const page = resolve('--vk-bg-page'), selected = resolve('--vk-primary-container');
    probe.remove();
    const bg = selector => getComputedStyle(document.querySelector(selector)).backgroundColor;
    const filled = [...document.querySelectorAll('#navigation .vk-ui-nav-item, #navigation .vk-ui-nav-item__indicator')]
      .filter(el => getComputedStyle(el).backgroundColor === selected)
      .map(el => (el.closest('a,button')?.getAttribute('aria-current') === 'page'));
    const noUtility = !document.querySelector('#profile-trigger, #navigation-expanded-appearance, #profile-menu, .vk-ui-nav-utility');
    const me = document.querySelector('#navigation-account a[data-destination=me]');
    const meIndicator = me?.querySelector('.vk-ui-nav-item__indicator');
    const meRow = me && getComputedStyle(me).backgroundColor;
    const meSelection = meIndicator && getComputedStyle(meIndicator);
    const meRail = me && {
      selected: me.getAttribute('aria-current') === 'page',
      label: me.querySelector('.vk-ui-nav-item__label').textContent,
      rowBackground: meRow,
      effectiveRowBackground: meRow === 'rgba(0, 0, 0, 0)' ? bg('#navigation') : meRow,
      indicatorBackground: meSelection?.backgroundColor,
      indicatorHasBox: Boolean(meSelection && meSelection.display !== 'contents'),
    };
    return { page, selected, body: bg('body'), rail: bg('#navigation'), bar: bg('#bottom-navigation'), noUtility, filled, meRail };
  })()`);
  check(facts.body === facts.page && facts.rail === facts.page && facts.bar === facts.page &&
    facts.noUtility && facts.filled.length >= 1 && facts.filled.every(Boolean),
    `${theme}: rail, page and bottom bar share bg-page; only the current destination is filled; rail has no Giao diện utility`);
  if (facts.meRail?.selected) {
    // DQ-11 is a separate visual contract. The existing expanded rail paints selection on
    // the row itself. #427 tracks this drift and the selected icon signal.
    console.log(`  .. DQ-11 /me rail row and selected signal (diagnostic, #427): ${JSON.stringify({
      ...facts.meRail, expectedRowBackground: facts.page, selectionToken: facts.selected,
      rowMatchesPage: facts.meRail.effectiveRowBackground === facts.page,
    })}`);
  }
}

async function waitForPageAccount(page) {
  await page.waitFor("document.querySelector('#settings-link,#page-appearance')", 'account loaded');
  if (await page.eval("!!document.querySelector('#settings-link')")) await page.click('#settings-link');
  await page.waitFor(`document.documentElement.dataset.hydrated === 'true' &&
    document.querySelector('#account-session')?.dataset.standing === 'active' &&
    document.querySelector('#page-appearance')`, 'hydrated and verified Tôi account panel');
  await page.eval('document.fonts.ready');
}

async function chooseTheme(page, value) {
  await waitForPageAccount(page);
  await chooseAppearance(page, 'theme', value);
  await page.waitFor(value === 'system' ? `!document.documentElement.hasAttribute('data-theme')` : `document.documentElement.dataset.theme === '${value}'`, `${value} appearance`);
  await page.waitFor(APPEARANCE_SETTLED, `${value} appearance transitions`);
  await assertBrand(page, value);
}

// The page token is the oracle: both theme-color tags follow the theme on screen.
const BROWSER_BAR = `(() => {
  const page = getComputedStyle(document.documentElement).getPropertyValue('--vk-bg-page').trim();
  const bars = [...document.querySelectorAll('meta[name="theme-color"]')];
  return page && bars.length === 2 && bars.every(bar => bar.content === page);
})()`;

async function assertBrand(page, preference) {
  const theme = preference === 'system'
    ? await page.eval(`matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light'`)
    : preference;
  // The favicon sits on the browser's own tab strip, so an in-app theme never changes it.
  await page.waitFor(`document.querySelector('#vink-favicon').getAttribute('href') === '/pkg/brand/quote-mark-' + (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light') + '.svg' && document.querySelector('#vink-manifest').getAttribute('href') === '/pkg/brand/quote-manifest-${theme}.webmanifest'`, `${theme} head icons`);
  await page.waitFor(BROWSER_BAR, `${theme} browser bar matches the page background`);
  await assertBrandPlacement(page);
  if (await page.eval(`location.pathname === '/'`)) {
    check(await page.eval(`(() => {
      const mark = document.querySelector('#discovery-tools .vk-brand__lockup');
      const style = getComputedStyle(mark), rect = mark.getBoundingClientRect();
      return style.backgroundImage.includes('quote-mark-${theme}.svg') && style.filter === 'none' &&
        rect.width === rect.height && rect.height === 2.25 * parseFloat(getComputedStyle(document.documentElement).fontSize) && mark.parentElement.textContent.trim() === '';
    })()`), `${theme} Explore mark uses the approved artwork once and reserves its ratio before decoding`);
  }
}

async function assertBrandPlacement(page) {
  check(await page.eval(`(() => {
    const brands = document.querySelectorAll('.vk-brand');
    if (document.querySelector('#navigation .vk-ui-rail__brand, .vk-ui-top-bar')) return false;
    if (location.pathname !== '/') return brands.length === 0;
    return brands.length === 1 && brands[0].closest('#explore #discovery-tools') &&
      brands[0].getClientRects().length > 0 && brands[0].getAttribute('href') === '/' &&
      brands[0].getAttribute('aria-label') === 'Vink — trang chủ';
  })()`), 'brand appears once in the Explore tools, links home, and is absent on other routes');
}

async function assertExploreHeader(page, scenario) {
  await page.eval('document.fonts.ready');
  check(await page.eval(`(() => {
    const brand=document.querySelector('#discovery-tools .vk-brand').getBoundingClientRect();
    const toolbar=document.querySelector('.vk-discovery-toolbar').getBoundingClientRect();
    const heading=document.querySelector('#explore-heading h1');
    const search=document.querySelector('#public-search');
    const launcher=document.querySelector('#open-public-search');
    const searchTarget=(search && search.getClientRects().length > 0 ? search : launcher)?.getBoundingClientRect();
    return brand.width>=44 && brand.right<=innerWidth && toolbar.width>0 && toolbar.right<=innerWidth &&
      !!heading && heading.textContent.trim().length>0 && getComputedStyle(heading).display!=='none' &&
      !!searchTarget && searchTarget.width>0 && searchTarget.right<=innerWidth &&
      document.documentElement.scrollWidth<=innerWidth;
  })()`), scenario + ': brand and toolbar hierarchy reflow');
}

async function brandAssets(page) {
  console.log('quote logo asset delivery and decoding:');
  const stylesheet = await page.eval(`document.querySelector('link[rel=stylesheet]').getAttribute('href')`);
  check(stylesheet === '/pkg/vink.css?brand=quote', 'brand migration uses a fresh stylesheet cache key');
  const cssResponse = await fetch(`${args.base}${stylesheet}`);
  const css = await cssResponse.text();
  check(cssResponse.ok && cssResponse.headers.get('content-type')?.startsWith('text/css') && css.includes('brand/quote-mark-light.svg') && !css.includes('brand/vpen-r1-') && !css.includes('brand/style6-'), 'versioned CSS resolves the quote artwork without historical asset URLs');
  for (const theme of ['light', 'dark']) {
    const svg = `/pkg/brand/quote-mark-${theme}.svg`;
    const mark = await fetch(`${args.base}${svg}`);
    check(mark.ok && mark.headers.get('content-type')?.startsWith('image/svg+xml'), `${theme} SVG is served as an image`);
    check(await page.eval(`(async () => { const image = new Image(); image.src = '${svg}'; await image.decode(); return image.naturalWidth > 0; })()`), `${theme} selected SVG decodes`);
    const response = await fetch(`${args.base}/pkg/brand/quote-manifest-${theme}.webmanifest`);
    const manifest = await response.json();
    check(response.ok && response.headers.get('content-type')?.includes('manifest') && manifest.id === '/' &&
      manifest.icons.every(icon => new URL(icon.src, response.url).pathname.startsWith(icon.purpose === 'maskable' ? '/pkg/brand/quote-tile' : '/pkg/brand/quote-badge')) &&
      ['any', 'maskable'].every(purpose => ['192x192', '512x512'].every(sizes => manifest.icons.some(icon => icon.purpose === purpose && icon.sizes === sizes))) &&
      manifest.icons.every(icon => ['any', 'maskable'].includes(icon.purpose)), `${theme} manifest has stable identity and separate any and maskable quote icons at 192/512`);
    for (const icon of manifest.icons) {
      check((await fetch(new URL(icon.src, response.url))).ok, `${theme} manifest icon ${icon.src} exists`);
    }
  }
  for (const size of [96, 192, 512]) {
    const path = `/pkg/brand/quote-badge-${size}.png`;
    const response = await fetch(`${args.base}${path}`);
    check(response.ok && response.headers.get('content-type')?.startsWith('image/png'), `${size}px PNG is served as an image`);
    check(await page.eval(`(async () => {
      const image = new Image(); image.src = '${path}'; await image.decode();
      if (image.naturalWidth !== ${size} || image.naturalHeight !== ${size}) return false;
      const canvas = document.createElement('canvas'); canvas.width = canvas.height = ${size};
      const context = canvas.getContext('2d'); context.drawImage(image, 0, 0);
      const alpha = (x, y) => context.getImageData(x, y, 1, 1).data[3];
      return alpha(0, 0) === 0 && alpha(${size} / 2, ${size} / 2) === 255;
    })()`), `${size}px PNG decodes at the declared size with transparent corners`);
  }
  check(await page.eval(`(() => {
    const links = document.querySelectorAll('link[rel="apple-touch-icon"]');
    return links.length === 1 && links[0].sizes.value === '180x180' && links[0].getAttribute('href') === '/pkg/brand/quote-tile-180.png' &&
      !document.querySelector('link[rel="preload"][href*="quote-tile"]');
  })()`), 'one apple-touch-icon is declared and no install icon is preloaded');
  for (const size of [180, 192, 512]) {
    const path = `/pkg/brand/quote-tile-${size}.png`;
    const response = await fetch(`${args.base}${path}`);
    check(response.ok && response.headers.get('content-type')?.startsWith('image/png'), `${size}px install tile is served as an image`);
    check(await page.eval(`(async () => {
      const image = new Image(); image.src = '${path}'; await image.decode();
      if (image.naturalWidth !== ${size} || image.naturalHeight !== ${size}) return false;
      const canvas = document.createElement('canvas'); canvas.width = canvas.height = ${size};
      const context = canvas.getContext('2d'); context.drawImage(image, 0, 0);
      const { data } = context.getImageData(0, 0, ${size}, ${size});
      let marked = 0;
      for (let i = 0; i < data.length; i += 4) {
        if (data[i + 3] !== 255) return false;
        if (data[i] === 0x2B && data[i + 1] === 0x10 && data[i + 2] === 0x50) continue;
        marked += 1;
        const x = (i / 4) % ${size} + .5 - ${size} / 2, y = Math.floor(i / 4 / ${size}) + .5 - ${size} / 2;
        if (Math.hypot(x, y) > ${size} * .4) return false;
      }
      return marked > 0;
    })()`), `${size}px install tile is opaque to its corners and keeps the mark inside the maskable safe zone`);
  }
  for (const legacy of ['quote-favicon.svg', 'style6-favicon.svg', 'style6-mark-light.svg', 'style6-mark-light-96.png', 'vpen-r1-favicon.svg', 'favicon.svg', 'vink-mark-light.svg', 'vink-mark-dark-compact.svg', 'vink-light-192.png']) {
    check((await fetch(`${args.base}/pkg/brand/${legacy}`)).status === 404, `historical ${legacy} is not served`);
  }
  check(await page.eval(`(async () => {
    const xml = new DOMParser();
    const svg = async name => xml.parseFromString(await (await fetch('/pkg/brand/' + name)).text(), 'image/svg+xml');
    const paths = (doc, attribute) => [...doc.querySelectorAll('path')].map(path => path.getAttribute(attribute));
    const same = (left, right) => left.length === 2 && left.every((value, i) => value === right[i]);
    const mono = await svg('quote-mark-mono.svg');
    if (!same(paths(mono, 'fill'), ['currentColor', 'currentColor'])) return false;
    for (const [theme, fills] of [['light', ['#4F2C93', '#C4166A']], ['dark', ['#E3D2FF', '#FF6FAE']]]) {
      const mark = await svg('quote-mark-' + theme + '.svg');
      if (!same(paths(mark, 'fill'), fills) || !same(paths(mark, 'd'), paths(mono, 'd'))) return false;
    }
    for (const name of ['quote-badge.svg', 'quote-tile.svg']) {
      const badge = await svg(name);
      if (badge.querySelector('rect')?.getAttribute('fill') !== '#2B1050' || !same(paths(badge, 'fill'), ['#F0E3FF', '#FF6FAE'])) return false;
    }
    return same(paths(await svg('quote-badge.svg'), 'd'), paths(mono, 'd')) &&
      same(paths(await svg('quote-tile.svg'), 'd'), paths(mono, 'd'));
  })()`), 'marks, badge and tile share one shape, and each surface keeps its approved colours');
  // Suppress both hydration assets to inspect the real server document with CSS +
  // appearance bootstrap. Leaving the WASM preload active while its JS consumer is
  // blocked strands an unconsumed fetch across these rapid navigations, stalling
  // the next document's same-URL fetch even after its DOM has finished loading.
  // Restore both assets before the unchanged hydration/interaction assertions.
  // Leptos's hydration script does not catch its `import()`, so each blocked document reports
  // exactly that rejected import; account for those here and keep any other error.
  const blockedImport = `TypeError: Failed to fetch dynamically imported module: ${args.base}/pkg/vink.js`;
  const errorsBefore = page.errors.length;
  await page.send('Network.setBlockedURLs', { urls: [`${args.base}/pkg/vink.js*`, `${args.base}/pkg/vink_bg.wasm*`] });
  for (const [theme, system] of [['light', 'light'], ['dark', 'light'], ['system', 'dark'], ['system', 'light']]) {
    await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: system }] });
    await page.eval(theme === 'system' ? `localStorage.removeItem('vink.ui.theme')` : `localStorage.setItem('vink.ui.theme', '${theme}')`);
    const errors = page.errors.length;
    await page.goto(`${args.base}/`);
    await page.waitForErrors(errors + 1);
    check(await page.eval(`document.documentElement.dataset.hydrated !== 'true' &&
      !document.documentElement.hasAttribute('data-theme')`),
    `stored ${theme}/OS ${system}: bootstrap follows the OS before session confirmation`);
    await assertBrand(page, 'system');
    await assertExploreHeader(page, `stored ${theme}/OS ${system} before hydration`);
    await page.capture(`brand-before-hydration-${theme}${theme === 'system' ? '-' + system : ''}`);
  }
  await page.send('Network.setBlockedURLs', { urls: [] });
  const blocked = page.errors.splice(errorsBefore);
  const onlyBlocked = blocked.length === 4 && blocked.every((e) => e === blockedImport);
  check(onlyBlocked, `the blocked bundle caused only its four rejected hydration imports${onlyBlocked ? '' : `: ${JSON.stringify(blocked)}`}`);
  await page.eval(`localStorage.removeItem('vink.ui.theme')`);
  await page.goto(`${args.base}/`);
  await page.waitFor(`document.documentElement.dataset.hydrated === 'true'`, 'hydration restored after brand bootstrap check');
  await page.send('Emulation.setEmulatedMedia', {features: [LIGHT_SYSTEM, {name: 'forced-colors', value: 'active'}]});
  check(await page.eval(`(() => {
    const s = getComputedStyle(document.querySelector('.vk-brand__lockup'));
    return s.maskImage.includes('quote-mark-mono.svg') && s.backgroundImage === 'none' &&
      s.backgroundColor !== 'rgba(0, 0, 0, 0)';
  })()`), 'forced colors renders the selected mono mark as a system-color mask');
  await page.capture('brand-forced-colors');
  await page.send('Emulation.setEmulatedMedia', {features: [LIGHT_SYSTEM]});
}

async function textContrast(page, theme, surface = 'shell', targets) {
  const selectors = targets ?? (surface.startsWith('editor-') ? (() => {
    const list = ['.vk-editor-heading__back', '[data-testid=save-status]', '#editor-work-actions-toggle', '#work-options-toggle', '#editor-body-label', '#editor-body-hint', '[data-testid=editor-body]'];
    if (surface === 'editor-dirty' || surface === 'editor-saving' || surface === 'editor-failed') list.push('#save');
    if (surface === 'editor-conflict') list.push('#save-recovery-jump');
    return list;
  })() : {
    outline: ['#editor-tab-outline', '.vk-editor-outline__item--title', '#editor-panel-outline [aria-current="location"] button'],
    desk: ['.vk-desk-prompt__text', '.vk-desk-prompt__cta', '.vk-draft-row__title', '.vk-draft-row .vk-draft-meta', '.vk-draft-search input', '#draft-sort-trigger', '#draft-status-trigger', '#draft-scope'],
    explore: ['#explore-heading h1', '#open-tag-filters', '.vk-public-row__eyebrow', '.vk-feed-date', '.vk-public-row__title', '.vk-public-row__byline .vk-ui-byline__name', '.vk-public-row__byline .vk-ui-avatar', '.vk-public-row__excerpt', '.vk-public-scope'],
    filter: ['#modal-tag-form legend', '#modal-tag-form a'],
    empty: ['.vk-empty-state__message', '.vk-empty-state__actions .vk-ui-button'],
    'desk-empty': ['.vk-empty-state__message', '#create-draft .vk-desk-prompt__cta-label'],
    reader: ['#reader-return', '#reader-header h1', '#reader-header .vk-ui-byline__name', '#reader-header .vk-work-byline__date', '.vk-reader .vk-document[data-format="markdown"] p'],
    me: ['#account-settings-title', '#profile-privacy-link', '.vk-appearance-row .vk-account-setting-label', '#page-theme-trigger', '#page-text-trigger', '#page-rail-trigger'],
  }[surface] ?? ['#navigation-toggle', '#navigation-primary a', RAIL_ME]);
  const pairs = await page.eval(`(() => {
    const rgb = value => value.match(/[\\d.]+/g).map(Number);
    const luminance = color => rgb(color).slice(0, 3).map(v => v / 255).map(v => v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4).reduce((sum, v, i) => sum + v * [0.2126, 0.7152, 0.0722][i], 0);
    const background = el => {
      for (; el; el = el.parentElement) {
        const color = getComputedStyle(el).backgroundColor;
        const alpha = rgb(color)[3] ?? 1;
        if (alpha === 1) return color;
        if (alpha !== 0) throw new Error('contrast requires alpha composition');
      }
      throw new Error('missing opaque background');
    };
    return ${JSON.stringify(selectors)}.flatMap(selector => {
      const el = document.querySelector(selector);
      if (!el) throw new Error('missing contrast target: ' + selector);
      if (el.dataset.state === 'disabled') return { selector, exempt: 'disabled control' };
      const foreground = getComputedStyle(el).color;
      const bg = background(el);
      const [a, b] = [luminance(foreground), luminance(bg)].sort((a, b) => b - a);
      const pair = { selector, foreground, background: bg, ratio: (a + 0.05) / (b + 0.05) };
      if (el.type !== 'search') return [pair];
      const placeholder = getComputedStyle(el, '::placeholder').color;
      const [p, q] = [luminance(placeholder), luminance(bg)].sort((a,b)=>b-a);
      return [pair, { selector: selector+'::placeholder', foreground: placeholder, background: bg, ratio: (p+0.05)/(q+0.05) }];
    });
  })()`);
  writeFileSync(join(dirname(args.state), `${surface}-contrast-${theme}.json`), JSON.stringify(pairs, null, 2));
  check(pairs.every(p => p.exempt || p.ratio >= 4.5), `${theme} ${surface} text contrast >= 4.5 (min ${Math.min(...pairs.filter(p => !p.exempt).map(p => p.ratio)).toFixed(2)}; disabled controls exempt)`);
}

// Check the same column on both screens, excluding the reserved scrollbar gutter.
function accountLayoutGeometry(context, hub, scenario) {
  const m = context.mePanel, near = (a, b) => Math.abs(a - b) <= 1;
  check(Boolean(m), `${scenario}: appearance geometry is present`);
  const column = parseFloat(m.pageColumn) * parseFloat(context.fontSize);
  const identity = hub.mePanel;
  check(near(m.surface.width, Math.min(m.main.contentWidth, column)) && near(m.surface.x, identity.surface.x) &&
    near(m.surface.width, identity.surface.width),
    `${scenario}: Tài khoản and Cài đặt share one page column and both edges`);
  check(near(m.surface.x - m.main.contentLeft, (m.main.contentWidth - m.surface.width) / 2),
    `${scenario}: the account column is centred`);
  check([identity.account, identity.identity].every(r => r && near(r.x, identity.surface.contentLeft) && near(r.width, identity.surface.contentWidth)),
    `${scenario}: account and identity share the surface axis and column measure`);
  check(identity.heading && identity.accountLabel && near(identity.heading.x, identity.accountLabel.x) && near(identity.heading.y, identity.accountLabel.y) &&
    near(identity.identity.y, identity.account.y) && near(identity.account.y, identity.surface.contentTop),
    `${scenario}: the title is inside the first account card`);
  check(identity.accountLabel.scrollWidth <= identity.accountLabel.clientWidth + 1 &&
    identity.avatar?.width === 64 && identity.avatar?.height === 64 && !identity.hasIllustration,
    `${scenario}: the account name fits beside the prominent avatar without reserved artwork`);
  if (context.width < 760) {
    check([m, identity].every(({main, surface}) => near(main.x, 0) && near(surface.x, 16) && near(surface.width, main.width - 32)),
      `${scenario}: narrow Tôi keeps one 16px gutter on both sides`);
  }
  const { preferences: p } = m;
  check(near(p.surface.width, m.surface.width) && p.rows.length === (context.width < 760 ? 2 : 3) &&
    p.rows.every(({ row, before, divider }) => near(row.x, p.surface.x) && near(row.width, p.surface.width) &&
      divider === 0 && (before === null || near(before, 2))),
    `${scenario}: preference rows fill the group, 2px apart and without dividers`);
  if (context.fontSize === '16px') {
    check(p.rows.every(({ row }) => near(row.height, 52)), `${scenario}: a preference takes one 52px row at 100%`);
  }
}

async function chooseTextSize(page, scale) {
  await chooseAppearance(page, 'text', scale);
  await page.waitFor(`getComputedStyle(document.documentElement).fontSize === '${16 * scale / 100}px' && ${APPEARANCE_SETTLED}`,
    `applies ${scale}% text`);
}

async function appearanceFocusContrast(page, scenario) {
  await page.eval(`Promise.all(document.getAnimations().filter(a=>Number.isFinite(a.effect?.getComputedTiming().endTime)).map(a=>a.finished.catch(()=>{})))`);
  const contrast = await page.eval(`(() => {
    const button=document.activeElement, s=getComputedStyle(button,'::after'), row=getComputedStyle(button.closest('.vk-appearance-row'));
    const luminance=color=>color.match(/[\\d.]+/g).slice(0,3).map(n=>{const v=Number(n)/255; return v<=0.04045?v/12.92:((v+0.055)/1.055)**2.4;}).reduce((sum,v,i)=>sum+v*[0.2126,0.7152,0.0722][i],0);
    const a=luminance(s.outlineColor), b=luminance(row.backgroundColor);
    return {ratio:(Math.max(a,b)+0.05)/(Math.min(a,b)+0.05), visible:button.id==='page-theme-trigger' && button.matches(':focus-visible') &&
      s.opacity==='1' && s.outlineStyle==='solid' && parseFloat(s.outlineWidth)>=2};
  })()`);
  check(contrast.visible && contrast.ratio>=3, `${scenario}: the focus ring around the whole row contrasts >=3:1 (${contrast.ratio.toFixed(2)})`);
}

async function preferenceSurfaces(page) {
  console.log('shared appearance surfaces and native build disclosure:');
  for (const theme of ['light', 'dark']) {
    await page.viewport(390, 844);
    await chooseTheme(page, theme);
    await page.eval(`document.querySelector('#page-text-trigger').focus()`);
    await page.key('Tab', 8);
    await appearanceFocusContrast(page, theme);
    await page.capture(`r22-me-${theme}-selected-focus`);
    check(await appearanceRows(page), `${theme}: each preference is one row with its current value`);
    await page.click('#library-back');
    await page.waitFor(`document.querySelector('#account-session')?.dataset.standing === 'active' &&
      document.querySelector('#page-account .vk-account-hero [data-kind=account]')?.dataset.initials === 'TT'`,
    'confirmed Active account shows the real avatar initials');
    check(await page.eval(`document.querySelectorAll('#build-info').length === 0 &&
      document.querySelectorAll('main h1').length === 1 &&
      document.querySelector('#me').firstElementChild.id === 'page-account' &&
      document.querySelector('#page-account').firstElementChild.classList.contains('vk-account-hero') &&
      document.querySelector('#page-account .vk-account-status h1.vk-ui-type-title.vk-ui-identity-name')?.textContent === 'Tác giả mẫu (dữ liệu phát triển)' &&
      getComputedStyle(document.querySelector('#me-title')).webkitLineClamp === '2' &&
      !document.querySelector('#page-account .vk-account-illustration')`),
      `${theme}: truthful account without prototype footer banner`);
  }

  await page.send('Network.setBlockedURLs', { urls: [`${args.base}/pkg/vink.js*`, `${args.base}/pkg/vink_bg.wasm*`] });
  await page.send('Emulation.setScriptExecutionDisabled', { value: true });
  const errorsBefore = page.errors.length;
  try {
    await page.goto(`${args.base}/me`);
    check(await page.eval(`document.documentElement.dataset.hydrated !== 'true' &&
      document.querySelector('#page-account #me-title')?.textContent === 'Tài khoản' &&
      document.querySelector('#account-session[data-standing="unknown"] .vk-pending-read[role="status"]')?.textContent.includes('Đang kiểm tra phiên…') &&
      !document.querySelector('#page-account :is(.vk-account-hero, .vk-account-avatar, [data-initials])')`),
    '#848 no-JS SSR /me exposes a neutral loading status and generic heading');
    check(await page.eval(`!document.querySelector('#build-info, #page-appearance, #auth-appearance, #account-email, #account-settings-title') &&
      !document.querySelector('#page-account').textContent.includes('Tác giả mẫu (dữ liệu phát triển)')`),
    'no-JS SSR /me omits private account details and appearance controls');
  } finally {
    await page.send('Emulation.setScriptExecutionDisabled', { value: false });
    await page.send('Network.setBlockedURLs', { urls: [] });
    const blocked = page.errors.splice(errorsBefore);
    check(blocked.every(error => /Failed to fetch dynamically imported module|Importing a module script failed|ERR_BLOCKED_BY_CLIENT/.test(error)), 'no-JS disclosure check produces only expected blocked imports');
  }
  await page.goto(`${args.base}/me`);
  await page.waitFor(`document.documentElement.dataset.hydrated === 'true'`, 'hydration restored after the native build detail');
}

async function accountAppearance(page) {
  console.log('shared account presentation and /me appearance preferences:');
  await page.viewport(1440);
  await page.goto(`${args.base}/me`);
  await page.waitFor(`document.documentElement.dataset.hydrated === 'true'`, 'canonical Tôi route for the appearance matrix');
  await page.waitFor(`[${JSON.stringify(RAIL_ME)}, '#page-account', '#bottom-navigation a[href="/me"]'].every(selector => {
    const badge = document.querySelector(selector + ' [data-kind=account]');
    return badge?.dataset.initials === 'TT' && !badge.querySelector('[data-icon=person-outline]');
  })`, 'the same current account initials appear on the rail, bottom bar and Tôi');
  check(await page.eval(`fetch('/api/v1/auth/session/account').then(async response => {
    const body = await response.json();
    return response.status === 200 && response.headers.get('cache-control') === 'no-store' &&
      body.display_name === document.querySelector('#me-title').textContent &&
      body.account_kind === 'member' &&
      Object.keys(body).sort().join(',') === 'account_kind,display_name,principal_id';
  })`), 'current account is read from the private session endpoint');
  await waitForPageAccount(page);
  check(await page.eval(`!document.querySelector('#profile-trigger, #navigation-expanded-appearance, #profile-menu, .vk-ui-nav-utility') &&
    document.querySelector('#page-appearance-title')?.textContent === 'Giao diện' &&
    [...document.querySelectorAll('.vk-appearance-row > svg')].map(icon => icon.dataset.icon).join() === 'light-mode-outline,format-size,menu-open'`),
    '/me owns Giao diện while rail/overlays carry no appearance button or modal');
  await railR4Surfaces(page, await page.eval(`matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light'`));
  const { nodes } = await page.send('Accessibility.getFullAXTree');
  const visible = nodes.filter(node => !node.ignored);
  check(['Chế độ màu: Hệ thống', 'Cỡ chữ: Mặc định', 'Thanh điều hướng: Tự động'].every(name =>
    visible.some(node => node.role.value === 'button' && node.name?.value === name &&
      node.properties?.some(prop => prop.name === 'hasPopup' && prop.value.value === 'menu'))),
    'Chrome AX names each preference with its current value and exposes its menu');

  await chooseAppearance(page, 'text', 125);
  await chooseAppearance(page, 'rail', 'compact');
  await page.waitFor(`${appearanceValue('text')} === '125' &&
    ${appearanceValue('rail')} === 'compact' &&
    getComputedStyle(document.documentElement).fontSize === '20px' &&
    ${RAIL_WIDTH} === 96`, '/me updates text size (1.25x -> 20px) and rail immediately');
  await page.reload();
  await page.waitFor(`document.documentElement.dataset.hydrated === 'true' &&
    ${appearanceValue('text')} === '125' &&
    ${appearanceValue('rail')} === 'compact' &&
    getComputedStyle(document.documentElement).fontSize === '20px'`, 'Lớn (125%) and rail choices survive reload');
  await waitForPageAccount(page);
  await chooseAppearance(page, 'text', 100);
  await page.waitFor(`!document.documentElement.dataset.text && getComputedStyle(document.documentElement).fontSize === '16px' &&
    ${appearanceValue('rail')} === 'compact' && ${RAIL_WIDTH} === 96`,
    'Mặc định restores 16px baseline without resetting rail or theme');
  await chooseAppearance(page, 'rail', 'auto');
  await page.waitFor(`!document.documentElement.dataset.text && !document.documentElement.dataset.rail &&
    Object.keys(localStorage).every(key => !/^vink[.]ui[.]member[.].+[.](text|rail)$/.test(key)) &&
    ${RAIL_WIDTH} === 220`, 'Mặc định and Tự động clear overrides');
  await chooseTheme(page, 'system');
  const itemFocused = value => `document.activeElement?.matches('#page-theme [data-key="${value}"]')`;
  const closedOnTrigger = `document.querySelector('#page-theme').hidden && document.activeElement?.id === 'page-theme-trigger'`;
  await page.eval(`document.querySelector('#page-theme-trigger').focus()`);
  await page.key('Enter');
  await page.waitFor(itemFocused('system'), 'Enter opens the theme menu on the current value');
  const menu = (await page.send('Accessibility.getFullAXTree')).nodes.filter(node => !node.ignored && node.role.value === 'menuitemradio');
  check(menu.map(node => node.name?.value).join('|') === 'Hệ thống|Sáng|Tối' && menu.map(node =>
    String(node.properties?.find(prop => prop.name === 'checked')?.value.value)).join('|') === 'true|false|false',
    'Chrome AX exposes the three theme choices and only the current one as checked');
  check(await page.eval(`(() => {
    const list = document.querySelector('#page-theme').getBoundingClientRect(), row = document.querySelector('#page-theme-trigger').getBoundingClientRect();
    return Math.abs(list.right - row.right) <= 1 && (list.top >= row.bottom || list.bottom <= row.top) &&
      list.top >= 0 && list.bottom <= innerHeight && list.left >= 0;
  })()`), 'the theme menu opens next to its value and inside the viewport');
  await page.key('ArrowDown');
  await page.waitFor(itemFocused('light'), 'Arrow moves inside the menu');
  check(await page.eval(`${appearanceValue('theme')} === 'system' && !document.documentElement.dataset.theme`), 'moving through the menu changes nothing yet');
  await page.key('Enter');
  await page.waitFor(`${appearanceValue('theme')} === 'light' && document.documentElement.dataset.theme === 'light' && ${closedOnTrigger}`,
    'Enter applies the choice and returns focus to the row');
  await page.key('Enter');
  await page.waitFor(itemFocused('light'), 'the menu reopens on the new value');
  await page.key('Escape');
  await page.waitFor(`${closedOnTrigger} && ${appearanceValue('theme')} === 'light'`, 'Escape closes the menu without a change');
  for (const value of ['system', 'light', 'dark']) await chooseAppearance(page, 'theme', value);
  check(await page.eval(`document.documentElement.dataset.theme === 'dark' &&
    document.querySelector('.vk-appearance-row[data-preference=theme] > svg').dataset.icon === 'dark-mode-outline'`),
    'successive theme intents settle on the final preference and its icon');

  await page.send('Emulation.setEmulatedMedia', { features: [LIGHT_SYSTEM, { name: 'forced-colors', value: 'active' }, { name: 'prefers-reduced-motion', value: 'reduce' }] });
  await page.eval(`document.querySelector('#page-text-trigger').focus()`);
  await page.key('Tab', 8);
  // CDP media/key acknowledgments do not guarantee style recalculation has settled.
  await page.waitFor(`document.activeElement?.id === 'page-theme-trigger' && document.activeElement.matches(':focus-visible') &&
    parseFloat(getComputedStyle(document.activeElement, '::after').transitionDuration) <= 0.001`,
    'reduced-motion reduces transitions below 1ms', 2000);
  await editorLayoutReady(page);
  await appearanceFocusContrast(page, 'forced-colors');
  await page.capture('appearance-forced-colors-reduced-motion');
  await page.key('Enter');
  await page.waitFor(itemFocused('dark'), 'forced-colors menu opens on the current value');
  check(await page.eval(`(() => {
    const on = document.querySelector('#page-theme [aria-checked=true]'), off = document.querySelector('#page-theme [aria-checked=false]');
    return Boolean(on.querySelector('[data-icon=check]')) && !off.querySelector('[data-icon=check]');
  })()`), 'forced-colors keeps a check on the current value');
  await page.key('Escape');
  await page.send('Emulation.setEmulatedMedia', { features: [LIGHT_SYSTEM] });

  await chooseTheme(page, 'light');
  await chooseAppearance(page, 'text', 125);
  await page.waitFor(`document.documentElement.dataset.text === '125' && getComputedStyle(document.documentElement).fontSize === '20px' && Object.entries(localStorage).some(([key, value]) => /^vink[.]ui[.]member[.].+[.]text$/.test(key) && value === '125')`, 'real Lớn (125%) control applies root font scale 1.25x on /me');
  const meOverflow = evaluateOverflowReport(await page.eval(buildOverflowInspectionScript()));
  check(meOverflow.ok, `AC-03 real-control 125% /me has no unintended overflow (${meOverflow.reasons.join('; ')})`);
  await page.click('.vk-ui-rail a[href="/"]');
  await page.waitFor(`location.pathname === '/' && document.documentElement.dataset.text === '125' && getComputedStyle(document.documentElement).fontSize === '20px'`, '125% preference persists across client route to /');
  await page.waitFor("document.querySelector('#open-tag-filters')", 'catalog exposes Lọc thẻ on the signed-in Explore route');
  const exploreOverflow = evaluateOverflowReport(await page.eval(buildOverflowInspectionScript()));
  check(exploreOverflow.ok, `AC-03 real-control 125% / has no unintended overflow (${exploreOverflow.reasons.join('; ')})`);
  for (const width of [320, 390]) {
    await page.viewport(width);
    await editorLayoutReady(page);
    const layout = await page.eval(`(() => {
      const tools = ['#open-public-search', '#discovery-tools .vk-brand']
        .map(selector => document.querySelector(selector)?.getBoundingClientRect());
      const mid = rect => (rect.top + rect.bottom) / 2;
      return {
        visible: tools.every(rect => rect?.width > 0 && rect.left >= 0 && rect.right <= innerWidth),
        filterVisible: (() => { const r = document.querySelector('#open-tag-filters').getBoundingClientRect(); return r.width >= 48 && r.left >= 0 && r.right <= innerWidth; })(),
        oneRow: tools.every(rect => rect && tools[0] && Math.abs(mid(rect) - mid(tools[0])) <= 2),
        toolRects: tools.map(rect => rect?.toJSON()),
        tabs: [...document.querySelectorAll('.vk-explore-modes a')].map(tab => tab.getBoundingClientRect().height),
        overflow: document.documentElement.scrollWidth - innerWidth,
      };
    })()`);
    check(layout.visible && layout.oneRow && layout.filterVisible && layout.tabs.length >= 2 &&
      layout.tabs.every(height => height >= 48) && layout.overflow <= 0,
      `AC-07 ${width}px at Lớn 125% keeps the search and logo in one row with a reachable filter and every mode reachable (${JSON.stringify(layout)})`);
  }
  await page.viewport(1440);
  await page.click('.vk-ui-rail a[href="/desk"]');
  await page.waitFor(`location.pathname === '/desk' && document.querySelector('#create-draft') && document.documentElement.dataset.text === '125' && getComputedStyle(document.documentElement).fontSize === '20px'`, '125% preference persists across client route to /desk');
  await page.reload();
  await page.waitFor(`document.documentElement.dataset.hydrated === 'true' && document.documentElement.dataset.text === '125' && getComputedStyle(document.documentElement).fontSize === '20px'`, '125% preference survives reload on /desk');
  await page.goto(`${args.base}/w/${SAMPLE_WORK}/mau-mua-tren-pho-cu`);
  await page.waitFor(`document.documentElement.dataset.hydrated === 'true' && document.documentElement.dataset.text === '125' && getComputedStyle(document.documentElement).fontSize === '20px'`, '125% preference persists to reader route');
  await page.click(RAIL_ME);
  await page.waitFor(`location.pathname === '/me' && document.documentElement.dataset.text === '125' && getComputedStyle(document.documentElement).fontSize === '20px'`, 'returning to /me preserves Lớn (125%)');
  await waitForPageAccount(page);
  check(await page.eval(`${appearanceValue('text')} === '125' && document.querySelector('#page-text-trigger').textContent.includes('Lớn')`),
    '/me preserves the Lớn value after multi-route persistence and reload');
  const meAx = await page.send('Accessibility.getFullAXTree');
  check(meAx.nodes.some(node => !node.ignored && node.role?.value === 'button' && node.name?.value === 'Cỡ chữ: Lớn'),
    'Chrome AX exposes Lớn as the current text size after multi-route persistence and reload');
  await page.capture('appearance-control-125-me', {
    scenario: 'AC-03-app-appearance-control',
    state: 'text-125-route-persisted',
    textScaleLane: 'app-appearance-control',
    requestedScene: { width: 1440, height: 900, scale: 125, theme: 'light' },
    requiredTargets: ['#account-settings-title', '#page-text-trigger'],
    boundary: 'real-local-postgresql-with-fixture-identity',
  });
  await chooseAppearance(page, 'text', 100);
  await page.waitFor(`!document.documentElement.dataset.text && getComputedStyle(document.documentElement).fontSize === '16px' &&
    Object.keys(localStorage).every(key => !/^vink[.]ui[.]member[.].+[.]text$/.test(key)) && document.documentElement.dataset.theme === 'light'`, 'restoring Mặc định via /me clears text scale while keeping theme');
  await chooseTheme(page, 'system');
  EVIDENCE_STATE.lanes.appAppearanceControl = 'PASS';
  await page.viewport(1440);
  await page.goto(`${args.base}/me`);
  await page.waitFor(`document.documentElement.dataset.hydrated === 'true'`, 'canonical Me restored');
}

// Fragment history still belongs to active shell overlays (the Medium modal rail); with no overlay
// it remains an ordinary in-page traversal and must not ask the dirty editor's leave guard.
async function shellFragmentHistory(page) {
  await page.viewport(768);
  await page.goto(`${args.base}/desk`);
  await page.waitFor(`document.documentElement.dataset.hydrated === 'true'`, 'fragment history hydration');
  await page.eval(`location.hash = 'shell-fragment'`);
  await page.waitFor(`location.hash === '#shell-fragment'`, 'fragment history entry');
  await sleep(100);
  await page.click('#navigation-toggle');
  await page.waitFor(RAIL_MODAL_OPEN, 'Medium rail opens for fragment Back check');
  await page.capture('768-fragment-overlay-before-back');
  await page.eval(`history.back()`);
  await page.waitFor(`!${RAIL_MODAL_OPEN}`, 'fragment Back closes Medium rail modal');
  await sleep(100);
  check(await page.eval(`location.pathname === '/desk' && location.hash === '#shell-fragment' && document.activeElement?.id === 'navigation-toggle'`), 'fragment Back closes the modal rail, retains the current URL and restores toggle focus');
  await page.capture('768-fragment-overlay-after-back');
  await page.eval(`history.back()`);
  await page.waitFor(`location.hash === ''`, 'next Back traverses the fragment');
  await page.eval(`history.forward()`);
  await page.waitFor(`location.hash === '#shell-fragment'`, 'Forward traverses the fragment without an overlay');
  check(await page.eval(`location.pathname === '/desk' && !${RAIL_MODAL_OPEN}`), 'plain fragment Back/Forward leaves the route and modal rail unchanged');
  await page.eval(`history.back()`);
  await page.waitFor(`location.hash === ''`, 'prepare fragment Forward with modal rail');
  await page.click('#navigation-toggle');
  await page.waitFor(RAIL_MODAL_OPEN, 'Medium rail opens for fragment Forward check');
  await page.eval(`history.forward()`);
  await page.waitFor(`!${RAIL_MODAL_OPEN}`, 'fragment Forward closes Medium rail modal');
  await sleep(100);
  check(await page.eval(`location.pathname === '/desk' && location.hash === '' && document.activeElement?.id === 'navigation-toggle'`), 'fragment Forward also closes the modal rail before changing the current URL');

  await page.viewport(768, 360);
  await page.eval(`document.documentElement.style.fontSize = '200%'; location.hash = 'shell-scroll'`);
  await sleep(100);
  await page.eval(`scrollTo(0, 500)`);
  const scroll = await page.eval(`scrollY`);
  check(scroll > 0, 'fragment scroll probe starts below the top of the page');
  await page.click('#navigation-toggle');
  await page.waitFor(RAIL_MODAL_OPEN, 'Medium rail opens for scrolled fragment Back check');
  await page.eval(`history.back()`);
  await page.waitFor(`!${RAIL_MODAL_OPEN}`, 'scrolled fragment Back closes Medium rail modal');
  await page.eval(`new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))`);
  check(await page.eval(`scrollY === ${scroll} && location.hash === '#shell-scroll' && document.activeElement?.id === 'navigation-toggle'`), 'held fragment Back preserves nonzero page scroll after native history restoration');
  await page.capture('768x360-fragment-scroll-text200');
  await page.eval(`document.documentElement.style.fontSize = ''; scrollTo(0, 0)`);
  await page.viewport(1440);
}

async function accountNavigationGeometry(page, selector, labelVisible, scenario) {
  const account = await page.eval(`(() => {
    const link = document.querySelector(${JSON.stringify(selector)});
    const avatar = link.querySelector('[data-kind="account"]');
    const label = link.querySelector('.vk-ui-nav-item__label');
    const rect = avatar?.getBoundingClientRect();
    return { width: rect?.width, height: rect?.height,
      radius: avatar && parseFloat(getComputedStyle(avatar).borderTopLeftRadius),
      label: label.textContent, labelVisible: label.getClientRects().length > 0,
      oneLine: label.getClientRects().length > 0 && label.getBoundingClientRect().height <= parseFloat(getComputedStyle(label).lineHeight) + 1 &&
        label.getBoundingClientRect().right <= link.getBoundingClientRect().right + 1,
      href: link.getAttribute('href') };
  })()`);
  const expected = await accountExpectation(page, 'Tài khoản');
  check(account.width === 32 && account.height === 32 && account.radius >= 16 &&
    account.label === expected.visible && account.labelVisible === labelVisible && account.href === '/me' &&
    (!labelVisible || account.oneLine),
  `${scenario}: 32px circular account avatar and expected /me label (${JSON.stringify(account)})`);
}

/** Only the current route uses the filled glyph. The member avatar replaces the account glyph. */
async function assertNavIcons(page, scope, activeDestination, { guest = false, label }) {
  const report = await page.eval(`(() => {
    const root = document.querySelector(${JSON.stringify(scope)});
    if (!root) return { present: false };
    const inspect = key => {
      const link = root.querySelector('a[data-destination=' + JSON.stringify(key) + ']');
      const svg = link?.querySelector('svg[data-icon]');
      const path = svg?.querySelector('path:not([fill=none])') ?? [...(svg?.querySelectorAll('path') ?? [])].at(-1);
      return {
        present: Boolean(link),
        current: link?.getAttribute('aria-current') === 'page',
        icon: svg?.getAttribute('data-icon') ?? null,
        path: path?.getAttribute('d') ?? null,
        avatar: Boolean(link?.querySelector('[data-kind="account"]')),
      };
    };
    const signInOpen = Boolean(document.querySelector('meta[name=vink-sign-in]'));
    return { present: true, signInOpen, explore: inspect('explore'), desk: inspect('desk'), me: inspect('me') };
  })()`);
  const wantExplore = activeDestination === 'explore' ? 'explore' : 'explore-outline';
  const wantDesk = activeDestination === 'desk' ? 'edit' : 'edit-outline';
  const wantMe = report.signInOpen ? 'login' : activeDestination === 'me' ? 'person' : 'person-outline';
  const meOk = guest === true
    ? report.me?.icon === wantMe && Boolean(report.me?.path)
    : guest === false
      ? Boolean(report.me?.avatar)
      : (report.me?.icon === wantMe && Boolean(report.me?.path)) || Boolean(report.me?.avatar);
  check(report.present &&
    report.explore?.present && report.desk?.present && report.me?.present &&
    report.explore.current === (activeDestination === 'explore') &&
    report.desk.current === (activeDestination === 'desk') &&
    report.me.current === (activeDestination === 'me') &&
    report.explore.icon === wantExplore && Boolean(report.explore.path) &&
    report.desk.icon === wantDesk && Boolean(report.desk.path) &&
    meOk,
  `#427 AC-04 ${label}: filled current and outlined inactive destinations (${JSON.stringify(report)})`);
  return report;
}

async function railReview(page) {
  const cases = [
    [1440, 900, 100, 'light', 220], [1440, 900, 100, 'light', 96],
    [1440, 900, 100, 'dark', 220], [1440, 900, 100, 'dark', 96],
    [1440, 900, 150, 'light', 220], [1440, 900, 150, 'dark', 220],
    [1024, 900, 200, 'light', 96], [1440, 900, 200, 'light', 220],
    [834, 360, 100, 'light', 96], [834, 360, 200, 'light', 96],
  ];
  for (const [width, height, scale, theme, railWidth] of cases) {
    await page.viewport(width, height);
    if ((await page.eval(RAIL_WIDTH)) !== railWidth) await page.click('#navigation-toggle');
    await page.waitFor(`${RAIL_WIDTH} === ${railWidth}`, 'rail toggle settles before geometry overrides');
    await page.eval(`document.documentElement.dataset.theme = '${theme}';
      delete document.documentElement.dataset.text;
      document.documentElement.style.fontSize = '${scale}%';`);
    await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: width - 10, y: 10 });
    await page.eval(`document.activeElement?.blur(); document.querySelector('#navigation').scrollTop = 0`);
    const name = `rail-r1-${width}x${height}-${railWidth}-${theme}-text${scale}`;
    await assertExploreHeader(page, name);
    await page.waitFor(APPEARANCE_SETTLED, `${name}: rail state-layer transitions settle`);
    await page.waitFor(`document.querySelector(${JSON.stringify(RAIL_ME + ' [data-kind="account"]')})`, `${name}: account ready`);
    await accountNavigationGeometry(page, RAIL_ME, railWidth === 220, name);
    await assertNavIcons(page, '#navigation', 'explore', { guest: false, label: name });
    const railNav = await page.eval(buildNavInspectionScript('#navigation'));
    check(railNav.present && railNav.items.filter(item => item.href).length === 3 &&
      railNav.items.length === 3 &&
      (await page.eval(`!document.querySelector('#profile-trigger, #navigation .vk-ui-nav-utility')`)),
      `${name}: #navigation renders only the three destination links with no Giao diện utility`);
    const baseLabel = railNav.items[0];
    check(railNav.items.every(item => item.wordsIntact && item.lineCount <= 2 && (item.labelTruncates || item.labelScrollWidth <= item.labelClientWidth + 1) &&
      item.labelFont === baseLabel?.labelFont && item.labelLineHeight === baseLabel?.labelLineHeight),
      `${name}: rail nav labels keep Vietnamese words intact, consistent font, and <= 2 lines`);
    const axProfile = await collectElementAccessibility(page, RAIL_ME);
    const axProfileEval = evaluateAccessibleElement(axProfile, { role: 'link', name: (await accountExpectation(page, 'Tài khoản')).name, excludeSubstrings: ['TT', '•'] });
    check(axProfileEval.ok, `${name}: account link AX exposes the member name and 'Tài khoản' without decorative badges (${axProfileEval.reasons.join('; ')})`);
    const railOverflow = evaluateOverflowReport(await page.eval(buildOverflowInspectionScript({ containers: ['#navigation'] })));
    check(railOverflow.ok, `${name}: rail and page have no unintended/hidden horizontal overflow (${railOverflow.reasons.join('; ')})`);
    check(await page.eval(`(() => {
      const rows = [...document.querySelectorAll('#explore .vk-public-row')];
      return rows.length > 0 && rows.every(row => row.scrollWidth <= row.clientWidth + 1);
    })()`), `${name}: each work link stays within its discovery row`);
    check(await page.eval(`(() => {
      const active = document.querySelector('#navigation a[aria-current=page]');
      const toggle = document.querySelector('#navigation-toggle');
      const indicator = active.querySelector('.vk-ui-nav-item__indicator');
      const label = active.querySelector('.vk-ui-nav-item__label');
      const item = getComputedStyle(active), pill = getComputedStyle(indicator);
      const r = indicator.getBoundingClientRect(), text = label.getBoundingClientRect();
      // R4.2 (#403): semi-square rail item (16), toggle (14) and vertical indicator (12).
      if (item.borderRadius !== '16px' || getComputedStyle(toggle).borderRadius !== '14px') return false;
      if (item.flexDirection === 'row') return active.getBoundingClientRect().height >= 56 && pill.display === 'contents';
      return r.width === 56 && r.height === 32 && pill.borderRadius === '12px' && text.top - r.bottom >= 4 &&
        item.backgroundColor === 'rgba(0, 0, 0, 0)' && pill.backgroundColor !== 'rgba(0, 0, 0, 0)';
    })()`), `${name}: active indicator follows rail orientation and controls keep their own radii`);
    await page.capture(name, {
      scenario: 'rail-r1',
      requestedScene: { width, height, scale, theme },
      textScaleLane: 'dom-override-geometry-only',
      requiredTargets: ['#navigation', '#navigation-toggle', RAIL_ME],
      railNav: { itemCount: railNav.items.length, fonts: railNav.items.map(i => i.labelFont), lineCounts: railNav.items.map(i => i.lineCount) },
      profileAx: axProfile.ax,
    });
    check(await page.eval(`(() => {
      const rail = document.querySelector('#navigation'), toggle = document.querySelector('#navigation-toggle');
      const centerX = rect => rect.left + rect.width / 2;
      const r = toggle.getBoundingClientRect();
      const glyph = [...toggle.querySelectorAll('svg')].find(icon => icon.getClientRects().length).getBoundingClientRect();
      const navIcons = [...rail.querySelectorAll('.vk-ui-nav-item .vk-ui-icon')];
      const aligned = navIcons.length === 3 && navIcons.every(icon =>
        Math.abs(centerX(glyph) - centerX(icon.getBoundingClientRect())) <= 1);
      const wordsFit = [...rail.querySelectorAll('.vk-ui-nav-item__label')].filter(label => label.getClientRects().length).every(label =>
        [...label.textContent.matchAll(/\\S+/g)].every(word => {
          const range = document.createRange();
          range.setStart(label.firstChild, word.index);
          range.setEnd(label.firstChild, word.index + word[0].length);
          // Chrome can split an ellipsized word into several fragments on one line.
          return new Set([...range.getClientRects()].map(rect => Math.round(rect.top))).size === 1;
        }));
      return location.pathname === '/' && rail.firstElementChild === toggle &&
        rail.getBoundingClientRect().width === ${railWidth} && r.width >= 48 && r.height >= 48 &&
        aligned && glyph.width < navIcons[0].getBoundingClientRect().width && rail.scrollWidth <= rail.clientWidth &&
        document.documentElement.scrollWidth <= innerWidth && wordsFit &&
        document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2)?.closest('button') === toggle;
    })()`), `${name}: toggle is first, icon axes align, target is reachable and words fit`);
    if (height === 360) {
      await page.eval(`document.querySelector('.vk-ui-skip-link').focus()`);
      await page.key('Tab');
      check(await page.eval(`(() => {
        const tip = document.querySelector('#navigation-tooltip');
        const r = tip.getBoundingClientRect(), toggle = document.querySelector('#navigation-toggle').getBoundingClientRect();
        const first = document.querySelector('#navigation-primary a').getBoundingClientRect();
        const overlaps = (a, b) => a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
        return document.activeElement?.id === 'navigation-toggle' && !tip.hidden &&
          r.left >= toggle.right && r.top < toggle.bottom && r.bottom > toggle.top && !overlaps(r, first) &&
          r.top >= 0 && r.bottom <= innerHeight && r.right <= innerWidth;
      })()`), `${name}: the focus tooltip sits right of the toggle and clears the first destination (#403)`);
      await page.capture(`${name}-tooltip`, {
        scenario: 'rail-r1-tooltip',
        requestedScene: { width, height, scale, theme },
        textScaleLane: 'dom-override-geometry-only',
        requiredTargets: ['#navigation', '#navigation-tooltip'],
      });
      await page.key('Escape');
      for (let i = 0; i < 3; i++) await page.key('Tab');
      check(await page.eval(`(() => {
        const link = document.querySelector(${JSON.stringify(RAIL_ME)}), r = link.getBoundingClientRect();
        return document.activeElement === link && r.top >= 0 && r.bottom <= innerHeight;
      })()`), `${name}: Tab reaches and reveals Tôi at the foot`);
      await page.capture(`${name}-account`, {
        scenario: 'rail-r1-account',
        requestedScene: { width, height, scale, theme },
        textScaleLane: 'dom-override-geometry-only',
        requiredTargets: ['#navigation', RAIL_ME],
      });
    }
  }
  await page.viewport(1440);
  await page.eval(`delete document.documentElement.dataset.text; document.documentElement.style.fontSize = ''`);
  await page.reload();
}

async function mediumRail(page) {
  await page.viewport(768, 1024);
  const toggle = '#navigation-toggle';
  const modal = '#navigation-expanded-toggle';
  await page.waitFor(`(() => {
    const control = document.querySelector('#navigation-toggle');
    return ${RAIL_WIDTH} === 96 && control.getAttribute('aria-expanded') === 'false' &&
      control.getAttribute('aria-label') === 'Mở rộng điều hướng' &&
      control.getAttribute('aria-controls') === 'navigation-modal' &&
      control.getAttribute('aria-haspopup') === 'dialog';
  })()`, 'Medium rail exposes its actual collapsed state');
  await page.eval(`window.__mediumRailMain = document.querySelector('#noi-dung');`);
  const mainRect = () => page.eval(`document.querySelector('#noi-dung').getBoundingClientRect().toJSON()`);
  const before = await mainRect();
  const storedRail = `JSON.stringify(Object.entries(localStorage).filter(([key]) => /^vink[.]ui[.]member[.].+[.]rail$/.test(key)))`;
  const preference = await page.eval(storedRail);
  await page.click(toggle);
  await page.waitFor(RAIL_MODAL_OPEN, 'first Medium toggle opens the modal rail');
  check(JSON.stringify(await mainRect()) === JSON.stringify(before), 'opening Medium rail leaves the main geometry in place');
  check(await page.eval(`(() => {
    const dialog = document.querySelector('#navigation-modal');
    document.querySelector('#noi-dung').focus();
    return document.activeElement?.id === 'navigation-expanded-toggle' &&
      document.querySelector('#navigation-toggle').getAttribute('aria-expanded') === 'true' &&
      document.querySelector('#navigation-expanded').getBoundingClientRect().width === 220 &&
      !dialog.querySelector('#navigation-expanded-appearance, .vk-ui-nav-utility') &&
      getComputedStyle(dialog, '::backdrop').backgroundColor !== 'rgba(0, 0, 0, 0)' &&
      window.__mediumRailMain === document.querySelector('#noi-dung');
  })()`), 'Medium rail renders a scrim, traps focus, omits Giao diện and retains the same main element');
  const modalAccount = '#navigation-expanded a[href="/me"]';
  await accountNavigationGeometry(page, modalAccount, true, 'Medium modal');
  await assertNavIcons(page, '#navigation-expanded', 'explore', { guest: false, label: 'Medium modal' });
  const modalAx = evaluateAccessibleElement(await collectElementAccessibility(page, modalAccount),
    { role: 'link', name: (await accountExpectation(page, 'Tài khoản')).name, excludeSubstrings: ['TT', '•'] });
  check(modalAx.ok, `Medium modal account link exposes the member name and Tài khoản (${modalAx.reasons.join('; ')})`);
  await page.key('Tab', SHIFT);
  check(await page.eval(`document.activeElement === document.querySelector(${JSON.stringify(modalAccount)}) &&
    document.activeElement.matches(':focus-visible') && getComputedStyle(document.activeElement).outlineStyle !== 'none'`),
  'Medium Shift+Tab reaches the account link with visible focus');
  await page.key('Tab');
  check(await page.eval(`document.activeElement?.id === 'navigation-expanded-toggle'`), 'Medium Tab wraps to the close control');
  await page.capture('768-modal-expanded-rail');
  await page.key('Escape');
  await page.waitFor(`!${RAIL_MODAL_OPEN} && document.activeElement?.id === 'navigation-toggle'`, 'Medium Escape dismisses and restores the base toggle');
  await page.key('Enter');
  await page.waitFor(RAIL_MODAL_OPEN, 'Medium Enter opens rail');
  const scrim = await page.eval(`(() => {
    const dialog = document.querySelector('#navigation-modal');
    const right = dialog.getBoundingClientRect().right;
    const edge = document.documentElement.clientWidth;
    const x = Math.floor((right + edge) / 2);
    const y = Math.floor(innerHeight / 2);
    return {x, y, hitsBackdrop: x > right && x < edge && document.elementFromPoint(x, y) === dialog};
  })()`);
  check(scrim.hitsBackdrop, 'Medium scrim point hits the modal backdrop within the content viewport');
  for (const type of ['mousePressed', 'mouseReleased']) {
    await page.send('Input.dispatchMouseEvent', {type, x: scrim.x, y: scrim.y, button: 'left', clickCount: 1});
  }
  await page.waitFor(`!${RAIL_MODAL_OPEN} && document.activeElement?.id === 'navigation-toggle'`, 'Medium scrim dismisses and restores the base toggle');
  await page.click(toggle);
  await page.click(modal);
  await page.waitFor(`!${RAIL_MODAL_OPEN} && document.activeElement?.id === 'navigation-toggle'`, 'explicit Medium collapse restores the base toggle');
  check(await page.eval(storedRail) === preference, 'transient Medium expansion preserves saved member preferences');
  await page.click(toggle);
  await page.waitFor(RAIL_MODAL_OPEN, 'open Medium rail before route selection');
  await page.eval('window.oldMainFocused = false; document.getElementById("noi-dung").addEventListener("focus", () => { if (location.pathname === "/") window.oldMainFocused = true; }, {once:true})');
  await page.click('#navigation-expanded a[href="/desk"]');
  await page.waitFor("location.pathname === '/desk' && !document.querySelector('#navigation-modal[open]')", 'selected Desk route owns focus after Medium rail navigation');
  check(await page.eval('window.oldMainFocused === false'), 'Navigate does not refocus the departing main');
  await page.eval('history.back()');
  await page.waitFor("location.pathname === '/' && document.querySelector('#explore-mode-works')", 'restore Explore after rail navigation');

}

async function adaptiveShell(page) {
  console.log('adaptive navigation and appearance:');
  await page.viewport(1440);
  await page.goto(`${args.base}/`);
  await page.waitFor(`document.documentElement.dataset.hydrated === 'true'`, 'shell hydration');
  await brandAssets(page);
  await railReview(page);
  check(await page.eval(`location.pathname === '/' && [...document.querySelectorAll('#navigation-primary a')].map(a => a.textContent).join('|') === 'Khám phá|Bàn viết'`), 'launch route stays /, Khám phá precedes Bàn viết');
  check((await page.eval(RAIL_WIDTH)) === 220, 'desktop defaults to a 220px rail');
  check(await page.eval(`(() => { const b = document.querySelector('#navigation-toggle'); return b.getAttribute('aria-expanded') === 'true' && b.getAttribute('aria-label') === 'Thu gọn điều hướng' && b.getAttribute('aria-controls') === 'navigation'; })()`), 'expanded rail toggle names the collapse it performs');
  check(await page.eval(`document.querySelectorAll('[role=tablist], [role=tab]').length === 0 && [...document.querySelectorAll('#navigation-primary a, .vk-ui-bottom-nav a')].every(a => a.getAttribute('href')?.startsWith('/'))`), 'route destinations are real links, not tabs');
  await page.send('Emulation.setEmulatedMedia', { features: [LIGHT_SYSTEM,
    { name: 'forced-colors', value: 'active' }, { name: 'prefers-reduced-motion', value: 'reduce' },
  ] });
  await page.eval(`window.__railToggle = document.querySelector('#navigation-toggle'); document.querySelector('.vk-ui-skip-link').focus()`);
  await page.key('Tab');
  const forcedFocus = await page.eval(`(() => {
    const style = getComputedStyle(window.__railToggle);
    return { focused: document.activeElement === window.__railToggle,
      visible: window.__railToggle.matches(':focus-visible'), outline: style.outlineStyle,
      width: parseFloat(style.outlineWidth),
      forcedColors: matchMedia('(forced-colors: active)').matches,
      reducedMotion: matchMedia('(prefers-reduced-motion: reduce)').matches,
      transition: getComputedStyle(document.querySelector('#navigation-primary a')).transitionDuration };
  })()`);
  check(forcedFocus.focused && forcedFocus.visible && forcedFocus.outline === 'solid' && forcedFocus.width >= 2 &&
    forcedFocus.forcedColors && forcedFocus.reducedMotion && parseFloat(forcedFocus.transition) <= 0.001,
  `Tab reaches a visible toggle focus ring in forced colors and reduced motion: ${JSON.stringify(forcedFocus)}`);
  await page.capture('rail-r1-1440-forced-colors-focus');
  const browseAligned = `(() => {
    const brand = document.querySelector('.vk-brand').getBoundingClientRect();
    const row = document.querySelector('.vk-public-row').getBoundingClientRect();
    const title = document.querySelector('#explore-heading h1').getBoundingClientRect();
    const search = document.querySelector('#open-public-search').getBoundingClientRect();
    return Math.abs(brand.left - row.left) <= 1 && brand.left < title.left && Math.abs(search.right - row.right) <= 1;
  })()`;
  check(await page.eval(browseAligned), 'expanded rail keeps the browse header on the column edges');
  await page.click('#open-public-search');
  await page.waitFor(`document.activeElement?.id === 'public-query'`, 'rail probe opens the search dock');
  await page.eval(`window.__exploreRailProbe = { input: document.activeElement, href: location.href }`);
  await page.send('Input.insertText', { text: 'Mưa trên phố' });
  await page.eval(`document.querySelector('#navigation-toggle').focus()`);
  await page.key('Enter');
  check((await page.eval(RAIL_WIDTH)) === 96 && await page.eval(`document.activeElement === window.__railToggle`), 'Enter collapses once and retains the toggle');
  check(await page.eval(`(() => {
    const { input, href } = window.__exploreRailProbe;
    return document.querySelector('#explore').dataset.search === 'open' &&
      input === document.querySelector('#public-query') && input.value === 'Mưa trên phố' && location.href === href;
  })()`), 'collapsing the rail retains the mounted search input, its draft and the dock URL');
  await page.key('Space');
  check((await page.eval(RAIL_WIDTH)) === 220 && await page.eval(`document.activeElement === window.__railToggle`), 'Space expands once and retains the toggle');
  await page.click('#clear-public-search');
  await page.waitFor(`document.querySelector('#public-query').value === ''`, 'clear rail probe text');
  await page.click('#close-public-search');
  await page.waitFor(`document.querySelector('#explore[data-search=closed] .vk-public-row')`, 'return from search to browse');
  await page.send('Emulation.setEmulatedMedia', { features: [LIGHT_SYSTEM] });
  await page.click('#navigation-toggle');
  check((await page.eval(RAIL_WIDTH)) === 96, 'manual compact rail is 96px');
  check(await page.eval(browseAligned), 'compact rail keeps the browse header on the column edges');
  check(await page.eval(`(() => { const b = document.querySelector('#navigation-toggle'); const r = b.getBoundingClientRect(); const rail = document.querySelector('.vk-ui-rail').getBoundingClientRect(); return location.pathname === '/' && b.getAttribute('aria-expanded') === 'false' && b.getAttribute('aria-label') === 'Mở rộng điều hướng' && r.width >= 44 && r.height >= 44 && r.left >= rail.left && r.right <= rail.right && document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2)?.closest('#navigation-toggle'); })()`), 'compact rail keeps a visible, unobstructed >=44px expand control on the same page');
  check(await page.eval(`getComputedStyle(document.querySelector('#navigation-primary a')).flexDirection === 'column'`), 'compact rail places icons above labels');
  await page.key('Escape');
  check(await page.eval(`document.querySelector('[role=tooltip]').hidden`), 'Escape dismisses the rail tooltip');
  await page.eval(`document.querySelector('#navigation-toggle').blur()`);
  await page.eval(`document.querySelector('#navigation-toggle').focus()`);
  check(await page.eval(`!document.querySelector('[role=tooltip]').hidden`), 'focus exposes the rail tooltip');
  await page.key('Escape');
  await page.eval(`document.querySelector('#navigation-toggle').blur()`);
  await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 1000, y: 20 });
  const hover = await page.eval(`(() => { const r = document.querySelector('#navigation-toggle').getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`);
  await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', ...hover });
  await page.waitFor(`!document.querySelector('[role=tooltip]').hidden`, 'hover tooltip');
  check(await page.eval(`(() => {
    const r = document.querySelector('#navigation-tooltip').getBoundingClientRect();
    const toggle = document.querySelector('#navigation-toggle').getBoundingClientRect();
    const first = document.querySelector('#navigation-primary a').getBoundingClientRect();
    const overlaps = (a, b) => a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
    return r.left >= toggle.right && Math.abs((r.top + r.bottom) / 2 - (toggle.top + toggle.bottom) / 2) <= 1 &&
      !overlaps(r, first) && r.right <= innerWidth &&
      document.querySelector('#navigation-tooltip').innerText.trim() === 'Mở rộng điều hướng';
  })()`), '#403 hover tooltip sits right of the toggle on its row and never covers Khám phá');
  await page.capture('1440-rail-tooltip-light');
  await page.key('Escape');
  check(await page.eval(`document.querySelector('[role=tooltip]').hidden`), 'Escape also dismisses a hover tooltip without trigger focus');
  await page.reload();
  check((await page.eval(RAIL_WIDTH)) === 220, 'navigation-only compact rail returns to the contextual default on reload');
  await page.viewport(1024);
  check((await page.eval(RAIL_WIDTH)) === 96, 'medium viewport uses contextual compact rail');
  await mediumRail(page);
  await page.reload();
  check((await page.eval(RAIL_WIDTH)) === 96, 'tablet defaults to a compact rail');
  await page.viewport(1440);
  await page.waitFor(`${RAIL_WIDTH} === 220`, 'desktop contextual default');
  await page.eval(`document.querySelector('.vk-ui-skip-link').focus()`);
  await page.key('Enter');
  check(await page.eval(`location.pathname === '/' && document.activeElement?.id === 'noi-dung'`), 'skip link moves focus to main without a route change');
  check(await page.eval(`(() => {
    let defaultPrevented = null;
    const record = (event) => { defaultPrevented = event.defaultPrevented; event.preventDefault(); };
    addEventListener('click', record, { once: true });
    document.querySelector('#navigation-primary a[href="/desk"]').dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, ctrlKey: true, metaKey: true, button: 0 }));
    return defaultPrevented === false && location.pathname === '/';
  })()`), 'modifier click on a destination is left to the browser (new tab/window), not routed');
  for (const path of ['/ban-vietnam', '/tac-pham/a/b', '/toi/khac']) {
    const response = await fetch(`${args.base}${path}`);
    const missingHtml = await response.text();
    check(response.status === 404 && missingHtml.includes('Không tìm thấy trang này.'), `${path} is a 404 page on the server`);
    check(!missingHtml.includes('class="vk-brand"'), `${path} omits the brand before hydration`);
    await page.goto(`${args.base}${path}`);
    await page.waitFor(`document.documentElement.dataset.hydrated === 'true' && document.querySelector('h1')?.textContent === 'Không tìm thấy trang này.'`, `${path} NotFound`);
    check(await page.eval(`document.querySelectorAll('[aria-current=page]').length === 0`), `${path} marks no destination active`);
    // #558: one borderless group centred in the free main slot on both axes, real recovery link.
    check(await page.eval(`(() => {
      const main = document.querySelector('.vk-main'), group = document.querySelector('[data-panel="error:not-found"] > .vk-empty-state');
      if (!group || !group.querySelector('h1') || !group.querySelector('.vk-empty-state__actions a.vk-ui-button[href]')) return false;
      const style = getComputedStyle(main), m = main.getBoundingClientRect(), g = group.getBoundingClientRect();
      const left = m.left + parseFloat(style.paddingLeft), right = m.right - parseFloat(style.paddingRight);
      const top = m.top + parseFloat(style.paddingTop), bottom = Math.min(innerHeight, m.bottom - parseFloat(style.paddingBottom));
      return Math.abs((g.left + g.right) / 2 - (left + right) / 2) <= 8 && Math.abs((g.top + g.bottom) / 2 - (top + bottom) / 2) <= 8
        && getComputedStyle(group).backgroundColor === 'rgba(0, 0, 0, 0)' && document.documentElement.scrollWidth <= innerWidth + 1;
    })()`), `${path} NotFound group is centred in the main slot (#558)`);
    await assertNavIcons(page, '#navigation', null, { guest: 'auto', label: `${path} 404 rail` });
    await assertBrandPlacement(page);
  }
  const legacyWork = '33333333-3333-4333-8333-333333333333';
  const legacyReview = `${args.base}/ban-viet/${legacyWork}/kiem-duyet`;
  const canonicalReview = `/desk?review=${legacyWork}`;
  const redirect = await fetch(legacyReview, { redirect: 'manual' });
  check(redirect.status === 301 && redirect.headers.get('location') === canonicalReview && redirect.headers.get('cache-control')?.includes('no-store') && redirect.headers.get('x-robots-tag')?.includes('noindex'),
    'legacy review permanently redirects to the Desk with the same work selected');
  await page.send('Page.navigate', { url: legacyReview });
  await page.waitFor(`location.pathname + location.search === ${JSON.stringify(canonicalReview)} &&
    document.readyState === 'complete'`, 'legacy navigation reaches the canonical Desk review');
  await page.waitFor(`document.documentElement.dataset.hydrated === 'true' &&
    document.querySelector('#navigation a[href="/desk"]').getAttribute('aria-current') === 'page'`, 'author review activates Desk on the rail');
  const deskIcons = await assertNavIcons(page, '#navigation', 'desk', { guest: 'auto', label: 'desktop rail /desk' });
  await page.viewport(390);
  check(await page.eval(`document.querySelector('#bottom-navigation a[href="/desk"]').getAttribute('aria-current') === 'page'`), 'author review activates Desk on the bottom bar');
  await assertNavIcons(page, '#bottom-navigation', 'desk', { guest: 'auto', label: 'mobile bottom bar /desk' });
  await canonicalUrlRedirectsAndNav(page, { base: args.base, check, ssr: true, sampleWork: legacyWork });
  await page.viewport(1440);
  await page.goto(`${args.base}/`);
  await page.waitFor(`document.documentElement.dataset.hydrated === 'true'`, 'shell hydration after unknown routes');
  const homeIcons = await assertNavIcons(page, '#navigation', 'explore', { guest: 'auto', label: 'desktop rail /' });
  check(homeIcons.explore.path !== deskIcons.explore.path && homeIcons.desk.path !== deskIcons.desk.path,
    'Explore and Desk switch SVG paths with the current route');
  await page.eval(`(() => { for (const href of ['/desk', '/', '/desk']) document.querySelector('#navigation-primary a[href="' + href + '"]').click(); })()`);
  await page.waitFor(`location.pathname === '/desk' && document.querySelector('#create-draft')`, 'rapid navigations settle on the last intent');
  check(await page.eval(`document.querySelector('#navigation-primary a[href="/desk"]').getAttribute('aria-current') === 'page' && [...document.querySelectorAll('[aria-current=page]')].filter(el => el.getClientRects().length).length === 1`), 'rapid navigations leave exactly the final destination active');
  await assertBrandPlacement(page);
  await r4PageColumns(page);
  await page.click('#navigation-primary a[href="/"]');
  await page.waitFor(`location.pathname === '/' && document.querySelector('#discovery-tools .vk-brand')`, 'back to Khám phá with its brand');
  await assertBrandPlacement(page);

  await page.click(RAIL_ME);
  await page.waitFor(`location.pathname === '/me' && document.querySelector('#me-title')`, 'Tôi route renders Giao diện');
  await waitForPageAccount(page);
  await assertNavIcons(page, '#navigation', 'me', { guest: false, label: 'desktop rail /me signed-in' });
  await railR4Surfaces(page, await page.eval(`matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light'`));
  await chooseTheme(page, 'dark');
  await textContrast(page, 'dark', 'me');
  await railR4Surfaces(page, 'dark');
  await page.capture('1440-toi-dark');
  await page.reload();
  await page.waitFor(`document.documentElement.dataset.theme === 'dark'`, 'verified member theme preference survives reload');
  await assertBrand(page, 'dark');
  await page.click('#navigation-primary a[href="/"]');
  await page.waitFor(`location.pathname === '/'`, 'return to Khám phá before testing RAIL_ME navigation');
  await assertBrand(page, 'dark');
  await page.click(RAIL_ME);
  await page.waitFor(`location.pathname === '/me' && document.querySelector('#me-title')`, 'real Tôi destination');
  check(await page.eval(`document.querySelector(${JSON.stringify(RAIL_ME)}).getAttribute('aria-current') === 'page' &&
    !document.querySelector('#profile-trigger, #profile-menu, .vk-ui-nav-utility')`),
    'the rail account link goes straight to /me and marks its route active without a rail utility');
  await page.viewport(1440);
  await page.click('#navigation-toggle');
  await page.waitFor(`${RAIL_WIDTH} === 96`, 'compact active account rail');
  await page.eval(`document.querySelector('#navigation-primary a[href="/desk"]').focus()`);
  await page.key('Tab');
  check(await page.eval(`(() => {
    const account = document.querySelector(${JSON.stringify(RAIL_ME)});
    const indicator = account.querySelector('.vk-ui-nav-item__indicator');
    return account.getAttribute('aria-current') === 'page' &&
      getComputedStyle(indicator).backgroundColor !== 'rgba(0, 0, 0, 0)' &&
      document.activeElement === account && account.matches(':focus-visible') &&
      getComputedStyle(account).outlineStyle !== 'none';
  })()`), 'compact account link keeps its selected pill and visible Tab focus');
  await accountNavigationGeometry(page, RAIL_ME, false, 'selected compact rail');
  await page.capture('1440-account-compact-active-focus');
  await page.click('#navigation-toggle');
  await page.waitFor(`${RAIL_WIDTH} === 220`, 'restore expanded active account rail');
  await shellFragmentHistory(page);
  await page.viewport(768);
  await page.click('#navigation-toggle');
  await page.waitFor(RAIL_MODAL_OPEN, 'Medium rail opens before mobile resize');
  await page.viewport(390);
  await page.waitFor(`!${RAIL_MODAL_OPEN}`, 'resize closes modal rail');
  check(await page.eval(`location.pathname === '/desk' && document.activeElement?.id === 'noi-dung'`), 'resize retains host route and focuses visible main');
  const mobileAccount = (await accountExpectation(page, 'Tài khoản')).visible;
  check(await page.eval(`[...document.querySelectorAll('.vk-ui-bottom-nav a')].map(a => a.querySelector('.vk-ui-nav-item__label').textContent).join('|') === ${JSON.stringify(`Khám phá|Bàn viết|${mobileAccount}`)}`), 'mobile destination order is Khám phá, Bàn viết, then the account (member name)');
  await page.click('.vk-ui-bottom-nav a[href="/me"]');
  await page.waitFor(`location.pathname === '/me' && document.querySelector('#settings-link')`, 'compact Tôi goes to canonical route');

  await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: 'dark' }] });
  await chooseTheme(page, 'system');
  const darkSurface = await page.eval(`getComputedStyle(document.body).backgroundColor`);
  await assertBrand(page, 'dark');
  await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: 'light' }] });
  await page.waitFor(`getComputedStyle(document.body).backgroundColor !== ${JSON.stringify(darkSurface)}`, 'system appearance follows OS changes');
  await assertBrand(page, 'light');
  await chooseTheme(page, 'dark');
  check((await page.eval(`getComputedStyle(document.body).backgroundColor`)) === darkSurface, 'explicit dark overrides a light system');
  await chooseTheme(page, 'light');
  await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: 'dark' }] });
  check((await page.eval(`getComputedStyle(document.body).backgroundColor`)) !== darkSurface, 'explicit light overrides a dark system');
  await page.send('Emulation.setEmulatedMedia', { features: [LIGHT_SYSTEM] });
  await chooseTheme(page, 'system');

  // Bootstrap and interactive writes must both tolerate browser privacy/storage denial.
  const { identifier } = await page.send('Page.addScriptToEvaluateOnNewDocument', { source: `for (const method of ['getItem','setItem','removeItem']) Storage.prototype[method] = () => { throw new DOMException('Storage denied', 'SecurityError'); };` });
  await page.reload();
  await chooseTheme(page, 'dark');
  await chooseTextSize(page, 125);
  await page.viewport(1440);
  await chooseAppearance(page, 'rail', 'compact');
  await page.waitFor(`document.documentElement.dataset.theme === 'dark' &&
    document.documentElement.dataset.rail === 'compact' &&
    document.documentElement.dataset.text === '125' &&
    getComputedStyle(document.documentElement).fontSize === '20px'`, 'storage-denied theme, text 125% and rail still work in memory');
  await assertBrand(page, 'dark');
  // Client navigation retains the session preference even while storage is unavailable.
  await page.click('#navigation-primary a[href="/"]');
  await page.waitFor(`location.pathname === '/' && document.documentElement.dataset.text === '125' && getComputedStyle(document.documentElement).fontSize === '20px'`, 'storage-denied host keeps session text scale');
  await page.click(RAIL_ME);
  await waitForPageAccount(page);
  await page.waitFor(`location.pathname === '/settings' && ${appearanceValue('theme')} === 'dark' &&
    ${appearanceValue('text')} === '125' &&
    ${appearanceValue('rail')} === 'compact'`, 'storage-denied dark, 125% and compact rail survive client navigation');
  await page.capture('appearance-storage-denied-page-dark');
  await chooseTheme(page, 'system');
  await chooseTextSize(page, 100);
  await chooseAppearance(page, 'rail', 'auto');
  await page.waitFor(`location.pathname === '/settings' && ${appearanceValue('theme')} === 'system' &&
    ${appearanceValue('text')} === '100'`, 'storage-denied System and Mặc định update cleanly');
  await page.capture('appearance-storage-denied-page-system');
  await page.send('Page.removeScriptToEvaluateOnNewDocument', { identifier });
  await page.reload();
  await chooseTheme(page, 'system');

  await accountAppearance(page);
  await preferenceSurfaces(page);

  for (const width of [1536, 1440, 1280, 1024, 834, 390, 360, 320]) {
    const height = width <= 360 ? 800 : width === 390 ? 844 : 900;
    await page.viewport(width, height);
    for (const theme of ['system', 'light', 'dark']) {
      await chooseTheme(page, theme);
      if (width === 1440 && theme !== 'system') await textContrast(page, theme, 'me');
      for (const scale of [100, 125]) {
        await chooseTextSize(page, scale);
        await page.eval(`scrollTo(0, 0)`);
        await bottomNavigationAlignment(page, `shell ${width}px/${scale}%/${theme}`);
        if (width >= 760) {
          await accountNavigationGeometry(page, RAIL_ME, width >= 1100, `shell ${width}px/${scale}%/${theme}`);
        }
        // Layout can update before glyphs repaint after a root-text change. The
        // generic capture helper also serves actual no-JS pages, so wait only here.
        await page.eval(`new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))`);
        const meMeta = {
          scenario: 'shell-me-matrix',
          state: `${theme}-text${scale}`,
          requestedScene: { width, height, scale, theme },
          textScaleLane: 'app-appearance-control',
          requiredTargets: ['#account-settings-title', '#page-appearance'],
          boundary: 'real-local-postgresql-with-fixture-identity',
        };
        const settings = await page.capture(`${width}-me-${theme}-text${scale}`, meMeta);
        await page.click('#library-back');
        await page.waitFor("document.querySelector('#settings-link') && document.querySelector('.vk-library')", 'library present');
        await page.eval('scrollTo(0, 0)');
        const hub = await page.capture(`${width}-account-${theme}-text${scale}`, {
          ...meMeta, requiredTargets: ['#me-title', '#page-account', '.vk-library'],
        });
        accountLayoutGeometry(settings, hub, `${width}px/${scale}% ${theme}`);
        const hubOverflow = evaluateOverflowReport(await page.eval(buildOverflowInspectionScript({
          containers: ['.vk-me', '.vk-account', '.vk-account-status', '.vk-library'],
        })));
        check(hubOverflow.ok, `Account fits (${hubOverflow.reasons.join('; ')})`);
        await waitForPageAccount(page);
        const meOverflow = evaluateOverflowReport(await page.eval(buildOverflowInspectionScript({
          containers: ['.vk-me', '.vk-account-settings', '#page-appearance'],
        })));
        check(meOverflow.ok, `${width}px/${scale}% ${theme}: /me has no unintended or hidden overflow (${meOverflow.reasons.join('; ')})`);
        check(await page.eval(`document.documentElement.scrollWidth <= innerWidth`), `${width}px/${scale}% ${theme}: no horizontal overflow`);
        check(await appearanceRows(page), `${width}px/${scale}% ${theme}: appearance choices keep whole labels and touch targets`);
        if (width < 760 && scale === 125) {
          await page.eval(`document.querySelector('#page-appearance').scrollIntoView({ block: 'start' })`);
          await page.capture(`${width}-me-${theme}-text${scale}-appearance`, {
            ...meMeta,
            state: `${theme}-text${scale}-appearance`,
            requiredTargets: ['#page-theme-trigger'],
          });
          await page.eval(`scrollTo(0, document.documentElement.scrollHeight)`);
          check(await page.eval(`(() => {
            const content = document.querySelector('.vk-me').getBoundingClientRect();
            const bar = document.querySelector('.vk-ui-bottom-nav').getBoundingClientRect();
            return content.bottom <= bar.top + 1;
          })()`), `${width}px/${scale}% ${theme}: end of page content remains reachable above navigation`);
          await page.capture(`${width}-me-${theme}-text${scale}-end`, {
            ...meMeta,
            state: `${theme}-text${scale}-end`,
            requiredTargets: ['#page-text-trigger'],
          });
          await page.eval(`scrollTo(0, 0)`);
        }
      }
      await chooseTextSize(page, 100);
    }
  }
  await page.viewport(1024);
  await chooseTheme(page, 'dark');
  await page.eval(`document.documentElement.style.fontSize = '200%'; scrollTo(0, 0)`);
  const compactWords = await page.eval(`(() => {
    const labels = [...document.querySelectorAll('#navigation .vk-ui-nav-item__label')].filter((el) => el.textContent === 'Khám phá');
    return { count: labels.length, intact: labels.every((el) => [[0,4],[5,8]].every(([a,b]) => {
      const range = document.createRange(); range.setStart(el.firstChild,a); range.setEnd(el.firstChild,b);
      return range.getClientRects().length === 1;
    })) };
  })()`);
  check(compactWords.count > 0 && compactWords.intact, '1024px / 200% stress text keeps compact rail Vietnamese words intact');
  await page.capture('1024-compact-words-text200', {
    scenario: 'shell-rail-stress-200',
    requestedScene: { width: 1024, height: 900, scale: 200, theme: 'dark' },
    textScaleLane: 'dom-override-geometry-only',
    requiredTargets: ['#navigation'],
  });
  await page.viewport(320);
  await page.capture('320-me-dark-text200-after-rail-reflow', {
    scenario: 'shell-me-stress-200',
    requestedScene: { width: 320, height: 900, scale: 200, theme: 'dark' },
    textScaleLane: 'dom-override-geometry-only',
    requiredTargets: ['#account-settings-title', '#page-appearance'],
  });
  check(await page.eval(`document.documentElement.scrollWidth <= innerWidth`), '320px / 200% stress text reflows without horizontal overflow');
  const stressOverflow = evaluateOverflowReport(await page.eval(buildOverflowInspectionScript({
    containers: ['.vk-me', '.vk-account-settings', '#page-appearance'],
  })));
  check(stressOverflow.ok, `320px / 200% stress: /me has no clipped controls (${stressOverflow.reasons.join('; ')})`);
  check(await appearanceRows(page), '320px / 200% stress: appearance controls keep whole Vietnamese labels and 48px targets');
  await page.waitFor(`parseFloat(getComputedStyle(document.querySelector('.vk-ui-scaffold')).getPropertyValue('--vk-ui-bar-height')) === document.querySelector('.vk-ui-bottom-nav').getBoundingClientRect().height`, 'measured bottom clearance');
  await page.eval(`scrollTo({top: document.documentElement.scrollHeight, behavior: 'instant'})`);
  check(await page.eval(`document.querySelector('.vk-me').getBoundingClientRect().bottom <= document.querySelector('.vk-ui-bottom-nav').getBoundingClientRect().top`), 'bottom bar clears the end of page content at 320px / 200% stress text');
  await page.capture('320-me-dark-text200-bottom', {
    scenario: 'shell-me-stress-200-bottom',
    requestedScene: { width: 320, height: 900, scale: 200, theme: 'dark' },
    textScaleLane: 'dom-override-geometry-only',
    requiredTargets: ['.vk-ui-bottom-nav', '#page-text-trigger'],
  });
  await page.click('.vk-ui-bottom-nav a[href="/desk"]');
  await page.waitFor(`location.pathname === '/desk' && document.querySelector('#create-draft')`, 'mobile desk destination');
  await page.capture('320-desk-dark-text200', {
    scenario: 'shell-desk-stress-200',
    requestedScene: { width: 320, height: 900, scale: 200, theme: 'dark' },
    textScaleLane: 'dom-override-geometry-only',
    requiredTargets: ['#desk-title', '#create-draft'],
  });
  await page.eval(`document.documentElement.style.fontSize = ''; scrollTo(0, 0)`);
  await page.click('.vk-ui-bottom-nav a[href="/me"]');
  await page.waitFor(`location.pathname === '/me'`, 'mobile Tôi to set Lớn 125%');
  await waitForPageAccount(page);
  await chooseTextSize(page, 125);
  await page.click('.vk-ui-bottom-nav a[href="/"]');
  await page.waitFor(`location.pathname === '/' && document.querySelector('#discovery-tools .vk-brand') && document.querySelector('#open-tag-filters')`, 'mobile discovery destination');
  await assertBrandPlacement(page);
  await page.eval(`document.querySelector('.vk-ui-skip-link').focus()`);
  await page.key('Tab');
  check(await page.eval(`document.activeElement.matches('.vk-brand:focus-visible') && getComputedStyle(document.activeElement).outlineStyle === 'solid'`), 'at 320px / 125% Lớn text, Tab reaches the Explore brand first with a visible focus ring');
  await page.key('Tab');
  check(await page.eval(`document.activeElement.matches('#open-public-search:focus-visible') && getComputedStyle(document.activeElement).outlineStyle === 'solid'`), 'Tab reaches the search icon after the brand');
  await page.eval("document.querySelector('.vk-explore-modes a:last-of-type').focus()");
  await page.key('Tab');
  check(await page.eval(`document.activeElement.matches('#open-tag-filters:focus-visible') && getComputedStyle(document.activeElement).outlineStyle === 'solid'`), 'Tab reaches the filter after the final mode');
  await page.click('.vk-ui-bottom-nav a[href="/me"]');
  await page.waitFor(`location.pathname === '/me'`, 'mobile Tôi screen');
  await chooseTheme(page, 'system');
  await chooseTextSize(page, 100);
  await page.eval(`scrollTo(0, 0)`);
  await page.viewport(1280);
  await appearanceFirstPaint(page);
}

/** Inspect the SSR document separately from the browser's confirmed account UI. */
async function appearanceFirstPaint(page) {
  const defaults = `!document.documentElement.dataset.theme && !document.documentElement.dataset.rail &&
    !document.documentElement.dataset.text && getComputedStyle(document.documentElement).fontSize === '16px'
    && !document.querySelector('#page-appearance, #auth-appearance')`;
  const response = await fetch(args.base + '/me');
  const html = await response.text();
  check(response.ok && !/id="(?:auth-appearance|page-appearance|profile-trigger|navigation-expanded-appearance|profile-menu)"/.test(html),
    'SSR emits generic Account HTML and leaves appearance settings out');
  const errorsBefore = page.errors.length;
  await page.eval(`localStorage.setItem('vink.ui.theme', 'dark'); localStorage.setItem('vink.ui.rail', 'compact');
    localStorage.setItem('vink.ui.text', '200')`);
  await page.send('Network.setBlockedURLs', { urls: [`${args.base}/pkg/vink.js*`, `${args.base}/pkg/vink_bg.wasm*`] });
  try {
    for (const [width, rail, theme] of [[1100, 220, 'light'], [1099, 96, 'dark'], [760, 96, 'light'], [759, 0, 'dark'], [1440, 220, 'light'], [768, 96, 'dark'], [320, 0, 'dark']]) {
      await page.viewport(width, 900);
      await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: theme }] });
      const errors = page.errors.length;
      await page.goto(args.base + '/me');
      await page.waitForErrors(errors + 1);
      check(await page.eval(`document.documentElement.dataset.hydrated !== 'true' && ${defaults}
        && Math.abs(${RAIL_WIDTH} - ${rail}) <= 1`), `${width}px SSR before hydration ignores legacy storage and lays out contextual navigation`);
      if (width >= 760 && width < 1100) {
        check(await page.eval(`(() => {
          const toggle = document.querySelector('#navigation-toggle');
          return toggle.getAttribute('aria-expanded') === 'false' &&
            toggle.getAttribute('aria-controls') === 'navigation-modal' &&
            toggle.querySelector('[data-icon="menu"]').getClientRects().length === 1;
        })()`), 'Medium rail button and glyph match compact CSS before hydration');
      }
      const link = width >= 760 ? RAIL_ME : '.vk-ui-bottom-nav a[href="/me"]';
      const label = await page.eval(`document.querySelector('meta[name="vink-sign-in"]') ? 'Đăng nhập' : 'Tài khoản'`);
      const ax = evaluateAccessibleElement(await collectElementAccessibility(page, link),
        { role: 'link', name: label, excludeSubstrings: ['TT', '•'] });
      check(ax.ok, `${width}px SSR exposes the generic account link (${ax.reasons.join('; ')})`);
      await page.capture(`appearance-first-paint-${theme}-${width}`, {textScale: 100, hydrationPhase: 'before-hydration'});
    }
  } finally {
    await page.send('Network.setBlockedURLs', { urls: [] });
    const blocked = page.errors.splice(errorsBefore);
    check(blocked.length === 7 && blocked.every(error => error === `TypeError: Failed to fetch dynamically imported module: ${args.base}/pkg/vink.js`),
      'pre-hydration coverage incurred only the expected blocked module requests');
  }
  await page.reload();
  await waitForPageAccount(page);
  check(await page.eval(`${appearanceValue('text')} === '100' &&
    !document.documentElement.dataset.text && localStorage.getItem('vink.ui.text') === '200'`),
  'confirmed member skips the unowned legacy choice and leaves that value intact');
  await page.eval(`['theme', 'rail', 'text'].forEach(name => localStorage.removeItem('vink.ui.' + name))`);
  await page.send('Emulation.setEmulatedMedia', { features: [LIGHT_SYSTEM] });
}

async function shellWithDirtyEditor(page, editorPath, written, view, selected) {
  const workId = editorPath.split('/').at(-1);
  const serverVersion = (await page.draft(workId)).version;
  console.log('shell utilities preserve the live dirty editor:');
  let writes = 0;
  const listener = (event) => {
    if (event.sessionId === page.sessionId && event.method === 'Network.requestWillBeSent' && ['PUT', 'POST'].includes(event.params.request.method)) writes++;
  };
  page.cdp.listeners.push(listener);
  check((await page.eval(RAIL_WIDTH)) === 96, 'desktop editor defaults to compact');
  await page.click('#navigation-toggle');
  check((await page.eval(RAIL_WIDTH)) === 220, 'manual preference can expand the editor rail');
  await page.click('#navigation-toggle');
  await page.tabToBody();
  await page.waitFor(`${selected} === ${JSON.stringify(LAST_LINE)}`, 'selection after rail changes');
  check(await page.eval(`!document.querySelector('#profile-trigger, #profile-menu, .vk-ui-nav-utility')`), 'editor rail has no Giao diện utility button');
  await page.eval(`location.hash = 'editor-fragment'`);
  await page.waitFor(`location.hash === '#editor-fragment'`, 'dirty editor fragment entry');
  await sleep(100);
  await page.viewport(768);
  await page.click('#navigation-toggle');
  await page.waitFor(RAIL_MODAL_OPEN, 'Medium modal rail opens in dirty editor');
  check(!(await page.dialogOpen('leave-editor')), 'opening Medium modal rail does not invoke the leave guard');
  await page.eval(`history.back()`);
  await page.waitFor(`!${RAIL_MODAL_OPEN}`, 'Back closes Medium modal rail before dirty editor navigation');
  check(await page.eval(`location.pathname === '${editorPath}' && location.hash === '#editor-fragment' && !document.querySelector('[data-testid=leave-editor]').open`), 'fragment Back closes modal rail and keeps the dirty editor URL without opening a second dialog');
  await page.eval(`history.back()`);
  await page.waitFor(`location.hash === ''`, 'plain fragment Back in dirty editor');
  check(await page.eval(`location.pathname === '${editorPath}' && !document.querySelector('[data-testid=leave-editor]').open`), 'plain fragment Back does not invoke the dirty editor leave guard');
  await page.viewport(1440);
  await page.tabToBody();
  await page.waitFor(`${selected} === ${JSON.stringify(LAST_LINE)}`, 'selection after modal rail traversal');
  await page.eval(`(() => { const content = document.querySelector('.cm-content'); content.blur(); content.focus(); })()`);
  check((await page.eval(selected)) === LAST_LINE, 'native content focus immediately restores the CodeMirror selection');
  check(await page.eval(view) && (await page.eval(selected)) === LAST_LINE && (await page.body()) === written && (await page.status()) === 'unsaved' && written.startsWith('# ' + TITLE + '\n'), 'rail changes preserve EditorView, selection, text and dirty state');

  const focusedSelection = `document.activeElement?.matches('.cm-content') && ${selected} === ${JSON.stringify(LAST_LINE)}`;
  const selectionAfterEscape = `!document.querySelector('[data-testid=leave-editor]').open && ${focusedSelection}`;
  check(await page.eval(`!document.querySelector('#editor-review-status')`), 'private draft without review history has no review link');
  for (const destination of ['/', '/desk', '/me']) {
    if (destination === '/me') {
      await page.click(RAIL_ME);
    } else {
      await page.click(`#navigation-primary a[href="${destination}"]`);
    }
    await page.waitFor(`document.querySelector('[data-testid=leave-editor]').open`, `dirty guard to ${destination}`);
    check(await page.eval(`location.pathname === '${editorPath}'`), `real ${destination} navigation consults the existing guard`);
    await page.key('Escape');
    await page.waitFor(selectionAfterEscape, `selection after cancelling navigation to ${destination}`);
  }
  await page.viewport(768);
  await page.click('#navigation-toggle');
  await page.waitFor(RAIL_MODAL_OPEN, 'Medium rail opens over the dirty editor');
  await page.click('#navigation-expanded a[href="/me"]');
  await page.waitFor(`!${RAIL_MODAL_OPEN} && document.querySelector('[data-testid=leave-editor]').open &&
    location.pathname === '${editorPath}'`, 'Medium account link closes the rail and goes through the dirty leave guard');
  await page.key('Escape');
  await page.waitFor(selectionAfterEscape, 'cancelling the Medium account link restores the editor selection');
  check(await page.eval(view) && (await page.body()) === written, 'Medium rail and the leave guard keep the same editor and text');
  await page.key('z', page.mod);
  check((await page.body()) === written.slice(0, -STANZA.length), 'Undo after cancelling the Tôi exit reaches the pre-navigation editor history');
  await page.key('Z', page.mod | SHIFT);
  check(await page.eval(view) && (await page.body()) === written, 'Redo restores the unsaved stanza in the same editor');
  await page.lineEnd();
  await page.lineStart(SHIFT);
  await page.waitFor(focusedSelection, 'keyboard selection restored after the history check');
  await page.click('#navigation-toggle');
  await page.waitFor(RAIL_MODAL_OPEN, 'Medium rail opens before mobile resize');
  await page.viewport(390);
  await page.waitFor(`!${RAIL_MODAL_OPEN}`, 'editor modal rail closes on mobile resize');
  check(await page.eval(view) && (await page.body()) === written && await page.eval(`location.pathname === '${editorPath}' && getComputedStyle(document.querySelector('.vk-ui-bottom-nav')).display === 'none'`), 'mobile resize retains editor and hides bottom bar');
  const priorTheme = await page.eval("document.documentElement.getAttribute('data-theme')");
  try {
    await page.eval("document.documentElement.dataset.theme = 'dark'");
    await page.waitFor(APPEARANCE_SETTLED, 'dirty editor dark colours settled');
    await editorLayoutReady(page);
    await page.capture('390-editor-dirty-dark', {
      requestedScene: { width: 390, height: 900, scale: 100, theme: 'dark' },
      target: '.cm-content',
      boundary: 'Dirty product editor with a DOM theme override',
    });
  } finally {
    await page.eval(priorTheme === null ? "document.documentElement.removeAttribute('data-theme')"
      : `document.documentElement.dataset.theme = ${JSON.stringify(priorTheme)}`);
  }
  await assertBrandPlacement(page);
  await page.eval('history.back()');
  await page.waitFor(`location.pathname === '${editorPath}' && document.querySelector('[data-testid=leave-editor]').open`, 'mobile history Back uses the leave guard');
  await page.key('Escape');
  await page.waitFor(selectionAfterEscape, 'selection restored after mobile Escape');
  await page.viewport(1280);
  await page.eval(`new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))`);
  await page.waitFor(`innerWidth === 1280 && ${focusedSelection}`, 'selection after mobile resize');
  check((await page.eval(selected)) === LAST_LINE && writes === 0, 'shell changes sent no draft writes and retained the caret selection');
  check((await page.draft(workId)).version === serverVersion, 'shell and fragment traversal preserve the confirmed draft version');
  page.cdp.listeners.splice(page.cdp.listeners.indexOf(listener), 1);
  await page.tabToBody();
  await page.waitFor(`${selected} === ${JSON.stringify(LAST_LINE)}`, 'selection after dirty shell checks');
}

// State anatomy and recovery targets at the same fixture, theme and CSS text scale.
// Focus each actual control so 200% content below the fold is inspected as well as the header.
async function captureRecovery(page, state, selector) {
  const before = await page.eval(`({width:innerWidth,height:innerHeight,theme:document.documentElement.dataset.theme,
    font:document.documentElement.style.fontSize,x:scrollX,y:scrollY})`);
  try {
    for (const theme of ['light', 'dark']) {
      await page.eval(`document.documentElement.dataset.theme='${theme}'`);
      for (const width of [1536, 1440, 1280, 1024, 834, 390, 360, 320]) {
        const height = 900;
        await page.viewport(width, height);
        for (const scale of [100, 200]) {
          await page.eval(`document.documentElement.style.fontSize='${scale}%'; scrollTo(0, 0)`);
          await page.eval(`new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))`);
          const containerBefore = await page.eval(buildTargetGeometryScript(selector));
          check(containerBefore.present, `${state} ${width}/${scale}/${theme}: recovery container ${selector} exists before scrolling`);
          const count = await page.eval(`document.querySelector(${JSON.stringify(selector)}).querySelectorAll('button,a[href]').length`);
          check(count > 0, `${state} ${width}/${scale}/${theme}: recovery container exposes at least one action`);
          const actionSummaries = [];
          for (let index = 0; index < count; index++) {
            await page.eval(`(() => { const el=document.querySelector(${JSON.stringify(selector)}).querySelectorAll('button,a[href]')[${index}];
              if(document.activeElement===el) el.blur(); el?.focus(); el?.setAttribute('data-vink-probe-action', '1'); })()`);
            await page.eval(`new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))`);
            const geometry = await page.eval(`(() => {
              const el=document.activeElement,r=el.getBoundingClientRect();
              const bar=document.querySelector('.vk-ui-bottom-nav');
              const limit=bar?.getClientRects().length ? bar.getBoundingClientRect().top : innerHeight;
              const label=el.querySelector('.vk-ui-button__label') || el;
              const walker=document.createTreeWalker(label,NodeFilter.SHOW_TEXT),brokenWords=[];
              const segmenter=new Intl.Segmenter('vi',{granularity:'word'});let wordCount=0;
              for(let node=walker.nextNode();node;node=walker.nextNode()) for(const word of segmenter.segment(node.textContent)) {
                if(!word.isWordLike) continue; wordCount++;
                const range=document.createRange();range.setStart(node,word.index);range.setEnd(node,word.index+word.segment.length);
                if(new Set([...range.getClientRects()].map(rect=>Math.round(rect.top))).size>1) brokenWords.push(word.segment);
              }
              // The first recovery carries the panel's primary emphasis, link or button alike.
              const background=getComputedStyle(el).backgroundColor;
              const primary=${index}!==0 || !/^rgba\(0, 0, 0, 0\)$|^transparent$/.test(background);
              // Native scroll positions round to CSS pixels; use the same 1px tolerance at both edges.
              return {ok:!!el.closest(${JSON.stringify(selector)}) && r.height>=44 && r.top>=-1 && r.bottom<=limit+1
                && document.documentElement.scrollWidth<=innerWidth && wordCount>0 && !brokenWords.length && primary,
                rect:r.toJSON(),limit,scrollWidth:document.documentElement.scrollWidth,wordCount,brokenWords,background};
            })()`);
            const actionTarget = await page.eval(buildTargetGeometryScript('[data-vink-probe-action="1"]'));
            await page.eval(`document.querySelector('[data-vink-probe-action]')?.removeAttribute('data-vink-probe-action')`);
            const targetEval = evaluateTargetGeometry(actionTarget, { requireFull: true, requireHit: true, minWidth: 44, minHeight: 44 });
            if (!geometry.ok || !targetEval.ok) {
              await page.capture(`recovery-failure-${state}-${width}-${scale}-${theme}`, {
                allowIncomplete: true,
                state: 'failure-capture',
                target: selector,
                requestedScene: { width, height, scale, theme },
              });
            }
            check(geometry.ok && targetEval.ok, `${state} ${width}/${scale}/${theme}: recovery ${index + 1}/${count} is reachable above navigation without horizontal overflow${index === 0 ? ' and carries primary emphasis' : ''} ${JSON.stringify({ geometry, targetReasons: targetEval.reasons })}`);
            actionSummaries.push({
              index,
              id: actionTarget.id,
              visible: actionTarget.visible,
              full: actionTarget.full,
              hit: actionTarget.hit,
              focused: actionTarget.focused,
              disabled: actionTarget.disabled,
              rect: actionTarget.rect,
              owner: actionTarget.owner,
            });
          }
          const containerAfter = await page.eval(buildTargetGeometryScript(selector));
          const containerCheck = evaluateTargetGeometry(containerAfter, { requireFull: false, requireHit: false });
          check(containerCheck.ok, `${state} ${width}/${scale}/${theme}: recovery container fits without horizontal overflow (${containerCheck.reasons.join('; ')})`);
          const overflow = evaluateOverflowReport(await page.eval(buildOverflowInspectionScript({ containers: [selector] })));
          check(overflow.ok, `${state} ${width}/${scale}/${theme}: recovery view has no hidden/unintended overflow (${overflow.reasons.join('; ')})`);
          await page.capture(`recovery-${state}-${width}-${scale}-${theme}`, {
            scenario: `recovery-${state}`,
            state,
            target: selector,
            requiredTargets: [selector],
            requestedScene: { width, height, scale, theme },
            textScaleLane: 'dom-override-geometry-only',
            recovery: { before: containerBefore, after: containerAfter },
            actions: actionSummaries,
            overflow,
          });
        }
      }
    }
  } finally {
    await page.eval(`document.documentElement.style.fontSize=${JSON.stringify(before.font)};
      ${before.theme ? `document.documentElement.dataset.theme=${JSON.stringify(before.theme)}` : 'delete document.documentElement.dataset.theme'}`);
    await page.viewport(before.width, before.height);
    await page.eval(`scrollTo(${before.x},${before.y})`);
  }
}

async function selectChevron(page) {
  console.log('Desk dropdowns: single-choice menus with keyboard and forced colors:');
  await page.goto(`${args.base}/desk`);
  await page.waitFor(`document.documentElement.dataset.hydrated==='true' && document.querySelector('#draft-sort-trigger')`, 'sort menu');
  for (const theme of ['light','dark']) for (const width of [320,390,834,1440,1536]) for (const scale of [100,200]) {
    await page.viewport(width);
    await page.eval(`document.documentElement.dataset.theme='${theme}';document.documentElement.style.fontSize='${scale}%';document.querySelector('#draft-sort-trigger').scrollIntoView({block:'center'})`);
    await page.eval('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))');
    const scenario=`select-desk-${theme}-${width}-${scale}`;
    // Real key dispatch: Enter opens on the checked item, ArrowDown moves, Enter picks.
    await page.eval(`document.querySelector('#draft-sort-trigger').focus()`);
    await page.key('Enter');
    await page.waitFor(`document.activeElement?.dataset.key==='recent' && document.activeElement.getAttribute('aria-checked')==='true'`, 'menu opens on the checked item');
    check(await page.eval(`(() => {
      const list=document.querySelector('#draft-sort').getBoundingClientRect(), t=document.querySelector('#draft-sort-trigger');
      return list.left>=0 && list.right<=innerWidth && list.top>=0 && list.bottom<=innerHeight && t.getAttribute('aria-expanded')==='true' &&
        [...document.querySelectorAll('#draft-sort [role=menuitemradio]')].every(item=>item.getBoundingClientRect().height>=48);
    })()`), `${scenario}: open list fits the viewport with 48px items`);
    await page.capture(scenario);
    await page.key('ArrowDown');
    await page.key('Enter');
    await page.waitFor(`document.querySelector('#draft-sort-trigger').dataset.value==='title' && document.activeElement.id==='draft-sort-trigger' && document.querySelector('#draft-sort').hidden`, 'keyboard A–Z');
    check(await page.eval(`document.querySelector('#draft-sort-trigger').getAttribute('aria-label')==='Sắp xếp: Tên A–Z'`), `${scenario}: trigger names its value`);
    await page.key('Enter');
    await page.waitFor(`document.activeElement?.dataset.key==='title'`, 'reopen on A–Z');
    await page.key('ArrowUp');
    await page.key('Enter');
    await page.waitFor(`document.querySelector('#draft-sort-trigger').dataset.value==='recent'`, 'keyboard recent');
  }
  await page.send('Emulation.setEmulatedMedia',{features:[LIGHT_SYSTEM,{name:'forced-colors',value:'active'}]});
  await page.eval(`document.querySelector('#draft-sort-trigger').focus()`);
  await page.key('Tab',SHIFT); await page.key('Tab');
  const focus=await page.eval(`(() => {const s=document.querySelector('#draft-sort-trigger'),c=getComputedStyle(s);return {focused:document.activeElement===s,outline:c.outlineWidth,border:c.borderTopWidth}})()`);
  check(focus.focused && focus.outline==='3px' && focus.border==='1px',`forced-colors: sort trigger keeps a border and a focus ring (${JSON.stringify(focus)})`);
  await page.capture('select-desk-forced-colors-1440-200');
  await page.send('Emulation.setEmulatedMedia',{features:[LIGHT_SYSTEM]});
  await page.eval(`document.documentElement.style.fontSize='';delete document.documentElement.dataset.theme`);
  await page.viewport(1280);
}

async function timestampPresentation(parent) {
  // This probe holds autosave and leaves an unsaved edit. Keep its clock and
  // beforeunload guard in a disposable session, away from the pagination browser.
  const { browserContextId } = await parent.cdp.send('Target.createBrowserContext');
  try {
    const page = await openPage(parent.cdp, browserContextId);
    await checkTimestampPresentation(page);
    check(page.errors.length === 0, 'timestamp context has no console errors');
  } finally {
    await parent.cdp.send('Target.disposeBrowserContext', { browserContextId });
    await parent.send('Page.bringToFront');
  }
}

async function checkTimestampPresentation(page) {
  const path = `${args.base}/w/${SAMPLE_WORK}/mau-mua-tren-pho-cu`;
  const selected = ".vk-work-byline__date time";
  const html = await (await fetch(path)).text();
  check(/<time[^>]*datetime="[^"]+"[^>]*>[^<]*UTC/.test(html), 'SSR gives a UTC label for the provider instant');
  await page.send('Emulation.setScriptExecutionDisabled', {value:true});
  try {
    await page.goto(path);
    check(await page.eval(`document.querySelector('${selected}').textContent.includes('UTC')`), 'no-JS Reader keeps its labelled UTC time');
  } finally { await page.send('Emulation.setScriptExecutionDisabled', {value:false}); }
  const setup = await page.send('Page.addScriptToEvaluateOnNewDocument', {source:`{
    if (location.pathname.startsWith('/w/')) {
      const observer = new MutationObserver(() => {
        const t = document.querySelector('.vk-work-byline__date time');
        if (t?.textContent.endsWith(' UTC')) { window.firstTime=t; observer.disconnect(); }
      });
      observer.observe(document,{subtree:true,childList:true,characterData:true});
    }
    window.testNow = Date.parse('2026-11-28T08:00:00Z');
    Date.now = () => window.testNow;
    const timers = window.minuteTimers = new Map();
    const start = window.setInterval.bind(window), stop = window.clearInterval.bind(window);
    window.setInterval = (fn, ms, ...args) => { const id = start(fn,ms,...args); if(ms===60000) timers.set(id,fn); return id; };
    window.clearInterval = id => { timers.delete(id); stop(id); };
  }`});
  const event = '2026-11-27T18:30:00Z';
  const stamps = [event, '2026-11-28T07:59:01Z','2099-01-01T00:00:00Z','2026-02-30T08:30:00Z','2026-11-28T07:59:01'];
  try {
    for (const [zone, expected, future] of [['Asia/Ho_Chi_Minh','13 giờ trước','07:00, 01/01/2099'],['America/Los_Angeles','Hôm qua','16:00, 31/12/2098']]) {
      await page.send('Emulation.setTimezoneOverride',{timezoneId:zone});
      await page.goto(path);
      await page.waitFor(`document.documentElement.dataset.hydrated==='true' && document.querySelector('${selected}')?.title.includes('GMT')`, 'local Reader after hydration');
      check(await page.eval(`window.firstTime===document.querySelector('${selected}')`), 'hydration adopts the UTC first-paint time element');
      const button = '.vk-work-byline__date button';
      await page.eval(`document.querySelector('${button}').focus()`);
      await page.key(zone==='America/Los_Angeles'?'Space':'Enter');
      check(await page.eval(`document.querySelector('${selected}').textContent===document.querySelector('${selected}').title && !document.querySelector('${button}').closest('a')`), 'keyboard reveals the exact instant outside the author link');
      await page.key('Escape');
      check(await page.eval(`document.activeElement===document.querySelector('${button}') && document.activeElement.getAttribute('aria-pressed')==='false'`),'Escape keeps focus on the timestamp');
      if (zone === 'America/Los_Angeles') {
        await page.viewport(320);
        await page.eval("document.documentElement.dataset.theme='dark';document.documentElement.style.fontSize='200%'");
        await page.send('Emulation.setTouchEmulationEnabled',{enabled:true});
        try {
          const point = await page.eval(`(() => {const b=document.querySelector('${button}'); b.scrollIntoView({block:'center'}); const r=b.getBoundingClientRect();return {x:r.left+r.width/2,y:r.top+r.height/2};})()`);
          await page.send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[point]});
          await page.send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});
          await page.waitFor(`document.querySelector('${button}').getAttribute('aria-pressed')==='true'`, 'touch shows exact time at 320/200%');
          check(await page.eval(`document.querySelector('${selected}').innerText===document.querySelector('${selected}').title && document.documentElement.scrollWidth<=innerWidth+1`),'touch disclosure wraps its full offset and zone');
        } finally {
          await page.send('Emulation.setTouchEmulationEnabled',{enabled:false});
          await page.viewport(1440);
        }
      }
      const gate = new DraftGate(page);
      // #1421: the last two rows have no draft, so their instant is the work's creation.
      gate.list = {body:{drafts:[...stamps,event,stamps[1]].map((updated_at,i)=>({work_id:`88888888-8888-4888-8888-${String(i).padStart(12,'0')}`,title:'[Time] '+i,version:i<stamps.length?i+1:null,updated_at}))}};
      await gate.enable();
      try {
        await page.goto(`${args.base}/desk`);
        const row = i => `document.querySelectorAll('.vk-draft-row')[${i}]`;
        const time = i => `${row(i)}?.querySelector('time')`;
        const said = (verb, label) => JSON.stringify(verb + ' ' + label.toLowerCase());
        await page.waitFor(`${time(0)}?.textContent===${said('Sửa', expected)} && ${time(1)}?.textContent==='Vừa sửa' && ${time(5)}?.textContent===${said('Tạo', expected)} && ${time(6)}?.textContent==='Vừa tạo'`, 'viewer calendar fixture');
        check(await page.eval(`${time(0)}.dateTime===${JSON.stringify(event)} && ${time(2)}.textContent===${JSON.stringify('Sửa lúc ' + future)} && [3,4].every(i=>{const r=document.querySelectorAll('.vk-draft-row')[i];return !r.querySelector('time[datetime]') && r.querySelector('.vk-author-work__time').textContent==='Thời gian không hợp lệ'}) && !document.querySelector('.vk-author-work-list, #draft-results').textContent.includes('Cập nhật')`), `#1421 ${zone}: preserved source, future absolute time, invalid and naive input`);
        const requests = gate.requests.length;
        await page.eval(`${row(0)}.querySelector('a').focus(); window.originalRow=${row(0)}; window.testNow+=61000; for (const tick of minuteTimers.values()) tick()`);
        await page.waitFor(`${time(1)}.textContent==='Sửa 2 phút trước' && ${time(6)}.textContent==='Tạo 2 phút trước'`, 'one shared minute tick updates the label');
        check(await page.eval(`minuteTimers.size===1 && originalRow===${row(0)} && originalRow.contains(document.activeElement)`) && gate.requests.length === requests,'idle tick retains row, focus and data without another GET');
        const offset = zone === 'Asia/Ho_Chi_Minh' ? 'GMT+07:00' : 'GMT-08:00';
        check(await page.eval(`(() => {
          const stamp = ${time(0)};
          const viewerZone = new Intl.DateTimeFormat('vi-VN').resolvedOptions().timeZone;
          return !document.querySelector('.vk-time-list-toggle') && stamp.title.includes('${offset}') &&
            stamp.title.endsWith('(' + viewerZone + ')') && stamp.textContent !== stamp.title &&
            stamp.getAttribute('aria-description').endsWith(stamp.title) && !${row(0)}.querySelector('a button, a a');
        })()`), 'each Desk row keeps its short label and own exact accessible instant');
        await page.eval("Object.defineProperty(document,'visibilityState',{configurable:true,value:'hidden'}); document.dispatchEvent(new Event('visibilitychange'))");
        await page.waitFor('minuteTimers.size===0','hidden stops the presentation timer');
        await page.send('Emulation.setTimezoneOverride',{timezoneId:zone==='America/Los_Angeles'?'Asia/Ho_Chi_Minh':'America/Los_Angeles'});
        await page.eval("delete document.visibilityState; document.dispatchEvent(new Event('visibilitychange'))");
        const resumed = expected==='Hôm qua'?'13 giờ trước':'Hôm qua';
        await page.waitFor(`minuteTimers.size===1 && ${time(0)}.textContent===${said('Sửa', resumed)}`, 'resume observes a new device zone');
      } finally { await gate.disable(); }
    }
    // 10:30Z is already January 1 in Kiritimati. Tokyo and New York still show December 31.
    for (const [zone, expected] of [['Pacific/Kiritimati','00:30, 01/01/2027'],['Asia/Tokyo','19:30, 31/12/2026'],['America/New_York','05:30, 31/12/2026']]) {
      await page.send('Emulation.setTimezoneOverride',{timezoneId:zone});
      const gate = new DraftGate(page);
      gate.list = {body:{drafts:[{work_id:SAMPLE_WORK,title:'Cuối năm',version:1,updated_at:'2026-12-31T10:30:00Z'}]}};
      await gate.enable();
      try {
        await page.goto(args.base+'/desk');
        await page.waitFor(`document.querySelector('.vk-draft-row time')?.textContent===${JSON.stringify('Sửa lúc ' + expected)}`, 'same future instant in '+zone);
      } finally { await gate.disable(); }
    }
    await page.send('Emulation.setTimezoneOverride',{timezoneId:'Europe/Paris'});
    const historical = new DraftGate(page);
    historical.list = {body:{drafts:[{work_id:'88888888-8888-4888-8888-000000000010',title:'Paris',version:1,updated_at:'1890-01-01T23:50:45Z'}]}};
    await historical.enable();
    try {
      await page.goto(args.base+'/desk');
      await page.waitFor("document.querySelector('.vk-draft-row time')?.textContent==='Sửa 2/1/1890'", 'historical 00:09:21 offset crosses midnight');
    } finally { await historical.disable(); }
    const unavailable = await page.send('Page.addScriptToEvaluateOnNewDocument',{source:`{
      const format = Intl.DateTimeFormat;
      Intl.DateTimeFormat = function(locale,...rest) {
        if (locale==='vi-VN') throw new RangeError('viewer formatter unavailable');
        return new format(locale,...rest);
      };
      Intl.DateTimeFormat.prototype = format.prototype;
    }`});
    try {
      await page.goto(path);
      await page.waitFor(`document.documentElement.dataset.hydrated==='true' && document.querySelector('${selected}')?.textContent.endsWith(' UTC')`, 'unavailable viewer formatter falls back to labelled UTC');
    } finally { await page.send('Page.removeScriptToEvaluateOnNewDocument',{identifier:unavailable.identifier}); }
    await page.goto(args.base+'/desk/'+SAMPLE_WORK);
    await page.waitFor(EDITOR_READY,'actual editor before the presentation tick');
    await holdEditorDebounce(page);
    await page.typeInBody(' Nhịp phút');
    const body = await page.body();
    const version = (await page.draft(SAMPLE_WORK)).version;
    await page.eval("window.activeEditor=document.activeElement; window.beforeY=scrollY; window.testNow+=60000; for(const tick of minuteTimers.values()) tick()");
    await page.eval('new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)))');
    check(body.endsWith(' Nhịp phút') && await page.body()===body && (await page.draft(SAMPLE_WORK)).version===version &&
      await page.eval('activeEditor===document.activeElement && activeEditor.isConnected && scrollY===beforeY && minuteTimers.size===1'),
      'minute tick preserves editor text, version, focus and scroll');
  } finally {
    await page.eval('window.__restoreEditorClock?.()');
    await page.send('Page.removeScriptToEvaluateOnNewDocument',{identifier:setup.identifier});
    await page.send('Emulation.setTimezoneOverride',{timezoneId:''});
  }
}

async function draftR6Hierarchy(page) {
  console.log('Desk #213: same R6 fixture, compact rows, full titles on focus and no resume read:');
  const title = 'Những ngày mưa ở khuỷu đường cũ, nơi người trở về vẫn nhớ tiếng Việt và những khổ thơ còn đang viết dở'.normalize('NFD');
  const cards = [title, 'Hiên nhà còn nắng', 'Bên kia ô cửa, nơi tiếng gió giữ lại những khổ thơ chưa kịp đặt tên'].map((title, i) => ({
    work_id: `88888888-8888-4888-8888-${String(i).padStart(12, '0')}`, title, version: 3-i, updated_at: '2026-11-09T08:42:00Z',
  }));
  const gate = new DraftGate(page); gate.list = {body:{drafts:cards}}; await gate.enable();
  await page.goto(`${args.base}/desk`);
  await page.waitFor(`document.querySelectorAll('[data-testid=draft-row]').length===3 && document.querySelector('#draft-scope').textContent.trim()==='Hiển thị 3 tác phẩm'`, 'compact R6 fixture');
  for (const [width, scale, theme] of [[390,100,'light'], [320,200,'dark'], [1440,100,'light'], [1280,100,'light'], [1440,200,'dark'], [1280,200,'dark']]) {
    await page.viewport(width);
    await page.send('Input.dispatchMouseEvent',{type:'mouseMoved',x:0,y:0});
    await page.eval(`document.documentElement.dataset.theme='${theme}';document.documentElement.style.fontSize='${scale}%';scrollTo(0,0)`);
    await page.eval(`Promise.all([...document.fonts].map(f=>f.load().catch(()=>{})))`);
    await page.eval(`Promise.all(document.getAnimations().filter(a=>Number.isFinite(a.effect.getComputedTiming().endTime)).map(a=>a.finished.catch(()=>{})))`);
    await page.capture(`r6-${width}-${scale}-${theme}`);
    check(await page.eval(`(() => {
      const rows=[...document.querySelectorAll('.vk-draft-row__link')], list=document.querySelector('#draft-results');
      return !document.querySelector('#resume, #resume-title-toggle') && document.documentElement.scrollWidth<=innerWidth &&
        getComputedStyle(list).backgroundColor==='rgba(0, 0, 0, 0)' && rows.every((row,i)=>
          row.getAttribute('href')==='/desk/'+${JSON.stringify(cards)}[i].work_id+'/read' &&
          row.querySelector('.vk-draft-row__title').textContent===${JSON.stringify(cards)}[i].title &&
          !row.textContent.includes('Phiên bản') && getComputedStyle(row).paddingLeft===getComputedStyle(row).paddingRight &&
          row.querySelectorAll('a,button,input').length===0);
    })()`), `#213 ${width}/${scale}/${theme}: no resume, full Unicode titles and exact IDs`);
    await flatDeskRows(page, `R6 ${width}/${scale}/${theme}`);
    await page.eval(`document.querySelector('#drafts').scrollIntoView({block:'start'})`);
    await page.capture(`r6-list-${width}-${scale}-${theme}`);
    await textContrast(page, theme, 'desk');
  }
  for (const forced of [false,true]) {
    await page.send('Emulation.setEmulatedMedia',{features:[{name:'forced-colors',value:forced?'active':'none'}]});
    await page.eval(`document.querySelector('.vk-draft-row__link').focus()`);
    await page.key('Tab'); await page.key('Tab', SHIFT);
    check(await page.eval(`(() => {
      const row=document.querySelector('.vk-draft-row__link'), t=row.querySelector('.vk-draft-row__title');
      return document.activeElement===row && row.matches(':focus-visible') && getComputedStyle(t).overflow==='visible' &&
        t.textContent===${JSON.stringify(title)} && parseFloat(getComputedStyle(row, '::after').outlineWidth)>=2;
    })()`), '#213 full NFD title expands on keyboard focus, including forced colors');
    await page.capture(`r6-focus-${forced?'forced-colors':'normal'}`);
  }
  check(gate.requests.length===1 && gate.requests.every(u=>new URL(u).searchParams.get('limit')==='24'), '#213 one bounded head GET, zero Recent/1 resume reads');
  await page.send('Emulation.setEmulatedMedia',{features:[LIGHT_SYSTEM]});
  await page.eval(`document.documentElement.style.fontSize=''`); await gate.disable();
}

async function draftReadLayout(page) {
  await page.waitFor(`/^[0-9]{2}:[0-9]{2}, [0-9]{2}[/][0-9]{2}[/][0-9]{4}$/.test(document.querySelector('#draft-read-meta time')?.textContent)`, 'draft shows the exact local minute and date');
  check(await page.eval(`(() => {
    const root = document.querySelector('#draft-read');
    const time = root.querySelector('#draft-read-meta time');
    return !root.querySelector('#draft-read-banner, .vk-submitted-banner, a a, a button, button a')
      && !/Chưa có bản công khai|Chỉ bạn xem được trang này/.test(root.textContent)
      && root.querySelector('#draft-read-header h1')?.textContent === 'Mưa đầu mùa'
      && root.querySelector('#draft-read-actions-trigger')?.ariaLabel === 'Thao tác bản nháp'
      && !root.querySelector('#draft-read-meta svg')
      && root.querySelector('#draft-read-meta > span:last-child').textContent.startsWith('Cập nhật ')
      && time.dateTime && time.title;
  })()`), '#1171 private metadata, exact time and empty state replace the draft banner');
  const previous = await page.eval('({ theme: document.documentElement.dataset.theme ?? null, size: document.documentElement.style.fontSize })');
  for (const theme of ['light', 'dark']) {
    for (const width of [320, 390, 834, 1440]) {
      await page.viewport(width);
      for (const scale of [100, 200]) {
        await page.eval(`document.documentElement.dataset.theme = '${theme}'; document.documentElement.style.fontSize = '${scale}%';`);
        await page.eval('document.fonts.ready.then(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))))');
        check(await page.eval(`(() => {
          const back = document.querySelector('#draft-read-back'), edit = document.querySelector('#draft-read-actions-trigger');
          const a = back.getBoundingClientRect(), b = edit.getBoundingClientRect();
          return document.documentElement.scrollWidth <= innerWidth + 1 && a.left >= 0 && b.right <= innerWidth + 1
            && Math.min(a.height, a.width, b.height, b.width) >= 44 && a.right <= b.left
            && Math.abs(a.top + a.height / 2 - b.top - b.height / 2) <= 1
            && back.innerText.includes('Bàn viết') && edit.scrollWidth <= edit.clientWidth + 1;
        })()`), `#1171 visible actions in one row at ${width}/${scale}% ${theme}`);
        await page.capture(`draft-read-${width}-${scale}-${theme}`, {
          requestedScene: { width, height: 900, scale, theme },
          requiredTargets: ['#draft-read-back', '#draft-read-actions-trigger', '#draft-read-meta'],
        });
      }
    }
  }
  await page.eval(`(() => {
    const { theme, size } = ${JSON.stringify(previous)}, root = document.documentElement;
    if (theme === null) delete root.dataset.theme; else root.dataset.theme = theme;
    root.style.fontSize = size;
  })()`);
  await page.viewport(390, 844);
  await page.eval("document.querySelector('#draft-read-back').focus()");
  await page.key('Tab');
  check(await page.eval("document.activeElement.id === 'draft-read-actions-trigger'"), '#1171 Tab goes from Bàn viết to the draft menu');
}

async function draftDashboard(page) {
  console.log('private dashboard: explicit list fixtures, search, states and retry-safe creation:');
  const gate = new DraftGate(page);
  let manuscriptRequests = 0;
  const countManuscripts = message => {
    if (message.sessionId === page.sessionId && message.method === 'Network.requestWillBeSent'
        && new URL(message.params.request.url).pathname.startsWith('/api/v1/drafts/')) manuscriptRequests++;
  };
  page.cdp.listeners.push(countManuscripts);
  const longTitle = '[Fixture] Đường về — Những ngày mưa ở khuỷu đường cũ, nơi người trở về vẫn nhớ tiếng Việt và những khổ thơ còn đang viết dở, dưới mái hiên của căn nhà nhỏ bên sông';
  const cards = Array.from({ length: 24 }, (_, i) => ({
    work_id: `88888888-8888-4888-8888-${String(i).padStart(12, '0')}`,
    title: i === 0 ? longTitle.normalize('NFD') : i === 1 ? '[Fixture] ĐƯỜNG VỀ CÓ NẮNG' : i === 2 ? '' : `[Fixture] Bản thảo ${i}`,
    version: i + 1, updated_at: '2026-11-01T08:30:00Z',
  }));
  cards[19].title = cards[18].title; // Repeated titles still open their own work IDs.
  gate.list = { body: { drafts: cards } };
  gate.holdGets = true;
  await gate.enable();
  await page.viewport(1440);
  if (await page.eval(`location.href === ${JSON.stringify(`${args.base}/desk`)}`)) {
    await page.reload();
  } else {
    await page.goto(`${args.base}/desk`);
    await page.waitFor(`document.documentElement.dataset.hydrated === 'true'`, 'hydrated dashboard');
  }
  const initial = await gate.next('gets');
  await page.waitFor(`document.querySelector('[data-testid=draft-loading]')`, 'initial dashboard loading');
  check(await page.eval(`document.querySelector('[data-testid=draft-content]').getAttribute('aria-busy') === 'true' && !document.querySelector('[data-testid=draft-empty]') && !document.querySelector('#create-draft') && document.querySelector('#draft-scope').hidden && document.querySelectorAll('#drafts [role=status]').length===1`), 'opening shows one status, no empty state and no create');
  await gate.fulfill(initial, 503, {error:{code:'dependency_unavailable'}});
  await page.waitFor(`!!document.querySelector('[data-testid=desk-error]')`, 'first-load failure');
  check(await page.eval(`!document.querySelector('[data-testid=draft-empty], [data-testid=draft-no-results], #create-draft') && !!document.querySelector('#draft-search')`), 'first-load failure is not empty and search stays reachable without enabling create');
  gate.holdGets = false;
  await page.click('#retry-drafts');
  await page.waitFor(`document.querySelectorAll('[data-testid=draft-row]').length === 24`, '24 loaded rows');
  const firstHref = `/desk/${cards[0].work_id}/read`;
  check(await page.eval(`!document.querySelector('#resume, #resume-title-toggle, [data-testid=draft-resume]') && document.querySelector('.vk-draft-row__link').getAttribute('href')===${JSON.stringify(firstHref)}`), 'removed resume has no replacement or disclosure; first row opens the authorized work');
  check(gate.requests.length===2 && gate.requests.every(u=>new URL(u).searchParams.get('limit')==='24'), 'failed initial read and retry each use only the page read');
  check(await page.eval(`document.querySelector('#draft-scope').textContent.trim()==='Hiển thị 24 tác phẩm' && document.querySelector('#draft-search-help').textContent === 'Theo tên bản thảo; gồm cả tác phẩm đã đăng'`), 'scope counts the visible page while search retains its description');
  check(await page.eval(`[...document.querySelectorAll('[data-testid=draft-row]')].every((row, i) => row.querySelector('a').getAttribute('href') === '/desk/' + ${JSON.stringify(cards)}[i].work_id + '/read' && row.querySelector('[data-testid=author-work-edit]').getAttribute('href') === '/desk/' + ${JSON.stringify(cards)}[i].work_id && !row.textContent.includes('Phiên bản') && row.querySelector('time').dateTime === '2026-11-01T08:30:00Z')`), 'every row keeps the provider work_id and raw update instant, with no visible version');
  check(manuscriptRequests === 0, 'list never fetches full manuscripts (no N+1)');
  // “Đã đăng” names a tab (VDR-DESK-TABS@r1), not a claim about any row in this private fixture.
  check(await page.eval(`(() => {
    const desk = document.querySelector('#desk').cloneNode(true);
    const tab = desk.querySelector('#desk-tab-published');
    if (!tab?.textContent.trim().startsWith('Đã đăng') || tab.getAttribute('aria-selected') !== 'true' ||
      desk.querySelector('#draft-status [data-key="published"]') ||
      document.querySelector('#draft-status-trigger').dataset.value !== 'all') return false;
    desk.querySelector('#desk-tabs').remove();
    return !desk.textContent.match(/Chưa đăng|Đã đăng|góp ý|thể loại|D-05|VINK_DEV_PRINCIPAL/);
  })()`), 'no invented publication/profile/feedback state or implementation copy');
  await page.eval(`document.querySelector('#draft-search').focus()`);
  check(await page.eval(`document.activeElement.id==='draft-search' && document.querySelector('#draft-search').placeholder==='Tìm kiếm' &&
    !document.querySelector('#open-draft-search, #close-draft-search') &&
    document.querySelector('#draft-tools').firstElementChild === document.querySelector('#desk-search-form') &&
    ['#draft-sort-trigger','#draft-status-trigger','#create-draft'].every(s => document.querySelector(s).checkVisibility())`),
    'search is the first list tool, beside status and sort, with no heading launcher');
  await page.viewport(390);
  const { nodes: deskAX } = await page.send('Accessibility.getFullAXTree');
  check(deskAX.some(node=>node.role?.value==='searchbox' && node.name?.value==='Tìm tác phẩm'), 'searchbox retains its native label');
  check(deskAX.some(node=>node.role?.value==='link' && node.name?.value.includes(cards[0].title)) && !deskAX.some(node=>node.role?.value==='button' && node.name?.value==='Xem đủ tên bản thảo'), 'accessibility tree retains the full title without resume disclosure');
  await page.send('Emulation.setEmulatedMedia', {features: [
    {name:'forced-colors',value:'active'}, {name:'prefers-reduced-motion',value:'reduce'}]});
  await page.eval(`new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))`);
  check(await page.eval(`document.activeElement.id==='draft-search' &&
    getComputedStyle(document.activeElement.closest('.vk-ui-search__shell')).outlineWidth === '2px'`),
    'reduced motion and forced colors keep a visibly focused search');
  await page.send('Emulation.setEmulatedMedia', {features:[LIGHT_SYSTEM]});

  const deskVisitPrompt = await page.eval(`document.querySelector('#create-draft [data-testid=desk-prompt-text]')?.textContent`);
  for (const theme of ['light','dark']) for (const scale of [100,150,200]) for (const width of [1536,1440,1280,1024,834,390,320]) {
    await page.viewport(width);
    await page.send('Input.dispatchMouseEvent',{type:'mouseMoved',x:0,y:0});
    await page.eval(`document.documentElement.dataset.theme='${theme}'; document.documentElement.style.fontSize='${scale}%'; document.activeElement.blur(); scrollTo(0,0)`);
    await page.eval(`Promise.all(document.getAnimations().filter(a=>Number.isFinite(a.effect.getComputedTiming().endTime)).map(a=>a.finished.catch(()=>{})))`);
    await page.capture(`desk-long-${width}-${scale}-${theme}`);
    check(await page.eval(`(() => {
      const ids = ['desk-search-form', 'create-draft', 'draft-sort-trigger', 'draft-status-trigger'];
      const [search, create, sort, statusFilter] = ids.map(id => document.getElementById(id));
      const [searchBox, createBox, sortBox, statusBox] = [search, create, sort, statusFilter].map(control => control.getBoundingClientRect());
      const cta = create.querySelector('.vk-desk-prompt__cta'), ctaBox = cta.getBoundingClientRect();
      const centerY = box => (box.top + box.bottom) / 2;
      const aligned = box => Math.abs(centerY(box) - centerY(searchBox)) <= 1;
      const heading = document.querySelector('#heading').getBoundingClientRect();
      const standard = ${scale} === 100;
      const searchStyle = getComputedStyle(search);
      const shell = search.querySelector('.vk-ui-search__shell');
      const fill = getComputedStyle(shell).backgroundColor;
      const narrowTools = ${width} <= 390;
      const createStyle = getComputedStyle(create);
      const title = document.querySelector('#desk-title').getBoundingClientRect();
      const lock = document.querySelector('.vk-desk-heading__privacy').getBoundingClientRect();
      const showAvatar = ${width} >= 834 && ${scale} === 100;
      const avatarBox = create.querySelector('.vk-desk-prompt__avatar')?.getBoundingClientRect();
      return [searchBox, ctaBox, sortBox, statusBox].every(box => box.width >= 48 && box.height >= 48 && box.left >= 0 && box.right <= innerWidth) &&
        createBox.left >= 0 && createBox.right <= innerWidth && Math.abs(createBox.left - heading.left) < 1 &&
        searchStyle.boxShadow === 'none' &&
        [shell, sort, statusFilter].every(el => !standard || Math.abs(el.getBoundingClientRect().height - 48) <= 1) &&
        getComputedStyle(sort).backgroundColor === getComputedStyle(statusFilter).backgroundColor && getComputedStyle(sort).backgroundColor !== fill &&
        getComputedStyle(statusFilter).borderRadius === '24px 8px 8px 24px' && getComputedStyle(sort).borderRadius === '8px 24px 24px 8px' &&
        [sort, statusFilter].every(el => getComputedStyle(el).fontWeight === '400' && (!standard || getComputedStyle(el).fontSize === '13px')) &&
        Math.abs(searchBox.left - createBox.left) < 1 &&
        (${width} < 834 || (!standard && ${width} <= 834) || aligned(statusBox) && aligned(sortBox)) &&
        (!narrowTools || Math.abs(searchBox.right - createBox.right) < 1 && statusBox.top >= searchBox.bottom &&
          Math.abs(sortBox.right - createBox.right) < 1 && (!standard || Math.abs(statusBox.top - sortBox.top) < 1)) &&
        create.querySelector('.vk-desk-prompt__cta-label')?.textContent === 'Viết' &&
        create.querySelector('[data-testid=desk-prompt-text]')?.textContent === ${JSON.stringify(deskVisitPrompt)} &&
        !!cta.querySelector('[data-icon=edit-outline]') && !create.querySelector('[data-icon=add]') &&
        createStyle.borderTopLeftRadius === '20px' && createStyle.borderTopWidth === '0px' && createStyle.boxShadow === 'none' &&
        (!showAvatar || (avatarBox && avatarBox.width >= 39 && avatarBox.height >= 39)) &&
        (${width} > 390 || !avatarBox || avatarBox.width === 0) &&
        [cta, sort, statusFilter].every(control => {
          const style = getComputedStyle(control);
          return (control !== cta || parseFloat(style.borderTopLeftRadius) >= control.getBoundingClientRect().height / 2) &&
            style.borderTopWidth === '0px' && style.boxShadow === 'none';
        }) &&
        searchBox.top >= createBox.bottom + 12 && searchBox.left >= createBox.left - 1 &&
        (!standard || [searchBox, ctaBox, sortBox, statusBox].every(box => Math.abs(box.height - 48) <= 1) &&
          (${width} < 834 || createBox.height >= 72) &&
          createBox.top >= heading.bottom - 1 && sortBox.top >= createBox.bottom + 12);
    })()`), `Desk ${theme} ${width}/${scale}: prompt bar above one tool row that starts with search`);
    check(await page.eval(DIRECT_WRITE), `#1010 Desk ${theme} ${width}/${scale}: direct write action`);
    check(await page.eval(`(() => {
      const row=document.querySelector('.vk-draft-row__link'), work=row.closest('.vk-author-work'), title=row.querySelector('.vk-draft-row__title'), meta=work.querySelector('.vk-draft-meta');
      const t=title.getBoundingClientRect(), m=meta.getBoundingClientRect(), r=work.getBoundingClientRect(), h=document.querySelector('#heading').getBoundingClientRect();
      const style = getComputedStyle(title);
      // Literata can extend past the line box. Check the text against the card and metadata.
      const range = document.createRange();
      range.selectNodeContents(title);
      const text = range.getBoundingClientRect();
      // The eyebrow (status · time) sits above the title, which is never clamped.
      const titleFits = style.webkitLineClamp === 'none' && style.overflow === 'visible' &&
        text.top >= m.bottom - 1 && text.bottom <= r.bottom && text.left >= r.left && text.right <= r.right;
      return !document.querySelector('#resume') && document.documentElement.scrollWidth<=innerWidth &&
        title.textContent===${JSON.stringify(cards[0].title)} && titleFits && t.top>=m.bottom-1 && m.top>=r.top &&
        !row.textContent.includes('Phiên bản') && row.getAttribute('href')===${JSON.stringify(firstHref)} && row.querySelectorAll('a,button,input').length===0 &&
        ['#drafts','.vk-draft-controls','#draft-results'].every(s=>Math.abs(document.querySelector(s).getBoundingClientRect().left-h.left)<1);
    })()`), `#213/#1011 ${theme} ${width}/${scale}: full title under its eyebrow and common list/search axis`);
    await page.eval(`document.querySelector('#draft-search').focus()`);
    await searchBarGeometry(page,'#draft-search',`Desk ${width}/${scale}/${theme}`);
    if (width === 390 && scale === 100) await draftSearchPill(page, theme);
    if (([390,1440].includes(width) && scale === 100) || (width === 320 && scale === 200)) {
      await page.eval('scrollTo(0,0)');
      await page.capture(`desk-search-focus-${width}-${scale}-${theme}`, {
        scenario: 'desk-search-tools-row', requiredTargets: ['#draft-search', '#draft-status-trigger', '#create-draft'],
      });
    }
    await page.eval(`document.activeElement.blur()`);
    await flatDeskRows(page,`Desk ${width}/${scale}/${theme}`);
    await textContrast(page,theme,'desk');
    await page.capture(`desk-list-${width}-${scale}-${theme}`);
    check(await page.eval(`(() => {
      const row=document.querySelector('.vk-draft-row__link'), arrow=row.querySelector('.vk-draft-row__open');
      const targets=['#draft-status-trigger','#draft-sort-trigger','#desk-search-form'].map(s=>document.querySelector(s).getBoundingClientRect());
      return !arrow && targets.every(r=>r.left>=0 && r.right<=innerWidth && r.width>=48 && r.height>=48);
    })()`), `#213 ${width}/${scale}: status/sort/search targets fit without shrinking`);
    check(await page.eval(`(() => {
      const create=document.querySelector('#create-draft');
      const r=create.getBoundingClientRect(), cta=create.querySelector('.vk-desk-prompt__cta'), label=create.querySelector('.vk-desk-prompt__cta-label');
      const range=document.createRange(); range.selectNodeContents(label);
      const picks=['#draft-status-trigger','#draft-sort-trigger'].map(s=>document.querySelector(s));
      return document.querySelectorAll('#create-draft').length===1 && create.type==='button' && create.closest('.vk-desk-create') && !create.closest('.vk-draft-controls') &&
        document.querySelectorAll('#desk h1').length===1 && document.querySelector('#drafts h2#draft-list-title')?.textContent==='Tác phẩm của bạn' &&
        picks.every(p=>p.getAttribute('aria-haspopup')==='menu' && p.querySelectorAll('svg[data-icon=expand-more]').length===1) &&
        label?.textContent==='Viết' && !!create.querySelector('.vk-desk-prompt') &&
        getComputedStyle(cta).backgroundColor!=='rgba(0, 0, 0, 0)' &&
        cta.querySelectorAll('svg[data-icon=edit-outline][aria-hidden=true]').length===1 && !create.querySelector('svg[data-icon=add]') &&
        r.width>=48 && r.height>=48 && r.left>=0 && r.right<=innerWidth &&
        [...range.getClientRects()].every(t=>t.left>=r.left-1 && t.right<=r.right+1 && t.top>=r.top-1 && t.bottom<=r.bottom+1) &&
        !create.querySelector('button,a,input') &&
        document.querySelector('#draft-status').getAttribute('role')==='menu';
    })()`), `#225 ${width}/${scale}/${theme}: one complete prompt bar with Viết CTA, decorative pen, and dropdown menus`);
    if (width<=390 && scale===200) {
      await page.eval(`document.querySelector('.vk-draft-row__link').focus()`); await page.key('Tab'); await page.key('Tab',SHIFT);
      const expanded = await page.eval(`(() => {
        const link = document.querySelector('.vk-draft-row__link'), active = document.activeElement;
        const title = link.querySelector('.vk-draft-row__title'), style = getComputedStyle(title);
        return { href: active.getAttribute('href'), focused: active === link && link.matches(':focus-visible'),
          overflow: style.overflow, clamp: style.webkitLineClamp };
      })()`);
      check(expanded.href === firstHref && expanded.focused && expanded.overflow === 'visible' && expanded.clamp === 'none',
        `keyboard reveals the entire title of the focused draft at 200% (${JSON.stringify(expanded)})`);
      await page.capture(`desk-title-expanded-${width}-${scale}-${theme}`);
      await page.eval(`document.querySelector('.vk-draft-row:last-child a').focus()`);
      await page.key('Tab'); await page.key('Tab',SHIFT);
      check(await page.eval(`(() => { const r=document.activeElement.getBoundingClientRect(), nav=document.querySelector('.vk-ui-bottom-nav').getBoundingClientRect(); return r.bottom<=nav.top+1 && r.top>=0; })()`), 'last row keyboard target is visible above bottom navigation');
      await page.capture(`desk-last-${width}-${scale}-${theme}`);
    }
  }
  for (const [width,height] of [[320,800],[390,844]]) {
    await page.viewport(width,height);
    await page.eval(`document.documentElement.style.fontSize=''; document.documentElement.dataset.text='200'; scrollTo(0,0); document.fonts.ready`);
    // VDR-DESK-TABS@r1 adds the tablist above the list: at 200% the list starts with it, and the
    // first card follows below the fold.
    const layout = await page.eval(`(() => {
      const tabs = document.querySelector('#desk-tabs').getBoundingClientRect(), row = document.querySelector('.vk-draft-row').getBoundingClientRect();
      return { top:tabs.top, bottom:tabs.bottom, row:row.top, left:row.left, nav:document.querySelector('#bottom-navigation').getBoundingClientRect().top,
        font:getComputedStyle(document.documentElement).fontSize, overflow:document.documentElement.scrollWidth>innerWidth };
    })()`);
    check(layout.font==='32px' && !layout.overflow && Math.abs(layout.left-16)<=1 && layout.top>=0 && layout.bottom<=layout.nav && layout.row>layout.bottom,
      `#408 the Desk tablist fits above the bottom bar at ${width}×${height}/200%: ${JSON.stringify(layout)}`);
    await page.capture(`desk-header-${width}-text200`, {
      requestedScene: { width,height,theme:'dark',scale:200 }, requiredTargets:['#heading','#desk-tabs','#bottom-navigation'],
      boundary:'Chrome-CDP viewport and in-app root text scale',
    });
  }
  await page.eval(`delete document.documentElement.dataset.text`);
  // Blank and unbroken titles retain their full accessible value and one real destination.
  for (const [variant,title] of [['blank',''],['word','[Fixture] '+'Đườngỹỷữợ'.repeat(20)]]) {
    gate.list={body:{drafts:[{...cards[0],title}]}};
    await wakeDesk(page);
    await page.waitFor(`document.querySelectorAll('[data-testid=draft-row]').length===1 && document.querySelector('.vk-draft-row__title').textContent===${JSON.stringify(title||'Bản nháp mới')}`,`one ${variant} row`);
    await page.viewport(320);
    for (const scale of [100,200]) {
      await page.eval(`document.documentElement.style.fontSize='${scale}%'; document.querySelector('.vk-draft-row__link').focus()`);
      check(await page.eval(`document.documentElement.scrollWidth<=innerWidth && getComputedStyle(document.querySelector('.vk-draft-row__title')).overflow==='visible'`), 'focused unbroken title reflows without loss');
      await page.capture(`desk-one-${variant}-320-${scale}`);
    }
  }
  await page.eval(`document.documentElement.style.fontSize = ''`);
  await page.viewport(1440);
  gate.list = { body: { drafts: cards } };
  await wakeDesk(page);
  await page.waitFor(`document.querySelectorAll('[data-testid=draft-row]').length === 24`, 'restore 24 loaded rows');
  const search = async text => {
    const requestsBefore = gate.requests.length;
    await page.eval(`document.querySelector('#draft-search').focus(); document.querySelector('#draft-search').select()`);
    await page.send('Input.insertText', { text });
    check(gate.requests.length === requestsBefore, 'unsubmitted search text does not issue a read');
    await page.key('Enter');
  };
  await page.waitFor(`document.querySelector('[data-testid=draft-result-count]').textContent.includes('24 tác phẩm')`, 'settled inventory before typing');
  await page.eval(`window.__resultAnnouncements=[]; window.__resultObserver = new MutationObserver(() => window.__resultAnnouncements.push(document.querySelector('[data-testid=draft-result-count]').textContent)); window.__resultObserver.observe(document.querySelector('[data-testid=draft-result-count]'), {childList:true,subtree:true,characterData:true})`);
  await search('duong ve');
  await page.waitFor(`document.querySelectorAll('[data-testid=draft-row]').length === 2`, 'accentless Vietnamese results');
  const filteredReads = gate.requests.length;
  await page.send('Input.insertText', {text: ' chưa gửi'});
  await page.key('Escape');
  check(await page.eval(`document.activeElement.id === 'draft-search' && document.activeElement.value === 'duong ve chưa gửi' &&
    document.querySelector('#draft-filter').textContent.includes('“duong ve”') &&
    !document.querySelector('#draft-filter').textContent.includes('chưa gửi') &&
    document.querySelectorAll('[data-testid=draft-row]').length === 2 &&
    !location.search`), 'Escape keeps the unsubmitted buffer; the filter names the applied query');
  await page.capture('desk-applied-filter-1440', {
    scenario: 'desk-search-tools-row', requiredTargets: ['#draft-filter', '#draft-search', '#clear-draft-filter'],
  });
  // DevTools bypasses the browser's platform shortcut dispatch. Send its native edit command.
  const undoKey = { key: 'z', code: 'KeyZ', modifiers: page.mod, windowsVirtualKeyCode: 90 };
  await page.send('Input.dispatchKeyEvent', { ...undoKey, type: 'rawKeyDown', commands: ['undo'] });
  await page.send('Input.dispatchKeyEvent', { ...undoKey, type: 'keyUp' });
  check(await page.eval(`document.activeElement.value === 'duong ve' &&
    document.querySelector('#draft-filter').textContent.includes('“duong ve”')`),
    '#531 native Undo edits only the unsubmitted buffer');
  await page.click('#clear-draft-filter');
  await page.waitFor(`!document.querySelector('#draft-filter') && document.querySelectorAll('[data-testid=draft-row]').length === 24`,
    'clear the applied filter');
  check(gate.requests.length === filteredReads + 1 && !new URL(gate.requests.at(-1)).searchParams.get('q'),
    '#531 editing issues no reads, clear issues one unfiltered read');
  await search('mưa');
  await page.waitFor(`document.querySelector('#draft-scope').textContent.trim() === 'Hiển thị 1 tác phẩm'`,
    'one Vietnamese title matches mưa');
  for (const width of [1440, 390]) {
    await page.viewport(width);
    check(await page.eval(`(() => {
      const tools = document.querySelector('#draft-tools'), filter = document.querySelector('#draft-filter');
      const count = document.querySelector('#draft-scope');
      return filter.textContent.includes('Đang lọc theo “mưa”') &&
        filter.querySelector('#clear-draft-filter').textContent.trim() === 'Bỏ lọc tên' &&
        filter.getBoundingClientRect().top >= tools.getBoundingClientRect().bottom &&
        filter.nextElementSibling === count && count.checkVisibility() &&
        count.getBoundingClientRect().bottom >= filter.getBoundingClientRect().top &&
        document.documentElement.scrollWidth <= innerWidth;
    })()`), `#1173 filter and count below the tools at ${width}px`);
    await page.capture(`desk-mua-${width}`, {
      scenario: 'desk-search-tools-row', requiredTargets: ['#draft-search', '#draft-filter', '#draft-scope'],
    });
  }
  await page.viewport(1440);
  await search('ĐƯỜNG VỀ CÓ NẮNG'.normalize('NFD'));
  await page.waitFor(`document.querySelectorAll('[data-testid=draft-row]').length === 1`, 'combining accented results');
  await search('không có tên này');
  await page.waitFor(`document.querySelector('[data-testid=draft-no-results]')`, 'no results');
  check(await page.eval(`document.activeElement.id==='draft-search'`), 'submitting a server query preserves focus');
  await page.waitFor(`document.querySelector('[data-testid=draft-result-count]').textContent.trim()==='Không có kết quả'`, 'one settled no-result announcement');
  check(await page.eval(`window.__resultAnnouncements.length>=3 && document.querySelectorAll('#drafts [role=status]').length===1`), 'one live result status reports each completed server query');
  check(await page.eval(`document.querySelector('#draft-scope').getBoundingClientRect().width <= 1 &&
    document.querySelector('[data-testid=draft-no-results]').innerText.includes('Không tìm thấy tác phẩm phù hợp.')`),
    'the empty state alone shows the miss while the live region announces it');
  await page.eval(`window.__resultObserver.disconnect()`);
  check(await page.eval(`!document.querySelector('[data-testid=draft-empty]') && !!document.querySelector('#create-draft') && !!document.querySelector('#draft-search')`), 'filtered miss is not first-use; create and search remain reachable');
  await page.viewport(390);
  await page.eval(`document.querySelector('#drafts').scrollIntoView({ block: 'start' })`);
  await page.capture('desk-no-results-390');
  check(await page.eval(`!!document.querySelector('[data-testid=draft-no-results] .vk-empty-state__actions #clear-draft-search.vk-ui-button--tonal') && document.querySelectorAll('#desk .vk-ui-button--filled').length===0 && document.querySelectorAll('#desk .vk-desk-prompt__cta').length===1 && !!document.querySelector('#create-draft .vk-desk-prompt__cta')`), 'F-16 clear is tonal and create is the sole filled action in no-results');
  await captureRecovery(page, 'desk-no-results', '[data-testid=draft-no-results]');
  await page.click('#clear-draft-search');
  await page.waitFor(`document.querySelectorAll('[data-testid=draft-row]').length === 24`, 'clear query');
  await page.waitFor(`document.activeElement?.id === 'draft-search'`, 'clearing draft results restores search focus');
  await page.click('#draft-sort-trigger');
  await page.waitFor(`document.querySelector('#draft-sort [data-key="title"]')?.checkVisibility()`, 'sort menu opens');
  await page.click('#draft-sort [data-key="title"]');
  await page.waitFor(`document.querySelector('[data-testid=draft-row]').textContent.includes('[Fixture] Bản thảo 10')`, 'title sort');
  check(await page.eval(`[...document.querySelectorAll('[data-testid=draft-row]')].every(row=>!row.textContent.includes('Phiên bản') && row.querySelector('time').dateTime==='2026-11-01T08:30:00Z')`), 'sorting preserves raw instants and compact metadata');
  await search('duong ve');
  await page.eval(`window.__draftSearchInput = document.querySelector('#draft-search'); window.__draftSubmits=0; document.querySelector('.vk-draft-search').addEventListener('submit',()=>window.__draftSubmits++)`);
  await page.key('Enter');
  await page.click('.vk-draft-search button[type=submit]');
  check(await page.eval(`!location.search && window.__draftSubmits===2 && document.querySelectorAll('[data-testid=draft-row]').length===2`), 'Desk Enter and click submit query the server without URL persistence and preserve server sort');
  await page.eval(`window.__draftSearchInput.dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true}))`);
  await page.eval(`window.__draftSearchInput.focus()`);
  await page.key('Enter');
  check(await page.eval(`window.__draftSubmits===2 && !location.search && window.__draftSearchInput.value==='duong ve'`), 'Desk synthetic composition Enter never submits or clears the private query');
  await page.eval(`window.__draftSearchInput.dispatchEvent(new CompositionEvent('compositionend',{bubbles:true}))`);
  gate.list = { status: 503, body: { error: { code: 'dependency_unavailable', message: 'test fixture' } } };
  gate.holdGets = true;
  const rowTop = `document.querySelector('#draft-results').getBoundingClientRect().top + scrollY`;
  // Measure refresh from the settled search layout, after its independent disclosure transition.
  const beforeRefresh = await page.eval(rowTop);
  await wakeDesk(page);
  const pendingRefresh = await gate.next('gets');
  check(await page.eval(`document.querySelector('[data-testid=draft-content]').getAttribute('aria-busy') === 'true' && document.querySelectorAll('[data-testid=draft-row]').length === 2 && window.__draftSearchInput === document.querySelector('#draft-search') && document.querySelector('#draft-search').value === 'duong ve' && !location.search`), 'pending refresh keeps loaded rows and private query/input without URL persistence');
  check(Math.abs(await page.eval(rowTop) - beforeRefresh) <= 1 && await page.eval(`
    document.querySelector('#draft-scope [data-testid=author-work-stale]').textContent==='Đang tải lại…' &&
    document.querySelector('#create-draft').getAttribute('aria-disabled')!=='true' &&
    !document.querySelector('#create-draft').disabled`), 'F-17 refresh keeps list geometry, marks the action busy and permits independent creation');
  gate.holdGets = false;
  await gate.answerGet(pendingRefresh);
  await page.waitFor(`document.querySelector('[data-testid=desk-error]')`, 'dependency failure');
  check(await page.eval(`!document.querySelector('[data-testid=draft-empty]') && document.querySelectorAll('[data-testid=draft-row]').length === 2 && document.querySelector('#draft-search').value === 'duong ve' && document.querySelector('[data-testid=desk-error]').textContent.includes('tải thành công gần nhất') && window.__draftSearchInput === document.querySelector('#draft-search')`), 'temporary refresh failure preserves the labelled last-success list, query and input identity');
  check(await page.eval(`!!document.querySelector('[data-testid=desk-error] .vk-empty-state__actions #retry-drafts')`), 'draft retry belongs to the error panel');
  await captureRecovery(page, 'desk-unavailable', '[data-testid=desk-error]');
  for (const theme of ['light', 'dark']) {
    await page.eval(`document.documentElement.dataset.theme = '${theme}'`);
    await page.eval(`Promise.all(document.getAnimations().filter(a => Number.isFinite(a.effect.getComputedTiming().endTime)).map(a => a.finished.catch(() => {})))`);
    for (const width of [1440, 320]) {
      await page.viewport(width);
      await page.eval(`scrollTo(0, 0)`);
      await page.capture(`desk-error-${width}-${theme}`);
    }
  }
  gate.list = { body: { drafts: cards } };
  await page.click('#retry-drafts');
  await page.waitFor(`document.querySelectorAll('[data-testid=draft-row]').length === 2`, 'retry with preserved query');
  check(await page.eval(`document.querySelector('#draft-search').value === 'duong ve' && document.querySelector('#draft-sort-trigger').dataset.value === 'title'`), 'query and sort survive failed refresh and retry');
  await page.waitFor(`document.querySelector('[data-testid=draft-content]').getAttribute('aria-busy') === 'false'`, 'retry settled before lifecycle hints');
  gate.holdGets = true;
  const beforeReconnectPosts = gate.postCount;
  const beforeBackgroundRefresh = await page.eval(rowTop);
  await page.eval(`document.querySelector('#draft-search').focus()`);
  await wakeDesk(page);
  await page.eval(`for (const name of ['online','focus','pageshow']) window.dispatchEvent(new Event(name))`);
  const backgroundList = await gate.next('gets');
  await sleep(150);
  check(gate.gets.length === 0 && gate.postCount === beforeReconnectPosts, 'Desk reconnect burst coalesces one GET and sends no mutation');
  check(await page.eval(`document.activeElement === window.__draftSearchInput && window.__draftSearchInput === document.querySelector('#draft-search') && window.__draftSearchInput.value === 'duong ve'`), 'background Desk refresh keeps the focused search node and private query');
  gate.holdGets = false;
  await gate.answerGet(backgroundList);
  await page.waitFor(`document.querySelector('[data-testid=draft-content]').getAttribute('aria-busy') === 'false'`, 'background Desk refresh accepted');
  check(Math.abs(await page.eval(rowTop) - beforeBackgroundRefresh)<=1, 'F-17 an accepted refresh of the same rows keeps the list position');
  check(await page.eval(`document.activeElement === window.__draftSearchInput`), 'background completion does not move focus');
  gate.list = { status: 403, body: { error: { code: 'forbidden', message: 'test fixture' } } };
  await wakeDesk(page);
  await page.waitFor(`document.querySelector('[data-testid=desk-access]')?.textContent.includes('không có quyền')`, 'forbidden dashboard');
  check(await page.eval(`!document.querySelector('[data-testid=draft-empty], #draft-list-title, #draft-search, #retry-drafts, #create-draft')`), 'forbidden clears the private heading and controls and keeps a distinct access state');
  await page.waitFor(`document.activeElement.id === 'desk-title'`, 'revoking the focused private search falls back to the Desk heading');
  await captureRecovery(page, 'desk-forbidden', '[data-testid=desk-access]');
  gate.list = { status: 401, body: { error: { code: 'unauthenticated', message: 'test fixture' } } };
  await page.reload();
  await page.waitFor(`document.querySelector('[data-testid=desk-access]')?.textContent.includes('Phiên đăng nhập cần được kiểm tra lại')`, 'unauthenticated dashboard while fixture standing remains active');
  await captureRecovery(page, 'desk-unauthenticated', '[data-testid=desk-access]');
  check(await page.eval(`!document.querySelector('#draft-list-title, #create-draft, #retry-drafts') && document.querySelector('[data-testid=desk-access] a').getAttribute('href').startsWith('/me')`), '401 during an active standing goes to Account for reconciliation');
  gate.list = { body: { drafts: cards } };
  await page.reload();
  await page.waitFor(`document.querySelector('#draft-results .vk-draft-row')`, 'list restored before a session-loss race');
  gate.holdGets = true;
  await wakeDesk(page);
  const expiredRefresh = await gate.next('gets');
  await page.click('#draft-search');
  await page.waitFor(`document.activeElement.id === 'draft-search'`, 'private search is focused during refresh');
  const latePosts = gate.postCount;
  await gate.fulfill(expiredRefresh, 401, { error: { code: 'unauthenticated' } });
  await page.waitFor(`document.querySelector('[data-testid=desk-access]') && !document.querySelector('#draft-list-title, #draft-results, #create-draft')`, 'F-17 session loss during refresh immediately clears the private list and create');
  await page.eval('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))');
  check(gate.postCount === latePosts && await page.eval(`location.pathname==='/desk' && !document.querySelector('#draft-results, #create-draft')`), 'F-17 a denied session cannot start writing');
  gate.holdGets = true;
  gate.list = { body: { drafts: [] } };
  await page.reload();
  const typedEmpty = await gate.next('gets');
  await page.typeAtEnd('#draft-search', ' ');
  await gate.answerGet(typedEmpty);
  await page.waitFor(`document.querySelector('[data-testid=draft-empty]') && document.activeElement.id === 'draft-search'`,
    '#1173 whitespace is still editable before submission');
  await page.key('Backspace');
  await page.waitFor(`document.querySelector('#draft-tools').hidden && document.activeElement.id === 'desk-title'`,
    '#1173 native deletion of the last character returns focus to the heading');
  await page.reload();
  const initialEmpty = await gate.next('gets');
  await page.typeAtEnd('#draft-search', 'duong ve');
  gate.holdGets = false;
  await gate.answerGet(initialEmpty);
  await page.waitFor(`document.querySelector('[data-testid=draft-empty]')`, 'authorized unfiltered empty dashboard');
  await page.key('Enter');
  await page.waitFor(`document.querySelector('[data-testid=draft-no-results]')`, 'empty filtered result is still a search miss');
  await page.click('#clear-draft-search');
  await page.waitFor(`document.querySelector('[data-testid=draft-empty]')`, 'unfiltered empty dashboard');
  check(await page.eval(`document.querySelectorAll('#create-draft').length === 1 && document.querySelector('#create-draft .vk-desk-prompt__cta-label')?.textContent === 'Viết' && !document.querySelector('[data-testid=draft-resume]')`), 'empty has exactly one primary create action');
  check(await page.eval(`document.querySelector('#create-draft').getBoundingClientRect().bottom <= document.querySelector('[data-testid=draft-empty]').getBoundingClientRect().top`), 'first create stays above the empty artwork');
  await page.waitFor(`document.activeElement.id === 'desk-title' &&
    !document.querySelector('#draft-search').checkVisibility()`, '#1014 clearing an empty library hides the tools and returns focus to Bàn viết');
  check(await page.eval(`document.querySelector('#desk-search-form').getBoundingClientRect().height === 0`),
    '#1014 the empty library reserves no space for a search field');
  await captureRecovery(page, 'desk-empty', '.vk-draft-list:has([data-testid=draft-empty]) .vk-desk-create');
  for (const theme of ['light', 'dark']) {
    await page.eval(`document.documentElement.dataset.theme = '${theme}'`);
    await page.eval(`Promise.all(document.getAnimations().filter(a => Number.isFinite(a.effect.getComputedTiming().endTime)).map(a => a.finished.catch(() => {})))`);
    for (const width of [1440, 320]) {
      await page.viewport(width);
      await page.eval(`scrollTo(0, 0)`);
      await page.capture(`desk-empty-${width}-${theme}`);
    }
  }
  check(manuscriptRequests === 0, 'search, sort and refresh never prefetch manuscripts');
  page.cdp.listeners = page.cdp.listeners.filter(listener => listener !== countManuscripts);
  gate.list = null;
  await page.goto(`${args.base}/desk?tab=drafts`);
  await page.waitFor("document.querySelector('#create-draft')", 'real list');
  const before = await page.eval(`fetch('/api/v1/drafts').then(r=>r.json()).then(list=>list.drafts.map(d=>d.work_id))`);
  const postsBefore = gate.postCount;
  await page.eval("document.querySelector('#create-draft').click(); document.querySelector('#create-draft')?.click()");
  await page.waitFor(EDITOR_READY, 'local editor opens');
  check(gate.postCount === postsBefore, 'opening twice creates no server draft');
  await page.typeInBody('# Mưa đầu');
  const lost = await gate.next('posts');
  gate.dropAck = true;
  await page.send('Fetch.continueRequest', { requestId: lost });
  await page.waitStatus('failed');
  check(gate.droppedStatus === 201 && gate.postCount === postsBefore + 1, 'the real first write committed but lost its response');
  const resumed = new Wire(page);
  await page.typeInBody(' mùa');
  await page.waitStatus('saved', 'the first write recovers without replaying POST');
  const recovered = await page.eval("location.pathname.split('/').pop()");
  page.cdp.listeners = page.cdp.listeners.filter(listener => listener !== resumed.listener);
  const reconciled = await page.draft(recovered);
  check(resumed.count('GET', '/drafts/' + recovered) === 1 &&
    resumed.count('PUT', '/drafts/' + recovered) === 1 &&
    reconciled.version === 2 && reconciled.document.source === '# Mưa đầu mùa',
    'GET confirms the original POST before one conditional update of the newer text');
  await page.click('.vk-editor-heading__back');
  await page.waitFor("document.querySelector('.vk-draft-row__link')", 'back to the saved draft');
  const after = await page.eval(`fetch('/api/v1/drafts').then(r => r.json()).then(list => list.drafts.map(d => d.work_id))`);
  const created = after.filter(id => !before.includes(id));
  check(created.length === 1 && created[0] === recovered && gate.postCount === postsBefore + 1, 'readback reconciles one durable work without replaying POST');
  check(await page.eval(`!!document.querySelector('.vk-draft-row__link[href="/desk/${created[0]}/read"]')`), 'reconciled draft is an ordinary row');
  const editorLink = '.vk-draft-row__link[href="/desk/' + created[0] + '/read"]';
  for (const [width,height] of [[768,1024], [360,800], [390,844]]) {
    await page.viewport(width,height);
    check(await page.eval(`!document.querySelector(${JSON.stringify(editorLink + ' .vk-draft-row__open')})`), `#410 the editor link has no decorative arrow at ${width}×${height}`);
  }
  check(await page.eval(`(() => {
    const link = document.querySelector(${JSON.stringify(editorLink)}), status = link.closest('.vk-author-work').querySelector('.vk-author-work__status');
    status.scrollIntoView({block:'center', behavior:'instant'}); const r = status.getBoundingClientRect();
    return document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2) === link;
  })()`), '#1371 the title link covers the whole row');
  await page.click(editorLink);
  // #1153 AC-04/05: the row reads the real private draft first; Sửa opens the same draft.
  await page.waitFor(`location.pathname === '/desk/${created[0]}/read' && document.querySelector('#draft-read-content') && document.querySelector('#draft-read-actions-trigger')`, '#1153 row opens the real draft read-only');
  check(await page.eval(`!document.querySelector('.cm-editor, [contenteditable=true], #publication') && !document.querySelector('#work-endorsement, #discussion') && document.activeElement?.closest('#draft-read-content') === null && document.querySelector('meta[name=robots]')?.content.includes('noindex')`), '#1153 the draft view has no editor, public feedback or focused field');
  await draftReadLayout(page);
  await page.key('Enter');
  await page.waitFor("document.activeElement?.getAttribute('role') === 'menuitem'", 'menu opens at edit');
  await page.key('Escape');
  await page.waitFor("document.activeElement.id === 'draft-read-actions-trigger'", 'Escape restores trigger');
  await page.key('Enter');
  await page.waitFor("document.activeElement?.getAttribute('role') === 'menuitem'", 'edit action focused');
  await page.key('Enter');
  await page.waitFor(`${EDITOR_READY} && ${TAGS_READY} && location.pathname === '/desk/${created[0]}'`, 'Sửa opens the real draft and its tags');
  check((await page.status()) === 'saved', 'reconciled draft opens at its real saved version');
  await onlyForMe(page);
  const renamed = '[Fixture] Tiêu đề vừa sửa — tiếng Việt ỹ ỷ ữ ợ';
  const paragraph = 'Một đoạn văn dưới tiêu đề.';
  await page.typeInBody(''); await page.key('a', page.mod); await page.send('Input.insertText',{text:'# '+renamed+'\n\n'+paragraph});
  await page.click('#save');
  await page.waitStatus('saved', 'Save submits the dirty editor and the server confirms it');
  await page.click('.vk-editor-heading__back');
  await page.waitFor(`location.pathname === '/desk' && document.querySelector('.vk-draft-row__link')`, 'return to dashboard');
  check(await page.eval(`document.querySelector('.vk-draft-row__link[href="/desk/${created[0]}/read"] .vk-draft-row__title').textContent===${JSON.stringify(renamed)}`), 'return after real save shows the acknowledged title on its work row');
  check((await (await fetch(args.base+'/api/v1/drafts/'+created[0])).json()).version === reconciled.version + 1, 'the real saved DTO version/CAS still advances without a visible version');
  // The same real row opens by keyboard and by a browser touch event, without a
  // second nested target or a tooltip/disclosure needed to read its full title.
  await page.viewport(390);
  const realRow = '.vk-draft-row__link[href="/desk/' + created[0] + '/read"]';
  await page.eval(`document.querySelector(${JSON.stringify(realRow)}).focus()`);
  await page.key('Tab'); await page.key('Tab', SHIFT);
  check(await page.eval(`document.activeElement.matches(${JSON.stringify(realRow)} + ':focus-visible')`), 'recent row has visible keyboard focus');
  const { nodes: rowAX } = await page.send('Accessibility.getFullAXTree');
  check(rowAX.some(node => node.role?.value === 'link' && node.name?.value.includes(renamed)), 'recent row accessibility name retains the complete title');
  await page.key('Enter');
  await page.waitFor(`location.pathname === '/desk/${created[0]}/read' && document.querySelector('#draft-read-header h1')?.textContent.includes(${JSON.stringify(renamed)})`, 'keyboard opens the same real row to read');
  check(await page.eval(`document.querySelectorAll('#draft-read-header h1').length === 1
    && !document.querySelector('#draft-read-content h1, #draft-read-empty')
    && document.querySelector('#draft-read-content').textContent.includes(${JSON.stringify(paragraph)})
    && !!document.querySelector('#draft-read-header #draft-read-meta')
    && !document.title.includes(${JSON.stringify(renamed)})`), '#1171 Markdown title appears once before the timestamp and out of the page title');
  const draftFrame = await fetch(args.base + '/desk/' + created[0] + '/read');
  check(draftFrame.ok && draftFrame.headers.get('cache-control')?.includes('no-store')
    && !(await draftFrame.text()).includes(renamed), '#1171 private SSR frame excludes the draft title and is never stored');
  await page.capture('draft-read-markdown', { requiredTargets: ['#draft-read-meta', '#draft-read-header h1'] });
  await page.click('#draft-read-back');
  await page.waitFor(`document.querySelector(${JSON.stringify(realRow)})`, 'return to the same recent row');
  const point = await page.eval(`(() => {
    const title = document.querySelector(${JSON.stringify(realRow)});
    title.scrollIntoView({block:'center'}); const r = title.getBoundingClientRect();
    return {x:r.left + r.width / 2, y:r.top + r.height / 2};
  })()`);
  await page.send('Emulation.setTouchEmulationEnabled', { enabled: true });
  await page.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ ...point, id: 1 }] });
  await page.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  await page.waitFor(`location.pathname === '/desk/${created[0]}/read' && document.querySelector('#draft-read-content')`, 'touch opens the same real row to read');
  await page.send('Emulation.setTouchEmulationEnabled', { enabled: false });
  await page.click('#draft-read-back');
  await page.waitFor(`document.querySelector(${JSON.stringify(realRow)})`, 'return after touch navigation');
  const rowUrl = `${args.base}/desk/${created[0]}/read`;
  const priorTargets = (await page.cdp.send('Target.getTargets')).targetInfos.map(target => target.targetId);
  await page.click(realRow, page.mod);
  let opened;
  for (let attempt = 0; attempt < 50 && !opened; attempt++) {
    const { targetInfos } = await page.cdp.send('Target.getTargets');
    opened = targetInfos.find(target => target.type === 'page' && target.url === rowUrl && !priorTargets.includes(target.targetId));
    if (!opened) await sleep(100);
  }
  check(opened && await page.eval(`location.pathname === '/desk'`), 'modifier-click opens the same draft view in a new tab, leaving the Desk in place');
  await page.cdp.send('Target.closeTarget', { targetId: opened.targetId });
  await page.viewport(1440);
  await page.click(realRow);
  await page.waitFor("document.querySelector('#draft-read-actions-trigger')", 'read to delete');
  const deleteMenu = async () => {
    await page.click('#draft-read-actions-trigger');
    await page.waitFor("document.activeElement?.getAttribute('role') === 'menuitem'", 'menu focused');
    await page.key('End'); await page.key('Enter');
    await page.waitFor("document.querySelector('#delete-work-dialog[open] #confirm-work-deletion')?.getAttribute('aria-disabled') !== 'true' && document.querySelector('#delete-work-dialog[open] #confirm-work-deletion')", 'confirm is ready');
  };
  await deleteMenu();
  await page.click('#cancel-work-deletion');
  await page.waitFor("document.activeElement.id === 'draft-read-actions-trigger'", 'cancel restores menu focus');
  check((await page.draft(created[0])).title === renamed, 'cancel leaves the named draft intact');
  await deleteMenu();
  await page.click('#confirm-work-deletion');
  await page.waitFor(`location.search === '?tab=drafts' && document.querySelector('#create-draft') && !document.querySelector(${JSON.stringify(realRow)})`, 'deletion returns to drafts without the deleted row');
  await gate.disable();
  await page.viewport(1440);
  await page.eval(`document.documentElement.removeAttribute('data-theme')`);
}

// Native browser submission is a separate boundary from the hydrated router's Form handler.
async function nativeExploreSearch(page) {
  console.log('Explore native GET with page JavaScript disabled:');
  const enter = async () => {
    // A native GET replaces this execution context. Wait for its SSR result below,
    // rather than Page.key's animation-frame evaluation in the departing document.
    for (const type of ['keyDown', 'keyUp']) {
      await page.send('Input.dispatchKeyEvent', { type, key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13, nativeVirtualKeyCode: 13, ...(type === 'keyDown' ? { text: '\r' } : {}) });
    }
  };
  // A no-JS document cannot consume HydrationScripts' WASM preload. Block both
  // assets here, as in the bootstrap checks, so the next hydrated document cannot
  // wait behind a stranded same-URL preload (observed ~20s in cold debug builds).
  await page.send('Network.setBlockedURLs', { urls: [`${args.base}/pkg/vink.js*`, `${args.base}/pkg/vink_bg.wasm*`] });
  await page.send('Emulation.setScriptExecutionDisabled', { value: true });
  try {
    await page.goto(`${args.base}/?q=old&q=duplicate&unused=1`);
    check(await page.eval(`document.documentElement.dataset.hydrated !== 'true' && document.querySelector('#public-search').method === 'get' && document.querySelector('#public-query').name === 'q'`), 'unhydrated SSR retains the real GET form and named input');
    await page.eval(`window.__nativeSearchDocument = true; document.querySelector('#public-query').focus(); document.querySelector('#public-query').select()`);
    await page.send('Input.insertText', { text: 'mua tren pho cu' });
    await enter();
    await page.waitFor(`location.search === '?q=mua+tren+pho+cu' && document.querySelectorAll('.vk-public-row').length === 1 && window.__nativeSearchDocument === undefined`, 'native Enter performs a new SSR GET with one q');
    check(await page.eval(`document.documentElement.dataset.hydrated !== 'true' && JSON.stringify([...new URL(location.href).searchParams.keys()]) === '["q"]'`), 'native GET replaces duplicate/obsolete parameters without an empty submitter pair');
    await page.eval(`document.querySelector('#clear-public-search').focus()`);
    await enter();
    await page.waitFor(`!location.search && document.querySelector('#public-query')?.value === '' && document.querySelectorAll('.vk-public-row').length === 1`, 'native clear anchor navigates to / without submitting');
    check(true, 'keyboard clear navigates to / with page JavaScript still disabled');
    await page.eval(`document.querySelector('#public-query').focus()`);
    await page.send('Input.insertText', { text: 'không có tác phẩm này' });
    // The usual click helper waits for page rAF callbacks, which disabled page JS cannot run.
    const point = await page.eval(`(() => {
      const button = document.querySelector('#public-search button[type=submit]');
      button.scrollIntoView({ block: 'center' });
      const r = button.getBoundingClientRect();
      return { x: r.x + r.width / 2, y: r.y + r.height / 2 };
    })()`);
    for (const type of ['mousePressed', 'mouseReleased']) {
      await page.send('Input.dispatchMouseEvent', { type, ...point, button: 'left', clickCount: 1 });
    }
    await page.waitFor(`document.querySelector('[data-testid=public-no-results]') && new URL(location.href).searchParams.get('q') === 'không có tác phẩm này'`, 'native submit button renders the SSR no-results state');
    check(true, 'native submit button returns the correct SSR no-results state');
  } finally {
    await page.send('Emulation.setScriptExecutionDisabled', { value: false });
    await page.send('Network.setBlockedURLs', { urls: [] });
  }
}

async function publicReading(page) { await discoveryReading(page, { args, check, textContrast }); }

// The border box must fit the viewport AND every clipping ancestor. A successful .focus()
// or unchanged window.scrollX is compatible with a clipped or covered action.
function editorTargetGeometry(selector) {
  const el = document.querySelector(selector);
  const root = document.documentElement;
  const page = { scrollX, scrollY, scrollWidth: root.scrollWidth, clientWidth: root.clientWidth };
  if (!el?.checkVisibility({ visibilityProperty: true, opacityProperty: true })) {
    return { selector, present: Boolean(el), full: false, hit: false, page };
  }
  const rect = el.getBoundingClientRect();
  const clip = { left: 0, right: root.clientWidth, top: 0, bottom: innerHeight };
  let owner = document.scrollingElement;
  for (let node = el.parentElement; node && node !== root; node = node.parentElement) {
    const css = getComputedStyle(node);
    const bounds = node.getBoundingClientRect();
    const left = bounds.left + node.clientLeft;
    const top = bounds.top + node.clientTop;
    if (css.overflowX !== 'visible') {
      clip.left = Math.max(clip.left, left);
      clip.right = Math.min(clip.right, left + node.clientWidth);
    }
    if (css.overflowY !== 'visible') {
      clip.top = Math.max(clip.top, top);
      clip.bottom = Math.min(clip.bottom, top + node.clientHeight);
    }
    if (owner === document.scrollingElement && /auto|scroll/.test(css.overflowY)) owner = node;
  }
  const full = rect.width > 0 && rect.height > 0 &&
    rect.left >= clip.left - 1 && rect.right <= clip.right + 1 &&
    rect.top >= clip.top - 1 && rect.bottom <= clip.bottom + 1;
  const x = (rect.left + rect.right) / 2;
  const inset = Math.min(6, rect.height / 4);
  const hit = full && [rect.top + inset, (rect.top + rect.bottom) / 2, rect.bottom - inset]
    .every(y => el.contains(document.elementFromPoint(x, y)));
  const style = getComputedStyle(el);
  const label = el.querySelector('.vk-ui-button__label') ?? el;
  return {
    selector, present: true, full, hit, rect: rect.toJSON(), clip, page,
    focused: el === document.activeElement,
    focusRing: el.matches(':focus-visible') && parseFloat(style.outlineWidth) > 0,
    labelFits: label.scrollWidth <= label.clientWidth + 1,
    disabled: el.matches(':disabled,[aria-disabled=true]'),
    description: el.getAttribute('aria-describedby')?.split(/\s+/)
      .map(id => document.getElementById(id)?.textContent.trim()).join(' ') ?? null,
    owner: { id: owner.id || owner.tagName, scrollTop: owner.scrollTop,
      scrollHeight: owner.scrollHeight, clientHeight: owner.clientHeight,
      scrollWidth: owner.scrollWidth, clientWidth: owner.clientWidth },
    scrollWidth: el.scrollWidth, clientWidth: el.clientWidth,
  };
}

const editorTarget = (page, selector) => page.eval(`(${editorTargetGeometry})(${JSON.stringify(selector)})`);
const fitsEditorAction = m => m.full && m.hit && m.labelFits && m.rect.width >= 44 && m.rect.height >= 44 &&
  m.page.scrollWidth <= m.page.clientWidth + 1 && m.owner.scrollWidth <= m.owner.clientWidth + 1;
const editorLayoutReady = page => page.eval(`document.fonts.ready.then(() => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r))))`);
const editorSceneName = (stem, { width, height, scale, theme }) => `${stem}-${width}x${height}-${scale}-${theme}`;
const captureEditorScene = (page, stem, editorScene, evidence) =>
  page.capture(editorSceneName(stem, editorScene), { editorScene, boundary: 'CDP root font override; synthetic LocalFixture', ...evidence });

async function openTextConflict(page) {
  if (!await page.eval("document.querySelector('#editor-text-conflict')?.open")) {
    await page.click('#save-recovery-jump');
    await page.waitFor("document.querySelector('#editor-text-conflict')?.open", 'open conflict confirmation');
  }
}

async function editorRecoveryScene(page, kind, scene, stem) {
  const conflict = kind === 'conflict';
  const trigger = conflict ? '#save-recovery-jump' : '#save';
  const workspace = `() => ['#editor-paper', '#work-options'].map(s => {
    const el = document.querySelector(s);
    // A hidden mobile rail has no document coordinates. Tracking its zero rect
    // plus scrollY would count a scroll to the menu as movement of the paper.
    if (!el.checkVisibility()) return null;
    const r = el.getBoundingClientRect();
    return [r.x, r.y + scrollY, r.width];
  })`;
  await page.eval(`document.querySelector('${trigger}').scrollIntoView({block:'start'})`);
  await editorLayoutReady(page);
  check(fitsEditorAction(await editorTarget(page, trigger)), `${stem}: toolbar recovery fits`);
  const before = await page.eval(`(${workspace})()`);
  if (conflict) {
    await openTextConflict(page);
    await page.waitFor("document.activeElement.id === 'editor-text-conflict-title'", 'conflict title receives initial focus');
    await page.key('Tab');
    check(await page.eval("document.activeElement.id === 'conflict-stay'"), 'Tab reaches the safe conflict action');
    await page.key('Tab');
    check(await page.eval("document.activeElement.id === 'keep-mine'"), 'overwrite remains a separate explicit action');
  } else {
    await page.click('#editor-work-actions-toggle');
    await page.waitFor(scene.width < 760
      ? "document.querySelector('#editor-work-actions')?.open === true"
      : "document.querySelector('#editor-work-actions').matches(':popover-open')",
      'retry details open');
  }
  const after = await page.eval(`(${workspace})()`);
  check(before[0] && JSON.stringify(after) === JSON.stringify(before),
    `${stem}: recovery leaves paper and options geometry intact ${JSON.stringify({ before, after })}`);
  await captureEditorScene(page, stem, scene, { target: conflict ? '#editor-text-conflict' : '#editor-save-details' });
  if (conflict) {
    await page.key('Escape');
    await page.waitFor("!document.querySelector('#editor-text-conflict').open && document.activeElement.id === 'save-recovery-jump'", 'Escape restores conflict trigger focus');
  } else if (scene.width < 760) {
    await page.click('#editor-work-actions-close');
    await page.waitFor("!document.querySelector('#editor-work-actions')?.open", 'mobile retry details close');
  } else {
    await page.click('#editor-work-actions-toggle');
  }
}

async function leaveActionScene(page, scene, stage, expected, disabled = []) {
  const dialog = '#leave-editor';
  const title = `${dialog} .vk-ui-dialog__title`;
  const stem = `editor-leave-${stage}`;
  const name = editorSceneName(stem, scene);
  const read = () => Promise.all(expected.map(id => page.eval(buildTargetGeometryScript(`#${id}`))));
  await editorLayoutReady(page);
  const modalTop = await page.eval(buildModalInspectionScript(dialog));
  const branchTopEval = evaluateLeaveModalBranch(modalTop, stage);
  check(branchTopEval.ok, `${name}: leave modal branch (${stage}) passes (${branchTopEval.reasons.join('; ')})`);
  const inventory = await page.eval(`[...document.querySelectorAll('${dialog} button')].map(b => b.id)`);
  check(inventory.join() === expected.join(), `${name}: exact action inventory ${JSON.stringify(inventory)}`);
  const anatomy = await page.eval(`(() => {
    const d = document.querySelector('${dialog}');
    const panel = d.querySelector('.vk-ui-dialog__panel');
    const ps = getComputedStyle(panel);
    const padLeft = parseFloat(ps.paddingLeft), padRight = parseFloat(ps.paddingRight);
    const padTop = parseFloat(ps.paddingTop), padBottom = parseFloat(ps.paddingBottom);
    const ctx = d.querySelector('.vk-ui-dialog__context');
    const filled = [...d.querySelectorAll('.vk-ui-button--filled')].map(b => b.id);
    const secondary = d.querySelector('.vk-ui-dialog__actions--secondary');
    const secondaryBorder = secondary ? parseFloat(getComputedStyle(secondary).borderTopWidth) : 0;
    const classes = Object.fromEntries([...d.querySelectorAll('button')].map(b => [b.id, [...b.classList]]));
    return { padLeft, padRight, padTop, padBottom, ctxId: ctx?.id ?? null, ctxText: ctx?.textContent?.trim() ?? '', filled, secondaryBorder, classes };
  })()`);
  const minGutter = scene.width >= 390 && scene.scale === 100 ? 24 : 12;
  check(anatomy.padLeft >= minGutter - 0.5 && Math.abs(anatomy.padLeft - anatomy.padRight) < 1 &&
      Math.abs(anatomy.padTop - anatomy.padBottom) < 1 && anatomy.ctxId === 'leave-editor-context' &&
      anatomy.ctxText.length > 0 && anatomy.filled.length <= 1 && anatomy.secondaryBorder === 0,
    `${name}: shared dialog anatomy, gutter (>=${minGutter}px), divider-free actions and <=1 filled CTA ${JSON.stringify(anatomy)}`);
  check(anatomy.classes['leave-close']?.includes('vk-ui-icon-button') &&
      anatomy.classes['leave-discard']?.includes('vk-ui-button--danger-text') &&
      anatomy.classes['leave-save']?.includes('vk-ui-button--filled') &&
      !anatomy.classes['leave-export'],
    `${name}: hierarchy Close=tonal icon, Discard=DangerText, Save=Filled`);
  await page.eval(`document.querySelector('${title}').focus({preventScroll:true}); document.querySelector('${dialog}').scrollTop = 0`);
  const top = await read();
  const dialogRect = await page.eval(`document.querySelector('${dialog}').getBoundingClientRect().toJSON()`);
  const scrollBefore = top[0].page.scrollY;
  await captureEditorScene(page, `${stem}-top`, scene, {
    stage,
    canDiscard: branchTopEval.canDiscard,
    scroll: modalTop.scroll,
    modalActions: modalTop.actions,
    actions: top,
    requiredTargets: [dialog, ...expected.map(id => `#${id}`)],
  });

  // Scroll inside the dialog with wheel events. The last action must be wholly visible at
  // the actual end, including when some controls above it are now outside the scrollport.
  for (let i = 0; i < 2; i++) {
    await page.send('Input.dispatchMouseEvent', { type: 'mouseWheel', deltaX: 0, deltaY: 2400,
      x: dialogRect.x + dialogRect.width / 2, y: dialogRect.y + dialogRect.height / 2 });
    await editorLayoutReady(page);
  }
  const modalBottom = await page.eval(buildModalInspectionScript(dialog));
  const branchBottomEval = evaluateLeaveModalBranch(modalBottom, stage);
  check(branchBottomEval.ok, `${name}: leave modal bottom branch (${stage}) passes (${branchBottomEval.reasons.join('; ')})`);
  const bottom = await read();
  const last = bottom.at(-1);
  check(fitsEditorAction(last) && last.owner.id === 'leave-editor' && last.page.scrollY === scrollBefore &&
      Math.abs(last.owner.scrollHeight - last.owner.clientHeight - last.owner.scrollTop) <= 1,
    `${name}: wheel to the end reveals the last action without scrolling the page ${JSON.stringify(last)}`);
  await captureEditorScene(page, `${stem}-bottom`, scene, {
    stage,
    canDiscard: branchBottomEval.canDiscard,
    scroll: modalBottom.scroll,
    modalActions: modalBottom.actions,
    actions: bottom,
    requiredTargets: [dialog, ...expected.map(id => `#${id}`)],
  });

  await page.eval(`document.querySelector('${title}').focus({preventScroll:true}); document.querySelector('${dialog}').scrollTop = 0`);
  for (const id of expected) {
    await page.key('Tab');
    // The negative tabindex heading precedes the close button and both actions.
    const m = await page.eval(buildTargetGeometryScript(`#${id}`));
    check(fitsEditorAction(m) && m.focused && m.focusRing && m.disabled === disabled.includes(id) &&
        (!m.disabled || m.description) && m.page.scrollY === scrollBefore,
      `${name}: Tab reveals ${id} with its expected state ${JSON.stringify(m)}`);
    await captureEditorScene(page, `${stem}-focus-${id}`, scene, {
      stage,
      canDiscard: branchTopEval.canDiscard,
      action: m,
      requiredTargets: [dialog, `#${id}`],
    });
  }
  for (const id of expected.slice(0, -1).reverse()) {
    await page.key('Tab', SHIFT);
    const m = await page.eval(buildTargetGeometryScript(`#${id}`));
    check(fitsEditorAction(m) && m.focused && m.focusRing,
      `${name}: Shift+Tab reveals ${id} ${JSON.stringify(m)}`);
  }
}

async function editorEvidenceNegativeControls(page, scene) {
  const last = '#leave-save';
  await page.eval(`document.querySelector('${last}').scrollIntoView({block:'center',behavior:'instant'})`);
  const original = await page.eval(buildTargetGeometryScript(last));
  check(fitsEditorAction(original), 'negative control starts with a reachable last action');
  try {
    await page.eval(`(() => {
      const dialog = document.querySelector('#leave-editor');
      dialog.style.overflowX = 'hidden';
      const overflow = document.createElement('span');
      overflow.id = 'editor-overflow-fixture';
      overflow.style.cssText = 'position:absolute;top:0;left:0;width:200vw;height:1px;pointer-events:none';
      dialog.append(overflow);
    })()`);
    const overflow = await page.eval(buildTargetGeometryScript(last));
    const hiddenOverflowEval = evaluateOverflowReport(await page.eval(buildOverflowInspectionScript({ containers: ['#leave-editor'] })));
    check(!fitsEditorAction(overflow) && overflow.owner.scrollWidth > overflow.owner.clientWidth &&
      overflow.page.scrollX === original.page.scrollX && !hiddenOverflowEval.ok && hiddenOverflowEval.unintendedOverflows.length > 0,
      'oracle rejects horizontally overflowing content inside a clipped scroll owner even when scrollX === 0');
    EVIDENCE_STATE.negativeControls.overflowWithoutScrollX = 'PASS';

    await page.eval(`document.querySelector('#editor-overflow-fixture').remove(); document.querySelector('#leave-editor').style.overflowX=''`);
    await page.eval(`document.querySelector('${last}').style.transform='translateX(-200vw)'`);
    const clipped = await page.eval(buildTargetGeometryScript(last));
    const clippedEval = evaluateTargetGeometry(clipped);
    check(!fitsEditorAction(clipped) && !clippedEval.ok && clipped.page.scrollX === original.page.scrollX &&
      clipped.page.scrollWidth === original.page.scrollWidth, 'oracle rejects a clipped action even with unchanged page scrollX and scrollWidth');
    await page.eval(`document.querySelector('${last}').style.visibility='hidden'`);
    const hidden = await page.eval(buildTargetGeometryScript(last));
    const hiddenEval = evaluateTargetGeometry(hidden);
    check(!hidden.visible && !hiddenEval.ok, 'oracle rejects a visibility:hidden target');
    await page.eval(`document.querySelector('${last}').style.visibility=''; document.querySelector('${last}').style.transform=''`);
    EVIDENCE_STATE.negativeControls.clippedOrHiddenTarget = 'PASS';

    await page.eval(`document.querySelector('${last}').id='missing-last-action'`);
    const missingLastTarget = await page.eval(buildTargetGeometryScript(last));
    const missingLastEval = evaluateTargetGeometry(missingLastTarget);
    const missingLastModalEval = evaluateLeaveModalBranch(await page.eval(buildModalInspectionScript('#leave-editor')), 'text-conflict');
    check(!missingLastTarget.present && missingLastEval.status === 'INCOMPLETE' && !missingLastModalEval.ok,
      'oracle reports a missing last action distinctly from clipping');
    EVIDENCE_STATE.negativeControls.missingLastModalAction = 'PASS';
  } finally {
    await page.eval(`const el = document.querySelector('#missing-last-action,${last}'); if (el) { el.id='leave-save'; el.style.transform=''; el.style.visibility=''; }`);
    await page.eval(`document.querySelector('#editor-overflow-fixture')?.remove(); document.querySelector('#leave-editor').style.overflowX=''`);
  }
  const { width, height, scale, theme } = scene;
  const actual = { width, height, fontSize: `${16 * scale / 100}px`, theme, dpr: 1 };
  let rejected = false;
  try {
    validateEditorCapture(editorSceneName('editor-negative', { ...scene, height: height + 100 }),
      scene, actual, { width, height });
  } catch (error) {
    rejected = error.message.includes('capture scene mismatch') || error.message.includes('height mismatch');
  }
  let silent800Rejected = false;
  try {
    validateCaptureScene({
      name: `nav-ban-viet-${width}x800-200-${theme}`,
      requestedScene: { width, height: 800, scale: 200, theme },
      actual: { width, height: 900, fontSize: '32px', theme, dpr: 1 },
      pngMeta: { width, height: 900 },
    });
  } catch (error) {
    silent800Rejected = error.message.includes('mismatched viewport filename') || error.message.includes('height mismatch');
  }
  check(rejected && silent800Rejected, 'oracle rejects silent 900-height substitution and mismatched viewport filenames');
  EVIDENCE_STATE.negativeControls.mismatchedViewportFilename = 'PASS';

  const missingScenarioTarget = await page.eval(buildTargetGeometryScript('#nonexistent-vink-target-195'));
  const currentRoute = await page.eval('location.pathname');
  const missingTargetEval = evaluateTargetGeometry(missingScenarioTarget);
  const incompleteManifest = validateManifestRecord('missing-target-scene', {
    schemaVersion: MANIFEST_SCHEMA_VERSION,
    scenarioId: 'negative-control-missing-target',
    captureStatus: 'INCOMPLETE',
    state: 'failed',
    hydrated: true,
    route: currentRoute,
    width,
    layoutWidth: width,
    height,
    dpr: 1,
    theme,
    fontSize: actual.fontSize,
    captured_at: new Date().toISOString(),
    viewport: { width, height, layoutWidth: width, clientWidth: width, clientHeight: height, dpr: 1 },
    scrollOwner: { tagName: 'HTML' },
    source: { sourceSHA: SOURCE_IDENTITY.sourceSHA, dirtyInputs: SOURCE_IDENTITY.dirtyInputs },
    png: { sha256: 'a'.repeat(64), width, height, byteSize: 128 },
    targets: { required: [missingScenarioTarget] },
  });
  check(missingTargetEval.status === 'INCOMPLETE' && !incompleteManifest.ok,
    'oracle marks missing scenario target INCOMPLETE and blocks PASS manifest certification');
  EVIDENCE_STATE.negativeControls.missingTargetIncomplete = 'PASS';
}

async function setEditorScene(page, { width, height, scale, theme }) {
  await page.viewport(width, height);
  await page.eval(`document.documentElement.style.fontSize='${scale}%'; document.documentElement.dataset.theme='${theme}'`);
  await editorLayoutReady(page);
  await page.waitFor("!document.querySelector('#work-options')?.getAnimations().length", 'panel transition finished');
}

async function editorChrome(page) {
  await imagesClosed(page, { args, check });
  await editorPaperFirst(page, { args, check, editorTarget, fitsEditorAction, holdEditorDebounce, setEditorScene, shift: SHIFT });
  await editorWriting(page, { args, check, setEditorScene, captureEditorScene, editorTarget, fitsEditorAction });
  console.log('editor chrome: reflow, save races and recovery:');
  await page.viewport(1440);
  await page.goto(`${args.base}/desk`);
  await page.waitFor(`document.querySelector('#create-draft') && document.documentElement.dataset.hydrated === 'true'`, 'desk for editor chrome');
  await page.click('#create-draft');
  await page.waitFor(EDITOR_READY, 'chrome draft');
  await onlyForMe(page);
  const wasExpanded = await page.eval("document.querySelector('#editor-panel-content').open");
  await openPanel(page);
  await checkTabs(page, check, '.vk-editor-tabs', [
    ['editor-tab-options', 'editor-panel-options'], ['editor-tab-outline', 'editor-panel-outline'],
  ]);
  if (!wasExpanded) await page.click('#work-options-toggle');
  await page.eval("document.querySelector('.cm-content').focus()");

  const title = 'Những ngày mưa ở khuỷu đường cũ — '.repeat(6).slice(0, 200);
  const poem = Array.from({ length: 8 }, (_, i) => `Khổ ${i + 1} — Sáng nay trời đổ mưa rào,\n  ngõ nhỏ ướt mềm từng viên gạch cũ.\nNgười về còn nhớ tiếng Việt không?`).join('\n\n');
  await page.typeInBody('# ' + title + '\n\n' + poem);
  await page.waitFor(`(() => {
    const paper = document.querySelector('#editor-paper'), box = paper.getBoundingClientRect();
    const view = document.querySelector('.cm-content').cmTile.root.view;
    const caret = view.coordsAtPos(view.state.selection.main.head);
    return paper.scrollTop > 0 && scrollY === 0 && box.bottom <= innerHeight &&
      caret && caret.top >= box.top && caret.bottom <= box.bottom;
  })()`, 'desktop scrolls the paper alone and keeps the last verse visible');
  await page.click('#save');
  await page.waitStatus('saved');
  const workId = await page.eval(`location.pathname.split('/').pop()`);
  const live = `window.__chromeEditor === document.querySelector('.cm-editor') && document.querySelectorAll('.cm-editor').length === 1`;
  await page.eval(`window.__chromeEditor = document.querySelector('.cm-editor')`);
  const cleanPositions = new Map();
  const geometry = async state => {
    await page.eval(`document.activeElement?.blur()`);
    for (const width of [1536, 1440, 1280, 1024, 834, 390, 360, 320]) {
      for (const scale of [100, 150, 200]) {
        for (const theme of ['light', 'dark']) {
          const height = 900;
          await page.viewport(width, height);
          await page.eval(`document.documentElement.style.fontSize = '${scale}%'; document.documentElement.dataset.theme = '${theme}'; scrollTo(0, 0)`);
          await page.eval(`document.fonts.ready.then(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))))`);
          // Closed native details can leave chip transitions idle with unresolved finished
          // promises. Poll current visible transitions instead of holding stale promises.
          await page.waitFor(`!document.getAnimations().some(a => a.playState === 'running' && a.effect.target?.checkVisibility() && Number.isFinite(a.effect.getComputedTiming().endTime))`, 'visible editor transitions settled');
          const scenario = `editor-${state}-${width}-${scale}-${theme}`;
          if (width === 1440 && scale === 100) await textContrast(page, theme, `editor-${state}`);
          const overflow = evaluateOverflowReport(await page.eval(buildOverflowInspectionScript({
            containers: ['.vk-editor', '.vk-editor-paper', '#editor-toolbar'],
          })));
          check(overflow.ok && await page.eval(`document.documentElement.scrollWidth <= innerWidth && ${live}`),
            `${scenario}: no unintended overflow (${overflow.reasons.join('; ')}) and one live EditorView`);
          check(await page.eval(`(() => {
            const toolbar = document.querySelector('#editor-toolbar'), t = toolbar.getBoundingClientRect();
            return [...toolbar.querySelectorAll('button,summary')].filter(el=>el.checkVisibility()).every(button => {
              const r = button.getBoundingClientRect(), label = button.querySelector('.vk-ui-button__label');
              return r.width >= 48 && r.height >= 48 && r.left >= t.left && r.right <= t.right && r.top >= t.top && r.bottom <= t.bottom && (!label || label.scrollWidth <= label.clientWidth + 1);
            }) && (document.querySelector('[data-testid=save-status]').textContent.trim().length === 0) === ('${state}' === 'clean');
          })()`), `${scenario}: status text (silent only when clean) and all toolbar targets fit`);
          if (width <= 834 || scale === 200) check(await page.eval(`getComputedStyle(document.querySelector('#editor-toolbar')).position === 'static'`), `${scenario}: toolbar stays in document flow`);
          check(await page.eval(`(() => {
            const nodes = ['.vk-editor-paper', '.vk-editor-paper .vk-field:has(> [data-testid=editor-body])', '[data-testid=editor-body]', '#editor-toolbar', '.vk-editor-recovery'].flatMap(s => [...document.querySelectorAll(s)]);
            const flat = nodes.every(el => {
              const s = getComputedStyle(el);
              return ['Top','Right','Bottom','Left'].every(side => parseFloat(s['border'+side+'Width']) === 0) && s.boxShadow === 'none' && s.backgroundImage === 'none' && (s.outlineStyle === 'none' || parseFloat(s.outlineWidth) === 0);
            });
            const expected = { clean:'', dirty:'Chưa lưu', saving:'Đang lưu', failed:'Chưa rõ đã lưu', offline:'Mất kết nối', conflict:'Xung đột' };
            // #593 AC-12: clean keeps a quiet Lưu but no success icon, success copy or tag label; the save
            // details stay the visible focus owner and the internal states stay truthful.
            const cleanSlotOk = '${state}' !== 'clean' || (document.querySelector('#save')?.textContent === 'Lưu' && document.querySelector('#save').classList.contains('vk-ui-button--tonal') && !document.querySelector('#save-slot .vk-save-slot__icon') &&
              !document.querySelector('[data-testid=tag-status]') && !document.querySelector('#save-slot').textContent.includes('Đã lưu') && !document.querySelector('#work-info')?.textContent.includes('Đã lưu thẻ') &&
              document.querySelector('#save-slot').dataset.status === 'saved' && document.querySelector('#editor-work-actions-toggle').checkVisibility() &&
              getComputedStyle(document.querySelector('[data-testid=save-status]'), '::before').content === 'none');
            const problemSlotOk = '${state}' !== 'conflict' || (!document.querySelector('#save') && Boolean(document.querySelector('#save-recovery-jump')));
            return flat && cleanSlotOk && problemSlotOk &&
              document.querySelector('[data-testid=save-status]').textContent === expected['${state}'] &&
              getComputedStyle(document.querySelector('[data-testid=editor-body]')).backgroundColor === 'rgba(0, 0, 0, 0)' &&
              getComputedStyle(document.querySelector('.vk-editor-paper .vk-field:has(> [data-testid=editor-body])')).backgroundColor === 'rgba(0, 0, 0, 0)' &&
              document.querySelectorAll('#editor-toolbar [role=status],.vk-editor-recovery [role=status],.vk-editor-recovery [role=alert]').length === 1 &&
              [...document.querySelectorAll('.vk-editor [aria-describedby]')].every(el => el.getAttribute('aria-describedby').split(/\\s+/).every(id => document.getElementById(id))) &&
              !document.querySelector('.vk-editor-paper [aria-invalid=true]') &&
              getComputedStyle(document.querySelector('#editor-body-hint')).position === 'absolute';
          })()`), `${scenario}: one uninterrupted writing sheet, flat resting chrome, complete descriptions and one live status owner`);

          if (state === 'clean' && scale === 100 && [1280, 1440].includes(width)) {
            check(await page.eval(`(() => {
              const [back, focus, menu] = ['#back-to-desk', '#editor-focus-toggle', '#editor-work-actions-toggle']
                .map(s => document.querySelector(s).getBoundingClientRect());
              return document.querySelector('#editor-heading').textContent === 'Chỉnh sửa bài viết' &&
                back.right < focus.left && focus.right <= menu.left &&
                Math.max(back.top, focus.top, menu.top) < Math.min(back.bottom, focus.bottom, menu.bottom);
            })()`), `${scenario}: single row for Back, focus and menu, with a named screen`);
          }

          if (([1440, 1280, 390].includes(width) && scale <= 150) ||
              ['clean', 'failed', 'offline'].includes(state)) {
            const key = [width, scale, theme].join('/');
            // #1007: the action cell may widen the bar leftwards beside the heading; its end edge,
            // the details trigger and the paper keep their place.
            const positions = await page.eval(`(() => {
              const toolbar = document.querySelector('#editor-toolbar').getBoundingClientRect();
              const paper = document.querySelector('#editor-paper').getBoundingClientRect();
              return [toolbar.right + scrollX, toolbar.top + scrollY, paper.left + scrollX, paper.top + scrollY];
            })()`);
            if (state === 'clean') cleanPositions.set(key, positions);
            const baseline = cleanPositions.get(key);
            check(positions.every((n, i) => Math.abs(n - baseline[i]) <= 1),
              `${scenario}: toolbar and paper stay in place ${JSON.stringify({baseline, positions})}`);
          }

          await page.capture(scenario, {
            scenario: `editor-${state}`,
            state,
            requestedScene: { width, height, scale, theme },
            textScaleLane: 'dom-override-geometry-only',
            requiredTargets: ['[data-testid=editor-body]', '#editor-toolbar'],
            overflow,
          });
          if (state === 'clean') {
            await page.waitFor(TAGS_READY, 'metadata loaded');
            await page.waitFor(`(() => {
              const options = document.querySelector('#work-options');
              const paper = document.querySelector('#editor-paper').getBoundingClientRect();
              const box = options.getBoundingClientRect();
              return innerWidth < 768 ? !options.checkVisibility() :
                box.left > paper.right && Math.abs(box.top - paper.top) < 1 &&
                Math.abs(box.width - (innerWidth >= 1024 ? 300 : 56)) < 1;
            })()`, `${scenario}: drawer, rail or full paper`);
            await page.eval("window.__metadataQuery=document.querySelector('#work-tags-query')");
            const trigger = width >= 1024 ? 'work-options-toggle' : width < 768 ? 'editor-mobile-panel-toggle' : 'editor-rail-expand';
            const wasOpen = await page.eval("document.querySelector('#editor-panel-content').open");
            await page.eval(`document.getElementById('${trigger}').focus()`);
            await page.key('Enter');
            check(await page.eval(`document.querySelector('#editor-panel-content').open !== ${wasOpen} && window.__metadataQuery===document.querySelector('#work-tags-query') && ${live}`),
              `${scenario}: options toggle without remounting the editor or tag search`);
            await page.key(wasOpen ? 'Space' : 'Escape');
            check(await page.eval(`document.querySelector('#editor-panel-content').open === ${wasOpen} && document.activeElement.id === '${trigger}'`),
              `${scenario}: options restore their initial state with focus`);
          }
          if (width <= 390 && scale === 200) {
            await page.eval(`document.querySelector('.cm-content').scrollIntoView({block:'start'})`);
            await page.capture(`${scenario}-title`);
            await page.eval(`document.querySelector('[data-testid=editor-body]').scrollIntoView({block:'start'})`);
            await page.capture(`${scenario}-writing`);
          }
          if (state === 'failed' || state === 'conflict') {
            const recovery = state === 'failed' ? '#save' : '#save-recovery-jump';
            check(await page.eval(`document.querySelector('${recovery}')?.checkVisibility()`),
              `${scenario}: recovery is reachable in the toolbar`);
          }
        }
      }
    }
    await page.viewport(1440);
    // Let the restored viewport deliver its resize before focusing a tooltip; a
    // resize dismisses tooltips by design, even when the browser has already focused.
    await page.eval(`document.documentElement.style.fontSize = ''; document.documentElement.dataset.theme = 'light'; scrollTo(0,0);
      new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))`);
  };
  await geometry('clean');
  await page.eval(`document.querySelector('#editor-work-actions-toggle').focus()`);
  await page.key('Enter');
  check(await page.eval(`document.querySelector('#editor-work-actions').matches(':popover-open') && document.querySelector('#editor-save-details').textContent.includes('phiên bản 1') && document.querySelector('#editor-save-details').textContent.includes('trên máy chủ') && !document.querySelector('#editor-save-details').textContent.includes('Đã lưu trên máy') && !document.querySelector('#editor-save-details').textContent.includes('tự động') && getComputedStyle(document.querySelector('#editor-toolbar')).position==='static' && ${live}`), 'work menu gives server version without device or autosave claims');
  await page.key('Enter');
  // Clean activation, clean Ctrl/Cmd+S and clean editor focus must never issue a redundant PUT.
  let cleanWrites = 0;
  const cleanPutListener = (message) => {
    if (message.sessionId === page.sessionId && message.method === 'Network.requestWillBeSent' && message.params.request.method === 'PUT') cleanWrites++;
  };
  page.cdp.listeners.push(cleanPutListener);
  await page.click('#editor-work-actions-toggle');
  await page.key('Escape');
  await page.eval(`document.querySelector('.cm-content').focus()`);
  await page.key('s', page.mod);
  await sleep(200);
  page.cdp.listeners = page.cdp.listeners.filter((item) => item !== cleanPutListener);
  check(cleanWrites === 0 && (await page.status()) === 'saved', 'clean save slot, clean Ctrl/Cmd+S and clean editor focus issue zero PUT writes');
  await page.eval("document.querySelector('#editor-work-actions-toggle').focus()");
  await page.key('Tab');
  check(await page.eval("document.activeElement.closest('#editor-markdown-toolbar') && !document.querySelector('#preview, #draft-preview')"),
    'Tab moves from the closed save details to the format tools without a standalone preview');
  await page.send('Emulation.setEmulatedMedia', {features:[LIGHT_SYSTEM,{name:'forced-colors',value:'active'}]});
  for (const [field, ring] of [['.cm-content', '.vk-editor-body']]) {
    await page.eval(`document.querySelector('${field}').focus()`);
    check(await page.eval(`(() => {
      const s = getComputedStyle(document.querySelector('${ring}'));
      return s.outlineStyle === 'solid' && parseFloat(s.outlineWidth) >= 2;
    })()`), field + ': system focus outline in forced colors');
    await page.capture('writing-forced-body', {target:field});
  }
  await page.send('Emulation.setEmulatedMedia', {features:[LIGHT_SYSTEM,{name:'forced-colors',value:'none'}]});
  await holdEditorDebounce(page);
  await page.typeInBody('\n\nChữ mới e\u0302\u0301 — chưa lưu.');
  // Give this input its own native history group before the observer's edit/undo pair.
  await sleep(700);
  const dirtyText = await page.body();
  await page.eval(`window.__statusMutations = 0; window.__statusObserver = new MutationObserver(records => window.__statusMutations += records.length); window.__statusObserver.observe(document.querySelector('[data-testid=save-status]'), { subtree:true, childList:true, characterData:true });`);
  await page.typeInBody('x');
  await page.key('z', page.mod);
  await page.eval(`new Promise(r => requestAnimationFrame(r))`);
  check(await page.eval(`window.__statusMutations === 0`), 'typing and undo within Unsaved do not repeatedly mutate the polite status');
  check((await page.body()) === dirtyText, 'announcement probe restores the same dirty fixture after undo');
  await page.eval(`window.__statusObserver.disconnect()`);
  // #593 AC-12: while the autosave timer owns the edit the readout stays silent, but Lưu stays.
  check(await page.eval(`document.querySelector('[data-testid=save-status]').textContent === '' &&
    document.querySelector('[data-testid=save-status]').dataset.status === 'unsaved' && document.querySelector('#save')?.checkVisibility()`),
    'normal autosave wait is silent, keeps the truthful unsaved state and the manual Lưu action');
  // The debounce is held here, as when autosave cannot run; the grace then ends visibly.
  await page.waitFor(`document.querySelector('[data-testid=save-status]').textContent === 'Chưa lưu'`, 'blocked autosave surfaces Chưa lưu after the quiet grace', 9000);
  await geometry('dirty');
  await page.eval(`document.querySelector('#save').focus()`);
  await page.waitFor(`!document.querySelector('#save-tooltip').hidden && getComputedStyle(document.querySelector('#save-tooltip')).visibility === 'visible'`, 'save focus tooltip');
  check(await page.eval(`document.querySelector('#save').getAttribute('aria-describedby').includes('save-tooltip') && document.querySelector('#save-tooltip').getAttribute('role') === 'tooltip' && document.querySelector('#save-tooltip').textContent.includes(${JSON.stringify(page.mac ? '⌘ + S' : 'Ctrl + S')})`), 'dirty save button keeps platform shortcut tooltip');
  await page.key('Escape');
  check(await page.eval(`document.querySelector('#save-tooltip').hidden && document.activeElement.id === 'save'`), 'save Escape dismisses only the tooltip');
  // shellWithDirtyEditor in the main phase checks native selection and unsaved text
  // through actual Giao diện choices; its short fixture avoids DOM virtualization.
  await page.eval(`document.querySelector('.cm-content').dispatchEvent(new KeyboardEvent('keydown', {key:'s',ctrlKey:true,isComposing:true,bubbles:true,cancelable:true}))`);
  check((await page.status()) === 'unsaved', 'composing shortcut never saves a partial syllable (synthetic guard check)');
  check(!await page.eval(`Boolean(document.querySelector('.vk-editor-help'))`), 'quiet editor removes long line-break writing help');
  // Desktop R5 places the writing-focus toggle between Save and the work menu.
  await page.eval(`document.querySelector('#save').focus()`);
  await page.key('Tab');
  check(await page.eval("document.activeElement.id === 'editor-focus-toggle'"), 'Tab from Save reaches writing focus');
  await page.waitFor("document.querySelector('#focus-tooltip:not([hidden])')?.textContent === 'Ẩn điều hướng và thanh công cụ'", 'writing focus explains what disappears');
  await page.key('Tab');
  check(await page.eval(`!document.querySelector('#preview, #draft-preview') &&
    document.activeElement.matches('#editor-work-actions-toggle') && document.activeElement.checkVisibility()`),
    'dirty editor Tab reaches visible tools with no standalone preview');
  await page.key('Tab');
  check(await page.eval(`!!document.activeElement.closest('#editor-markdown-toolbar')`), 'dirty closed Thêm reaches Markdown tools');
  const gate = new SaveGate(page);
  await gate.enable();
  await page.eval(`document.querySelector('#save').focus()`);
  await page.key('Enter');
  const first = await gate.next();
  await page.waitStatus('saving');
  check(await page.eval(`document.activeElement?.id === 'save' && document.querySelector('[data-testid=save-status]').textContent === 'Đang lưu' && document.querySelector('#save').textContent.includes('Đang lưu…')`), 'keyboard Enter on #save preserves focus and Vietnamese pending text');
  await page.eval(`document.querySelector('#save').click(); document.querySelector('#save').click()`);
  await page.key('s', page.mod);
  await page.typeInBody(' Gõ tiếp khi chờ.');
  await geometry('saving');
  check(gate.held.length === 0, 'double click and save shortcut cannot dispatch another pending PUT');
  await gate.release(first);
  await page.waitStatus('unsaved');
  check((await page.draft(workId)).document.source.endsWith('\n\nChữ mới e\u0302\u0301 — chưa lưu.'), 'ack only persisted its snapshot (exact NFD text, blank lines), not newer typing');
  await page.eval(`document.querySelector('#save').focus()`);
  await page.key('Space');
  const failedReq = await gate.next();
  await page.waitStatus('saving');
  await page.eval(`window.__statusMutations = 0;
    window.__statusObserver.observe(document.querySelector('[data-testid=save-status]'),
      { subtree: true, childList: true, characterData: true });`);
  await gate.fail(failedReq);
  await page.waitStatus('failed');
  await page.eval(`new Promise(r => requestAnimationFrame(r))`);
  check(await page.eval(`window.__statusMutations === 1 && document.querySelector('[data-testid=save-status]').textContent === 'Chưa rõ đã lưu'`),
    '#1009 AC-03 a lost response updates the polite status once');
  check(await page.eval(`document.activeElement?.id === 'save' && document.querySelector('#save').textContent.includes('Thử lưu lại')`), 'Space on #save keeps focus on retry button after failure');
  await geometry('failed');
  for (const scene of [
    { width: 320, height: 900, scale: 200, theme: 'light' },
    { width: 320, height: 800, scale: 200, theme: 'dark' },
    { width: 390, height: 420, scale: 200, theme: 'light' },
    { width: 1440, height: 900, scale: 100, theme: 'dark' },
  ]) {
    await setEditorScene(page, scene);
    await editorRecoveryScene(page, 'failed', scene, 'editor-failed');
  }
  await setEditorScene(page, { width: 1440, height: 900, scale: 100, theme: 'light' });
  check(await page.eval(`document.querySelector('#editor-save-details').textContent.includes('chưa rõ') &&
    !document.querySelector('#editor-work-actions').matches(':popover-open') && !document.querySelector('#editor-save-details').contains(document.querySelector('#save')) &&
    !document.querySelector('#export-failed')`), 'retry stays in the toolbar and uncertain save details remain available');
  await page.click('#editor-work-actions-toggle');
  check(await page.eval(`document.querySelector('#editor-work-actions').matches(':popover-open') && document.querySelector('#editor-save-details').textContent.includes('chưa có bản khôi phục tự động') && ${live}`), 'pointer opens truthful native failure detail without remounting the editor');
  await page.key('Space');
  check(await page.eval(`!document.querySelector('#editor-work-actions').matches(':popover-open') && document.activeElement.matches('#editor-work-actions-toggle')`), 'Space closes native detail while retaining its trigger focus');
  await page.viewport(320);
  await page.eval(`document.documentElement.style.fontSize='200%';document.querySelector('#editor-work-actions-toggle').scrollIntoView({block:'center'})`);
  const detailPoint = await page.eval(`(() => {const r=document.querySelector('#editor-work-actions-toggle').getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2};})()`);
  await page.send('Emulation.setTouchEmulationEnabled', {enabled:true});
  await page.send('Input.dispatchTouchEvent', {type:'touchStart',touchPoints:[{...detailPoint,id:1}]});
  await page.send('Input.dispatchTouchEvent', {type:'touchEnd',touchPoints:[]});
  await page.waitFor(`document.querySelector('#editor-work-actions')?.open === true`, 'touch opens mobile sheet failure detail');
  check(await page.eval(`document.documentElement.scrollWidth<=innerWidth && ${live}`), 'mobile sheet recovery detail supports touch and complete 200% text at 320px without losing the editor');
  await page.capture('editor-failure-detail-touch-320-200-light');
  await page.send('Emulation.setTouchEmulationEnabled', {enabled:false});
  await page.click('#editor-work-actions-close');
  await page.waitFor(`!document.querySelector('#editor-work-actions')?.open`, 'close mobile sheet');
  await page.eval(`document.documentElement.style.fontSize=''`);
  await page.viewport(1440);
  // CodeMirror only mounts the visible lines. Read its document across viewport changes.
  const source = "document.querySelector('.cm-content').cmTile.root.view.state.doc.toString()";
  const textAfterFailure = await page.eval(source) + ' Viết tiếp sau lỗi.';
  await page.typeInBody(' Viết tiếp sau lỗi.');
  await page.waitFor(`${source} === ${JSON.stringify(textAfterFailure)}`, 'typing after a lost response keeps the buffer');
  check(await page.eval(`window.__statusMutations === 1 && document.querySelector('[data-testid=save-status]').dataset.status === 'failed'`),
    '#1009 AC-03 opening details and typing keep the same failure without repeating it');
  await page.eval(`window.__statusObserver.disconnect()`);

  await page.click('#save');
  await gate.release(await gate.next());
  await page.waitStatus('saved');
  check((await page.draft(workId)).document.source === textAfterFailure, 'deliberate retry saves the current text after reconciliation');
  const savedBeforeUnavailable = (await page.draft(workId)).version;
  await page.typeInBody(' Gõ lúc máy chủ tạm nghỉ.');
  await page.click('#save');
  await page.send('Fetch.fulfillRequest', {
    requestId: await gate.next(), responseCode: 503,
    responseHeaders: [{ name: 'content-type', value: 'application/json' }],
    body: Buffer.from(JSON.stringify({ error: { code: 'dependency_unavailable', message: 'CDP fixture' } })).toString('base64'),
  });
  await page.waitStatus('failed');
  check(await page.eval(`document.querySelector('[data-testid=save-status]').textContent === 'Máy chủ lỗi' &&
    document.querySelector('#editor-save-details').textContent.includes('Máy chủ tạm không phục vụ')`) &&
    (await page.draft(workId)).version === savedBeforeUnavailable, 'injected 503 leaves text unconfirmed and identifies the unavailable server');
  await page.capture('editor-save-unavailable', { target: '[data-testid=save-status]' });
  await page.click('#save');
  await gate.release(await gate.next());
  await page.waitStatus('saved');
  const savedBeforeAuth = (await page.draft(workId)).version;
  await page.typeInBody(' Gõ khi hết phiên.');
  await page.click('#save');
  await page.send('Fetch.fulfillRequest', {
    requestId: await gate.next(), responseCode: 401,
    responseHeaders: [{ name: 'content-type', value: 'application/json' }],
    body: Buffer.from(JSON.stringify({ error: { code: 'unauthenticated', message: 'CDP fixture' } })).toString('base64'),
  });
  await page.waitStatus('failed');
  check(await page.eval(`document.querySelector('[data-testid=save-status]').textContent === 'Phiên hết hạn' &&
    document.querySelector('#editor-save-details').textContent.includes('Phiên đăng nhập đã hết')`) &&
    (await page.eval(source)).endsWith(' Gõ khi hết phiên.') &&
    (await page.draft(workId)).version === savedBeforeAuth,
    '#1009 AC-01/AC-04 injected 401 names expired session in save readout while keeping typed text');
  await page.capture('editor-save-expired', { target: '[data-testid=save-status]' });
  await page.click('#save');
  await gate.release(await gate.next());
  await page.waitStatus('saved');
  await gate.disable();

  const connection = offline => ({offline, latency: 0, downloadThroughput: -1, uploadThroughput: -1});
  await page.send('Network.emulateNetworkConditions', connection(true));
  await page.typeInBody(' Viết ngoại tuyến.');
  await page.click('#save'); await page.waitStatus('failed');
  check(await page.eval("!navigator.onLine && document.querySelector('[data-testid=save-status]').textContent === 'Mất kết nối'"),
    'offline indicator requires an observed offline browser');
  await geometry('offline');
  await page.send('Network.emulateNetworkConditions', connection(false));
  await page.click('#save'); await page.waitStatus('saved');

  // Response stage: server has really committed. A retry must GET and enter conflict, with
  // no second PUT even when that first reconciliation itself fails (403 here).
  const responseGate = new SaveGate(page, 'Response');
  await responseGate.enable();
  await page.typeInBody(' Đã tới máy chủ.');
  await page.click('#save');
  const response = await responseGate.next();
  const committed = await page.draft(workId);
  check(paragraphs(committed.document).at(-1).lines.at(-1).endsWith('Đã tới máy chủ.'), 'held response belongs to a real committed save');
  await responseGate.fail(response);
  await responseGate.disable();
  await page.waitStatus('failed');
  let writes = 0, denyRead = true;
  const listener = message => {
    if (message.sessionId !== page.sessionId || message.method !== 'Fetch.requestPaused') return;
    const { requestId, request } = message.params;
    if (request.method === 'PUT') writes++;
    if (request.method === 'GET' && denyRead) {
      denyRead = false;
      page.send('Fetch.fulfillRequest', { requestId, responseCode: 403, body: Buffer.from(JSON.stringify({ error: { code: 'forbidden', message: 'fixture' } })).toString('base64'), responseHeaders: [{ name: 'content-type', value: 'application/json' }] }).catch(() => {});
    } else page.send('Fetch.continueRequest', { requestId }).catch(() => {});
  };
  page.cdp.listeners.push(listener);
  await page.send('Fetch.enable', { patterns: [{ urlPattern: '*/api/v1/drafts/*', requestStage: 'Request' }] });
  await page.click('#save');
  await page.waitFor(`document.querySelector('#editor-save-details')?.textContent.includes('bị từ chối')`, 'failed reconciliation remains visible');
  check(await page.eval(`document.querySelector('[data-testid=save-status]').textContent === 'Bị từ chối'`), 'rejected write is distinguishable from an unconfirmed response');
  await page.capture('editor-save-rejected', { target: '[data-testid=save-status]' });
  check(writes === 0, 'failed reconciliation cannot write');
  await page.typeInBody(' Chữ còn trên trang.');
  await page.click('#save');
  await page.waitStatus('conflict');
  check(writes === 0, 'retry after a failed reconciliation still reads before writing');
  await page.send('Fetch.disable');
  page.cdp.listeners = page.cdp.listeners.filter(item => item !== listener);
  await geometry('conflict');
  await page.eval("document.querySelector('#save-recovery-jump').focus()");
  await page.key('Enter');
  await page.waitFor("document.querySelector('#editor-text-conflict').open && document.activeElement.id === 'editor-text-conflict-title'", 'toolbar opens the recovery dialog at its title');
  await page.key('Enter');
  check((await page.draft(workId)).version === committed.version, 'Enter on the conflict title cannot confirm overwrite');
  await page.key('Escape');
  await page.waitFor("!document.querySelector('#editor-text-conflict').open", 'conflict dialog closes');
  check((await page.draft(workId)).version === committed.version, 'unknown outcome never blindly replays an already committed save');
  for (const scene of [
    { width: 320, height: 800, scale: 200, theme: 'light' },
    { width: 390, height: 844, scale: 200, theme: 'dark' },
  ]) {
    await setEditorScene(page, scene);
    await editorRecoveryScene(page, 'conflict', scene, 'editor-conflict');
  }
  await setEditorScene(page, { width: 1440, height: 900, scale: 100, theme: 'light' });

  // Both dialogs preserve the live document and keep background actions inert.
  for (const kind of ['conflict', 'leave']) {
    const dialog = kind === 'conflict' ? '#editor-text-conflict' : '#leave-editor';
    if (kind === 'conflict') await openTextConflict(page);
    else await page.click('.vk-editor-heading__back');
    await page.waitFor(`document.querySelector('${dialog}').open`, `${kind} dialog`);
    for (const width of [1440, 1024, 834, 390, 320]) for (const scale of [100, 200]) for (const theme of ['light', 'dark']) {
      await page.viewport(width);
      await page.eval(`document.documentElement.style.fontSize = '${scale}%'; document.documentElement.dataset.theme = '${theme}'; document.querySelector('${dialog}').scrollTop = 0`);
      await page.waitFor(`!document.getAnimations().some(a => a.playState === 'running' && a.effect.target?.checkVisibility() && Number.isFinite(a.effect.getComputedTiming().endTime))`, 'visible editor transitions settled');
      await page.capture(`editor-${kind}-${width}-${scale}-${theme}`);
      check(await page.eval(`(() => { const d = document.querySelector('${dialog}'), r = d.getBoundingClientRect(), p = parseFloat(getComputedStyle(d.querySelector('.vk-ui-dialog__panel')).paddingLeft); return r.left >= 0 && r.right <= innerWidth && r.top >= 0 && r.bottom <= innerHeight && d.scrollWidth <= d.clientWidth + 1 && (${width} >= 390 && ${scale} === 100 ? p >= 23.5 : p >= 11.5) && ${live}; })()`), `${kind} ${width}/${scale}/${theme}: dialog fits, shared gutter holds and text view survives`);
      await page.eval(`document.querySelector('${dialog} .vk-ui-dialog__title').focus()`);
      await page.key('Tab');
      check(await page.eval(`document.activeElement.id === '${kind === 'conflict' ? 'conflict-stay' : 'leave-close'}'`), `${kind}: Tab reaches the safe action`);
      await page.capture(`editor-${kind}-${width}-${scale}-${theme}-actions`);
      check(await page.eval(`(() => { const r = document.activeElement.getBoundingClientRect(); return r.top >= 0 && r.bottom <= innerHeight; })()`), `${kind} ${width}/${scale}/${theme}: keyboard reveals safe action`);
    }
    await page.key('Escape');
    await page.waitFor(`!document.querySelector('${dialog}').open`, `${kind} closed`);
  }
  const conflictChoices = ['leave-close', 'leave-discard', 'leave-save'];
  const shortScene = { width: 390, height: 420, scale: 200, theme: 'dark' };
  const conflictScenes = [320, 390, 1440].flatMap(width =>
    [100, 200].flatMap(scale => ['light', 'dark'].map(theme =>
      ({ width, height: width === 320 ? 800 : width === 390 ? 844 : 900, scale, theme }))));
  conflictScenes.push(shortScene, { width: 320, height: 900, scale: 200, theme: 'dark' });
  // Escape restores the writing selection on the next frame, potentially scrolling
  // the mobile page. Wait for that restoration before targeting Back again.
  await page.waitFor("document.activeElement?.matches('.cm-content')", 'writing focus after leaving the dialog');
  await setEditorScene(page, conflictScenes[0]);
  await page.click('.vk-editor-heading__back');
  await page.waitFor(`document.querySelector('#leave-editor').open`, 'reopened conflict choices');
  for (const scene of conflictScenes) {
    await setEditorScene(page, scene);
    await leaveActionScene(page, scene, 'text-conflict', conflictChoices, ['leave-save']);
  }
  await setEditorScene(page, shortScene);
  await editorEvidenceNegativeControls(page, shortScene);
  const { nodes } = await page.send('Accessibility.getFullAXTree');
  for (const label of ['Đóng và tiếp tục viết', 'Bỏ thay đổi', 'Lưu và rời đi']) {
    const action = nodes.find(node => node.role.value === 'button' && node.name?.value === label);
    check(action && (label !== 'Lưu và rời đi' || action.properties?.some(p => p.name === 'disabled' && p.value.value)),
      `Chrome AX exposes ${label} with the expected state`);
  }
  check(!nodes.some(node => node.role.value === 'button' && /Tải/.test(node.name?.value ?? '')), 'Chrome AX exposes no draft export button in leave dialog');
  await page.eval(`document.querySelector('#leave-close').focus()`);
  await page.key('Tab');
  check((await editorTarget(page, '#leave-discard')).focused, 'keyboard reaches discard after close');
  await page.key('Tab');
  await page.key('Enter');
  check(await page.eval(`document.querySelector('#leave-editor').open && location.pathname.endsWith('${workId}')`) &&
    (await page.draft(workId)).version === committed.version, 'activating disabled Save keeps the text conflict and stored version');
  await page.key('Escape');
  await page.waitFor(`!document.querySelector('#leave-editor').open && document.activeElement.matches('.cm-content') && ${live}`, 'Escape restores the writing field and editor instance');
  await page.typeInBody('');
  await page.key('ArrowLeft', SHIFT);
  const caret = `(() => { const s = getSelection(); return { text: s.toString(), anchor: s.anchorOffset, focus: s.focusOffset }; })()`;
  const writingPosition = `({ caret: ${caret}, y: scrollY })`;
  const beforeBack = await page.eval(writingPosition);
  check(beforeBack.caret.text.length > 0 && beforeBack.y > 0, 'Back cancellation starts with writing selected below the fold');
  await page.eval(`history.back()`);
  await page.waitFor(`location.pathname.endsWith('${workId}') && document.querySelector('#leave-editor').open`, 'Back is held at the editor while in conflict');
  await page.click('#leave-close');
  // The native dialog closes before the next-frame focus restoration and CodeMirror's
  // selection synchronization. Observe the restored state after those have both settled.
  const restored = `!document.querySelector('#leave-editor').open && document.activeElement.matches('.cm-content') &&
    JSON.stringify(${writingPosition}) === ${JSON.stringify(JSON.stringify(beforeBack))} && ${live}`;
  await page.waitFor(restored, 'Stay restores the original selection, caret and page scroll after Back');
  await editorLayoutReady(page);
  check(await page.eval(restored), 'restored selection, caret and scroll remain stable after the next layout');

  await page.viewport(1440, 360);
  await page.eval(`document.documentElement.style.fontSize=''; scrollTo(0,0)`);
  check(await page.eval(`getComputedStyle(document.querySelector('#editor-toolbar')).position === 'static'`), 'short desktop leaves writing viewport clear');
  await page.capture('editor-short-desktop-1440');
  await page.viewport(390, 420);
  // Finish the desktop→mobile reflow before issuing document/line movement. Otherwise
  // Chrome's resize scroll anchoring can run after CodeMirror's keyboard scroll and undo it.
  await editorLayoutReady(page);
  await page.typeInBody('');
  await page.lineStart();
  // CodeMirror schedules selection scrolling after resize. Observe the resulting geometry,
  // without scrolling/focusing on the test's behalf or weakening the viewport bounds.
  const mobileCaretReady = `(() => { if (!document.activeElement?.matches('.cm-content') || !getSelection()?.rangeCount) return false; const r = getSelection().getRangeAt(0).getBoundingClientRect(); return getComputedStyle(document.querySelector('#editor-toolbar')).position === 'static' && r.top >= 0 && r.bottom <= innerHeight; })()`;
  try {
    await page.waitFor(mobileCaretReady, 'reduced mobile viewport keeps the active caret visible without fixed controls', 2000);
  } catch (error) {
    console.error('mobile caret geometry:', await page.eval(`(() => {
      const selection=getSelection(), range=selection?.rangeCount ? selection.getRangeAt(0).getBoundingClientRect() : null;
      return {active:document.activeElement?.className, range:range?.toJSON(), height:innerHeight, scrollY, toolbar:getComputedStyle(document.querySelector('#editor-toolbar')).position};
    })()`));
    await page.capture('editor-short-mobile-caret-failed', {scenario:'existing-editor-resize-caret-regression',boundary:'Chrome-CDP-geometry'});
    throw error;
  }
  await editorLayoutReady(page);
  check(await page.eval(mobileCaretReady), 'reduced mobile viewport keeps the active caret visible without fixed controls');
  await page.capture('editor-short-mobile-390');
  await page.viewport(1440);
  // The mobile check leaves the caret in the body. Move it to the title so
  // CodeMirror's pending selection scroll does not fight a DOM scrollIntoView.
  await page.eval(`document.documentElement.dataset.theme = 'light'; document.querySelector('.cm-content').focus()`);
  await editorLayoutReady(page);
  await page.key(page.mac ? 'ArrowUp' : 'Home', page.mod);
  const titleVisible = `(() => {
    const content = document.querySelector('.cm-content');
    const top = content.getBoundingClientRect().top;
    return document.activeElement === content && content.cmTile.root.view.state.selection.main.head === 0 &&
      top >= document.querySelector('#editor-toolbar').getBoundingClientRect().bottom && top < innerHeight;
  })()`;
  await page.waitFor(titleVisible, 'keyboard reaches the visible title above the body');
  await editorLayoutReady(page);
  check(await page.eval(titleVisible), 'document-flow tools do not cover the focused title');
  await page.capture('editor-sticky-title-1440');
  await openTextConflict(page);
  await page.click('#keep-mine');
  await page.waitStatus('saved');
  await page.reload();
  await page.waitFor(EDITOR_READY, 'chrome editor reloaded');
  check((await page.draft(workId)).title === title && paragraphs((await page.draft(workId)).document).length === 10, 'long title and poetry survive explicit recovery and reload');
  await page.click('.vk-editor-heading__back');
  await page.waitFor(`location.pathname === '/desk' && document.querySelector('#create-draft')`, 'clean editor leaves before Forward scenario');
  await page.eval(`history.back()`);
  await page.waitFor(`location.pathname === '/desk/${workId}' && ${EDITOR_READY}`, 'Back reopens the clean editor');
  await onlyForMe(page);
  await page.typeInBody(' Chữ mới trước nút Tiến.');
  await page.eval(`history.forward()`);
  await page.waitFor(`document.querySelector('#leave-editor').open`, 'Forward is held while dirty');
  check(await page.eval(`location.pathname === '/desk/${workId}'`), 'Forward restores the editor URL before the router leaves');
  await page.click('#leave-close');
  check((await page.body()).endsWith('Chữ mới trước nút Tiến.'), 'Stay after Forward keeps the local text');
  await page.click('#save');
  await page.waitStatus('saved');

  // Verify dirty -> pending -> saved keeps keyboard focus on the Save button,
  // without leaking focus to <body>, and Ctrl/Cmd+S from body preserves CodeMirror focus.
  await gate.enable();
  await page.eval(`window.__afterReloadEditor = document.querySelector('.cm-editor')`);
  await page.typeInBody(' Kiểm tra focus.');
  await page.waitStatus('unsaved');
  await page.eval(`document.querySelector('#save').focus()`);
  await page.key('Enter');
  const handoffReq = await gate.next();
  await page.waitStatus('saving');
  await gate.release(handoffReq);
  await page.waitStatus('saved');
  check(await page.eval(`document.activeElement?.id === 'save' && document.querySelector('#save').textContent === 'Lưu' && document.activeElement.checkVisibility()`), 'keyboard save dirty -> pending -> saved keeps focus on the quiet Lưu');
  // Reflow can move the destination to a new row: check actual clipping/hit testing,
  // not only activeElement, in a narrow enlarged-text short viewport.
  await setEditorScene(page, {width:320,height:420,scale:200,theme:'dark'});
  await page.typeInBody(' Lưu trên cửa sổ hẹp.');
  await page.click('#save');
  const narrowAck = await gate.next();
  await gate.release(narrowAck); await page.waitStatus('saved');
  await page.waitFor(`document.activeElement.id === 'save' && document.activeElement.textContent === 'Lưu'`, 'narrow ACK destination');
  const narrowFocus = await editorTarget(page, '#save');
  check(fitsEditorAction(narrowFocus) && narrowFocus.focused && !await page.eval(`document.querySelector('#editor-work-actions')?.open || document.querySelector('#editor-work-actions')?.matches(':popover-open')`), '320x420/text200 ACK keeps focus on a fully visible Lưu');
  await captureEditorScene(page, 'paper-ack-focus', {width:320,height:420,scale:200,theme:'dark'}, {action:narrowFocus});
  await setEditorScene(page, {width:1440,height:900,scale:100,theme:'light'});
  // A keyboard save should keep an open menu and its own focus.
  await page.typeInBody(' Lưu khi công cụ còn mở.');
  // Changing breakpoints replaces the mobile trigger. Open the desktop popover
  // after typing so the editor click cannot light-dismiss it before Save.
  await page.eval(`document.querySelector('#editor-work-actions-toggle').focus()`);
  await page.key('Space');
  await page.waitFor(`document.querySelector('#editor-work-actions')?.matches(':popover-open')`, 'desktop tools open before keyboard save');
  await page.eval(`document.querySelector('#save').focus()`);
  await page.key('Enter');
  await gate.release(await gate.next());
  await page.waitStatus('saved');
  check(await page.eval(`document.querySelector('#editor-work-actions').matches(':popover-open') && document.activeElement.id === 'save'`), 'save ACK retains open tools and focus on Lưu');
  await page.eval(`document.querySelector('#editor-work-actions-toggle').focus()`);
  await page.key('Space');
  await page.eval(`document.querySelector('.cm-content').focus()`);
  await page.typeInBody(' Giữ con trỏ.');
  await page.waitStatus('unsaved');
  await page.key('s', page.mod);
  const cmSaveReq = await gate.next();
  await gate.release(cmSaveReq);
  await page.waitStatus('saved');
  check(await page.eval(`document.activeElement?.classList.contains('cm-content') && window.__afterReloadEditor === document.querySelector('.cm-editor') && document.querySelectorAll('.cm-editor').length === 1`), 'Ctrl/Cmd+S from body keeps focus and live EditorView in place after saved');
  await gate.disable();

  // A pre-write GET is not a PUT already in flight: discard cancels that future mutation.
  const beforeDiscard = await page.draft(workId);
  await gate.enable();
  await page.typeInBody(' Chữ bỏ khi đang đối chiếu.');
  await page.click('#save');
  await gate.fail(await gate.next());
  await page.waitStatus('failed');
  await gate.disable();
  await page.click('.vk-editor-heading__back');
  await page.waitFor(`document.querySelector('#leave-editor').open`, 'leave choices in failed save state');
  await setEditorScene(page, shortScene);
  await leaveActionScene(page, shortScene, 'failed', conflictChoices, []);
  await page.key('Escape');
  await page.waitFor(`!document.querySelector('#leave-editor').open`, 'close failed leave dialog before retry reconciliation');
  await setEditorScene(page, { width: 1440, height: 900, scale: 100, theme: 'light' });
  let heldRead = null, postDiscardWrites = 0;
  const holdRead = message => {
    if (message.sessionId !== page.sessionId || message.method !== 'Fetch.requestPaused') return;
    const { requestId, request } = message.params;
    if (request.method === 'GET') heldRead = requestId;
    else {
      if (request.method === 'PUT') postDiscardWrites++;
      page.send('Fetch.continueRequest', { requestId }).catch(() => {});
    }
  };
  page.cdp.listeners.push(holdRead);
  await page.send('Fetch.enable', { patterns: [{ urlPattern: `*/api/v1/drafts/${workId}`, requestStage: 'Request' }] });
  await page.click('#save');
  const deadline = Date.now() + 10000;
  while (!heldRead && Date.now() < deadline) await sleep(50);
  check(heldRead !== null, 'reconciliation GET is pending before navigation');
  await page.click('#navigation-primary a[href="/desk"]');
  await page.waitFor(`document.querySelector('#leave-editor').open`, 'leave while reconciliation is pending');
  await page.click('#leave-save');
  await setEditorScene(page, shortScene);
  await page.eval("document.querySelector('#leave-discard').scrollIntoView({block:'center',behavior:'instant'})");
  await editorLayoutReady(page);
  const discard = await editorTarget(page, '#leave-discard');
  check(fitsEditorAction(discard) && !discard.disabled,
    `discard stays reachable while reconciliation is pending ${JSON.stringify(discard)}`);
  await page.click('#leave-discard');
  await page.waitFor(`location.pathname === '/desk' && document.querySelector('#create-draft')`, 'discard left the editor');
  await page.send('Fetch.continueRequest', { requestId: heldRead });
  await sleep(700);
  check(postDiscardWrites === 0 && await page.eval(`location.pathname === '/desk'`), 'late reconciliation cannot start PUT or navigate after discard');
  await page.send('Fetch.disable');
  page.cdp.listeners = page.cdp.listeners.filter(item => item !== holdRead);
  check((await page.draft(workId)).version === beforeDiscard.version, 'discard before PUT leaves the server version unchanged');

  // Save and leave waits inside the dialog, then leaves once the ACK settles the text.
  await page.click('#create-draft');
  await page.waitFor(EDITOR_READY, 'draft for save-and-leave after ACK');
  await page.typeInBody('Chữ đang chờ xác nhận.');
  await gate.enable();
  await page.eval('history.back()');
  await page.waitFor(`document.querySelector('#leave-editor').open`, 'leave while unsaved');
  const openLeave = `document.querySelector('#leave-editor')?.open`;
  await leaveActionScene(page, shortScene, 'unsaved', conflictChoices);
  await page.key('Tab');
  await page.key('Tab');
  check((await editorTarget(page, '#leave-save')).focused, 'Enter targets Save after Close and Discard');
  await page.key('Enter');
  const pendingAck = await gate.next();
  await page.waitStatus('saving');
  check(await page.eval(`${openLeave} && document.querySelector('#leave-save').textContent.trim() === 'Đang lưu…'`), 'save-and-leave waits inside the dialog');
  await leaveActionScene(page, shortScene, 'saving', conflictChoices, ['leave-save']);
  await gate.release(pendingAck);
  await page.waitFor(`!${openLeave} && location.pathname === '/desk' && document.querySelector('#create-draft')`, 'the ACK completes save-and-leave');
  await gate.disable();
  await page.click('#create-draft');
  await page.waitFor(EDITOR_READY, 'draft for the disposal check');
  await onlyForMe(page);
  // A committed response delivered after disposal cannot move focus in a new draft.
  await page.typeInBody('Trước khi rời'); await page.waitStatus('saved');
  const disposedGate = new SaveGate(page, 'Response');
  await disposedGate.enable();
  const disposedWork = await page.eval(`location.pathname.split('/').pop()`);
  await page.typeInBody(' ACK sau khi rời bản cũ.');
  await page.eval(`document.querySelector('#save').focus()`); await page.key('Enter');
  const disposedAck = await disposedGate.next();
  await page.eval('history.back()');
  await page.waitFor(`document.querySelector('#leave-editor').open`, 'leave with committed response held');
  await page.click('#leave-discard');
  await page.waitFor(`location.pathname==='/desk' && document.querySelector('#create-draft')`, 'disposed old editor');
  await page.click('#create-draft'); await page.waitFor(EDITOR_READY, 'new draft before old ACK');
  const nextWork = await page.eval(`location.pathname.split('/').pop()`);
  await page.eval(`document.querySelector('.cm-content').focus(); window.__newDraftBody=document.activeElement; void 0`);
  await disposedGate.release(disposedAck);
  await sleep(700);
  check(nextWork!==disposedWork && await page.eval(`location.pathname==='/desk/${nextWork}' && document.activeElement===__newDraftBody && document.activeElement.checkVisibility() && !document.querySelector('#editor-work-actions').matches(':popover-open')`), 'disposed draft late ACK cannot steal editor focus or open tools in a new draft');
  await disposedGate.disable();
  // The rest of mainPhase uses the desktop rail after opening a fresh reader document.
  await page.viewport(1440);
  await page.eval(`document.documentElement.style.fontSize=''; document.documentElement.dataset.theme='light'`);
}

async function readerRoutingAndPrivacy(page) {
  await serverHtml();
  // Each contract establishes its own navigation, cache and assertions. Dispose its
  // documents before the next contract, including any WASM instances kept in history.
  for (const verify of [readerBeforeHydration, conditionalPublicReads, tracePublicReadLifecycle]) {
    const { browserContextId } = await page.cdp.send('Target.createBrowserContext');
    const reader = await openPage(page.cdp, browserContextId);
    activePage = reader; // Keep the failing document available to the common capture and teardown.
    await verify(reader, { args, check });
    check(reader.errors.length === 0, `${verify.name} has no unexpected browser errors: ${reader.errors.join(' | ')}`);
    await page.cdp.send('Target.disposeBrowserContext', { browserContextId });
    activePage = page;
  }
  await page.send('Page.bringToFront');
  const formerPilot = '/thu-nghiem/bieu-cam';
  const response = await fetch(args.base + formerPilot);
  const missing = await response.text();
  check(response.status === 404 && missing.includes('Không tìm thấy trang này.') &&
    !missing.includes('expression-pilot') && !missing.includes('author-profile-heading'),
  'the former expression URL is a product not-found on direct HTTP');
  for (const path of ['/pkg/expressions/pilot.js', '/pkg/expressions/NOTICE.txt']) {
    check((await fetch(args.base + path)).status === 404, `product does not serve ${path}`);
  }
  const expressionRequests = [];
  const recordExpressionRequest = message => {
    if (message.sessionId === page.sessionId && message.method === 'Network.requestWillBeSent' &&
        /\/pkg\/.*(?:expressions|expression_hydration|dotlottie)/.test(message.params.request.url)) {
      expressionRequests.push(message.params.request.url);
    }
  };
  page.cdp.listeners.push(recordExpressionRequest);
  try {
    await page.send('Network.enable');
    for (const route of ['/w/33333333-3333-4333-8333-333333333333/mau-mua-tren-pho-cu', '/']) {
      await page.goto(args.base + route);
      await page.waitFor("document.documentElement.dataset.hydrated === 'true'", 'hydrate product route');
    }
    check(expressionRequests.length === 0, 'Explore and Reader make no Preview runtime requests');
  } finally {
    page.cdp.listeners.splice(page.cdp.listeners.indexOf(recordExpressionRequest), 1);
  }
  await page.eval(`(() => {
    const link = document.createElement('a');
    link.id = 'former-pilot-link';
    link.href = ${JSON.stringify(formerPilot)};
    link.textContent = 'Former preview URL';
    document.querySelector('main').prepend(link);
    window.__beforeFormerPilot = true;
  })()`);
  await page.click('#former-pilot-link');
  await page.waitFor(`location.pathname === ${JSON.stringify(formerPilot)} &&
    window.__beforeFormerPilot === true && document.querySelector('main h1')?.textContent.includes('Không tìm thấy trang này.') &&
    !document.querySelector('#expression-pilot, #author-profile-heading')`, 'client navigation reaches product not-found');
}

async function readerRendering(page) {
  console.log('reader in the browser:');
  await page.goto(`${args.base}/w/${SAMPLE_WORK}/mau-mua-tren-pho-cu`);
  await page.waitFor(`document.documentElement.dataset.hydrated === 'true'`, 'hydration');
  check(true, 'page hydrated');
  check(await page.eval(`document.querySelector('#navigation-primary a[href="/"]').getAttribute('aria-current') === 'page'`), 'reader belongs to the Khám phá destination');
  const blocks = await page.eval(`[...document.querySelectorAll('.vk-reader .vk-document[data-format="markdown"] p')].map((b) => b.textContent)`);
  check(blocks.length === 2, 'two stanzas render as two blocks');
  check(blocks[1].split('\n').length === 4 && blocks[1].includes(INDENTED_LINE), 'line breaks and indentation survive rendering');
  check(await page.eval(`[...document.querySelectorAll('.vk-discussion [role="status"]:empty')].every((el) => getComputedStyle(el).display === 'none')`), 'empty discussion status nodes collapse without adding dead grid gaps');

  console.log('self-hosted fonts:');
  const loaded = await page.eval(`document.fonts.ready.then(() => [...document.fonts].filter((f) => f.status === 'loaded').map((f) => f.family.replaceAll('"', '') + ' ' + f.weight))`);
  check(loaded.includes('Be Vietnam Pro 400') && loaded.includes('Literata 200 900'), `reader loaded the UI and reading faces (${loaded.join(', ')})`);
  const served = await page.eval(`fetch('/pkg/fonts/literata-variable.woff2').then((r) => r.status + ' ' + r.headers.get('content-type'))`);
  check(served === '200 font/woff2', 'font files are served as font/woff2');
  const editorOnReader = await page.eval(`performance.getEntriesByType('resource').some((e) => e.name.endsWith('/pkg/vink-editor.js'))`);
  check(!editorOnReader, 'the public reader does not load the editor runtime');
}

async function readerPhase(page) {
  await readerRoutingAndPrivacy(page);
  await publicReading(page);
  await page.viewport(1440, 900);
  await readerRendering(page);
}

async function discussionPhase(page) {
  await discussionReadingAndWrites(page);
  await endorsementAsAuthor(page, { args, check });
}

async function appearanceShellPhase(page) {
  await adaptiveShell(page);
  await bottomNavigationRegression(page);
  // The nav matrix persists its last page-theme choice; later main steps start from the
  // system preference that adaptiveShell restored, not from a leaked explicit theme.
  await page.viewport(1440, 900);
  await page.goto(args.base + '/me');
  await chooseTheme(page, 'system');
  await page.eval(`document.documentElement.style.fontSize = ''; scrollTo(0, 0)`);
}

async function deskPhase(page) {
  await page.viewport(1440, 900);
  await authorWorks(page, {args,check,DraftGate,sleep});
  await draftDashboard(page);
  // Session-generation fixtures must not broadcast into subsequent real Desk scenarios.
  const { browserContextId: emptyContext } = await page.cdp.send('Target.createBrowserContext');
  try {
    const emptyPage = await openPage(page.cdp, emptyContext);
    await deskEmptyState(emptyPage, {args,check,DraftGate,textContrast});
    check(emptyPage.errors.length === 0, '#259 isolated empty-state context has no console errors');
  } finally {
    await page.cdp.send('Target.disposeBrowserContext', { browserContextId: emptyContext });
  }
  await draftR6Hierarchy(page);
  await timestampPresentation(page);
  await draftPagination(page, { args, check, DraftGate, sleep });
  await deskReturn(page, { args, check, DraftGate });
  await selectChevron(page);
}

// #1077: a layout change on the actual draft, including non-collapsed selection.
async function writingFocusLayout(page) {
  const toggle = '#editor-focus-toggle';
  const view = "document.querySelector('.cm-content').cmTile.root.view";
  // Live Preview changes rendered punctuation as the selection moves between lines.
  const source = () => page.eval(`${view}.state.doc.toString()`);
  const raw = await source();
  await page.eval(`(() => {
    window.__focusView = ${view};
    window.__focusOptions = document.querySelector('#work-options');
    __focusView.focus();
    __focusView.dispatch({ selection: { anchor: 8, head: 3 } });
    document.querySelector('${toggle}').focus();
  })()`);
  const intact = `__focusView === ${view} && document.querySelectorAll('.cm-editor').length === 1 &&
    __focusView.state.selection.main.anchor === 8 && __focusView.state.selection.main.head === 3 &&
    __focusOptions === document.querySelector('#work-options')`;
  await page.key('Enter');
  check(await page.eval(`(() => {
    const paper = document.querySelector('#editor-paper').getBoundingClientRect();
    return ${intact} && __focusView.hasFocus &&
      Math.abs(paper.left + paper.right - document.documentElement.clientWidth) < 2 &&
      !document.querySelector('#navigation').checkVisibility() && !__focusOptions.checkVisibility() &&
      !document.querySelector('#editor-markdown-toolbar')?.checkVisibility() &&
      document.querySelector('#editor-work-actions-toggle').checkVisibility() &&
      document.querySelector('${toggle}').getAttribute('aria-label') === 'Thoát tập trung' &&
      document.querySelector('#save').checkVisibility();
  })()`) && await source() === raw, '#1077 Enter centers the same selected manuscript and keeps save available ' +
    JSON.stringify(await page.eval(`({intact: ${intact}, focused: __focusView.hasFocus,
      paper: document.querySelector('#editor-paper').getBoundingClientRect().toJSON(), width: innerWidth,
      focus: document.querySelector('#editor-focus-toggle').getAttribute('aria-pressed'),
      chrome: ['#navigation', '#editor-markdown-toolbar', '#work-options'].map(s => document.querySelector(s)?.checkVisibility())})`)));
  await page.eval('history.back()');
  await page.waitFor("document.querySelector('#leave-editor').open", 'focus mode guards dirty Markdown on history Back');
  await page.key('Escape');
  await page.waitFor("!document.querySelector('#leave-editor').open", 'stay on the same paper');
  await page.click(toggle);
  check(await page.eval(`${intact} && document.querySelector('#navigation').checkVisibility() &&
    __focusOptions.checkVisibility() && document.querySelector('${toggle}').getAttribute('aria-label') === 'Tập trung' &&
    Boolean(document.querySelector('#editor-markdown-toolbar')?.checkVisibility())`) &&
    await source() === raw, '#1077 exit restores tools without replacing the view, selection or options');
  await page.eval('delete window.__focusView; delete window.__focusOptions');
}

async function editorPhase(page) {
  // The scoped caller creates its own Reader context. Legacy main already reached it.
  if (args.phase !== 'main') {
    await page.viewport(1440, 900);
    await page.goto(`${args.base}/w/${SAMPLE_WORK}/mau-mua-tren-pho-cu`);
    await page.waitFor("document.documentElement.dataset.hydrated === 'true'", 'hydrated Reader before client navigation');
  }
  console.log('client navigation and draft creation:');
  await page.eval(`window.__vinkNavigation = 'kept'`);
  await page.click('#navigation-primary a[href="/desk"]');
  await page.waitFor(`location.pathname === '/desk' && document.querySelector('#create-draft')`, 'desk list');
  check(await page.eval(`window.__vinkNavigation === 'kept'`), 'navigation stayed in the hydrated app (no full reload)');
  await page.click('#create-draft');
  await page.waitFor(EDITOR_READY, 'new draft editor');
  await page.typeInBody('Mưa'); await page.waitStatus('saved');
  await page.waitFor(TAGS_READY, 'tags after creation');
  const workId = await page.eval(`location.pathname.split('/').pop()`);
  check((await page.status()) === 'saved', 'new draft starts saved at version 1');
  await onlyForMe(page);

  await page.eval(`document.querySelector('.cm-content').cmTile.root.view.dispatch({changes:{from:0,to:3}})`);
  console.log('CodeMirror 6 body editor:');
  check(await page.eval(`!document.querySelector('#draft-title,#editor-format-group') && document.querySelectorAll('.cm-editor').length === 1`), 'one Markdown editor with no separate title or format control');
  const runtime = await page.eval(`performance.getEntriesByType('resource').find((e) => e.name.endsWith('/pkg/vink-editor.js'))?.responseStatus ?? null`);
  const runtimeType = await page.eval(`fetch('/pkg/vink-editor.js').then((r) => r.headers.get('content-type'))`);
  check(runtime === 200 && /javascript/.test(runtimeType), `editor runtime loaded from /pkg/vink-editor.js (${runtimeType})`);
  check(await page.eval(`document.getElementById(document.querySelector('.cm-content').getAttribute('aria-labelledby'))?.textContent === 'Nội dung bài viết'`), 'text box is named by “Nội dung bài viết”');
  await page.waitFor(`document.activeElement?.matches('.cm-content')`, 'a new, empty draft starts with focus in CodeMirror');

  console.log('typing and saving Vietnamese text:');
  await page.typeInBody(BODY.slice(0, -2));
  let composed = 'not supported';
  try {
    await page.send('Input.imeSetComposition', { text: 'd', selectionStart: 1, selectionEnd: 1 });
    await page.send('Input.imeSetComposition', { text: 'đ', selectionStart: 1, selectionEnd: 1 });
    await page.send('Input.insertText', { text: 'đ' });
    composed = 'simulated';
  } catch {
    await page.send('Input.insertText', { text: 'đ' });
  }
  await page.send('Input.insertText', { text: '.' });
  console.log(`  ..  IME composition events: ${composed} (not a real OS IME)`);
  check((await page.body()) === BODY, 'CodeMirror holds exactly the typed text, lines and stanza');
  check((await page.status()) === 'unsaved', 'status shows unsaved after typing');
  await writingFocusLayout(page);
  await page.click('#save');
  await page.waitStatus('saved', 'save confirmation');
  check((await page.eval(`document.querySelector('#editor-save-details').textContent`)).includes('phiên bản 2'), 'saved only after server confirmed version 2');

  const stored = await page.draft(workId);
  check(stored.title === TITLE, 'server stored the title');
  check(stored.document.format === 'markdown' && stored.document.source === BODY && JSON.stringify(paragraphs(stored.document)) === JSON.stringify([
    { lines: ['# ' + TITLE] },
    { lines: ['Sáng nay trời đổ mưa rào,', '  ngõ nhỏ ướt mềm từng viên gạch cũ.'] },
    { lines: ['Người về có nhớ hay sao —', 'ỹ ỷ ữ ợ Đ đ.'] },
  ]), 'server stored the exact typed source: stanzas, lines, indentation and diacritics');

  console.log('reload keeps the confirmed draft:');
  // Page.reload can return while the old, hydrated editor is still present.
  // Wait for its window to be replaced before accepting the new editor as ready.
  await page.eval(`window.__vinkBeforeReload = true`);
  await page.send('Page.reload');
  await page.waitFor(
    `window.__vinkBeforeReload === undefined && document.readyState === 'complete' && ${EDITOR_READY} && !document.querySelector('textarea[name=title]') && document.documentElement.dataset.hydrated === 'true'`,
    'new editor after reload',
  );
  check((await page.body()) === BODY, 'text restored after reload');
  await onlyForMe(page);

  console.log('version conflict with another tab:');
  const other = await page.eval(`fetch('/api/v1/drafts/${workId}', {
    method: 'PUT',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ expected_version: 2, document: { format: 'markdown', source: '# Tab khác\\n\\nBản của tab khác.' } }),
  }).then((r) => r.status)`);
  check(other === 200, 'another tab saved version 3 first');
  await page.typeInBody(TAIL);
  await page.click('#save');
  await page.waitStatus('conflict', 'conflict state');
  check((await page.body()) === BODY + TAIL, 'conflict keeps the text being written');
  const serverAfterConflict = await page.draft(workId);
  check(serverAfterConflict.title === 'Tab khác' && serverAfterConflict.version === 3, 'stale save wrote nothing');
  await page.eval(`document.querySelector('.cm-editor').__appearanceConflictView = 'kept'`);
  await page.click('#navigation-toggle');
  check((await page.eval(RAIL_WIDTH)) === 220, 'expanding rail in conflicted editor leaves editor intact');
  await page.click('#navigation-toggle');
  await page.click(RAIL_ME);
  await page.waitFor(`document.querySelector('[data-testid=leave-editor]').open`, 'profile navigation from a conflicted editor uses the guard');
  check(await page.eval(`location.pathname === '/desk/${workId}' && document.querySelector('.cm-editor').__appearanceConflictView === 'kept'`) && (await page.body()) === BODY + TAIL && (await page.status()) === 'conflict', 'rail toggles and guarded Tôi navigation retain the conflicted editor and text');
  await page.key('Escape');
  await openTextConflict(page);
  await page.click('#keep-mine');
  await page.waitStatus('saved', 'explicit overwrite');
  const final = await page.draft(workId);
  check(final.version === 4 && final.title === TITLE, 'author chose to keep local text: version 4');

  console.log('confirmed text leaves without asking; reopening through the app:');
  const editorPath = `/desk/${workId}`;
  await page.click('.vk-editor-heading__back');
  // The editor was reloaded, so the way back opens the default tab; the new work is a draft.
  await page.waitFor(`location.pathname === '/desk' && document.querySelector('#desk-tab-drafts')`, 'desk list');
  await page.click('#desk-tab-drafts');
  await page.waitFor(`document.querySelector('a[href="${editorPath}"]')`, 'the new draft lists under “Bản nháp”');
  check(!(await page.dialogOpen('leave-editor')), 'no leave dialog for server-confirmed text');
  await page.click(`a[href="${editorPath}"]`);
  await page.waitFor(`location.pathname === '${editorPath}' && ${EDITOR_READY}`, 'editor reopened');

  console.log('one EditorView keeps selection and history across theme, preview and dialogs:');
  await page.eval(`document.querySelector('.cm-editor').__vinkView = 'kept'`);
  const view = `document.querySelector('.cm-editor')?.__vinkView === 'kept' && document.querySelectorAll('.cm-editor').length === 1`;
  await holdEditorDebounce(page);
  await page.typeInBody(STANZA);
  const written = BODY + TAIL + STANZA;
  check((await page.body()) === written, 'new stanza typed with an indented line');
  await page.lineStart(SHIFT);
  const selected = `getSelection().toString()`;
  check((await page.eval(selected)) === LAST_LINE, 'platform line-start shortcut selects the last line');
  await shellWithDirtyEditor(page, editorPath, written, view, selected);
  // R5: the shared writing sheet owns the theme fill; the body remains transparent.
  const surface = `getComputedStyle(document.querySelector('.vk-editor-paper')).backgroundColor`;
  const lightSurface = await page.eval(surface);
  await page.eval(`document.documentElement.dataset.theme = 'dark'`);
  await page.waitFor(`${surface} !== ${JSON.stringify(lightSurface)}`, 'dark theme applied');
  check(await page.eval(view), 'theme change kept the same EditorView');
  check((await page.eval(selected)) === LAST_LINE, 'theme change kept the selection');

  check(await page.eval(`!document.querySelector('#preview, #draft-preview') && ${view}`)
    && (await page.draft(workId)).version === 4 && (await page.body()) === written,
  'theme and shell changes preserve the unsaved stanza without recreating standalone preview');

  await page.click('#navigation-primary a[href="/"]');
  await page.waitFor(`document.querySelector('[data-testid=leave-editor]').open`, 'leave dialog from the Khám phá rail link');
  check((await page.eval(`location.pathname`)) === editorPath, 'Khám phá link held while text is unsaved');
  await page.key('Escape');
  await page.waitFor(`!document.querySelector('[data-testid=leave-editor]').open`, 'leave dialog closed by Escape');
  check((await page.eval(`location.pathname`)) === editorPath, 'Escape stays in the editor');
  check(await page.eval(`document.activeElement?.classList.contains('cm-content')`), 'Escape returns focus to the text');
  check((await page.eval(selected)) === LAST_LINE && (await page.body()) === written, 'Escape keeps the text and selection');
  check(await page.eval(view), 'dialog kept the same EditorView');

  // Returning focus restores the saved selection over the next two frames. A key the editor's
  // keymap handles inside them must win: on Linux CI, End arrived ~20 ms after the dialog closed,
  // the late restore re-selected the line and the typed text replaced it. Hold animation frames
  // from that focus until the key is in, so the key lands inside the restore on every platform.
  await page.click('#navigation-primary a[href="/"]');
  await page.waitFor(`document.querySelector('[data-testid=leave-editor]').open`, 'leave dialog again from the Khám phá rail link');
  await page.eval(`(() => {
    const raf = window.requestAnimationFrame.bind(window);
    window.__vinkFocused = new Promise((resolve) => {
      const hold = (event) => {
        if (!event.target.matches?.('[data-testid=editor-body] .cm-content')) return;
        window.removeEventListener('focus', hold, true);
        const held = [];
        window.requestAnimationFrame = (callback) => { held.push(callback); return 0; };
        window.__vinkReleaseFrames = () => {
          window.requestAnimationFrame = raf;
          held.forEach((callback) => raf(callback));
          return held.length;
        };
        resolve();
      };
      // Capture runs before CodeMirror's own focus handler schedules its restore.
      window.addEventListener('focus', hold, true);
    });
  })()`);
  await page.key('Escape', 0, { settle: false });
  await page.eval(`window.__vinkFocused`);
  await page.lineEnd({ settle: false });
  check((await page.eval(`window.__vinkReleaseFrames()`)) > 0, 'line end reached the editor while frames from the returning focus were held');
  await page.eval(`new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(() => requestAnimationFrame(resolve))))`);
  await page.send('Input.insertText', { text: ' Thêm' });
  check((await page.body()) === `${written} Thêm`, 'typed after the dialog');
  await page.click('#editor-focus-toggle');
  await page.key('z', page.mod);
  check((await page.body()) === written, 'Ctrl/Cmd+Z undoes the last insertion');
  await page.key('Z', page.mod | SHIFT);
  check((await page.body()) === `${written} Thêm`, 'Ctrl/Cmd+Shift+Z redoes it');
  check(await page.eval(view), 'undo and redo in the same EditorView');
  await page.click('#editor-focus-toggle');
  await page.eval(`delete document.documentElement.dataset.theme`);

    console.log('shortcut save, then back/forward with unsaved text:');
    await page.key('s', page.mod);
    await page.waitStatus('saved', 'Ctrl/Cmd+S save');
    const afterShortcut = await page.draft(workId);
    check(afterShortcut.version === 5, 'Ctrl/Cmd+S saved version 5');
    await page.typeInBody(' Lui lại.');
    await page.eval(`history.back()`);
    await page.waitFor(`document.querySelector('[data-testid=leave-editor]').open`, 'leave dialog from history back');
    check((await page.eval(`location.pathname`)) === editorPath, 'back is held and the editor URL restored');
    await page.click('#leave-close');
    check((await page.eval(`location.pathname`)) === editorPath && (await page.body()).endsWith(' Lui lại.'), 'closing the dialog keeps the route and the text');
    await page.eval(`history.back()`);
    await page.waitFor(`document.querySelector('[data-testid=leave-editor]').open`, 'leave dialog again');
    await page.eval(`document.querySelector('[data-testid=leave-editor]').dispatchEvent(new Event('close'))`);
    check(await page.eval(`document.querySelector('[data-testid=leave-editor]').open`), 'queued close from a previous dialog cannot dismiss the reopened leave intent');
    await page.click('#leave-save');
    await page.waitFor(`location.pathname === '/desk'`, 'save and leave');
    const afterLeave = await page.draft(workId);
    check(afterLeave.version === 6 && paragraphs(afterLeave.document).at(-1).lines.at(-1) === `${LAST_LINE} Thêm Lui lại.`, 'left only after the server confirmed the latest text (version 6)');

    console.log('cancelling a save-and-leave in flight:');
    const gate = new SaveGate(page);
    try {
      await gate.enable();
    await page.waitFor(`document.querySelector('a[href="${editorPath}"]')`, 'the saved draft lists again');
    await page.click(`a[href="${editorPath}"]`);
    await page.waitFor(`location.pathname === '${editorPath}' && ${EDITOR_READY}`, 'editor reopened');
    await page.typeInBody(' Hủy.');
    await page.click(RAIL_ME);
    await page.waitFor(`document.querySelector('[data-testid=leave-editor]').open`, 'leave dialog');
    check(!(await page.eval(`document.querySelector('[data-testid=leave-recovery]')`)), 'no discard offered while saving is still possible');
    await page.click('#leave-save');
    const held = await gate.next();
    await page.waitStatus('saving');
    await page.key('Escape');
    await page.waitFor(`!document.querySelector('[data-testid=leave-editor]').open`, 'stayed while saving');
    const pendingText = await page.body();
    await page.eval(`document.querySelector('.cm-editor').__appearancePendingView = 'kept'`);
    await page.click('#navigation-toggle');
    await page.click('#navigation-toggle');
    await page.click(RAIL_ME);
    await page.waitFor(`document.querySelector('[data-testid=leave-editor]').open`, 'profile navigation during a pending save uses the guard');
    check(await page.eval(`location.pathname === '${editorPath}' && document.querySelector('.cm-editor').__appearancePendingView === 'kept'`) && (await page.body()) === pendingText && (await page.status()) === 'saving' && gate.held.length === 0, 'rail toggle keeps the same pending editor protected without starting another save');
    await page.key('Escape');
    await gate.release(held);
    await page.waitStatus('saved', 'late acknowledgement');
    await sleep(700);
    check((await page.eval(`location.pathname`)) === editorPath, 'a late successful save did not navigate');

    console.log('persistent failure: explicit discard and late acknowledgement:');
    await page.typeInBody(' Mất kết nối.');
    await page.click('#navigation-primary a[href="/"]');
    await page.waitFor(`document.querySelector('[data-testid=leave-editor]').open`, 'leave dialog');
    await page.click('#leave-save');
    await gate.fail(await gate.next());
    await page.waitStatus('failed', 'failed save');
    check((await page.eval(`document.querySelector('#leave-editor-context').textContent`)).includes('Chưa lưu được'), 'dialog explains the failed save');
    check((await page.eval(`location.pathname`)) === editorPath && (await page.body()).endsWith(' Mất kết nối.'), 'failure keeps the route and the text');
    await page.click('#leave-save');
    const late = await gate.next();
    await page.click('#leave-discard');
    await page.waitFor(`location.pathname === '/'`, 'left without saving');
    await page.click('#navigation-primary a[href="/desk"]');
    await page.waitFor(`document.querySelector('#draft-search') && document.querySelector('[data-testid=draft-content]')?.getAttribute('aria-busy') === 'false'`, 'desk first page');
    // Other tests create more than one page. Find the intended draft through the real query.
    const otherDraft = await page.draft(SAMPLE_WORK);
    await page.eval(`document.querySelector('#draft-search').focus(); document.querySelector('#draft-search').select()`);
    await page.send('Input.insertText', { text: otherDraft.title });
    await page.key('Enter');
    await page.waitFor(`document.querySelector('a[href="/desk/${SAMPLE_WORK}"]')`, 'desk list');
    await page.click(`a[href="/desk/${SAMPLE_WORK}"]`);
    await page.waitFor(`location.pathname === '/desk/${SAMPLE_WORK}' && ${EDITOR_READY}`, 'another draft');
    await page.typeInBody(' Bản khác.');
    await gate.release(late);
    await sleep(1000);
    check((await page.eval(`location.pathname`)) === `/desk/${SAMPLE_WORK}`, 'the late acknowledgement did not navigate again');
    check((await page.status()) === 'unsaved', 'nor marked the other draft saved');
  } finally {
    await gate.disable();
  }

  await page.eval('window.__restoreEditorClock?.()');
  await draftTags(page, workId);
  return workId;
}

async function editorFormatPhase(page) {
  if (args.phase !== 'main') {
    await page.viewport(1440, 900);
    await page.goto(`${args.base}/desk`);
    await page.waitFor("document.documentElement.dataset.hydrated === 'true'", 'hydrated Desk before opening format fixtures');
  }
  await deskBudget(page, { args, check });
  await deskRefusesLossyOpen(page);
  await markdownLivePreview(page);
  await editorDeskRegressions(page, { args, check });
  await markdownBudget(page, { args, check });
  await editorCoreContracts(page, { args, check, sampleWork: SAMPLE_WORK });
  await checkLongDraft(page, {base: args.base, check, ready: EDITOR_READY});
}

async function writeRestartState(page, workId) {
  const kept = await page.draft(workId);
  const text = kept.document.source;
  writeFileSync(args.state, JSON.stringify({ workId, title: kept.title, text, version: kept.version }));
}

// Compatibility for callers of the direct browser smoke CLI. xtask resolves the main alias
// to these suites and runs each with a fresh Chrome profile and evidence directory.
async function mainPhase(page) {
  await readerRoutingAndPrivacy(page);
  await discussionPhase(page);
  await appearanceShellPhase(page);
  await deskPhase(page);
  await publicReading(page);
  await editorChrome(page);
  await readerRendering(page);
  const workId = await editorPhase(page);
  await editorFormatPhase(page);
  await writeRestartState(page, workId);
}

// #255/#263/#256: Markdown opens in Live Preview without a separate title box, while CRLF
// line endings that CodeMirror normalizes are still refused before opening.
async function deskRefusesLossyOpen(page) {
  console.log('desk opens Markdown cleanly and refuses lossy CRLF drafts:');
  {
    const doc = { format: 'markdown', source: '# Mưa đầu mùa\n\nThân bài.\n' };
    const created = await page.eval(`(async () => {
      const post = await fetch('/api/v1/drafts', { method: 'POST', headers: {'Content-Type': 'application/json'}, body: JSON.stringify({work_id: crypto.randomUUID(), document: {format: 'markdown', source: 'Mưa'}}) });
      const draft = await post.json();
      const put = await fetch('/api/v1/drafts/' + draft.work_id, { method: 'PUT',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ expected_version: draft.version, document: ${JSON.stringify(doc)} }) });
      return { id: draft.work_id, status: put.status };
    })()`);
    check(created.status === 200, 'Markdown draft saved through the API');
    await page.goto(`${args.base}/desk/${created.id}`);
    await page.waitFor(EDITOR_READY, 'Markdown draft opens in Bàn viết');
    const mdDiag = await page.eval(`(() => ({
      unavailable: Boolean(document.querySelector('[data-testid=desk-format-unavailable]')),
      hasTitle: Boolean(document.querySelector('#draft-title')),
      dataFormat: document.querySelector('.vk-editor')?.dataset.format ?? null,
      hasToolbar: Boolean(document.querySelector('#editor-markdown-toolbar')),
      hydrated: document.documentElement.dataset.hydrated ?? null,
    }))()`);
    check(!mdDiag.unavailable && !mdDiag.hasTitle && mdDiag.dataFormat === 'markdown' && mdDiag.hasToolbar,
      `Markdown opens in single Live Preview editor without #draft-title (${JSON.stringify(mdDiag)})`);
    const stored = await page.draft(created.id);
    check(stored.version === 2 && JSON.stringify(stored.document) === JSON.stringify(doc)
      && stored.title === 'Mưa đầu mùa', 'Markdown source untouched on open; title derives from the first H1');
  }

  {
    const doc = {format:'markdown',source:'Dòng một\r\nDòng hai'};
    const created = await page.eval(`(async () => {
      const post = await fetch('/api/v1/drafts', { method: 'POST', headers: {'Content-Type': 'application/json'}, body: JSON.stringify({work_id: crypto.randomUUID(), document: {format: 'markdown', source: 'Mưa'}}) });
      const draft = await post.json();
      const put = await fetch('/api/v1/drafts/' + draft.work_id, { method: 'PUT',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ expected_version: draft.version, document: ${JSON.stringify(doc)} }) });
      return { id: draft.work_id, status: put.status };
    })()`);
    check(created.status === 200, 'CRLF draft saved through the API');
    await page.goto(`${args.base}/desk/${created.id}`);
    await page.waitFor(`document.querySelector('[data-testid=desk-format-unavailable]')`, 'CRLF stop state');
    check(!(await page.eval(`!!document.querySelector('.cm-content')`)), 'CRLF: no editor, so nothing can be re-saved');
    const stored = await page.draft(created.id);
    check(stored.version === 2 && JSON.stringify(stored.document) === JSON.stringify(doc), 'CRLF: source untouched');
  }
}

// #256/#257/#262 + nut-gui-luu: Markdown, single-editor Live Preview,
// AST Mục lục (Cách 1), Send/Save state icon transitions.
// The R5 drawer docks only in the desktop viewport tier.
async function outlineNeedsSheet(page) {
  return page.eval('innerWidth < 1024');
}

async function markdownLivePreview(page) {
  console.log('editor live preview (#256), outline (#257), direct writing (#1141) & send/save button:');
  const cmView = `document.querySelector('.cm-content').cmTile.root.view`;
  await page.viewport(1440, 900);
  await page.goto(`${args.base}/desk`);
  await page.waitFor(`document.querySelector('#create-draft') && !document.querySelector('#create-draft-format') && document.documentElement.dataset.hydrated === 'true'`, 'direct write on Desk');
  await page.click('#create-draft');
  await page.waitFor(EDITOR_READY, 'created markdown draft editor');
  await onlyForMe(page);
  await holdEditorDebounce(page);
  let workId;
  check(await page.eval(`document.querySelector('.vk-editor')?.dataset.format === 'markdown' && Boolean(document.querySelector('#editor-markdown-toolbar')) && !document.querySelector('#draft-title')`), 'created Markdown draft opens directly in Markdown Live Preview');
  await page.eval(`window.__mdView = ${cmView}; true`);
  await writingFocus(page, { check, setEditorScene, shift: SHIFT, format: 'markdown' });

  const sample = '# Tiếng mưa qua hiên\n\n##   Hiên nhà\n\nMái ngói **gạch ướt** và *thưa dần* bên [Vink](https://vink.vn).\n\nĐoạn văn thường giữ nguyên.\n\n```\n# Không phải heading\n```\n';
  await page.typeInBody(sample);
  await page.waitStatus('unsaved');

  await writingFocusLayout(page);

  // Verify first save button (nut-gui-luu): 18px save icon + 8px gap + label "Lưu".
  const v1Metrics = await page.eval(`(() => {
    const btn = document.querySelector('#save');
    const content = btn.querySelector('.vk-draft-action-content');
    const svg = content.querySelector('svg');
    const root = document.documentElement;
    const saved = root.dataset.text;
    try {
      return ['100', '200'].map(scale => {
        root.dataset.text = scale;
        const {width, height} = svg.getBoundingClientRect();
        return {scale, text: btn.textContent, icon: content.dataset.draftIcon, gap: getComputedStyle(content).columnGap, width, height};
      });
    } finally {
      if (saved === undefined) delete root.dataset.text;
      else root.dataset.text = saved;
    }
  })()`);
  check(v1Metrics.every(m => m.text === 'Lưu' && m.icon === 'save' && m.gap === '8px' && m.width === 18 && m.height === 18),
    `v1 primary action renders Lưu with 18px save icon and 8px gap at both text scales (${JSON.stringify(v1Metrics)})`);

  const gate = new SaveGate(page);
  try {
    await gate.enable();
    await page.click('#save');
    const firstPut = await gate.next();
    await page.waitStatus('saving');
    check(await page.eval(`document.querySelector('#save')?.textContent === 'Đang lưu…' && document.querySelector('#save .vk-draft-action-content')?.dataset.draftIcon === 'spin' && document.querySelector('[data-testid=save-status]')?.textContent === 'Đang lưu'`),
      'v1 pending state switches to Đang lưu… with spinner icon');
    await gate.release(firstPut);
    await page.waitStatus('saved');
    check(await page.eval(`document.querySelector('[data-testid=save-status]')?.textContent.trim() === '' && document.querySelector('#save')?.textContent === 'Lưu'`), 'clean acknowledgment returns the toolbar to its quiet saved state');
    workId = await page.eval(`location.pathname.split('/').pop()`);
    const savedV2 = await page.draft(workId);
    check(savedV2.version === 1 && savedV2.title === 'Tiếng mưa qua hiên' && savedV2.document.format === 'markdown',
      'first save commits Markdown draft and derives title from first H1');
    await writingFocus(page, { check, setEditorScene, shift: SHIFT, format: 'markdown', filled: true });

    // v2 edit transitions to Lưu + save floppy icon -> Đang lưu…
    await page.typeInBody('Dòng thêm ở bản 2.\n');
    await page.waitStatus('unsaved');
    check(await page.eval(`document.querySelector('#save')?.textContent === 'Lưu' && document.querySelector('#save .vk-draft-action-content')?.dataset.draftIcon === 'save'`),
      'v2 dirty action shows Lưu with floppy save icon');
    await page.click('#save');
    const secondPut = await gate.next();
    await page.waitStatus('saving');
    check(await page.eval(`document.querySelector('#save')?.textContent === 'Đang lưu…' && document.querySelector('#save .vk-draft-action-content')?.dataset.draftIcon === 'spin'`),
      'v2 pending state switches to Đang lưu… with spinner icon');
    await gate.release(secondPut);
    await page.waitStatus('saved');
  } finally {
    await gate.disable();
    await page.eval("window.__restoreEditorClock()");
  }

  // #256 Live Preview: reveal ## when caret enters H2 line, hide when moving back to paragraph.
  await page.eval(`(() => {
    const v = ${cmView};
    const pos = v.state.doc.line(3).from + 6;
    v.focus();
    v.dispatch({ selection: { anchor: pos } });
  })()`);
  await page.waitFor(`(() => {
    const lines = [...document.querySelectorAll('.cm-line')];
    const h2 = lines.find(l => l.textContent.includes('Hiên nhà'));
    return Boolean(h2?.classList.contains('cm-writing-h2')) && [...(h2?.querySelectorAll('.cm-markdown-marker') || [])].some(m => m.textContent.trimEnd() === '##');
  })()`, 'caret in H2 reveals ## marker');
  await page.waitFor("!document.querySelector('#work-options').getAnimations().length", 'paper width settles');
  const headingX = await page.eval(`(() => {
    const v = ${cmView}, mark = document.querySelector('.cm-writing-h2 .cm-heading-marker');
    const r = mark.getBoundingClientRect();
    if (!mark.contains(document.elementFromPoint(r.left + 2, r.top + r.height / 2))) return null;
    return v.coordsAtPos(v.state.doc.line(3).from + mark.textContent.length, 1)?.left;
  })()`);
  check(Number.isFinite(headingX) && await page.eval("document.querySelector('#md-heading-tool').getAttribute('aria-pressed') === 'true'"),
    'the editable prefix is reachable and the toolbar follows the caret');
  await page.eval("document.querySelector('#editor-tab-options').focus()");
  await page.waitFor("!document.querySelector('.cm-heading-marker')", 'blur hides heading prefix');
  const blurredHeading = await page.eval(`(() => {
    const v = ${cmView}, pos = v.state.doc.line(3).from + 5;
    return { x: v.coordsAtPos(pos, 1).left, caret: v.state.selection.main.head - pos };
  })()`);
  check(Math.abs(blurredHeading.x - headingX) < 1 && blurredHeading.caret === 1,
    'extra spaces in a heading do not shift the text or selection on blur ' + JSON.stringify({ headingX, blurredHeading }));

  await page.eval(`(() => {
    const v = ${cmView};
    const pos = v.state.doc.line(7).from + 2;
    v.focus();
    v.dispatch({ selection: { anchor: pos } });
  })()`);
  await page.waitFor(`(() => {
    const lines = [...document.querySelectorAll('.cm-line')];
    const h2 = lines.find(l => l.textContent.includes('Hiên nhà'));
    return Boolean(h2?.classList.contains('cm-writing-h2')) && !h2?.textContent.includes('##');
  })()`, 'leaving H2 hides ## marker while keeping heading formatting');

  // Toolbar formatting buttons (B, I, Link, H menu), Undo/Redo & IME composition on the same EditorView.
  const beforeFmt = await page.eval(`${cmView}.state.doc.toString()`);
  for (const [key, button] of [['b', 'bold'], ['i', 'italic'], ['k', 'link']]) {
    await page.eval(`(() => {
      const v = ${cmView}, line = v.state.doc.line(7);
      v.focus();
      v.dispatch({ selection: { anchor: line.from, head: line.from + 4 } });
    })()`);
    await page.key(key, page.mod);
    check(await page.eval(`${cmView}.hasFocus && document.querySelector('#md-${button}[aria-pressed=true]') !== null &&
      ${cmView}.state.doc.toString() !== ${JSON.stringify(beforeFmt)}`), button + ' shortcut keeps focus and updates the toolbar');
    await page.key('z', page.mod);
    await page.waitFor(`${cmView}.state.doc.toString() === ${JSON.stringify(beforeFmt)}`, 'undo ' + button + ' shortcut');
  }
  await page.eval(`(() => {
    const v = ${cmView};
    const line = v.state.doc.line(7);
    v.focus();
    v.dispatch({ selection: { anchor: line.from, head: line.from + 4 } });
  })()`);
  await page.click('#md-bold');
  await page.waitFor(`${cmView}.state.doc.toString().includes('**Đoạn**') && ${cmView}.hasFocus &&
    document.querySelector('#md-bold[aria-pressed=true]')`, '#md-bold wraps selection and keeps focus');
  await new Promise(r => setTimeout(r, 600));
  await page.click('#md-heading-tool');
  await page.waitFor(`document.querySelector('#md-heading-menu')`, 'heading menu opens');
  await page.click('#md-heading-menu button:has([data-heading-level="2"])');
  await page.waitFor(`${cmView}.state.doc.toString().includes('## **Đoạn**')`, 'heading menu applies H2');
  await page.key('z', page.mod);
  await page.key('z', page.mod);
  await page.waitFor(`${cmView}.state.doc.toString() === ${JSON.stringify(beforeFmt)}`, 'Undo restores exact source before toolbar edits');
  await page.eval(`(() => { const v = ${cmView}; const p = v.state.doc.line(7).to; v.focus(); v.dispatch({ selection: { anchor: p } }); })()`);
  await page.send('Input.imeSetComposition', { text: ' d', selectionStart: 2, selectionEnd: 2 });
  await page.send('Input.insertText', { text: ' dấu' });
  await new Promise(r => setTimeout(r, 80));
  await page.key('z', page.mod);
  await page.waitFor(`${cmView}.state.doc.toString() === ${JSON.stringify(beforeFmt)}`, 'IME commit undoes cleanly back to saved buffer');
  check(await page.eval(`window.__mdView === ${cmView} && document.querySelectorAll('.cm-editor').length === 1`),
    'Live Preview formatting and IME preserve the single EditorView');

  // Save clean before Mục lục checks.
  if ((await page.status()) !== 'saved') {
    await page.click('#save');
    await page.waitStatus('saved');
  }

  // #257 Mục lục Cách 1: AST headings, fenced code excluded, click jump without dirtying, responsive & Escape.
  await openPanel(page);
  await page.click('#work-options-toggle');
  await page.waitFor("document.activeElement.id === 'editor-rail-expand' && document.querySelector('#work-options').dataset.panelState === 'rail'", 'collapse returns focus to rail');
  const panelKeys = '(' + (page.mac ? '⌘' : 'Ctrl') + '+\\)';
  check(await page.eval("document.querySelector('#rail-expand-tooltip').textContent") === 'Hiện bảng bên ' + panelKeys &&
    await page.eval("document.querySelector('#panel-collapse-tooltip').textContent") === 'Ẩn bảng bên ' + panelKeys,
    '#1251 both directions use the platform panel shortcut');
  await page.key('Enter');
  await page.waitFor("document.activeElement.id === 'work-options-toggle'", 'expand restores drawer focus');
  await page.waitFor("!document.querySelector('#work-options').getAnimations().length", 'expanded drawer settles');
  // A focused hint must follow the control while the text preference changes.
  try {
    for (const scale of [125, 200]) {
      await page.eval(`document.documentElement.dataset.text = '${scale}'`);
      await editorLayoutReady(page);
      check(await page.eval(`(() => {
        const trigger = document.querySelector('#work-options-toggle');
        const r = trigger.getBoundingClientRect();
        const hint = document.querySelector('#panel-collapse-tooltip').getBoundingClientRect();
        return document.activeElement === trigger && hint.width > 0 && hint.left >= 0 &&
          hint.right <= document.documentElement.clientWidth &&
          trigger.contains(document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2));
      })()`), 'panel hint and collapse target fit after text scaling to ' + scale);
    }
  } finally {
    await page.eval('delete document.documentElement.dataset.text');
  }
  await openPanel(page, 'outline');
  const outlineItems = await page.eval(`[...document.querySelectorAll('.vk-editor-outline__item')].map(el => {
    const btn = el.closest('button');
    const cs = btn ? getComputedStyle(btn) : null;
    return {
      text: el.textContent.trim(),
      cls: el.className,
      current: el.closest('[aria-current]')?.getAttribute('aria-current') ?? null,
      font: cs?.fontFamily ?? '',
      weight: cs?.fontWeight ?? '',
      bg: cs?.backgroundColor ?? '',
    };
  })`);
  check(outlineItems.length === 2
    && outlineItems[0].text === 'Tiếng mưa qua hiên'
    && outlineItems[0].cls.includes('--title')
    && outlineItems[0].font.includes('Literata')
    && outlineItems[1].text === 'Hiên nhà'
    && outlineItems[1].cls.includes('--h2')
    && outlineItems[1].weight === '500',
    `Mục lục Cách 1 renders Literata title + medium H2 and skips code-fence # (${JSON.stringify(outlineItems)})`);

  await page.click('#editor-panel-outline button:has(.vk-editor-outline__item--h2)');
  await page.waitFor(`(() => {
    const active = document.querySelector('#editor-panel-outline [aria-current="location"] .vk-editor-outline__item');
    const h2Line = [...document.querySelectorAll('.cm-line')].find(l => l.textContent.includes('Hiên nhà'));
    return active?.textContent.trim() === 'Hiên nhà' && [...(h2Line?.querySelectorAll('.cm-markdown-marker') || [])].some(m => m.textContent.trimEnd() === '##');
  })()`, 'outline item click jumps caret, reveals ##, and highlights active heading');
  check((await page.status()) === 'saved', 'jumping through outline never marks draft dirty');

  try {
    for (const scene of [320, 390, 834, 1023, 1024, 1440].flatMap(width =>
      ['100', '125', '200'].flatMap(scale => ['light', 'dark'].map(theme => ({
        width, scale, theme,
      }))))) {
      await setEditorScene(page, { ...scene, height: 900 });
      await openPanel(page, 'outline');
      const overlay = await outlineNeedsSheet(page);
      if (scene.width === 320 || (scene.width === 1440 && scene.scale === '100')) {
        check(overlay === (scene.width === 320), `outline matrix covers compact and docked layouts at ${scene.width}/${scene.scale}`);
      }
      await page.waitFor(`document.querySelector('#editor-panel-content[open]')?.matches(':modal') === ${overlay}`,
        `outline switches between sheet and sidebar at ${scene.width}/${scene.scale}/${scene.theme}`);
      const layout = await page.eval(`(() => {
        const panel = document.querySelector('#editor-panel-content');
        return {
          overflow: document.documentElement.scrollWidth > innerWidth,
          pos: panel ? getComputedStyle(panel).position : null,
          besidePaper: panel?.closest('#work-options') != null &&
            panel.getBoundingClientRect().left >= document.querySelector('#editor-paper').getBoundingClientRect().right,
          modal: panel?.matches(':modal'),
          role: panel?.getAttribute('role'),
          rootFont: parseFloat(getComputedStyle(document.documentElement).fontSize),
        };
      })()`);
      check(!layout.overflow && layout.rootFont === 16 * Number(scene.scale) / 100 &&
        (overlay ? layout.pos === 'fixed' && layout.modal && layout.role === null
          : layout.pos === 'static' && layout.besidePaper && !layout.modal && layout.role === 'group'),
        `Markdown + Mục lục scene ${scene.width}/${scene.scale}/${scene.theme} has no horizontal overflow (${JSON.stringify(layout)})`);
      if ((scene.width === 320 && scene.scale === '200' && scene.theme === 'dark') ||
          (scene.width === 1440 && scene.scale === '100' && scene.theme === 'light') ||
          (scene.width === 1024 && scene.scale === '125' && scene.theme === 'light')) {
        await page.waitFor(APPEARANCE_SETTLED, 'outline theme and highlight colors settled');
        await textContrast(page, scene.theme, 'outline');
        await page.capture('markdown-outline-' + [scene.width, scene.scale, scene.theme].join('-'), {
          scenario: 'markdown-outline', target: '#editor-tab-outline', boundary: 'Chrome, seeded private draft',
          textScaleLane: 'dom-override-geometry-only',
        });
      }
    }
    await page.viewport(390, 844);
    await openPanel(page, 'outline');
    await page.waitFor(`document.querySelector('#editor-panel-content:modal')?.contains(document.activeElement)`,
      'the compact outline takes focus when it becomes a modal sheet');
    check(await page.eval(`Boolean(document.querySelector('#editor-panel-outline li > ul > li button'))`),
      'H2 is a nested list item of the first H1 for assistive technology');
    await page.key('Tab');
    check(await page.eval(`document.querySelector('#editor-panel-content').contains(document.activeElement)`),
      'Tab stays inside the outline sheet');
    check(await page.eval("document.activeElement.id === 'work-options-toggle' && !document.querySelector('#panel-collapse-tooltip').hidden"),
      'Tab reaches the collapse button and its tooltip');
    await page.key('Escape');
    check(await page.eval("document.querySelector('#panel-collapse-tooltip').hidden && document.querySelector('#editor-panel-content:modal')"),
      'Escape dismisses the tooltip before the sheet');
    await page.key('Escape');
    await page.waitFor(`!document.querySelector('#editor-panel-content').open && document.activeElement?.id === 'editor-mobile-panel-toggle'`,
      'Escape closes mobile Mục lục sheet and restores focus to the panel trigger');
  } finally {
    await page.viewport(1440, 900);
    await page.eval(`document.documentElement.style.fontSize = ''; document.documentElement.dataset.theme = 'light'; scrollTo(0, 0)`);
  }


  const closingWork = workId;
  const { nodes } = await page.send('Accessibility.getFullAXTree');
  check(!nodes.some(n => /Định dạng bản thảo|AsciiDoc|Đổi định dạng/.test(n.name?.value ?? '')) &&
    await page.eval("!document.querySelector('#editor-format-group,#format-convert-dialog')"),
    '#1141 no format switch in DOM or accessibility tree');
  // The earlier matrix forces DOM sizes to test CSS. Reopen the saved Markdown draft
  // under both actual preferences set on Tôi, without an inline font-size override.
  await page.viewport(1440);
  await page.click(RAIL_ME);
  await waitForPageAccount(page);
  await page.waitFor(`location.pathname === '/settings' && document.querySelector('#page-text-trigger')`, 'Cài đặt opens from the saved editor');
  try {
    for (const scale of [100, 125]) {
      await chooseTextSize(page, scale);
      await page.viewport(1023, 900);
      await page.goto(`${args.base}/desk/${closingWork}`);
      await page.waitFor(`${EDITOR_READY} && document.querySelector('#editor-tab-outline')`, 'saved Markdown opens with the chosen text preference');
      await openPanel(page, 'outline');
      for (const width of [1023, 1024]) {
        await page.viewport(width, 900);
        const modal = await outlineNeedsSheet(page);
        await page.waitFor(`(() => {
          const root = document.documentElement, panel = document.querySelector('#editor-panel-content[open]');
          const expectedText = ${scale === 125 ? "'125'" : 'undefined'};
          return root.dataset.text === expectedText && !root.style.fontSize &&
            getComputedStyle(root).fontSize === '${16 * scale / 100}px' && root.scrollWidth <= innerWidth &&
            panel && panel.matches(':modal') === ${modal} &&
            getComputedStyle(panel).position === '${modal ? 'fixed' : 'static'}' &&
            panel.getAttribute('role') === ${modal ? 'null' : "'group'"};
        })()`, `Mục lục at ${width}px with the app's ${scale}% text preference`);
      }
      if (scale === 125) {
        await page.viewport(390, 844);
        await openPanel(page, 'outline');
        await page.key('Escape');
        await page.waitFor(`!document.querySelector('#editor-panel-content').open && document.activeElement?.id === 'editor-mobile-panel-toggle'`,
          'Escape returns focus to Mục lục at Lớn 125%');
      }
      await page.viewport(1440);
      await page.click(RAIL_ME);
      await waitForPageAccount(page);
      await page.waitFor(`location.pathname === '/settings' && document.querySelector('#page-text-trigger')`, 'return to Cài đặt from the saved Markdown draft');
    }
  } finally {
    if (await page.eval("location.pathname !== '/settings' && location.pathname !== '/me'")) {
      await page.viewport(1440);
      await page.goto(`${args.base}/settings`);
    }
    await waitForPageAccount(page);
    await chooseTextSize(page, 100);
  }
}

// Confirmed tags show no label (#593 AC-12); the truthful tag state lives on #work-info.
const TAGS_READY = `document.querySelector('#work-info')?.dataset.tagStatus && document.querySelector('#work-tags-query')`;

const SAVE_SILENT = `document.querySelector('[data-testid=save-status]')?.textContent === '' && !document.querySelector('[data-testid=tag-status]') && !document.querySelector('#save-slot .vk-save-slot__icon') && document.querySelector('#save')?.textContent === 'Lưu'`;

function tagStatus(page) {
  return page.eval(`document.querySelector('#work-info')?.dataset.tagStatus ?? null`);
}

function waitTagStatus(page, status, what = `tags ${status}`) {
  return page.waitFor(`document.querySelector('#work-info')?.dataset.tagStatus === ${JSON.stringify(status)}`, what);
}

function draftTagsOf(page, workId) {
  return page.eval(`fetch('/api/v1/drafts/${workId}/tags').then((r) => r.json())`);
}

function chipLabels(page) {
  return page.eval(`[...document.querySelectorAll('#work-tags-themes .vk-tag-chip__label')].map((l) => l.textContent)`);
}

// #1435: the topic field is its own search. The list opens under it only while something is typed,
// focus never leaves the field, and aria-activedescendant names the row Enter would add.
const TOPIC_QUERY_FOCUSED = "document.activeElement?.id === 'work-tags-query'";
const TOPIC_LIST = ".vk-tag-combobox__list";
const TOPIC_LIST_OPEN = `(document.querySelector('#work-tags-query').getAttribute('aria-expanded') === 'true' && document.querySelector('${TOPIC_LIST}').checkVisibility())`;
const TOPIC_ROWS = '#work-tags-options [role=option]';
const TOPIC_ACTIVE = "document.getElementById(document.querySelector('#work-tags-query').getAttribute('aria-activedescendant') ?? '')";
const topicRows = (page) => page.eval(`[...document.querySelectorAll('${TOPIC_ROWS}')].map(row => row.querySelector('.vk-tag-option__label > span').textContent)`);

async function typeTopic(page, text) {
  if (!await page.eval(TOPIC_QUERY_FOCUSED)) await page.click('#work-tags-query');
  await page.eval("document.querySelector('#work-tags-query').select()");
  await page.send('Input.insertText', { text });
}

async function chooseTopicByKeyboard(page, name) {
  await typeTopic(page, name);
  await page.waitFor(`${TOPIC_ACTIVE}?.querySelector('.vk-tag-option__label > span').textContent === ${JSON.stringify(name)}`, `the first match for ${name} is ready for Enter`);
  await page.key('Enter');
  await page.waitFor(`${TOPIC_QUERY_FOCUSED} && document.activeElement.value === '' && !${TOPIC_LIST_OPEN}`, 'adding a topic empties the field and keeps the caret in it');
}

async function checkTopicFieldLayout(page) {
  const original = await page.eval(`({width:innerWidth, height:innerHeight,
    font:document.documentElement.style.fontSize, theme:document.documentElement.dataset.theme ?? null})`);
  for (const width of [320, 390, 834, 1280, 1440]) {
    for (const scale of [100, 200]) {
      for (const theme of ['light', 'dark']) {
        const scene = { width, height: 900, scale, theme };
        await setEditorScene(page, scene);
        await openPanel(page);
        const paper = await page.eval("document.querySelector('.vk-editor-paper').getBoundingClientRect().toJSON()");
        await typeTopic(page, 'm');
        await page.waitFor(`${TOPIC_LIST_OPEN} && ${TOPIC_ACTIVE}?.textContent.startsWith('Mùa')`, 'the list opens under the field');
        await page.eval("document.querySelector('#work-tags-themes').scrollIntoView({block:'nearest'})");
        const geometry = await page.eval(`(() => {
          const list = document.querySelector('${TOPIC_LIST}'), drawer = document.querySelector('#editor-panel-content');
          const box = list.getBoundingClientRect(), panel = drawer.getBoundingClientRect();
          const field = document.querySelector('#work-tags-query').getBoundingClientRect();
          const row = ${TOPIC_ACTIVE}.getBoundingClientRect(), close = document.querySelector('#work-options-toggle').getBoundingClientRect();
          const paper = document.querySelector('.vk-editor-paper').getBoundingClientRect(), before = ${JSON.stringify(paper)};
          return {
            pageFits: document.documentElement.scrollWidth <= innerWidth + 1 && drawer.scrollWidth <= drawer.clientWidth + 1,
            listFits: list.scrollWidth <= list.clientWidth + 1 && box.left >= panel.left && box.right <= panel.right + 1 && box.top >= field.bottom,
            rowInReach: row.top >= panel.top && row.bottom <= Math.min(panel.bottom, innerHeight) + 1,
            paperStable: Math.abs(paper.width - before.width) <= 1 && Math.abs(paper.height - before.height) <= 1,
            field: field.height, row: row.height, close: Math.min(close.width, close.height),
          };
        })()`);
        const finger = width < 1024 ? 44 : 38;
        check(geometry.pageFits && geometry.listFits && geometry.rowInReach && geometry.paperStable &&
          geometry.field >= 44 && geometry.row >= finger && geometry.close >= (width < 1024 ? 44 : 40),
          `#1435 AC-09 topic field and its first row fit at ${width}px, ${theme}, ${scale}% text ${JSON.stringify(geometry)}`);
        if ((theme === 'dark' && scale === 200) || (theme === 'light' && scale === 100)) {
          await page.capture(`1435-topic-field-${width}-${theme}-${scale}`, {
            requestedScene: scene, textScaleLane: 'dom-override-geometry-only',
            requiredTargets: ['#work-tags-query', TOPIC_ROWS],
          });
        }
        await page.key('Escape');
        check(await page.eval(`document.querySelector('#editor-panel-content').open && document.querySelector('#work-tags-query').value === '' && !${TOPIC_LIST_OPEN}`),
          'the first Escape only clears the words being looked up');
      }
    }
  }
  await page.viewport(original.width, original.height);
  await page.eval(`document.documentElement.style.fontSize = ${JSON.stringify(original.font)};
    ${original.theme ? 'document.documentElement.dataset.theme = ' + JSON.stringify(original.theme) : 'delete document.documentElement.dataset.theme'}`);
  await page.waitFor("document.querySelector('#editor-panel-content').open", 'restore docked writing options');
}

/** #1435 AC-08. CDP has no on-screen keyboard: shrink what the page reads as the visual viewport and
 * send its real resize event. Real phones stay a manual check. */
async function topicAboveKeyboard(page) {
  await setEditorScene(page, { width: 390, height: 844, scale: 100, theme: 'light' });
  await openPanel(page);
  await page.click('#work-tags-query');
  await page.eval(`Object.defineProperty(visualViewport, 'height', { configurable: true, get: () => 508 }); visualViewport.dispatchEvent(new Event('resize'))`);
  await typeTopic(page, 'ky');
  await page.waitFor(`${TOPIC_ACTIVE}?.textContent.startsWith('Ký ức')`, 'a suggestion while the keyboard is open');
  await page.eval('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');
  const seen = await page.eval(`(() => {
    const at = el => { const r = el.getBoundingClientRect(); return [Math.round(r.top), Math.round(r.bottom)]; };
    const sheet = document.querySelector('#editor-panel-content'), close = document.querySelector('#work-options-toggle');
    return { modal: sheet.matches(':modal'), sheet: at(sheet), field: at(document.querySelector('#work-tags-query')), row: at(${TOPIC_ACTIVE}),
      close: [close.getAttribute('aria-label'), close.offsetWidth, close.offsetHeight, Boolean(close.querySelector('[data-icon=close]'))] };
  })()`);
  check(seen.modal && seen.sheet[1] <= 508 && seen.field[0] >= seen.sheet[0] && seen.field[1] < seen.row[0] && seen.row[1] <= 508 &&
    seen.close[0] === 'Đóng bảng' && seen.close[1] >= 44 && seen.close[2] >= 44 && seen.close[3],
    '#1435 AC-08 the field and its first suggestion stay above a simulated keyboard inside the sheet ' + JSON.stringify(seen));
  await page.capture('1435-topic-keyboard-390-light');
  await page.eval(`delete visualViewport.height; visualViewport.dispatchEvent(new Event('resize'))`);
  await page.key('Escape');
  await page.key('Escape');
  await page.waitFor("!document.querySelector('#editor-panel-content').open && document.activeElement.id === 'editor-mobile-panel-toggle'", 'the next Escape closes the sheet');
  await page.viewport(1440, 900);
  await page.eval("document.documentElement.style.fontSize = ''; delete document.documentElement.dataset.theme");
  await page.waitFor("document.querySelector('#editor-panel-content').open", 'docked options again');
}

async function checkTopicSearchRecovery(page) {
  let failed = false;
  let delayed;
  const intercept = ({ sessionId, method, params }) => {
    if (sessionId !== page.sessionId || method !== 'Fetch.requestPaused') return;
    const query = new URL(params.request.url).searchParams.get('q');
    const requestId = params.requestId;
    if (query === 'ky uc') {
      delayed = requestId;
    } else if (query === 'zzzzkhongkhop869' && !failed) {
      failed = true;
      page.send('Fetch.failRequest', { requestId, errorReason: 'ConnectionClosed' }).catch(() => {});
    } else {
      page.send('Fetch.continueResponse', { requestId }).catch(() => {});
    }
  };
  page.cdp.listeners.push(intercept);
  await page.send('Fetch.enable', { patterns: [{ urlPattern: '*/api/v1/tags/suggestions?*', requestStage: 'Response' }] });
  try {
    await typeTopic(page, 'ky uc');
    for (let tries = 0; !delayed && tries < 100; tries++) await sleep(50);
    check(Boolean(delayed), 'the unaccented search response was held');
    await typeTopic(page, 'zzzzkhongkhop869');
    const error = "document.querySelector('.vk-tag-combobox__note')?.textContent.startsWith('Chưa tìm được chủ đề.')";
    await page.waitFor(error, 'network error is shown for the current query');
    await page.capture('869-editor-search-error');
    await page.eval(`document.querySelector('${TOPIC_LIST} button').id='topic-search-retry'`);
    await page.click('#topic-search-retry');
    const empty = "document.querySelector('.vk-tag-combobox__note')?.textContent === 'Không có “zzzzkhongkhop869”. Các chủ đề đang có:'";
    await page.waitFor(empty, 'retry reaches the real server; nothing matches, so the catalog is shown');
    await page.send('Fetch.continueResponse', { requestId: delayed });
    await sleep(150);
    const known = await topicRows(page);
    check(await page.eval(empty) && known.length >= 3 && !known.includes('Ký ức'), `the late response does not replace the current result, and chosen topics are not offered (${known})`);
    const chosen = (await chipLabels(page)).join();
    await page.key('Enter');
    check(await page.eval(`${TOPIC_ACTIVE} === null && ${TOPIC_QUERY_FOCUSED}`) && (await chipLabels(page)).join() === chosen, '#1435 AC-06 Enter never guesses when nothing matches');
    await page.key('ArrowDown');
    check(await page.eval(`${TOPIC_ACTIVE}?.id === 'work-tags-option-0' && ${TOPIC_QUERY_FOCUSED}`), 'the arrows reach the catalog rows without leaving the field');
    await page.capture('869-editor-no-results');
  } finally {
    await page.send('Fetch.disable');
    page.cdp.listeners = page.cdp.listeners.filter((listener) => listener !== intercept);
  }
}

/** TAG-PR-05 against the labelled loopback LocalFixture and the scratch PostgreSQL catalog that
 * `verify web` seeded through `vink-app tag` (Tản văn, Thơ; Ký ức + alias Hồi ức, Gia đình, Mùa,
 * Đô thị). Tag saves are real writes; every outcome is read back from the server. */
async function draftTags(page, workId) {
  console.log('draft tags: real catalog, metadata-only leave guard, IME, save/reload, conflict, lost ACK:');
  const editorPath = `/desk/${workId}`;
  // The previous step leaves another draft with unsaved text on purpose; accept only that
  // browser unload prompt to load this editor without writing the other draft.
  const acceptUnload = (message) => {
    if (message.sessionId === page.sessionId && message.method === 'Page.javascriptDialogOpening' && message.params.type === 'beforeunload') {
      page.send('Page.handleJavaScriptDialog', { accept: true }).catch(() => {});
    }
  };
  page.cdp.listeners.push(acceptUnload);
  await page.goto(`${args.base}${editorPath}`);
  page.cdp.listeners = page.cdp.listeners.filter((item) => item !== acceptUnload);
  await page.waitFor(`${EDITOR_READY} && ${TAGS_READY} && document.documentElement.dataset.hydrated === 'true'`, 'editor with tags');
  await holdEditorDebounce(page);
  const textVersion = (await page.draft(workId)).version;
  await onlyForMe(page);
  check((await tagStatus(page)) === 'saved' && (await page.status()) === 'saved' && await page.eval(SAVE_SILENT), 'a draft without tags starts saved and silent');
  const html = await (await fetch(`${args.base}${editorPath}`)).text();
  check(!html.includes('Thông tin tác phẩm') && !html.includes('work-tags'), 'SSR never renders the private tag section or its data');
  await page.waitFor(`document.querySelector('#work-tags-form-select')?.options.length === 3`, 'form choices from the real catalog');
  await page.eval(`document.querySelector('.cm-editor').__vinkTagsView = 'kept'`);
  const view = `document.querySelector('.cm-editor')?.__vinkTagsView === 'kept' && document.querySelectorAll('.cm-editor').length === 1`;
  const bodyBefore = await page.body();
  await page.waitFor("document.querySelector('#editor-panel-content').open", 'desktop options open by default');
  await page.click('#work-options-toggle');
  check(await page.eval("!document.querySelector('#editor-panel-content').open && document.querySelector('#work-tags-form-select').value === ''"),
    'collapsed options retain the mounted initial selection');
  await page.eval(`window.__tagQuery = document.querySelector('#work-tags-query'); document.querySelector('#editor-rail-expand').focus()`);
  await page.key('Enter');
  check(await page.eval(`document.querySelector('#editor-panel-content').open && window.__tagQuery===document.querySelector('#work-tags-query') && ${view}`), 'Enter opens the existing TagSelector in place');
  await page.key('Space');
  check(await page.eval(`!document.querySelector('#editor-panel-content').open && document.activeElement.matches('#editor-rail-expand') && ${view}`), 'Space closes metadata without losing focus, selector or EditorView');
  await page.key('Enter');

  // A metadata-only change is unsaved work: the toolbar says so and leaving is held.
  await page.eval(`const select = document.querySelector('#work-tags-form-select');
    select.focus();
    select.value = [...select.options].find(o => o.textContent.trim() === 'Tản văn').value;
    select.dispatchEvent(new Event('change', { bubbles: true }));`);
  await waitTagStatus(page, 'unsaved');
  check((await page.status()) === 'unsaved', 'the toolbar status covers a tag-only change');
  await page.click('#work-options-toggle');
  check(await page.eval(`!document.querySelector('#editor-panel-content').open && document.querySelector('#work-tags-form-select').selectedOptions[0].textContent.trim() === 'Tản văn'`), 'closing options retains the mounted unsaved selection');
  await page.click('#navigation-primary a[href="/"]');
  await page.waitFor(`document.querySelector('[data-testid=leave-editor]').open`, 'leave dialog for a tag-only change');
  check((await page.eval(`document.querySelector('#leave-editor-context').textContent`)).includes('Thẻ đã chọn'), 'the dialog names the unsaved tags');
  await page.key('Escape');
  await page.waitFor(`!document.querySelector('[data-testid=leave-editor]').open`, 'stayed');
  check((await page.eval(`location.pathname`)) === editorPath, 'a tag-only change held the navigation');
  check(await page.eval(`!document.querySelector('#editor-panel-content').open && document.activeElement.matches('#editor-rail-options')`), 'staying returns focus to the visible closed metadata trigger');
  await page.key('Enter');

  // IME: Enter while composing neither chooses a theme nor submits the editor form.
  let puts = 0;
  const countPuts = (message) => {
    if (message.sessionId === page.sessionId && message.method === 'Network.requestWillBeSent' && message.params.request.method === 'PUT') puts++;
  };
  page.cdp.listeners.push(countPuts);
  const header = await page.eval(`(() => {
    const heading = document.querySelector('#back-to-desk').getBoundingClientRect();
    const management = document.querySelector('#editor-work-actions-toggle').getBoundingClientRect();
    const toolbar = document.querySelector('#editor-toolbar').getBoundingClientRect();
    return {
      width: innerWidth,
      headingRight: Math.round(heading.right),
      managementLeft: Math.round(management.left),
      managementRight: Math.round(management.right),
      toolbarLeft: Math.round(toolbar.left),
      sameRow: management.top < toolbar.bottom && toolbar.top < management.bottom,
      room: heading.right <= management.left + 1 && management.right <= toolbar.right + 1,
    };
  })()`);
  check(header.sameRow && header.room, `#894 heading, work management and save fit in the docked editor ${JSON.stringify(header)}`);
  await page.capture('869-editor-closed');
  await page.click('#editor-work-actions-toggle');
  await page.waitFor("document.querySelector('#editor-work-actions:popover-open #editor-save-details')?.checkVisibility()", 'work management shows save details');
  check(await page.eval("document.activeElement.id === 'editor-work-actions-toggle'"), 'opening save details never focuses Delete');
  await page.capture('869-editor-work-management', { requiredTargets: ['#editor-work-actions-toggle', '#editor-delete-work'] });
  await page.click('#editor-delete-work');
  await page.waitFor("document.querySelector('#delete-work-dialog').open", 'author deletion confirmation is open');
  await page.capture('869-editor-cancel-delete', { requiredTargets: ['#delete-work-dialog-title', '#cancel-work-deletion'] });
  await page.click('#cancel-work-deletion');
  await page.waitFor("!document.querySelector('#delete-work-dialog').open && document.activeElement.id === 'editor-work-actions-toggle'", 'cancel keeps the draft and restores work management focus');
  await page.click('#work-tags-query');
  check(await page.eval(`${TOPIC_QUERY_FOCUSED} && !${TOPIC_LIST_OPEN} && document.querySelectorAll('${TOPIC_ROWS}').length === 0 &&
    document.activeElement.placeholder === 'Thêm chủ đề' && document.querySelectorAll('#work-tags-themes input, #work-tags-themes button').length === 1`),
    '#1435 AC-04 one empty field and nothing listed under it');
  const { nodes: topicAX } = await page.send('Accessibility.getFullAXTree');
  check(topicAX.some(node => node.role?.value === 'combobox' && node.name?.value === 'Thêm chủ đề'
      && node.properties?.some(prop => prop.name === 'expanded' && prop.value.value === false)),
  'Chrome accessibility tree names the topic field and reports it closed');
  await page.capture('1435-topic-empty');
  await checkTopicFieldLayout(page);
  await topicAboveKeyboard(page);
  check(await page.eval("matchMedia('(hover: hover) and (pointer: fine) and (min-width: 1024px)').matches"),
    '#1435 the desktop topic field has a hover-capable fine pointer for its Enter hint');
  // Unaccented words find the accented name. The match is bold and the first row is marked.
  await typeTopic(page, 'do');
  await page.waitFor(`${TOPIC_ACTIVE}?.textContent.startsWith('Đô thị')`, 'suggestions for unaccented words');
  check(await page.eval(`(() => {
    const row = ${TOPIC_ACTIVE};
    return row.id === 'work-tags-option-0' && row.getAttribute('aria-selected') === 'true' && row.querySelector('b').textContent === 'Đô' &&
      Number(getComputedStyle(row.querySelector('b')).fontWeight) >= 600 && row.querySelector('.vk-tag-option__key').checkVisibility() &&
      document.querySelector('#work-tags-status').textContent === '1 gợi ý.';
  })()`), '#1435 AC-04 the match is bold, the first row is marked and the count is announced');
  await page.capture('1435-topic-suggestions');
  await page.key('Escape');
  check(await page.eval(`${TOPIC_QUERY_FOCUSED} && document.activeElement.value === '' && !${TOPIC_LIST_OPEN}`), '#1435 AC-05 Escape clears the words and stays in the field');
  await typeTopic(page, 'do');
  await page.waitFor(TOPIC_LIST_OPEN, 'list before Tab');
  await page.key('Tab');
  await page.waitFor(`!${TOPIC_LIST_OPEN} && !(${TOPIC_QUERY_FOCUSED}) && document.activeElement?.tagName !== 'BODY'`, 'Tab leaves the field, closes its list and keeps focus on the next control');
  await page.click('#work-tags-query');
  await page.waitFor(TOPIC_LIST_OPEN, 'the words are still there on return');
  await page.click('.cm-content');
  await page.waitFor(`!${TOPIC_LIST_OPEN}`, 'a press outside closes the list');
  await page.click('#work-tags-query');
  await page.key('Escape');
  await page.send('Input.imeSetComposition', { text: 'hồ', selectionStart: 2, selectionEnd: 2 });
  await page.key('Enter');
  check(puts === 0 && (await chipLabels(page)).length === 0, 'Enter during composition chose nothing and saved nothing');
  await page.send('Input.insertText', { text: 'hồi' });
  await page.waitFor(`document.querySelector('#work-tags-options')?.textContent.includes('qua tên “Hồi ức”')`, 'suggestions for the committed query');
  await page.viewport(390, 844);
  await page.waitFor("!document.querySelector('#editor-panel-content').open && document.activeElement.id === 'editor-mobile-panel-toggle'", 'resize collapses options and returns focus');
  await page.viewport(1440, 900);
  await page.waitFor("document.querySelector('#editor-panel-content').open", 'wide options reopen');
  check(await page.eval(`window.__tagQuery === document.querySelector('#work-tags-query') && window.__tagQuery.value === 'hồi' && ${view}`)
    && puts === 0, 'resize retains the live tag search, editor and zero mutations');
  check(await page.eval(`!${TOPIC_LIST_OPEN}`), 'folding the options closes the list');
  await page.click('#work-tags-query');
  await page.waitFor(TOPIC_LIST_OPEN, 'the list opens again with the field');
  const alias = await page.eval(`${TOPIC_ACTIVE}?.textContent ?? ''`);
  check(alias.includes('Ký ức') && alias.includes('qua tên “Hồi ức”'), `the alias that matched is named (${alias})`);
  await page.capture('869-editor-alias');
  await page.click('#work-tags-option-0');
  await page.waitFor(`document.querySelector('#work-tags-themes .vk-tag-chip__label')?.textContent === 'Ký ức'`, 'theme chosen from a suggestion');
  await page.waitFor(`document.getElementById('work-tags-query').value === '' && ${TOPIC_QUERY_FOCUSED} && !${TOPIC_LIST_OPEN}`, 'the field clears and keeps focus after choosing');
  check(await page.eval("document.querySelector('#work-tags-status').textContent === 'Đã thêm Ký ức. 1/3 chủ đề.'"), '#1435 AC-09 the added topic is announced');
  await page.key('Backspace');
  check((await chipLabels(page)).join() === 'Ký ức', '#1435 AC-05 Backspace in an empty field removes nothing');
  await page.capture('869-editor-one-of-three');
  await checkTopicSearchRecovery(page);
  await chooseTopicByKeyboard(page, 'Đô thị');
  await page.waitFor(`document.querySelectorAll('#work-tags-themes .vk-tag-chip').length === 2`, 'Enter chose the marked match');
  check(puts === 0, 'choosing tags does not write before the idle deadline');
  check(await page.eval(view) && (await page.body()) === bodyBefore, 'tag edits kept the same EditorView and text');

  // A refusal belongs to the submitted chips. Respond after the author removes the
  // refused chip; the corrected selection must still be saveable with its original CAS.
  const pendingTags = new SaveGate(page);
  await pendingTags.enable();
  await chooseTopicByKeyboard(page, 'Gia đình');
  await page.waitFor(`document.querySelectorAll('#work-tags-themes .vk-tag-chip').length === 3`, 'third theme selected');
  await page.send('Input.insertText', { text: 'mùa' });
  check(await page.eval(`(() => {
    const field = document.querySelector('#work-tags-query');
    return field.readOnly && field.getAttribute('aria-disabled') === 'true' && field.value === '' && field.placeholder === 'Đã đủ 3 chủ đề' &&
      document.querySelector('#work-tags-limit').textContent.includes('Đã đủ 3 chủ đề') && !${TOPIC_LIST_OPEN};
  })()`), '#1435 AC-06 a fourth topic cannot be typed and the field says why');
  await page.capture('869-editor-three-of-three');
  const familyTag = (await page.eval(`fetch('/api/v1/tags?facet=theme').then((r) => r.json())`)).tags.find((tag) => tag.label === 'Gia đình');
  await page.click('#save');
  const refusedTagPut = await pendingTags.next();
  await page.click('#work-tags-theme-2-remove');
  await page.waitFor("!document.querySelector('#work-tags-query').readOnly && document.querySelector('#work-tags-query').placeholder === 'Thêm chủ đề'", 'removing one opens the field again');
  await page.waitFor(`document.querySelector('#editor-save-details').textContent.includes('lựa chọn mới nhất vẫn cần được lưu tiếp')`, 'toolbar records the selection made while saving');
  const refusal = JSON.parse(readFileSync(new URL('../../../services/vink-app/contracts/http/v1/fixtures/error.tag_retired.json', import.meta.url), 'utf8'));
  refusal.error.tag_id = familyTag.tag_id;
  delete refusal.error.successor_id;
  await page.send('Fetch.fulfillRequest', {
    requestId: refusedTagPut, responseCode: 409,
    responseHeaders: [{name: 'Content-Type', value: 'application/json'}],
    body: Buffer.from(JSON.stringify(refusal)).toString('base64'),
  });
  await waitTagStatus(page, 'unsaved', 'a late refusal cannot block the corrected selection');
  await pendingTags.disable();
  check(puts === 1 && await page.eval(`!document.querySelector('[data-testid=tag-refused]') && document.querySelector('#save')?.textContent === 'Lưu'`), 'late refusal for a removed tag leaves one save action and no stale warning');
  puts = 0;

  await page.key('s', page.mod);
  await waitTagStatus(page, 'saved', 'tags saved by Ctrl/Cmd+S');
  await page.waitStatus('saved', 'toolbar saved');
  page.cdp.listeners = page.cdp.listeners.filter((item) => item !== countPuts);
  check(puts === 1, `only the tags were sent (${puts} PUT)`);
  check(await page.eval(SAVE_SILENT), 'a confirmed tag-only save leaves neither “Đã lưu” nor “Đã lưu thẻ”');
  let stored = await draftTagsOf(page, workId);
  check(stored.version === 2 && stored.form?.label === 'Tản văn' && stored.themes.map((t) => t.label).join() === 'Ký ức,Đô thị', `server stored the exact selection (v${stored.version})`);
  check((await page.draft(workId)).version === textVersion, 'a tag save does not change the text version');
  const publication = await fetch(`${args.base}/api/v1/works/${workId}/publication`);
  check(publication.status === 404, 'saving tags published nothing');

  await page.eval(`window.__vinkBeforeReload = true`);
  await page.send('Page.reload');
  await page.waitFor(`window.__vinkBeforeReload === undefined && ${EDITOR_READY} && ${TAGS_READY} && document.documentElement.dataset.hydrated === 'true'`, 'editor after reload');
  await holdEditorDebounce(page);
  await page.waitFor(`document.querySelectorAll('#work-tags-themes .vk-tag-chip').length === 2`, 'tags restored');
  check((await chipLabels(page)).join() === 'Ký ức,Đô thị' && await page.eval(`document.querySelector('#work-tags-form-select').selectedOptions[0].textContent.trim() === 'Tản văn'`), 'reload shows the confirmed tags');

  await page.waitFor("document.querySelector('#editor-panel-content').open", 'desktop options reopen on reload');

  // #1012: the author's docked collapse is remembered for this member; the docked layout keeps
  // its default when storage is unavailable, and reopening clears the flag.
  const OPTIONS_FLAG = `Object.keys(localStorage).filter((k) => k.startsWith('vink.ui.member.') && k.endsWith('.editor-options')).map((k) => localStorage.getItem(k))`;
  const optionsGeometry = `(() => {
    const paper = document.querySelector('#editor-paper').getBoundingClientRect();
    const options = document.querySelector('#work-options').getBoundingClientRect();
    return { paperWidth: paper.width, optionsWidth: options.width, optionsHeight: options.height, gap: options.left - paper.right };
  })()`;
  check((await page.eval(`${OPTIONS_FLAG}.length`)) === 0, '1012: no flag before the author collapses the docked options');
  const openGeometry = await page.eval(optionsGeometry);
  await page.click('#work-options-toggle');
  check(await page.eval(`!document.querySelector('#editor-panel-content').open && ${OPTIONS_FLAG}.join() === 'collapsed'`), '1012: a docked collapse stores one member-scoped display flag');
  const collapsedGeometry = await page.eval(optionsGeometry);
  console.log(`  ..  1012 measured at ${await page.eval('innerWidth')}px: open ${JSON.stringify(openGeometry)}; collapsed ${JSON.stringify(collapsedGeometry)}`);
  await page.eval(`window.__vinkBeforeReload = true`);
  await page.send('Page.reload');
  await page.waitFor(`window.__vinkBeforeReload === undefined && ${EDITOR_READY} && ${TAGS_READY} && document.documentElement.dataset.hydrated === 'true'`, '1012: editor after reload');
  await holdEditorDebounce(page);
  await page.eval(`new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))`);
  check(await page.eval(`!document.querySelector('#editor-panel-content').open
    && document.querySelector('#work-options').dataset.viewport === 'desktop'
    && !document.querySelector('#work-options').contains(document.activeElement)`), '1012: reload keeps the docked options collapsed without moving focus into them');
  await page.eval(`window.__vinkGetItem = Storage.prototype.getItem;
    window.__vinkBlockedReads = 0;
    Storage.prototype.getItem = function () { window.__vinkBlockedReads++; throw new DOMException('blocked', 'SecurityError'); };`);
  await page.viewport(390, 844);
  await page.waitFor("document.querySelector('#work-options').dataset.viewport === 'mobile'", '1012: narrow layout');
  // Let the ResizeObserver report the narrow layout before widening again.
  await page.eval(`new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))`);
  check(await page.eval("!document.querySelector('#editor-panel-content').open"), '1012: narrow options stay collapsed');
  await page.viewport(1440, 900);
  await page.waitFor("document.querySelector('#editor-panel-content').open", '1012: unreadable storage falls back to open docked options');
  check(await page.eval(`window.__vinkBlockedReads > 0`), '1012: the fallback came from a refused storage read');
  await page.eval(`Storage.prototype.getItem = window.__vinkGetItem; delete window.__vinkGetItem; delete window.__vinkBlockedReads;`);
  await page.click('#work-options-toggle');
  // The rail glides while the panel folds: the button can leave the pointer between press and release.
  await page.eval(`Promise.allSettled(document.querySelector('#work-options').getAnimations().map(({ finished }) => finished)).then(() => true)`);
  await page.click('#editor-rail-expand');
  check(await page.eval(`document.querySelector('#editor-panel-content').open && ${OPTIONS_FLAG}.length === 0`), '1012: reopening while docked clears the flag');
  await onlyForMe(page);

  // Another tab saves first: the stale save writes nothing; the author chooses.
  const mua = (await page.eval(`fetch('/api/v1/tags?facet=theme').then((r) => r.json())`)).tags.find((t) => t.label === 'Mùa');
  const other = await page.eval(`fetch('/api/v1/drafts/${workId}/tags', { method: 'PUT', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ expected_version: 2, form: null, themes: [${JSON.stringify(mua.tag_id)}] }) }).then((r) => r.status)`);
  check(other === 200, 'another tab saved tags version 3');
  await page.click('#work-tags-theme-0-remove');
  await waitTagStatus(page, 'unsaved');
  check(await page.status() === 'unsaved' && await page.eval(`
    document.querySelector('[data-testid=save-status]').textContent === '' &&
    document.querySelector('#save')?.textContent === 'Lưu' &&
    document.querySelector('[data-testid=tag-status]')?.textContent === 'Chưa lưu thẻ'`),
    'the toolbar stays quiet while the panel still distinguishes unsaved tags from saved text');
  await page.waitFor(`document.querySelector('[data-testid=save-status]').textContent === 'Chưa lưu'`,
    'blocked tag autosave surfaces Chưa lưu after the quiet grace', 9000);
  // Removing a chip restores focus in the next frame. Finish that interaction before
  // moving to the toolbar, then hold the request to observe focus before the 409.
  await page.eval(`new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))`);
  await pendingTags.enable();
  await page.eval(`document.querySelector('#save').focus()`);
  await page.key('Enter');
  const conflictPut = await pendingTags.next();
  await waitTagStatus(page, 'saving', 'tag conflict request in flight');
  check(await page.eval(`document.activeElement?.id === 'save'`), 'pending tag save retains the focused toolbar button');
  await pendingTags.release(conflictPut);
  await waitTagStatus(page, 'conflict', 'tag conflict');
  await pendingTags.disable();
  await page.waitFor(`document.activeElement?.id === 'save-recovery-jump'`, 'tag conflict hands keyboard focus back to the save slot');
  check((await page.eval(`document.querySelector('[data-testid=save-status]').textContent`)) === 'Xung đột' && await page.eval(`document.querySelector('#save') === null && document.querySelector('#save-recovery-jump')?.textContent.includes('Xử lý xung đột thẻ')`), 'tag conflict routes to tag recovery instead of blind save retry');
  check((await page.eval(`document.querySelector('[data-testid=tag-conflict]').textContent`)).includes('Đang lưu: Mùa'), 'the conflict shows the stored tags by name');
  stored = await draftTagsOf(page, workId);
  check(stored.version === 3 && stored.themes.map((t) => t.label).join() === 'Mùa', 'the stale tag save wrote nothing');
  check((await chipLabels(page)).join() === 'Đô thị', 'the conflict keeps the author\'s selection on the page');
  const tagConflictScene = { width: 320, height: 800, scale: 200, theme: 'dark' };
  const beforeScene = await page.eval(`({width:innerWidth,height:innerHeight,font:document.documentElement.style.fontSize,theme:document.documentElement.dataset.theme ?? null})`);
  await setEditorScene(page, tagConflictScene);
  await page.waitFor("!document.querySelector('#editor-panel-content').open", 'narrow options fold on resize');
  await page.click('#editor-focus-toggle');
  check(await page.eval(`!document.querySelector('#work-options').checkVisibility() &&
    document.querySelector('#save-recovery-jump').checkVisibility() &&
    document.querySelector('#editor-focus-toggle').checkVisibility() &&
    document.documentElement.scrollWidth <= document.documentElement.clientWidth + 1`),
    '#1077 at 320px and 200% the exit and tag recovery fit the focused layout');
  await page.click('#save-recovery-jump');
  await page.waitFor("document.activeElement.id === 'editor-tag-conflict'", 'tag recovery leaves focus mode and focuses the conflict');
  check(await page.eval("!document.querySelector('#export-tags') && document.querySelector('#editor-panel-content').open && document.querySelector('#tags-keep-mine')?.checkVisibility()"),
    'toolbar recovery reveals the deliberate tag overwrite without exporting');
  await page.key('Escape');
  await page.click('.vk-editor-heading__back');
  await page.waitFor(`document.querySelector('#leave-editor').open`, 'leave with tag conflict');
  await leaveActionScene(page, tagConflictScene, 'tag-conflict',
    ['leave-close', 'leave-discard', 'leave-save'], ['leave-save']);
  check(await page.eval(`document.querySelector('#leave-editor-context').textContent.includes('Thẻ đã đổi ở nơi khác')`), 'leave prompt explains the tag conflict');
  await page.key('Tab');
  await page.key('Tab');
  check((await editorTarget(page, '#leave-save')).focused, 'Enter targets Save after Close and Discard');
  await page.key('Enter');
  check(await page.eval(`document.querySelector('#leave-editor').open`) && (await draftTagsOf(page, workId)).version === 3,
    'disabled save-and-leave preserves tag conflict and stored version');
  await page.key('Escape');
  await page.waitFor(`!document.querySelector('#leave-editor').open && document.activeElement.id === 'editor-mobile-panel-toggle'`, 'Escape returns from tag conflict to its writing context');
  await page.viewport(beforeScene.width, beforeScene.height);
  await page.eval(`document.documentElement.style.fontSize=${JSON.stringify(beforeScene.font)};
    ${beforeScene.theme ? 'document.documentElement.dataset.theme=' + JSON.stringify(beforeScene.theme) : 'delete document.documentElement.dataset.theme'}`);
  await page.waitFor("document.querySelector('#editor-panel-content').open", 'wide options are open for explicit tag recovery');
  await page.click('#tags-keep-mine');
  await waitTagStatus(page, 'saved', 'explicit tag overwrite');
  stored = await draftTagsOf(page, workId);
  check(stored.version === 4 && stored.form?.label === 'Tản văn' && stored.themes.map((t) => t.label).join() === 'Đô thị', 'the author chose their selection: version 4');

  // While the acknowledgement is held, undo the selection that the server already committed.
  const responses = new SaveGate(page, 'Response');
  await responses.enable();
  await chooseTopicByKeyboard(page, 'Gia đình');
  await page.waitFor(`document.querySelectorAll('#work-tags-themes .vk-tag-chip').length === 2`, 'second theme');
  await page.click('#save');
  const lost = await responses.next();
  await page.click('#work-tags-theme-1-remove');
  check((await chipLabels(page)).join() === 'Đô thị', 'the author restored the old selection while saving');
  await page.click('.vk-editor-heading__back');
  check(!await page.dialogOpen('leave-editor') && await page.eval('location.pathname') === editorPath,
    'the pending tag save holds navigation silently even after restoring the old selection');
  await responses.fail(lost);
  await responses.disable();
  await waitTagStatus(page, 'failed', 'unconfirmed tag save');
  await page.waitFor(`document.querySelector('#leave-editor').open`, 'lost tag acknowledgement opens the existing dialog');
  check((await page.eval(`document.querySelector('[data-testid=save-status]').textContent`)) === 'Chưa rõ đã lưu', 'the toolbar says the text is saved and tag save is unconfirmed');
  stored = await draftTagsOf(page, workId);
  check(stored.version === 5, 'the dropped answer belonged to a committed save');
  check((await page.eval(`location.pathname`)) === editorPath, 'a lost tag acknowledgement keeps the author in the editor');
  await page.click('#leave-close');
  check(await page.eval(`(() => {
    const options = document.querySelector('#editor-panel-content[open]');
    const retry = options?.querySelector('[data-testid=tag-failed] button#tags-retry');
    return !document.querySelector('#export-tags') && retry?.checkVisibility() && !retry.disabled &&
      retry.closest('dialog') === options && !options.matches(':modal');
  })()`), 'uncertain tags expose direct retry in open work options without export or another disclosure');
  await page.click('#tags-retry');
  await waitTagStatus(page, 'unsaved', 'reconciled version with a newer local selection');
  stored = await draftTagsOf(page, workId);
  check(stored.version === 5 && stored.themes.map((t) => t.label).join() === 'Đô thị,Gia đình', 'the retry reconciled through GET without writing again');
  check((await chipLabels(page)).join() === 'Đô thị' && (await page.draft(workId)).version === textVersion, 'reconciliation keeps the newer selection and leaves the text untouched');

  // Text and tags together: leaving waits for both confirmations.
  await page.typeInBody(' Cùng thẻ.');
  await waitTagStatus(page, 'unsaved');
  await page.click('.vk-editor-heading__back');
  check(!await page.dialogOpen('leave-editor'), 'Bàn viết flushes both parts without asking');
  await page.waitFor(`location.pathname === '/desk'`, 'left after both saves');
  stored = await draftTagsOf(page, workId);
  const text = await page.draft(workId);
  check(stored.version === 6 && stored.themes.map((t) => t.label).join() === 'Đô thị' && text.version === textVersion + 1 && paragraphs(text.document).at(-1).lines.at(-1).endsWith(' Cùng thẻ.'), 'left only after the text and the tags were both confirmed');
}

/** After `verify web` retired Đô thị (successor Mùa) between the phases: the tag stays on the
 * draft, is written as retired and is replaced in place only by the author's action. */
async function retiredTagAfterRestart(page, workId) {
  console.log('a tag retired by the curator stays on the draft until the author replaces it:');
  await page.waitFor(`${TAGS_READY} && document.querySelector('#work-tags-theme-0')`, 'tags after restart');
  check(await page.eval(`(() => { const chip = document.getElementById('work-tags-theme-0'); return chip.dataset.status === 'retired' && chip.textContent.includes('Đô thị') && chip.textContent.includes('Đã ngừng dùng'); })()`), 'the retired tag is kept and written as retired');
  check((await tagStatus(page)) === 'saved' && (await page.status()) === 'saved', 'a kept retired tag is not an unsaved change');
  await onlyForMe(page);
  await openPanel(page);
  await page.click('#work-tags-theme-0-replace');
  await waitTagStatus(page, 'unsaved');
  check((await chipLabels(page)).join() === 'Mùa', 'the curator\'s successor replaced it in place');
  await page.click('#save');
  await waitTagStatus(page, 'saved', 'replacement saved');
  const stored = await draftTagsOf(page, workId);
  check(stored.themes.map((t) => `${t.label}:${t.status}`).join() === 'Mùa:active', 'the server holds the successor');
}

/** Real local fixture identity + scratch PostgreSQL writes. Rendering fixtures used below
 * have a separate label and never substitute for persistence/auth/moderation evidence. */
async function wakeDiscussion(page) {
  await page.eval("(() => { const now = performance.now.bind(performance); performance.now = () => now() + 121000; window.dispatchEvent(new Event('focus')); })()");
}

// Headless macOS Chrome can deliver Cmd+Z without routing the platform edit action.
async function discussionUndoInput(page) {
  await page.goto('about:blank');
  await page.eval(`(() => {
    const field = document.createElement('textarea');
    document.body.append(field);
    field.focus();
  })()`);
  const controlText = 'native undo control';
  await page.send('Input.insertText', { text: controlText });
  const controlHas = value => page.eval(`document.activeElement === document.querySelector('textarea') &&
    document.activeElement.value === ${JSON.stringify(value)}`);
  check(await controlHas(controlText), 'Undo control receives native text input');

  const shortcut = () => page.key('z', page.mod);
  await shortcut();
  if (await controlHas('')) {
    console.log('  ok  Undo control uses the headless CDP shortcut');
    return { press: shortcut, label: 'CDP shortcut' };
  }

  check(page.mac && await controlHas(controlText),
    'only a confirmed macOS headless shortcut miss can use the CDP edit command');
  const editCommand = async () => {
    const key = { key: 'z', code: 'KeyZ', modifiers: page.mod, windowsVirtualKeyCode: 90 };
    await page.send('Input.dispatchKeyEvent', { ...key, type: 'rawKeyDown', commands: ['undo'] });
    await page.send('Input.dispatchKeyEvent', { ...key, type: 'keyUp' });
  };
  await editCommand();
  check(await controlHas(''), 'Undo control verifies the CDP edit command after the shortcut miss');
  return { press: editCommand, label: 'CDP edit command' };
}

async function discussionReadingAndWrites(page) {
  const nativeUndo = await discussionUndoInput(page);
  console.log('D2T-03: anonymous SSR, local discussion writes and exact keyed reconciliation:');
  const endpoint = `${args.base}/api/v1/works/${SAMPLE_WORK}/discussion`;
  const wirePattern = `${args.base}/api/v1/works/*/discussion`;
  await page.goto(`${args.base}/w/${SAMPLE_WORK}/mau-mua-tren-pho-cu`);
  await page.waitFor(`document.documentElement.dataset.hydrated==='true' && document.querySelector('#reader-author-menu-trigger') && document.querySelector('#reader-author-menu [data-key="comments-mode"]') && document.querySelector('#comments-mode')?.getAttribute('aria-busy') === 'false'`, 'local fixture discussion readiness');
  check(await page.eval(`!!document.querySelector('meta[name="vink-local-discussion-fixture"]') && document.querySelector('#feedback-region > .vk-discussion-load > .vk-discussion-fixture-note:last-child')?.textContent.includes('Định danh thử trên thiết bị này')`), 'fixture readiness is labelled at the foot of the region and supplied by the trusted host');
  check(await page.eval("!document.querySelector('#discussion-refresh, #own-comments-refresh, #discussion-read-retry, #own-comments-retry')"), 'authenticated healthy discussion has no manual reload control');
  await page.waitFor("!document.getElementById('own-comments')", '#561 a loaded empty own projection leaves no private section');
  await page.eval("document.querySelector('#root-composer').focus({preventScroll:true})");
  await traceDiscussionRefresh(page, args.base, SAMPLE_WORK, 'wake', { empty: '.vk-discussion-empty' });
  if (process.env.E2E_DISCUSSION_IDLE_CHECK === '1') {
    await sleep(180);
    const ledger = recordTransport(page, args.base, () => 'discussion-idle');
    const idleStart = performance.now();
    try {
      await page.eval(`window.vinkIdleWentHidden = document.hidden;
        window.vinkIdleVisibility = new AbortController();
        document.addEventListener('visibilitychange', () => {
          window.vinkIdleWentHidden ||= document.hidden;
        }, { signal: window.vinkIdleVisibility.signal });`);
      await sleep(300_000);
      const stayedVisible = await page.eval('!document.hidden && !window.vinkIdleWentHidden');
      const reads = ledger.rows.filter(row => row.method === 'GET' &&
        ['public-discussion', 'own-discussion', 'actor-discussion'].includes(row.kind));
      const elapsedMs = Math.round(performance.now() - idleStart);
      console.log('#860 trace idle ' + JSON.stringify({ elapsedMs, stayedVisible, discussionReads: reads.length }));
      check(stayedVisible && reads.length === 0 && elapsedMs >= 300_000,
        '#860 visible idle for five minutes makes no Discussion read');
    } finally {
      ledger.stop();
      await page.eval('window.vinkIdleVisibility?.abort()');
    }
  }
  check(await page.eval("!document.getElementById('root-composer-help') && !document.querySelector('#feedback-region .vk-feedback-policy')"),
    '#561 the empty field has its own label with no persistent instruction or policy note');
  // #560 mapping: docs/engineering/web-semantics.md. Local author and real settings CAS.
  const authorMenuTrigger = '#reader-header #reader-author-menu-trigger';
  const commentsModeItem = '#reader-author-menu [data-key="comments-mode"]';
  check(await page.eval("document.querySelector('#comments-mode').dataset.modeKind === 'open' && !document.querySelector('#comments-mode .vk-discussion-mode__status, .vk-discussion-mode__dot') && !document.querySelector('#feedback-region #discussion-mode-toggle, #feedback-region .vk-discussion-mode-action') && document.querySelector('#reader-author-menu [data-key=\"comments-mode\"]')?.textContent?.trim() === 'Tắt nhận xét'")
    && await matchesAXButton(page, authorMenuTrigger, { name: 'Thao tác khác', expanded: false }),
    '#560 open policy exposes the close action inside the Reader author menu');
  const prefix = 'D2T-03 [Mẫu] Đọc khổ thơ\n\n  Tiếng Việt 👩‍💻 🌧️ mùa ';
  const text = prefix + 'hạ';
  const newer = ' Chữ mới sau khi gửi.';
  await page.eval(`window.discussionComposerNode = document.querySelector('#root-composer')`);
  await page.typeAtEnd('#root-composer', prefix);
  await page.send('Input.imeSetComposition', { text: 'hạ', selectionStart: 2, selectionEnd: 2 });
  const held = [];
  const waitHeld = async count => {
    const deadline = Date.now() + 10_000;
    while (held.length < count) {
      if (Date.now() > deadline) throw new Error(`timed out waiting for discussion response ${count}`);
      await sleep(50);
    }
  };
  const listener = message => {
    if (message.sessionId !== page.sessionId || message.method !== 'Fetch.requestPaused') return;
    if (decodeURIComponent(new URL(message.params.request.url).pathname) !== new URL(`${endpoint}/comments`).pathname) {
      page.send('Fetch.continueRequest', { requestId: message.params.requestId }).catch(() => {});
      return;
    }
    if (message.params.request.method === 'POST') held.push(message.params);
    else page.send('Fetch.continueRequest', { requestId: message.params.requestId }).catch(() => {});
  };
  page.cdp.listeners.push(listener);
  await page.send('Fetch.enable', { patterns: [{ urlPattern: `${wirePattern}/comments`, requestStage: 'Response' }] });
  let commentId;
  try {
    await page.click('#root-composer-send');
    await page.waitFor('document.querySelector("#root-composer-send")?.getAttribute("aria-disabled")==="true"', 'pending send blocks a second activation');
    await waitHeld(1);
    check(held[0].responseStatusCode === 201, 'the real server committed a new pending comment before the response is lost');
    await page.typeAtEnd('#root-composer', newer);
    await page.click('#root-composer-send');
    check(held.length === 1, 'double activation starts only one command');
    await page.send('Fetch.failRequest', { requestId: held[0].requestId, errorReason: 'ConnectionClosed' });
    await page.waitFor(`document.querySelector('#feedback-region').textContent.includes('Kiểm tra lần gửi') && document.querySelector('#comments-mode')?.getAttribute('aria-busy') === 'false'`, 'lost ACK is uncertain, never falsely failed or public');
    await page.send('Emulation.setEmulatedMedia', {features:[{name:'prefers-reduced-motion',value:'reduce'}]});
    for (const [width, scale] of [[390,100],[320,200]]) {
      await page.viewport(width);
      await page.eval(`(async () => {
        document.documentElement.dataset.theme='dark'; document.documentElement.style.fontSize='${scale}%';
        await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));
        const recovery=document.querySelector('.vk-discussion-delivery .vk-ui-button--filled');
        recovery.focus({preventScroll:true}); recovery.scrollIntoView({block:'center',behavior:'instant'});
        await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));
        recovery.scrollIntoView({block:'center',behavior:'instant'});
      })()`);
      const recovery = '.vk-discussion-composer:has(#root-composer) .vk-discussion-delivery';
      const palette = await page.eval(`(() => {
        const card = document.querySelector(${JSON.stringify(recovery)});
        const probe = document.createElement('span');
        probe.style.cssText = 'color:var(--vk-on-info-container);background-color:var(--vk-info-container)';
        card.append(probe);
        const result = {
          tone: card.dataset.tone,
          text: getComputedStyle(card.querySelector('p')).color,
          background: getComputedStyle(card).backgroundColor,
          body: getComputedStyle(document.body).color,
          tokenText: getComputedStyle(probe).color,
          tokenBackground: getComputedStyle(probe).backgroundColor,
        };
        probe.remove();
        return result;
      })()`);
      console.log('uncertain recovery palette', JSON.stringify(palette));
      check(palette.tone === 'unknown' && palette.text === palette.tokenText && palette.background === palette.tokenBackground,
        'uncertain receipt uses the resolved on-info-container foreground and info-container background');
      await textContrast(page, 'dark', `discussion-uncertain-${width}-${scale}`, [`${recovery} [role="status"]`, `${recovery} > p`]);
      check(await page.eval(`(() => {
        const region=document.querySelector('#root-composer').closest('.vk-discussion-composer');
        const delivery=region.querySelector('.vk-discussion-delivery'), send=document.querySelector('#root-composer-send');
        return getComputedStyle(delivery).borderTopLeftRadius==='20px' &&
          [...region.querySelectorAll('.vk-ui-button--filled')].filter(b=>b.getAttribute('aria-disabled')!=='true').length===1 &&
          send.getAttribute('aria-disabled')==='true' && !!document.getElementById(send.getAttribute('aria-describedby')) &&
          region.textContent.split('Chưa rõ kết quả gửi').length===2 && document.documentElement.scrollWidth<=innerWidth;
      })()`), `uncertain/${width}/${scale}: one enabled primary recovery, disabled described Send and separate 20px status`);
      await page.capture(`discussion-local-uncertain-${width}-${scale}-dark`, {boundary:'real-local-postgresql-with-lost-response'});
    }
    await page.click('.vk-discussion-delivery .vk-ui-button--filled');
    check(true, '320/text200/reduced motion: the real recovery target is reachable above bottom navigation');
    await waitHeld(2);
    await page.eval(`document.documentElement.style.fontSize=''; delete document.documentElement.dataset.theme`);
    await page.viewport(1280);
    await page.send('Emulation.setEmulatedMedia', {features:[LIGHT_SYSTEM]});
    const first = requestBody(held[0].request, SCHEMAS.submitComment), replay = requestBody(held[1].request, SCHEMAS.submitComment);
    check(JSON.stringify(first) === JSON.stringify(replay) && held[1].responseStatusCode === 200, 'reconciliation replays exactly the same key/body/target; server returns the original receipt');
    await page.send('Fetch.continueRequest', { requestId: held[1].requestId });
    await page.waitFor(`document.querySelector('#own-comments [data-own-comment]') && !document.querySelector('.vk-discussion-delivery-slot') && document.querySelector('#comments-mode')?.getAttribute('aria-busy') === 'false'`, 'accepted review appears in the private list only');
    check(await page.eval(`document.querySelector('#root-composer').value===${JSON.stringify(text + newer)}`), 'late success keeps all newly typed text');
    const own = await (await fetch(endpoint)).json();
    const matches = own.roots.filter(root => root.root.kind === 'comment' && root.root.comment.body === text.trim());
    check(matches.length === 1 && matches[0].root.comment.visibility === 'own_pending', 'keyed replay persisted exactly one own-pending comment in real PostgreSQL');
    commentId = matches[0].root.comment.comment_id;
    await page.waitFor(`document.querySelector('#own-comments [data-own-comment="${commentId}"]')`, 'the pending item appears in Nhận xét của bạn');
    check(await page.eval(`document.querySelector('#own-comments-list')?.hidden === true && document.querySelector('#own-comments-toggle')?.textContent.includes('chờ duyệt')`), 'Nhận xét của bạn starts folded with a per-status summary');
    await page.click('#own-comments-toggle');
    await page.waitFor("document.querySelector('#own-comments-toggle[aria-expanded=true]') && document.querySelector('#own-comments-list')?.getClientRects().length", 'pending list expands');
    check(await page.eval(`(() => {
      const list = document.getElementById('own-comments-list');
      const card = list.querySelector('[data-own-comment]').getBoundingClientRect();
      const region = document.getElementById('own-comments');
      const head = region.querySelector('.vk-discussion-own-head').getBoundingClientRect();
      return card.height > 0 && Math.abs(card.top - head.bottom - parseFloat(getComputedStyle(region).rowGap)) <= 1;
    })()`), 'empty live regions leave only one grid gap above the first own item');
    const publicHtml = await (await fetch(`${args.base}/w/${SAMPLE_WORK}/mau-mua-tren-pho-cu`)).text();
    check(!publicHtml.includes('D2T-03 [Mẫu] Đọc khổ thơ') && !publicHtml.includes('own_pending') && !publicHtml.includes('own_rejected'), 'public SSR and hydration payload exclude fixture viewer-private comments');
  } finally {
    await page.send('Fetch.disable');
    page.cdp.listeners = page.cdp.listeners.filter(item => item !== listener);
  }
  // Selection opens Aa commands without replacing an already edited native session.
  await page.eval(`(() => {
    const field = document.querySelector('#root-composer');
    window.vkNativeFormatOwner = field;
    field.focus(); field.setSelectionRange(0, 3);
    field.dispatchEvent(new MouseEvent('mouseup', {bubbles:true}));
  })()`);
  await page.waitFor(`document.querySelector('.vk-compact-field:has(#root-composer) [role=group][aria-label="Định dạng nhận xét"]')?.checkVisibility()`, 'selection opens native formatting');
  check(await page.eval(`['bold', 'italic', 'link'].map(id => document.getElementById('root-composer-' + id + '-tooltip')?.textContent).join('|') === 'In đậm|In nghiêng|Chèn liên kết'`),
    '#1251 native formatting never advertises editor shortcuts');
  // Synthetic composition/key events exercise the app's cancellation, not the OS IME.
  const imeEscape = await page.eval(`(() => {
    const field = document.querySelector('#root-composer'), oldValue = field.value;
    const selection = [field.selectionStart, field.selectionEnd];
    const escape = options => field.dispatchEvent(new KeyboardEvent('keydown',
      {key:'Escape', bubbles:true, cancelable:true, ...options}));
    const browserFlag = escape({isComposing:true});
    const legacyKey = escape({keyCode:229});
    field.dispatchEvent(new CompositionEvent('compositionstart', {bubbles:true}));
    const appState = escape({});
    field.dispatchEvent(new CompositionEvent('compositionend', {bubbles:true}));
    return {browserFlag, legacyKey, appState, focused:document.activeElement === field,
      keptText:field.value === oldValue,
      keptSelection:field.selectionStart === selection[0] && field.selectionEnd === selection[1]};
  })()`);
  check(Object.values(imeEscape).every(Boolean) && await page.eval("document.querySelector('.vk-comment-toolbar')?.checkVisibility()"),
    'composition Escape remains available to the IME and preserves the open toolbar and draft ' + JSON.stringify(imeEscape));
  await page.click('.vk-compact-field:has(#root-composer) [data-format-action=bold] button');
  check(await page.eval(`document.querySelector('#root-composer') === window.vkNativeFormatOwner && document.querySelector('#root-composer').value === ${JSON.stringify('**' + (text + newer).slice(0,3) + '**' + (text + newer).slice(3))}`), 'native formatting retains its textarea and applies the selected command');
  await page.capture('722-native-selection-toolbar', {target:'#root-composer', boundary:'real-local-postgresql-with-fixture-identity'});
  const undoApplied = await page.eval("document.execCommand('undo')");
  check(undoApplied && await page.eval(`document.querySelector('#root-composer')?.value === ${JSON.stringify(text + newer)}`), 'native DOM undo command restores pre-format source');
  const redoApplied = await page.eval("document.execCommand('redo')");
  check(redoApplied && await page.eval(`document.querySelector('#root-composer')?.value === ${JSON.stringify('**' + (text + newer).slice(0,3) + '**' + (text + newer).slice(3))}`), 'native DOM redo command restores formatting');
  await nativeUndo.press();
  await page.waitFor(`document.activeElement === window.vkNativeFormatOwner &&
    document.querySelector('#root-composer') === window.vkNativeFormatOwner &&
    document.activeElement.value === ${JSON.stringify(text + newer)}`, `native formatting Undo (${nativeUndo.label})`);
  console.log(`  ok  native formatting Undo restores the pre-format source in the same textarea (${nativeUndo.label})`);
  await page.key('Escape');
  check(await page.eval(`!document.querySelector('.vk-compact-field:has(#root-composer) [role=group][aria-label="Định dạng nhận xét"]')?.checkVisibility()`), 'Escape closes the formatting surface');

  // Simulate a final IME buffer update arriving before input/compositionend as policy closes.
  const closingDraft = text + newer + ' ơ';
  await page.eval(`(() => {
    const field = document.querySelector('#root-composer');
    field.focus();
    field.dispatchEvent(new CompositionEvent('compositionstart', {bubbles:true}));
    field.value = ${JSON.stringify(closingDraft)};
    field.setSelectionRange(3, 12, 'backward');
  })()`);
  await page.click(authorMenuTrigger);
  await page.waitFor(`document.querySelector('${authorMenuTrigger}')?.getAttribute('aria-expanded') === 'true' && document.querySelector('#reader-author-menu')?.hasAttribute('data-placed')`, 'open author menu to close comments');
  await page.click(commentsModeItem);
  await page.waitFor(`document.querySelector('${commentsModeItem}')?.textContent?.trim()==='Mở nhận xét' && document.querySelector('#comments-mode')?.getAttribute('aria-busy') === 'false'`, 'author closes comments with generation CAS');
  check(await page.eval("document.querySelector('#comments-mode').dataset.modeKind === 'author-closed' && document.activeElement?.id === 'reader-author-menu-trigger'")
    && await matchesAXButton(page, authorMenuTrigger, { name: 'Thao tác khác', expanded: false }),
    '#560 closed policy updates the menu item to Mở nhận xét and returns focus to the trigger');
  await page.send('Browser.grantPermissions', { permissions: ['clipboardReadWrite', 'clipboardSanitizedWrite'] });
  check(await page.eval(`!document.querySelector('#root-composer') && !document.querySelector('#root-composer-send') && document.querySelector('#comments-mode [role=status]')?.textContent.includes('Bạn đã tắt nhận xét.') && !!document.querySelector('[data-own-comment="${commentId}"]') && !document.querySelector('[id^=reply-to-]') && !document.querySelector('#comments-mode')?.textContent.includes('Nhận xét cũ vẫn hiển thị')`), 'closing removes composer and reply actions while retaining the notice and readable own projection');
  // #808 A: heading row (without author toggle), one quiet policy line, one recovery card and
  // two sibling sections. The unsent text is read apart from the submitted own snapshot.
  const closedHierarchy = await page.eval(`(() => {
    const region = document.getElementById('feedback-region');
    const trigger = document.querySelector('#reader-header #reader-author-menu-trigger');
    const mode = document.getElementById('comments-mode');
    const card = region.querySelector('.vk-discussion-draft-recovery');
    const text = card?.querySelector('.vk-discussion-draft-text');
    const slot = region.querySelector('.vk-discussion-composer > .vk-discussion-delivery-slot');
    const own = document.querySelector('[data-own-comment="${commentId}"] .vk-discussion-own-body');
    const publicHeading = document.getElementById('public-comments-heading');
    const ownRegion = document.getElementById('own-comments');
    return {
      noDiscussionToggle: !region.querySelector('#discussion-mode-toggle, .vk-discussion-mode-action'),
      authorMenuInHeader: !!trigger && trigger.getBoundingClientRect().width >= 48 && trigger.getBoundingClientRect().height >= 48,
      quietPolicy: getComputedStyle(mode).backgroundColor === 'rgba(0, 0, 0, 0)'
        && !!mode.querySelector('.vk-discussion-mode__status .vk-ui-icon'),
      recoveryCard: card?.querySelector('.vk-discussion-draft-recovery__title')?.textContent.trim() === 'Nháp chưa gửi'
        && !!card.querySelector('.vk-discussion-closed-actions button'),
      unsentDraft: text?.textContent === ${JSON.stringify(closingDraft)}
        && text !== own && own?.textContent.trim() !== text.textContent.trim(),
      noDuplicateReceipt: !slot,
      privateSection: ownRegion?.querySelector('#own-comments-privacy')?.getAttribute('aria-label') === 'Chỉ bạn thấy cho đến khi được duyệt'
        && !ownRegion.querySelector('#own-comments-privacy').hasAttribute('aria-describedby')
        && document.getElementById('own-comments-privacy-tooltip')?.textContent.includes('Chỉ bạn thấy cho đến khi được duyệt'),
      publicSectionFollows: !!publicHeading && !!ownRegion
        && !!(ownRegion.compareDocumentPosition(publicHeading) & Node.DOCUMENT_POSITION_FOLLOWING),
    };
  })()`);
  check(Object.values(closedHierarchy).every(Boolean),
    '#808 closed hierarchy: heading, policy, draft and private/public sections ' + JSON.stringify(closedHierarchy));
  check(await page.eval(`(() => {
    const empty = document.querySelector('.vk-discussion-empty');
    return empty?.querySelector('h3')?.textContent === 'Chưa có nhận xét công khai'
      && empty.querySelector('.vk-empty-state__message').textContent === ''
      && !empty.querySelector('button, a')
      && !!document.querySelector('#own-comments [data-own-comment="${commentId}"]');
  })()`), '#849 closed public empty uses neutral copy while the pending item stays in Nhận xét của bạn');
  await page.eval("document.querySelector('.vk-discussion-empty').scrollIntoView({block:'center'})");
  await page.capture('849-public-empty-closed', {target:'.vk-discussion-empty', boundary:'real-local-postgresql-with-fixture-identity'});
  await page.eval(`[...document.querySelectorAll('.vk-discussion-closed-actions button')].find(b=>b.textContent.includes('Sao chép nháp'))?.click()`);
  await page.waitFor(`document.querySelector('.vk-discussion-closed-actions [data-copied="true"]')?.textContent.includes('Đã sao chép nháp')`, 'closed draft copy confirmation');
  check(await page.eval('navigator.clipboard.readText()') === closingDraft, 'closed draft copy writes exact draft text to real clipboard');
  // A missing Clipboard API exposes the unchanged draft as selectable text.
  await page.eval(`Object.defineProperty(navigator, 'clipboard', { configurable: true, value: undefined })`);
  try {
    await page.eval(`[...document.querySelectorAll('.vk-discussion-closed-actions button')].find(b=>b.textContent.includes('Sao chép nháp')).click()`);
    await page.waitFor(`(() => {
      const fallback = document.querySelector('.vk-discussion-draft-recovery .vk-discussion-draft-text');
      const status = document.querySelector('.vk-discussion-closed-actions [role="status"]');
      return status?.textContent.includes('Không thể tự động sao chép. Đã chọn sẵn nháp') && !status.hasAttribute('data-copied')
        && fallback?.textContent === ${JSON.stringify(closingDraft)} && getComputedStyle(fallback).userSelect === 'text'
        && fallback.dataset.selected === 'true' && document.activeElement === fallback
        && String(getSelection()) === ${JSON.stringify(closingDraft)};
    })()`, 'missing clipboard preselects the unchanged draft in its recovery card');
  } finally {
    await page.eval(`delete navigator.clipboard`);
  }

  const closed = await (await fetch(endpoint)).json();
  check(!closed.settings.comments_open && closed.settings.generation > 1, 'closed mode is a durable provider fact');
  await captureDiscussionMatrix(page, 'local-postgres-closed', '#feedback-heading', 'real-local-postgresql-with-fixture-identity');
  await page.click(authorMenuTrigger);
  await page.waitFor(`document.querySelector('${authorMenuTrigger}')?.getAttribute('aria-expanded') === 'true' && document.querySelector('#reader-author-menu')?.hasAttribute('data-placed')`, 'open author menu to reopen comments');
  await page.click(commentsModeItem);
  await page.waitFor(`document.querySelector('${commentsModeItem}')?.textContent?.trim()==='Tắt nhận xét' && document.querySelector('#comments-mode')?.getAttribute('aria-busy') === 'false' && document.querySelector('#remove-comment-${commentId}')`, 'author reopens the same thread');
  check(await page.eval(`document.querySelector('#root-composer')?.value === ${JSON.stringify(closingDraft)} && !document.querySelector('#root-composer').readOnly && document.querySelector('#root-composer').selectionStart === 3 && document.querySelector('#root-composer').selectionEnd === 12 && document.querySelector('#root-composer').selectionDirection === 'backward' && document.querySelector('#root-composer-send')?.getAttribute('aria-disabled') !== 'true'`), 'reopening restores draft and selection and ends interrupted composition');
  // VDR-DISCUSSION-R4@r1 §2: asking opens an in-place confirmation; only “Gỡ” sends DELETE.
  await page.eval(`document.querySelector('#own-comments-toggle[aria-expanded="false"]')?.click()`);
  await page.click(`#remove-comment-${commentId}`);
  await page.waitFor(`document.activeElement?.id==='cancel-remove-comment-${commentId}' && document.querySelector('#confirm-remove-comment-${commentId}')`, 'removal asks in place and focuses “Giữ lại”');
  check(await page.eval(`!!document.querySelector('[data-own-comment="${commentId}"] .vk-discussion-own-body')?.textContent && !document.querySelector('#remove-comment-${commentId}')`), 'nothing is removed before confirmation');
  await page.click(`#cancel-remove-comment-${commentId}`);
  await page.waitFor(`document.activeElement?.id==='remove-comment-${commentId}' && !document.querySelector('#confirm-remove-comment-${commentId}')`, '“Giữ lại” closes the confirmation and returns focus');
  await page.click(`#remove-comment-${commentId}`);
  await page.waitFor(`document.querySelector('#confirm-remove-comment-${commentId}')`, 'confirmation reopened');
  await page.click(`#confirm-remove-comment-${commentId}`);
  await page.waitFor(`!document.querySelector('[data-own-comment="${commentId}"] .vk-discussion-own-body')?.textContent && document.querySelector('#comments-mode')?.getAttribute('aria-busy') === 'false'`, 'own removal refreshes the authorized projection');

  console.log('D2T-03: labelled provider fixture projection for flat contexts and responsive states:');
  const fixture = JSON.parse(readFileSync(new URL('../../../services/vink-app/contracts/http/v1/fixtures/discussion.public.get.json', import.meta.url), 'utf8'));
  fixture.work_id = SAMPLE_WORK;
  const rootId = fixture.roots[0].root.comment.comment_id;
  const replyId = fixture.roots[0].preview[0].comment_id;
  let currentFixture = structuredClone(fixture);
  const replyRequests = [];
  const replyPage = JSON.parse(readFileSync(new URL('../../../services/vink-app/contracts/http/v1/fixtures/discussion.public.replies.json', import.meta.url), 'utf8'));
  const replyCursors = [];
  let heldInitialPublic = null;
  let holdInitialRead = true;
  let failRead = true;
  let failNextPage = false;
  let expireCursor = false;
  const readCursors = [];
  const nextRootId = '0192f3a1-0000-7000-8000-000000000098';
  const nextRoot = structuredClone(fixture.roots[0]);
  nextRoot.root.comment.comment_id = nextRootId;
  nextRoot.root.comment.body = '[Mẫu] Nhận xét ở trang kế.';
  nextRoot.preview = [];
  nextRoot.public_replies = 0;
  nextRoot.preview_next_cursor = null;
  const fixtureListener = message => {
    if (message.sessionId !== page.sessionId || message.method !== 'Fetch.requestPaused') return;
    const path = decodeURIComponent(new URL(message.params.request.url).pathname);
    if (message.params.request.method === 'POST' && path === new URL(`${endpoint}/comments`).pathname) {
      replyRequests.push(message.params);
      return;
    }
    if (message.params.request.method === 'GET' && path === new URL(`${endpoint}/public/roots/${rootId}/replies`).pathname) {
      replyCursors.push(new URL(message.params.request.url).searchParams.get('cursor'));
      page.send('Fetch.fulfillRequest', { requestId: message.params.requestId, responseCode: 200,
        responseHeaders: [{ name: 'Content-Type', value: 'application/json' }],
        body: Buffer.from(JSON.stringify(replyPage)).toString('base64'),
      }).catch(() => {});
      return;
    }
    if (message.params.request.method !== 'GET' || path !== new URL(`${endpoint}/public`).pathname) {
      page.send('Fetch.continueRequest', { requestId: message.params.requestId }).catch(() => {});
      return;
    }
    const cursor = new URL(message.params.request.url).searchParams.get('cursor');
    readCursors.push(cursor);
    if (holdInitialRead && cursor === null) {
      holdInitialRead = false;
      heldInitialPublic = message.params.requestId;
      return;
    }
    if (expireCursor && cursor === 'expired-root-cursor') {
      page.send('Fetch.fulfillRequest', { requestId: message.params.requestId, responseCode: 422,
        responseHeaders: [{ name: 'Content-Type', value: 'application/json' }],
        body: Buffer.from(JSON.stringify({ error: { code: 'validation_failed', field: 'cursor', message: 'fixture expired cursor' } })).toString('base64'),
      }).catch(() => {});
      return;
    }
    if (failRead || (failNextPage && cursor !== null)) {
      page.send('Fetch.fulfillRequest', { requestId: message.params.requestId, responseCode: 503,
        responseHeaders: [{ name: 'Content-Type', value: 'application/json' }, { name: 'Cache-Control', value: 'no-store' }],
        body: Buffer.from(JSON.stringify({ error: { code: 'unavailable', message: 'fixture outage' } })).toString('base64'),
      }).catch(() => {});
      return;
    }
    page.send('Fetch.fulfillRequest', { requestId: message.params.requestId, responseCode: 200,
      responseHeaders: [{ name: 'Content-Type', value: 'application/json' }, { name: 'Cache-Control', value: 'no-store' }],
      body: Buffer.from(JSON.stringify(cursor === null ? currentFixture : { ...currentFixture, roots: [nextRoot], next_cursor: 'expired-root-cursor' })).toString('base64'),
    }).catch(() => {});
  };
  page.cdp.listeners.push(fixtureListener);
  await page.send('Fetch.enable', { patterns: [{ urlPattern: `${wirePattern}*`, requestStage: 'Request' }] });
  try {
    // Client navigation exercises the 300ms static skeleton and initial resource error cleanly.
    await page.goto(`${args.base}/`);
    await page.waitFor(`document.documentElement.dataset.hydrated==='true' && document.querySelector('a[href="/w/${SAMPLE_WORK}/mau-mua-tren-pho-cu"]')`, 'reader link for initial-read failure');
    await page.click(`a[href="/w/${SAMPLE_WORK}/mau-mua-tren-pho-cu"]`);
    const waitHeldDeadline = Date.now() + 5000;
    while (!heldInitialPublic && Date.now() < waitHeldDeadline) await sleep(20);
    check(!!heldInitialPublic, 'the first public GET is held before measuring the skeleton');
    await sleep(120);
    check(await page.eval(`!document.querySelector('.vk-discussion-skeleton-list')`), '300ms gate hides skeleton before threshold');
    await page.waitFor(`!!document.querySelector('.vk-discussion-skeleton-list')`, 'static skeleton appears after 300ms delay');
    check(await page.eval(`!document.querySelector('.vk-discussion-comment') && getComputedStyle(document.querySelector('.vk-discussion-skeleton-list .vk-ui-skeleton')).animationName==='none'`), 'skeleton is static and never creates comment items');
    await page.send('Fetch.fulfillRequest', { requestId: heldInitialPublic, responseCode: 503,
      responseHeaders: [{ name: 'Content-Type', value: 'application/json' }, { name: 'Cache-Control', value: 'no-store' }],
      body: Buffer.from(JSON.stringify({ error: { code: 'unavailable', message: 'fixture outage' } })).toString('base64'),
    });
    // The error DOM mounts while LoadingGate still honours the skeleton's minimum visible time.
    const retrySelector = '#discussion-load-retry';
    await page.waitFor(`!document.querySelector('.vk-discussion-skeleton-list')
      && document.querySelector('${retrySelector}')?.checkVisibility()
      && document.querySelector('${retrySelector}').getAttribute('aria-disabled') !== 'true'`,
      'initial read shows an actionable retry after the skeleton clears');
    await page.eval(`document.querySelector('${retrySelector}').scrollIntoView({block:'center', behavior:'instant'})`);
    check(await page.eval(`document.querySelector('.vk-discussion-load-error[data-tone="adverse"]')?.textContent.includes('Không tải được nhận xét') && !document.querySelector('.vk-discussion-empty')`), 'initial error is distinct from empty state');
    check(await page.eval("!document.querySelector('#feedback-region #comments-mode, #feedback-region #root-composer-send')"),
      '#560 failed initial read makes no policy or send claim');
    const failedInitialReads = readCursors.length;
    check(failedInitialReads === 1, 'one failed initial GET exposes the retry button');
    await page.capture('discussion-contract-fixture-initial-error', { scenario: 'D2T-03-load-retry', target: retrySelector, boundary: 'intercepted-provider-contract-fixture-no-persistence' });
    const retryAnchors = {
      section: '#feedback-region',
      heading: '#feedback-heading',
      card: '.vk-discussion-load-error',
      button: retrySelector,
    };
    const retry = async key => {
      heldInitialPublic = null;
      holdInitialRead = true;
      await page.key(key);
      await page.waitFor('document.querySelector("#discussion-load-retry")?.getAttribute("aria-busy") === "true"',
        'the retry button shows progress while its GET is held');
      const deadline = Date.now() + 5000;
      while (!heldInitialPublic && Date.now() < deadline) await sleep(20);
      if (!heldInitialPublic) throw new Error('retry did not send a public GET');
    };
    const answerRetry = (responseCode, body) => page.send('Fetch.fulfillRequest', {
      requestId: heldInitialPublic,
      responseCode,
      responseHeaders: [{ name: 'Content-Type', value: 'application/json' }, { name: 'Cache-Control', value: 'no-store' }],
      body: Buffer.from(JSON.stringify(body)).toString('base64'),
    });
    await page.eval('window.vinkDiscussionRetry = document.querySelector("#discussion-load-retry"); window.vinkDiscussionRetry.focus({preventScroll:true})');
    await observeLayoutShifts(page);
    const idleRetry = await measureLayout(page, retryAnchors);
    await retry('Space');
    await page.key('Space');
    check(readCursors.length === failedInitialReads + 1, '#860 one GET while the retry is pending');
    const pendingRetry = await measureLayout(page, retryAnchors);
    check(await page.eval('document.activeElement === window.vinkDiscussionRetry && !document.querySelector(".vk-discussion-skeleton-list")') &&
      pendingRetry.scroll[1] === idleRetry.scroll[1] && layoutDrift(idleRetry, pendingRetry) <= 1,
      '#860 503 → held retry: same focused button and card geometry, no skeleton or scroll ' + JSON.stringify({ idleRetry, pendingRetry }));
    await page.capture('discussion-860-retry-pending', { target: retrySelector, boundary: 'intercepted-provider-contract-fixture-no-persistence' });
    await page.key('Tab');
    check(await page.eval('window.vinkDiscussionNextFocus = document.activeElement; document.activeElement !== window.vinkDiscussionRetry'),
      '#860 the reader can move focus while the retry is held');
    const movedScroll = await page.eval('scrollY');
    await answerRetry(503, { error: { code: 'unavailable', message: 'fixture outage' } });
    await page.waitFor('document.querySelector("#discussion-load-retry")?.dataset.state === "enabled"', 'repeated failure enables the same retry');
    const failedRetry = await measureLayout(page, retryAnchors);
    check(await page.eval('document.querySelector("#discussion-load-retry") === window.vinkDiscussionRetry && document.activeElement === window.vinkDiscussionNextFocus') &&
      failedRetry.scroll[1] === movedScroll && layoutDrift(idleRetry, failedRetry) <= 1,
      '#860 503 → 503: same error, geometry, and independently moved focus ' + JSON.stringify({ failedRetry, shifts: await layoutShifts(page) }));

    await page.eval('window.vinkDiscussionRetry.focus()');
    const successScroll = await page.eval('scrollY');
    await retry('Enter');
    check(readCursors.length === failedInitialReads + 2, '#860 the next intentional retry sends one GET');
    await answerRetry(200, currentFixture);
    failRead = false;
    await page.waitFor('document.querySelector("#reply-to-' + replyId + '") && document.querySelector("#comments-mode")?.getAttribute("aria-busy") === "false"', 'initial retry completes with contract fixture projection');
    check(!await page.eval('!!document.querySelector("#discussion-load-retry")'), 'successful retry replaces the error with the loaded comments');
    check(await page.eval('document.activeElement.id === "feedback-heading" && scrollY === ' + successScroll),
      '#860 503 → 200: focus moves to the existing heading without scrolling');
    // These projected IDs are absent from the real endorsement store. Its independent read
    // settles to a blocked reaction with an accessible description and no visible warning.
    const reasonId = `endorse-comment-${replyId}-blocked`;
    await page.waitFor(`(() => {
      const reason = document.getElementById('${reasonId}');
      const endorse = document.getElementById('endorse-comment-${replyId}');
      return reason?.hidden && reason.textContent === 'Tạm chưa thể Ưng.'
        && endorse?.getAttribute('aria-describedby')?.split(' ').includes('${reasonId}')
        && document.getElementById('reply-to-${replyId}')?.checkVisibility();
    })()`, 'the fixture reply is visible beside the confirmed unavailable endorsement');
    await page.waitFor(`(() => {
      const count = document.getElementById('endorse-comment-${replyId}-count');
      return count?.dataset.count === 'unavailable' && count.getClientRects().length === 0
        && count.textContent.includes('chưa có số liệu')
        && document.getElementById('endorse-comment-${replyId}').getAttribute('aria-describedby').split(' ').includes(count.id);
    })()`, '#992 unavailable reply hides the mark and separator but keeps the count description');
    // The projection is intercepted in this part of the scenario. Existing focus,
    // visibility and draft assertions below independently observe the actual composer.
    const rootReply = `#feedback-region #reply-to-${rootId}`;
    const replyMatches = expanded => matchesAXButton(page, rootReply, { name: 'Trả lời', expanded });
    const hiddenRootId = fixture.roots[1].root.comment_id;
    await discussionReplyLane(page, rootId, { replies: 3, pageControl: true });
    await discussionReplyLane(page, hiddenRootId, { replies: 1 });
    const contextReplyId = fixture.roots[0].preview[1].comment_id;
    const context = '#comment-' + contextReplyId + ' .vk-discussion-context';
    await discussionContextTypography(page, context);
    const { ax: replyList } = await collectElementAccessibility(page, '#thread-' + rootId + ' .vk-discussion-replies');
    check(replyList.role === 'list' && replyList.name === 'Phản hồi theo thứ tự cũ đến mới',
      '#616 the flat reply tier is a named native list in AX');
    check(await page.eval(`(() => {
      const published = document.querySelector('${context}');
      const name = published.querySelector('.vk-discussion-context__name');
      const unavailable = document.querySelector('#comment-${fixture.roots[0].preview.at(-1).comment_id} .vk-discussion-context');
      return name.textContent === 'Minh' && !name.closest('a') &&
        published.querySelector('a')?.getAttribute('href') === '#comment-${replyId}' &&
        unavailable.textContent === 'Bình luận được trả lời không còn hiển thị' && !unavailable.querySelector('a');
    })()`), '#616 published context keeps the correct comment link and safe text fallback');
    check(await replyMatches(false), '#560 root reply is an accessible collapsed button');
    check(!await replyMatches(true)
      && !await matchesAXButton(page, rootReply, { name: 'Mở bình luận', expanded: false }),
      '#560 wrong disclosure state and accessible name are rejected');
    await page.click(`#reply-to-${replyId}`);
    await page.waitFor(`document.activeElement?.id==='reply-composer-${rootId}'`, 'reply moves focus to its own stable field');
    check(await replyMatches(true), '#560 root reply reflects the expanded composer after real input');
    const editorSelector = '#reply-composer-' + rootId;
    const editor = await collectElementAccessibility(page, editorSelector);
    const linkedContext = await page.eval("document.activeElement?.getAttribute('aria-describedby') === " + JSON.stringify(editorSelector.slice(1) + '-target'));
    check(editor.ax.role === 'textbox' && editor.ax.name === 'Viết phản hồi'
      && editor.ax.description?.startsWith('Trả lời ') && linkedContext,
      '#561 reply textarea exposes its contextual description and keeps an independent label');
    check(await matchesAXButton(page, editorSelector + '-close', { name: 'Đóng ô trả lời, giữ nháp' }),
      '#561 close icon is an action with a name and no disclosure state');
    const draft = 'Bản trả lời có ngữ cảnh\n\n  Giữ nguyên 👩‍💻 đ';
    await discussionReplyLane(page, rootId, { replies: 3, pageControl: true, composer: true });
    await discussionContextTypography(page, '#reply-composer-' + rootId + '-target');
    await page.typeAtEnd(editorSelector, draft.slice(0, -1));
    await page.send('Input.imeSetComposition', { text: 'd', selectionStart: 1, selectionEnd: 1 });
    await page.send('Input.imeSetComposition', { text: 'đ', selectionStart: 1, selectionEnd: 1 });
    await page.send('Input.insertText', { text: 'đ' });
    check(await page.eval(`document.activeElement?.value === ${JSON.stringify(draft)}`) && replyRequests.length === 0,
      '#616 CDP composition commits Vietnamese in the native reply textarea without submitting');
    check(await page.eval(`(() => {
      const field = document.querySelector('${editorSelector}');
      const root = document.querySelector('#root-composer'), rootLabel = root.labels[0];
      return field && rootLabel?.textContent.trim() === 'Viết nhận xét' && rootLabel.getBoundingClientRect().width <= 1
        && !field.closest('.vk-feedback-composer').textContent.includes('Rời trang có thể mất nháp')
        && !field.closest('.vk-feedback-composer').textContent.includes('Duyệt trước khi hiện công khai');
    })()`), '#849 reply drafting stays quiet and the root composer keeps its accessible label');
    await page.eval(`window.discussionReplyComposerNode = document.querySelector('${editorSelector}');
      window.discussionReplyComposerNode.setSelectionRange(1, 4, 'backward')`);
    check(await page.eval(`document.querySelector('#comment-${replyId}')?.dataset.replyTarget==='true' && document.querySelector('.vk-discussion-reply-target')?.dataset.target==='reply'`), 'targeted reply highlights inside the branch');
    check(await page.eval(`document.querySelectorAll('.vk-discussion-replies .vk-discussion-replies').length===0 && document.querySelectorAll('#reply-composer-${rootId}').length===1`), 'reply-to-reply mounts one composer in its root and no third indentation level');
    await page.click('.vk-discussion-reply-target button');
    await page.waitFor(`document.activeElement?.id==='reply-composer-${rootId}' && document.querySelector('.vk-discussion-reply-target')?.dataset.target==='root'`, 'selecting the root again keeps draft and focus');
    check(await page.eval(`(() => {
      const field = document.activeElement;
      return field === window.discussionReplyComposerNode && field.value === ${JSON.stringify(draft)} &&
        field.selectionStart === 1 && field.selectionEnd === 4 && field.selectionDirection === 'backward';
    })()`), '#616 changing the target to the root keeps the exact textarea, Unicode draft and backward selection');
    await page.click(`#reply-to-${replyId}`);
    await page.waitFor(`document.activeElement?.id==='reply-composer-${rootId}'`, 're-select reply target');
    await captureDiscussionMatrix(page, 'contract-fixture-flat', `#comment-${rootId}`, 'intercepted-provider-contract-fixture-no-persistence');
    const identityFixture = structuredClone(currentFixture);
    const identityThread = identityFixture.roots[0];
    const longName = 'Người viết ghi lại những câu chuyện của thành phố lúc trời vừa đổ mưa';
    const longHandle = 'nguoivietnhungcauchuyenkhitroidomua';
    const replyHandle = 'bandocnhungngaymuatrenphocu';
    for (const [comment, handle] of [
      [identityThread.root.comment, longHandle], [identityThread.preview[0], replyHandle],
    ]) {
      comment.author_display_name = longName;
      comment.author = { kind: 'linked', pen_name: longName, handle, href: '/@' + handle };
    }
    Object.assign(identityThread.preview[1].reply_to, {
      author_display_name: longName, author: identityThread.preview[0].author,
    });
    identityThread.preview[1].body = 'Tiếng Việt ở cuối phố.\n\nMưa rơi qua thềm. 👩‍💻';
    const deleted = identityThread.preview.at(-1);
    deleted.author = { kind: 'deleted', label: 'Tài khoản đã xóa' };
    currentFixture = identityFixture;
    await wakeDiscussion(page);
    await page.waitFor(`document.getElementById('comment-${rootId}-author')?.getAttribute('href') === '/@${longHandle}' &&
      document.getElementById('comment-${replyId}-author')?.getAttribute('href') === '/@${replyHandle}'`,
    '#615 linked root and reply with the same long pen name');
    for (const [id, handle] of [[rootId, longHandle], [replyId, replyHandle]]) {
      const { ax } = await collectElementAccessibility(page, `#comment-${id}-author`);
      check(ax.role === 'link' && ax.name === `Mở hồ sơ ${longName} (@${handle})`,
        '#615 each linked byline exposes the full name and its own handle in AX');
    }
    const linkedTarget = '#comment-' + contextReplyId + '-context-author';
    const { ax: targetLink } = await collectElementAccessibility(page, linkedTarget);
    check(targetLink.role === 'link' && targetLink.name === `Mở hồ sơ ${longName} (@${replyHandle})` &&
      await page.eval(`document.querySelector('${linkedTarget}').getAttribute('href') === '/@${replyHandle}'`),
      '#616 the published context links the intended profile when two authors share a name');
    await page.click('#reply-to-' + rootId);
    await page.waitFor(`document.activeElement?.matches('${editorSelector}')`, '#616 long-name composer root selection');
    for (const [width, height, scale, theme] of [
      [1440, 900, 100, 'light'], [834, 900, 125, 'light'], [390, 844, 100, 'dark'],
      [320, 800, 200, 'dark'], [320, 800, 200, 'light'],
    ]) {
      await page.viewport(width, height);
      const facts = await page.eval(`(async () => {
        const doc = document.documentElement;
        doc.dataset.theme = '${theme}';
        doc.dataset.text = '${scale === 125 ? 125 : 100}';
        doc.style.fontSize = '${scale === 200 ? '200%' : ''}';
        await document.fonts.ready;
        const linked = [['${rootId}', '${longHandle}'], ['${replyId}', '${replyHandle}']].map(([id, expectedHandle]) => {
          const byline = document.querySelector('#comment-' + id + ' .vk-discussion-byline');
          const link = byline.querySelector('a');
          const avatar = link.querySelector('.vk-ui-avatar');
          const name = link.querySelector('.vk-ui-byline__name');
          const handle = link.querySelector('.vk-ui-byline__handle');
          const nameStyle = getComputedStyle(name);
          return {
            onlyLink: byline.querySelectorAll('a').length === 1 && !link.querySelector('time'),
            twoLines: nameStyle.webkitLineClamp === '2' &&
              name.getBoundingClientRect().height <= 2 * parseFloat(nameStyle.lineHeight) + 1,
            summaryHandle: getComputedStyle(handle).textOverflow === 'ellipsis' && handle.textContent.trim() === '@' + expectedHandle,
            size: avatar.getBoundingClientRect().width,
          };
        });
        const neutral = document.querySelector('#comment-${deleted.comment_id} .vk-discussion-byline');
        const avatar = neutral.querySelector('.vk-ui-avatar');
        return {
          linked,
          neutral: !neutral.querySelector('a, .vk-ui-byline__handle') &&
            neutral.querySelector('[data-neutral]').textContent === 'Tài khoản đã xóa' &&
            avatar.dataset.tone === 'neutral' && avatar.dataset.initials === '',
          fits: doc.scrollWidth <= innerWidth + 1,
        };
      })()`);
      await discussionContextTypography(page, context);
      const composerHeading = editorSelector + '-target';
      await discussionContextTypography(page, composerHeading);
      const { ax: currentEditor } = await collectElementAccessibility(page, editorSelector);
      check(currentEditor.description === `Trả lời ${longName}` && await page.eval(`(() => {
        const target = document.querySelector('${composerHeading}');
        const icon = target.previousElementSibling, close = document.querySelector('${editorSelector}-close');
        return !target.querySelector('a') && document.querySelectorAll('${composerHeading}').length === 1 &&
          icon.dataset.icon === 'reply' && icon.getAttribute('aria-hidden') === 'true' &&
          icon.getAttribute('focusable') === 'false' && icon.getBoundingClientRect().right < target.getBoundingClientRect().left &&
          target.getBoundingClientRect().right < close.getBoundingClientRect().left;
      })()`), `#616 full long composer target remains in AX with a decorative leading icon and trailing close at ${width}/${scale}/${theme}`);
      await discussionReplyLane(page, rootId, { replies: 3, pageControl: true, composer: true });
      check(facts.neutral && facts.fits && facts.linked.every((entry, i) =>
        entry.onlyLink && entry.twoLines && entry.summaryHandle && entry.size === (i === 0 ? 44 : 32)),
      `#615 linked and deleted identity reflows at ${width}/${scale}/${theme} (${JSON.stringify(facts)})`);
    }
    currentFixture = fixture;
    await page.eval("document.documentElement.style.fontSize=''; delete document.documentElement.dataset.theme; delete document.documentElement.dataset.text");
    await page.viewport(1280);
    await wakeDiscussion(page);
    await page.waitFor(`!document.getElementById('comment-${rootId}-author') &&
      document.querySelector('#comment-${rootId} .vk-ui-byline__name')?.textContent === 'Lan Anh'`,
    '#615 restore the original projection before submission checks');
    await page.click('#reply-to-' + replyId);
    await page.waitFor(`document.activeElement?.matches('${editorSelector}')`, '#616 reselect reply-to-reply');
    await page.click(`#reply-composer-${rootId}-send`);
    const deadline = Date.now() + 10_000;
    while (!replyRequests.length) {
      if (Date.now() > deadline) throw new Error('timed out waiting for held fixture reply intent');
      await sleep(50);
    }
    const [replyRequest] = replyRequests;
    const request = requestBody(replyRequest.request, SCHEMAS.submitComment);
    check(request.target_id === replyId && request.body === draft && !!request.command_key,
      '#616 reply-to-reply posts the exact target and composed draft through the existing request');
    const compactPending = await page.eval(`(() => {
      const b=document.querySelector('#reply-composer-${rootId}-send'), f=document.querySelector('#reply-composer-${rootId}');
      const icon=b?.querySelector(':scope > .vk-ui-icon'), status=b?.querySelector('.vk-ui-action__leading svg');
      const r=b?.getBoundingClientRect(), sr=status?.getBoundingClientRect();
      return {busy:b?.getAttribute('aria-busy'), state:b?.dataset.state, readOnly:f?.readOnly,
        idleIcon:!!icon, spinner:!!status && status.checkVisibility(),
        spinnerBox:sr && {left:sr.left,right:sr.right,top:sr.top,bottom:sr.bottom},
        buttonBox:r && {left:r.left,right:r.right,top:r.top,bottom:r.bottom},
        name:b?.getAttribute('aria-label') || b?.textContent.trim()};
    })()`);
    console.log('compact pending:', JSON.stringify(compactPending));
    check(compactPending.busy==='true' && compactPending.state==='pending' && compactPending.readOnly===false &&
      !compactPending.idleIcon && compactPending.spinner && compactPending.name.includes('Gửi') &&
      compactPending.spinnerBox.left>=compactPending.buttonBox.left && compactPending.spinnerBox.right<=compactPending.buttonBox.right &&
      compactPending.spinnerBox.top>=compactPending.buttonBox.top && compactPending.spinnerBox.bottom<=compactPending.buttonBox.bottom,
      'compact Sending retains editable field and named busy target with visible contained spinner');
    await page.eval(`window.discussionReplyComposerNode = document.querySelector('#reply-composer-${rootId}');
      window.discussionReplyComposerNode.setSelectionRange(1, 4, 'backward')`);
    await page.click('#reply-composer-' + rootId + '-close');
    await page.waitFor(`document.querySelector('#reply-composer-${rootId}') === window.discussionReplyComposerNode && window.discussionReplyComposerNode.getClientRects().length === 0 && document.activeElement?.id==='reply-to-${replyId}' && document.querySelector('.vk-discussion-reply-kept')?.textContent.includes('Bản trả lời được giữ lại')`, 'reply composer collapsed cleanly with R4 kept pill');
    await discussionReplyLane(page, rootId, { replies: 3, pageControl: true, kept: true });
    check(await replyMatches(false), '#561 closing the editor restores the collapsed AX state');
    await page.click('#reopen-reply-' + rootId);
    await page.waitFor(`document.activeElement === window.discussionReplyComposerNode &&
      document.querySelector('#reply-composer-${rootId}') === window.discussionReplyComposerNode &&
      window.discussionReplyComposerNode.selectionStart === 1 && window.discussionReplyComposerNode.selectionEnd === 4 &&
      window.discussionReplyComposerNode.selectionDirection === 'backward' &&
      document.querySelector('#reply-composer-${rootId}-send')?.dataset.state === 'pending'`,
      'reopening restores focus and preserves the native textarea, selection and pending transport');
    check(replyRequests.length === 1, '#616 reopening a pending reply never issues an extra submission');
    await page.send('Fetch.fulfillRequest', { requestId: replyRequest.requestId, responseCode: 201,
      responseHeaders: [{ name: 'Content-Type', value: 'application/json' }],
      body: Buffer.from(JSON.stringify({ comment_id: '0192f3a1-0000-7000-8000-000000000099', status: 'pending', replayed: false })).toString('base64'),
    });
    await page.waitFor(`document.querySelector('#reply-composer-${rootId}')?.value==='' && !document.querySelector('.vk-discussion-reply-composer .vk-discussion-delivery-slot')`, 'unchanged reply clears only when its pending receipt arrives after reopening');
    await page.typeAtEnd(`#reply-composer-${rootId}`, 'Giữ nguyên bản trả lời mới 👩‍💻');
    check(await page.eval("!document.getElementById('comment-0192f3a1-0000-7000-8000-000000000099')"),
      '#616 a pending receipt stays outside the public reply list');
    check(true, 'intercepted fixture only: collapse/reopen does not cancel the feature transport or strand Sending');
    currentFixture = structuredClone(fixture);
    currentFixture.roots[0].preview = currentFixture.roots[0].preview.filter(comment => comment.comment_id !== replyId);
    currentFixture.roots[0].preview[0].reply_to = { kind: 'unavailable' };
    await wakeDiscussion(page);
    await page.waitFor(`!document.querySelector('#comment-${replyId}') && document.querySelector('#comments-mode')?.getAttribute('aria-busy') === 'false'`, 'context revocation fixture refresh');
    check(await page.eval(`document.querySelector('#reply-composer-${rootId}')?.value.includes('Giữ nguyên') && document.querySelector('#reply-composer-${rootId}-send')?.getAttribute('aria-disabled')==='true' && document.querySelector('.vk-discussion-target-lost')?.textContent.includes('Bình luận được trả lời không còn hiển thị') && document.querySelectorAll('.vk-discussion-replies .vk-discussion-comment').length===3`), 'revoked context shows warning card with copy/reselect without claiming deletion');
    await page.eval(`[...document.querySelectorAll('.vk-discussion-target-lost button')].find(b=>b.textContent.includes('Sao chép nháp'))?.click()`);
    await page.waitFor(`document.querySelector('.vk-discussion-target-lost [data-copied="true"]')?.textContent.includes('Đã sao chép nháp')`, 'revoked context copy feedback');
    const { ax: revokedEditor } = await collectElementAccessibility(page, editorSelector);
    check(revokedEditor.description === 'Bình luận được trả lời không còn hiển thị' &&
      await page.eval(`document.querySelectorAll('${editorSelector}-target').length === 1 &&
        !document.querySelector('#thread-${rootId} .vk-discussion-composer-context')`),
      '#616 a revoked target has one recovery description in AX and removes the stale name');
    await captureDiscussionMatrix(page, 'revoked-target', '.vk-discussion-target-lost', 'intercepted-provider-contract-fixture-no-persistence');
    const revokedDraft = await page.eval(`document.querySelector('#reply-composer-${rootId}').value`);
    check(await page.eval('navigator.clipboard.readText()') === revokedDraft, 'revoked context copy writes exact draft to real clipboard');
    await page.eval(`[...document.querySelectorAll('.vk-discussion-target-lost button')].find(b=>b.textContent.includes('Chọn bình luận khác'))?.click()`);
    await page.waitFor(`document.activeElement?.id==='reply-to-${rootId}'`, 'Chọn bình luận khác moves focus cleanly inside branch');
    await page.eval(`document.querySelector('.vk-discussion-reply-composer').scrollIntoView({ block: 'center', behavior: 'instant' })`);
    await page.capture('discussion-contract-fixture-context-revoked', { scenario: 'D2T-03-context', boundary: 'intercepted-provider-contract-fixture-no-persistence' });
    failRead = true;
    await wakeDiscussion(page);
    await page.waitFor(`document.querySelector('#comments-mode').textContent.includes('Chưa làm mới được') && document.querySelector('#comments-mode')?.getAttribute('aria-busy') === 'false'`, 'refresh failure uses read-specific copy');
    check(await page.eval(`!document.querySelector('#comments-mode').textContent.includes('chưa rõ kết quả') && !!document.querySelector('#comment-${rootId}') && document.querySelector('#reply-composer-${rootId}')?.value.includes('Giữ nguyên')`), 'failed refresh preserves loaded comments and draft without implying an unknown write');
    failRead = false;
    currentFixture = structuredClone(fixture);
    currentFixture.next_cursor = 'next-root-cursor';
    const retryRead = readCursors.length;
    check(await page.eval("document.querySelectorAll('#discussion-read-retry').length===1"), 'one localized retry after a failed background GET');
    await page.click('#discussion-read-retry');
    await page.waitFor(`document.querySelector('#root-pagination button') && document.querySelector('#root-list')?.dataset.hasMore === 'true' && document.querySelector('#comments-mode')?.getAttribute('aria-busy') === 'false'`, 'root pagination control');
    check(JSON.stringify(readCursors.slice(retryRead)) === JSON.stringify([null]), 'one new head GET on retry');
    check(await page.eval("!document.querySelector('#discussion-read-retry')"), 'recovered discussion removes its retry');
    failNextPage = true;
    const beforePaging = readCursors.length;
    await page.click('#root-pagination button');
    await page.waitFor(`document.querySelector('#root-pagination [role=status]')?.textContent.includes('Chưa tải thêm được')`, 'next-page failure is reported at its control');
    check(JSON.stringify(readCursors.slice(beforePaging)) === JSON.stringify(['next-root-cursor']), 'the failed cursor GET is intercepted as 503 rather than reaching the real server with a fixture cursor');
    check(await page.eval(`!document.querySelector('#comments-mode').textContent.includes('Chưa tải thêm được') && !document.querySelector('#comments-mode').textContent.includes('Chưa rõ kết quả') && document.querySelectorAll('.vk-discussion-comment').length>=3`), 'next-page failure stays beside its control, keeps loaded comments and does not claim an unknown write');
    await page.eval(`document.querySelector('#root-pagination').scrollIntoView({ block: 'center', behavior: 'instant' })`);
    await page.capture('discussion-contract-fixture-next-page-error', { scenario: 'D2T-03-paging', boundary: 'intercepted-provider-contract-fixture-no-persistence' });
    failNextPage = false;
    await page.click('#root-pagination button');
    await page.waitFor(`document.querySelector('#comment-${nextRootId}') && document.querySelector('#root-pagination') && document.querySelector('#comments-mode')?.getAttribute('aria-busy') === 'false'`, 'retry appends the returned page exactly once');
    check(JSON.stringify(readCursors.slice(beforePaging)) === JSON.stringify(['next-root-cursor', 'next-root-cursor']), 'failed page and its retry each issue one GET with the same cursor');
    check(await page.eval(`!!document.querySelector('#comment-${rootId}') && document.querySelector('#reply-composer-${rootId}')?.value.includes('Giữ nguyên')`), 'successful paging keeps prior comments and draft');
    await discussionReplyLane(page, nextRootId, { replies: 0 });
    await captureRootReplyComparison(page, nextRootId);
    await discussionReplyLane(page, nextRootId, { replies: 0 });
    const readsWithTail = readCursors.length;
    await wakeDiscussion(page);
    await sleep(250);
    check(readCursors.length === readsWithTail && await page.eval(`!!document.querySelector('#comment-${nextRootId}')`),
      'lifecycle wake leaves a loaded discussion tail alone');
    expireCursor = true;
    await page.click('#root-pagination button');
    await page.waitFor("document.querySelector('#root-pagination button')?.textContent.trim() === 'Tải từ đầu'", 'expired cursor offers a restart');
    await page.click('#root-pagination button');
    await page.waitFor(`!document.querySelector('#comment-${nextRootId}') && document.querySelector('[data-testid=discussion-chain-restarted]') && document.querySelector('#root-pagination button')`, 'explicit cursor recovery restarts the continuation');
    check(JSON.stringify(readCursors.slice(readsWithTail)) === JSON.stringify(['expired-root-cursor', null]), 'cursor recovery fetches the head without repeating the expired cursor');
    check(await page.eval(`document.querySelector('#reply-composer-${rootId}')?.value.includes('Giữ nguyên')`), 'chain restart keeps the unsent reply draft');
    await page.eval(`document.querySelector('[data-testid=discussion-chain-restarted]').scrollIntoView({ block: 'center' })`);
    await page.capture('discussion-chain-restarted', { scenario: '#202-head-refresh', boundary: 'intercepted-provider-contract-fixture-no-persistence' });
    await page.viewport(390);
    await page.eval(`document.documentElement.style.fontSize='200%'; document.querySelector('[data-testid=discussion-chain-restarted]').scrollIntoView({block:'center'})`);
    check(await page.eval(`document.documentElement.scrollWidth <= innerWidth + 1`), 'chain restart notice reflows at 390px / text 200%');
    await page.capture('discussion-chain-restarted-390-200', { scenario: '#202-head-refresh', viewport: {width:390}, textScale:200, boundary: 'intercepted-provider-contract-fixture-no-persistence' });
    const replyPageButton = '#thread-' + rootId + ' .vk-discussion-pagination button';
    await page.click(replyPageButton);
    const pagedReplyId = replyPage.replies[0].comment_id;
    await page.waitFor(`!!document.getElementById('comment-${pagedReplyId}')`, '#616 next reply page stays in the existing root lane');
    check(JSON.stringify(replyCursors) === JSON.stringify([fixture.roots[0].preview_next_cursor]) &&
      await page.eval(`document.querySelector('${editorSelector}') === window.discussionReplyComposerNode &&
        window.discussionReplyComposerNode.value.includes('Giữ nguyên')`),
      '#616 loading a reply page preserves its root, composer node and draft');
    await discussionReplyLane(page, rootId, { replies: 4, pageControl: true, composer: true });
    const chronological = [...fixture.roots[0].preview, ...replyPage.replies].map(row => 'comment-' + row.comment_id);
    check(await page.eval(`JSON.stringify([...document.querySelectorAll('#thread-${rootId} .vk-discussion-replies article')].map(row => row.id)) === ${JSON.stringify(JSON.stringify(chronological))}`),
      '#616 replies retain the public cursor order without a nested tier');
    currentFixture = { ...fixture, roots: [], next_cursor: null };
    await page.goto(`${args.base}/w/${SAMPLE_WORK}/mau-mua-tren-pho-cu`);
    await page.waitFor(`document.querySelector('.vk-discussion-empty') && document.querySelector('#comments-mode')?.getAttribute('aria-busy') === 'false'`, 'authoritative empty discussion state');
    await page.waitFor(`document.documentElement.dataset.hydrated === 'true' &&
      document.querySelector('.vk-discussion-empty')?.textContent.includes('Chưa có nhận xét công khai') &&
      !document.querySelector('#discussion-load-retry') && document.querySelector('#root-list')?.dataset.hasMore === 'false' &&
      !document.querySelector('#feedback-region .vk-ui-list-end')`, 'R4 hydrated empty state without retry or list end');
    check(await page.eval(`(() => {
      const empty = document.querySelector('.vk-discussion-empty');
      const region = empty.closest('#feedback-region').getBoundingClientRect();
      const box = empty.getBoundingClientRect(), text = empty.querySelector('.vk-empty-state__text');
      const heading = text?.querySelector('h3'), range = document.createRange();
      if (!heading) return false;
      range.selectNodeContents(heading);
      const title = range.getBoundingClientRect(), center = (region.left + region.right) / 2;
      return region.width > 0 && empty.classList.contains('vk-empty-state--region')
        && Math.abs(empty.querySelector('svg').getBoundingClientRect().width - (innerWidth < 760 ? 128 : 160)) <= 1
        && getComputedStyle(empty).backgroundColor === 'rgba(0, 0, 0, 0)'
        && text.getAttribute('role') === 'status' && heading.textContent === 'Chưa có nhận xét công khai'
        && text.querySelector('.vk-empty-state__message').textContent === 'Hãy mở đầu cuộc trò chuyện.'
        && !!empty.querySelector('svg[data-illustration=discussion][aria-hidden="true"]')
        && !empty.querySelector('button, a')
        && Math.abs((box.left + box.right) / 2 - center) <= 1
        && Math.abs((title.left + title.right) / 2 - center) <= 1
        && !getComputedStyle(document.querySelector('.vk-main')).display.includes('flex');
    })()`), '#558 empty discussion is a cardless region group with full-size artwork, centred in its own region without stretching the Reader');
    await page.eval("document.querySelector('.vk-discussion-empty').scrollIntoView({block:'center'})");
    await page.capture('849-public-empty-open', {target:'.vk-discussion-empty', boundary:'intercepted-public-discussion'});

  } finally {
    await page.send('Fetch.disable');
    page.cdp.listeners = page.cdp.listeners.filter(item => item !== fixtureListener);
    await page.eval(`document.documentElement.style.fontSize=''; delete document.documentElement.dataset.theme`);
    await page.viewport(1280);
  }
}

async function standaloneDiscussionReply(cdp) {
  const { browserContextId } = await cdp.send('Target.createBrowserContext');
  try {
    const page = await openPage(cdp, browserContextId);
    const fixture = JSON.parse(readFileSync(new URL('../../../services/vink-app/contracts/http/v1/fixtures/discussion.public.get.json', import.meta.url), 'utf8'));
    fixture.work_id = SAMPLE_WORK;
    const rootId = fixture.roots[0].root.comment.comment_id;
    const reads = `/api/v1/works/${SAMPLE_WORK}/discussion`;
    fixture.roots[0].root.comment.body_format = 'markdown';
    fixture.roots[0].root.comment.body = '# **Khổ đầu**';
    fixture.roots[0].preview[0].body_format = 'markdown';
    fixture.roots[0].preview[0].body = '_Khổ sau_';
    // Only the discussion projection is supplied by the contract fixture. The
    // Reader, guest Session and Auth dialog run through the real standalone host.
    const release = await fabricate(page, 'GET', reads + '/public', 200, fixture);
    const anchor = '#comment-' + rootId;
    await page.goto(args.base + '/tac-pham/' + SAMPLE_WORK + anchor,
      args.base + '/w/' + SAMPLE_WORK + '/mau-mua-tren-pho-cu' + anchor);
    await page.waitFor(`document.activeElement?.id === ${JSON.stringify(anchor.slice(1))} &&
      document.activeElement.getBoundingClientRect().top < innerHeight`,
      'the legacy Reader fragment reaches the public comment after CSR mount');
    await page.waitFor(`document.querySelector('#reply-to-${rootId}') &&
      document.querySelector('#reader-auth')?.dataset.standing === 'anonymous'`, '#616 CSR loaded a guest reply target');
    await release();
    check(await page.eval("document.querySelector('.vk-comment-markdown strong')?.textContent === 'Khổ đầu' && document.querySelector('.vk-comment-markdown em')?.textContent === 'Khổ sau' && !document.querySelector('.vk-comment-markdown h1')"),
      'standalone CSR renders the compact public root and reply from the format-aware contract');
    const posts = captureRequest(page, 'POST', reads + '/comments');
    try {
      const editor = '#reply-composer-' + rootId;
      await page.click('#reply-to-' + rootId);
      await page.waitFor(`document.activeElement?.matches('${editor}')`, '#616 CSR reply focus');
      await discussionReplyLane(page, rootId, { replies: 3, pageControl: true, composer: true });
      await discussionContextTypography(page, editor + '-target');
      await page.typeAtEnd(editor, 'Phản hồi chưa gửi.');
      check(posts.count() === 0 && await page.eval("!document.querySelector('#reader-auth').open"),
        '#616 CSR opening and typing a guest reply does not open Auth or post');
      await page.click(editor + '-send');
      await page.waitFor("document.querySelector('#reader-auth')?.open", '#616 CSR explicit Send opens guest Auth');
      check(posts.count() === 0, '#616 CSR opening Auth never submits the guest reply');
    } finally {
      posts.close();
    }
    check(page.errors.length === 0, '#616 CSR reply context has no console exceptions');
  } finally {
    await cdp.send('Target.disposeBrowserContext', { browserContextId });
  }
}

async function discussionReplyLane(page, rootId, expected) {
  const geometry = await page.eval(`(() => {
    const thread = document.getElementById('thread-${rootId}');
    const pattern = thread.querySelector('.vk-discussion-thread');
    const root = pattern.firstElementChild;
    const lane = pattern.querySelector(':scope > .vk-discussion-reply-lane');
    const group = lane.querySelector(':scope > .vk-discussion-reply-group');
    const list = group.querySelector(':scope > ul');
    const comments = [...list.querySelectorAll('.vk-discussion-comment')];
    const composer = lane.querySelector(':scope > .vk-discussion-reply-composer');
    const kept = lane.querySelector(':scope > .vk-discussion-reply-kept');
    const page = group.querySelector('.vk-discussion-pagination');
    const rect = el => el?.checkVisibility() ? el.getBoundingClientRect().toJSON() : null;
    const line = getComputedStyle(lane, '::before');
    const laneBox = rect(lane), rootBox = rect(root), groupBox = rect(group);
    const composerBox = rect(composer), keptBox = rect(kept);
    const avatars = comments.map(comment => rect(comment.querySelector('.vk-ui-avatar')));
    const bodies = comments.map(comment => rect(comment.querySelector('.vk-discussion-body')));
    const name = rect(root.querySelector('.vk-ui-byline__name'));
    const [first, last] = [groupBox ?? composerBox ?? keptBox, keptBox ?? composerBox ?? groupBox];
    const swatch = document.createElement('span');
    lane.append(swatch);
    swatch.style.color = 'var(--vk-outline-variant)';
    const outline = getComputedStyle(swatch).color;
    swatch.remove();
    return {
      replies: comments.length, flat: list.children.length === comments.length &&
        comments.every(comment => comment.parentElement.parentElement === list) && !list.querySelector('ul'),
      group: !!groupBox, composer: !!composerBox, kept: !!keptBox, pageControl: !!rect(page),
      groupTransparent: getComputedStyle(group).backgroundColor === 'rgba(0, 0, 0, 0)',
      mount: laneBox, root: rootBox, name, first, last, avatars, bodies, composerBox, keptBox,
      next: rect(thread.nextElementSibling),
      rail: laneBox && {
        width: parseFloat(line.borderInlineStartWidth), x: laneBox.left + parseFloat(line.insetInlineStart),
        top: laneBox.top + parseFloat(line.insetBlockStart),
        bottom: laneBox.bottom - parseFloat(line.insetBlockEnd),
        decorative: line.pointerEvents === 'none' && line.borderInlineStartColor === outline,
      },
      fits: document.documentElement.scrollWidth <= innerWidth + 1,
      // #976: the content column follows the thread's own width (20rem), not a viewport breakpoint.
      desktop: pattern.getBoundingClientRect().width >= 20 * parseFloat(getComputedStyle(document.documentElement).fontSize),
    };
  })()`);
  const visible = expected.replies > 0 || !!(expected.pageControl || expected.kept || expected.composer);
  const label = `#616 lane ${rootId.slice(-4)} ${JSON.stringify(expected)}`;
  check(geometry.flat && geometry.fits && geometry.groupTransparent && geometry.replies === expected.replies &&
    geometry.group === (expected.replies > 0 || !!expected.pageControl) &&
    geometry.pageControl === !!expected.pageControl && geometry.composer === !!expected.composer &&
    geometry.kept === !!expected.kept && !!geometry.mount === visible, label);
  if (!visible) return;
  const { mount, root, name, first, last, rail, avatars, bodies, composerBox, keptBox, next } = geometry;
  const gutter = mount.left - root.left;
  check((geometry.desktop ? gutter > 0 && (!name || Math.abs(mount.left - name.left) <= 1) : gutter >= 20 && gutter <= 28) &&
    rail.width === 1 && rail.decorative && rail.x >= root.left && rail.x + rail.width + 4 <= mount.left &&
    rail.top >= root.bottom && Math.abs(rail.top - first.top) <= 1 && Math.abs(rail.bottom - last.bottom) <= 1 &&
    (!next || rail.bottom <= next.top) &&
    avatars.every(box => Math.abs(box.left - mount.left) <= 1 && box.left > rail.x + rail.width) &&
    bodies.every(box => box.left >= mount.left && box.right <= mount.right + 1) &&
    [composerBox, keptBox].every(box => !box || Math.abs(box.left - mount.left) <= 1),
  `${label}: 1px connector and aligned children stay inside their own thread (gutter ${gutter}px)`);
}

async function discussionContextTypography(page, selector) {
  const metric = await page.eval(`(() => {
    const container = document.querySelector(${JSON.stringify(selector)});
    const prefix = container.querySelector('.vk-discussion-context__prefix');
    const target = container.querySelector('.vk-discussion-context__name');
    const prefixStyle = getComputedStyle(prefix), targetStyle = getComputedStyle(target);
    const swatch = document.createElement('span');
    container.append(swatch);
    swatch.style.color = 'var(--vk-on-surface-variant)';
    const prefixColor = getComputedStyle(swatch).color;
    swatch.style.color = 'var(--vk-on-surface)';
    const targetColor = getComputedStyle(swatch).color;
    swatch.remove();
    const style = getComputedStyle(target);
    return {
      prefix: Number(prefixStyle.fontWeight), target: Number(targetStyle.fontWeight),
      prefixRole: prefixStyle.color === prefixColor && prefixStyle.color !== targetColor,
      targetRole: targetStyle.color === targetColor,
      lineClamp: style.webkitLineClamp,
      lines: target.getBoundingClientRect().height / parseFloat(style.lineHeight),
    };
  })()`);
  check(metric.prefix === 400 && metric.target === 600 && metric.prefixRole && metric.targetRole &&
    metric.lineClamp === '2' && metric.lines > 0 && metric.lines <= 2.05,
  `#616 reply context uses normal/secondary prefix and semibold/on-surface target within two lines (${selector}: ${JSON.stringify(metric)})`);
}

// Compare the same root-only thread on the shipped Reader and the candidate.
async function captureRootReplyComparison(page, rootId) {
  const editor = '#reply-composer-' + rootId;
  await page.eval(`document.getElementById('reply-to-${rootId}').focus()`);
  await page.key('Enter');
  await page.waitFor(`document.activeElement?.matches('${editor}')`, '#616 root-only reply field focused');
  for (const [width, scale] of [[1440, 100], [320, 200]]) {
    await page.viewport(width, 900);
    const geometry = await page.eval(`(async () => {
      document.documentElement.dataset.theme = 'dark';
      document.documentElement.style.fontSize = '${scale === 200 ? '200%' : ''}';
      await document.fonts.ready;
      const root = document.querySelector('#comment-${rootId}');
      const thread = document.querySelector('#thread-${rootId}');
      const composer = thread.querySelector('.vk-discussion-reply-composer');
      const lane = thread.querySelector('.vk-discussion-reply-lane');
      const heading = composer.querySelector('.vk-discussion-reply-target p');
      const name = heading.querySelector('.vk-discussion-context__name');
      root.scrollIntoView({ block: 'start', behavior: 'instant' });
      const rect = el => el?.getBoundingClientRect().toJSON() ?? null;
      return { root: rect(root), composer: rect(composer), lane: rect(lane),
        railWidth: lane ? getComputedStyle(lane, '::before').borderInlineStartWidth : null,
        prefixWeight: getComputedStyle(heading.querySelector('.vk-discussion-context__prefix') ?? heading).fontWeight,
        targetWeight: getComputedStyle(heading.querySelector('.vk-discussion-context__name') ?? heading).fontWeight,
        nameClipped: name && name.scrollHeight > name.clientHeight + 1,
        focus: document.activeElement?.id, scrollWidth: document.documentElement.scrollWidth,
      };
    })()`);
    await discussionReplyLane(page, rootId, { replies: 0, composer: true });
    check(geometry.nameClipped === false, '#616 short target stays fully visible even at 320px / 200%');
    await page.capture(`discussion-root-reply-${width}-${scale}-dark`, {
      scenario: '#616-root-reply-composer', boundary: 'intercepted-provider-contract-fixture-no-persistence',
      requestedScene: { width, height: 900, scale, theme: 'dark' },
      textScaleLane: 'dom-override-geometry-only',
      requiredTargets: [`#comment-${rootId}`, editor], geometry,
    });
  }
  await page.eval("document.documentElement.style.fontSize=''; delete document.documentElement.dataset.theme");
  await page.viewport(1280, 900);
  await page.key('Tab', SHIFT);
  await page.waitFor(`document.activeElement?.matches('${editor}-close:focus-visible')`, '#616 reverse Tab reaches visible close focus');
  await page.key('Space');
  await page.waitFor(`document.activeElement?.id === 'reply-to-${rootId}'`, '#616 keyboard close restores focus to the initiating root');
}

async function discussionR5Geometry(page, width, scale, scenario) {
  const geometry = await page.eval(`(() => {
    const thread = document.querySelector('.vk-discussion-root'), pattern = thread.querySelector('.vk-discussion-thread');
    const root = pattern.querySelector(':scope > .vk-discussion-comment'), group = pattern.querySelector('.vk-discussion-reply-group');
    const composer = thread.querySelector('.vk-feedback-composer'), body = root.querySelector('.vk-discussion-body');
    // #976: Aa · Gửi follow an engaged composer; measure the open reply composer while it owns focus.
    composer.querySelector('textarea')?.focus({preventScroll:true});
    const rootFont = parseFloat(getComputedStyle(document.documentElement).fontSize);
    const segment = root.querySelector('.vk-discussion-actions .vk-discussion-action-segment[data-root="true"]');
    const rootEndorse = segment?.querySelector('.vk-endorsement .vk-ui-toggle__control');
    const rootReply = segment?.querySelector('[id^="reply-to-"]');
    const nameEl = root.querySelector('.vk-discussion-byline .vk-ui-byline__name');
    const avatarMetric = comment => {
      const byline = comment.querySelector('.vk-discussion-byline');
      const avatar = byline.querySelector('.vk-ui-avatar');
      const identity = byline.querySelector('.vk-ui-byline__identity');
      const name = byline.querySelector('.vk-ui-byline__name').getBoundingClientRect();
      const time = byline.querySelector('time').getBoundingClientRect();
      const circle = avatar.getBoundingClientRect();
      const style = getComputedStyle(avatar);
      return { width: circle.width, height: circle.height, radius: parseFloat(style.borderTopLeftRadius),
        stroke: parseFloat(style.borderTopWidth), gap: name.left - circle.right,
        expectedGap: parseFloat(getComputedStyle(identity).columnGap),
        nameLeft: name.left, timeLeft: time.left, timeTop: time.top,
        identityBottom: identity.getBoundingClientRect().bottom,
        bylineRight: identity.parentElement.getBoundingClientRect().right };
    };
    const time = root.querySelector('time');
    const disclosure = time.closest('button');
    const rect = e => { const r=e.getBoundingClientRect(); return {left:r.left, right:r.right, top:r.top, bottom:r.bottom}; };
    const controls = [...pattern.querySelectorAll('.vk-ui-toggle__control')];
    const luminance = color => {
      const rgb=color.match(/[0-9.]+/g).slice(0,3).map(Number).map(v=>v/255).map(v=>v<=0.04045?v/12.92:((v+0.055)/1.055)**2.4);
      return rgb[0]*0.2126+rgb[1]*0.7152+rgb[2]*0.0722;
    };
    const ratio=(a,b)=>{const x=luminance(a),y=luminance(b);return (Math.max(x,y)+0.05)/(Math.min(x,y)+0.05);};
    const resolveBackground = node => {
      const layers = [];
      for (let element = node; element; element = element.parentElement) {
        layers.unshift(getComputedStyle(element).backgroundColor);
      }
      const context = document.createElement('canvas').getContext('2d');
      for (const color of layers) { context.fillStyle = color; context.fillRect(0, 0, 1, 1); }
      return 'rgb(' + [...context.getImageData(0, 0, 1, 1).data].slice(0, 3).join(', ') + ')';
    };
    const replyBody = group.querySelector('.vk-discussion-body');
    const surface = resolveBackground(replyBody);
    const native = composer.querySelector('textarea');
    const entry = composer.querySelector('.vk-feedback-composer__compact');
    const aa = entry.querySelector('.vk-comment-format button');
    const send = entry.querySelector('button[id$="-send"]');
    const field = rect(native), format = rect(aa), action = rect(send);
    const fieldBg=resolveBackground(native);
    const ratios=[
      ratio(getComputedStyle(group.querySelector('.vk-discussion-body')).color,surface),
      ratio(getComputedStyle(group.querySelector('time')).color,surface),
      ratio(getComputedStyle(native).color,fieldBg),
      ratio(getComputedStyle(native, '::placeholder').color,fieldBg),
      ratio(getComputedStyle(rootEndorse).color, resolveBackground(rootEndorse)),
      ratio(getComputedStyle(rootReply).color, resolveBackground(rootReply)),
    ];
    const quietBlocks = controls.length >= 2 && controls.every(control => {
      const ids = control.getAttribute('aria-describedby')?.split(' ') ?? [];
      const reason = document.getElementById(control.id + '-blocked');
      return control.getAttribute('aria-disabled') === 'true'
        && ids.includes(reason?.id) && reason.hidden
        && ids.every(id => document.getElementById(id));
    });
    const segmentOrderOk = rootEndorse && rootReply && !!(rootEndorse.compareDocumentPosition(rootReply) & Node.DOCUMENT_POSITION_FOLLOWING);
    // #976: quiet text actions; only an expanded root Trả lời takes a container.
    const clear = el => getComputedStyle(el).backgroundColor === 'rgba(0, 0, 0, 0)';
    const segmentCornersOk = rootEndorse && rootReply && clear(rootEndorse) &&
      (rootReply.getAttribute('aria-expanded') === 'true' ? !clear(rootReply) : clear(rootReply)) &&
      !segment.querySelector('.vk-ui-button--tonal, [data-surface="tonal"]');
    const headingStatic = document.querySelector('.vk-discussion-head')?.textContent.includes('Nhận xét') &&
      !document.querySelector('.vk-discussion-order') &&
      document.querySelector('#root-list')?.dataset.order === 'oldest-first' &&
      !document.querySelector('#feedback-region select');
    return {root:rect(root), group:rect(group), composer:rect(composer), body:rect(body),
      segment:rect(segment), segmentInset:-parseFloat(getComputedStyle(segment).marginInlineStart),
      column:pattern.getBoundingClientRect().width >= 20 * rootFont, gapExpected:1.25 * rootFont,
      avatarLeft:rect(root.querySelector('.vk-discussion-byline .vk-ui-avatar')).left,
      nameLeft:rect(nameEl).left,
      avatars:[avatarMetric(root), ...[...group.querySelectorAll('.vk-discussion-comment')].map(avatarMetric)],
      readerAvatar:document.querySelector('#reader-header .vk-ui-avatar').getBoundingClientRect().width,
      fieldPadLeft:field.left - rect(entry).left,
      fieldPadRight:rect(entry).right - action.right,
      separate:field.bottom <= format.top + 1 && field.bottom <= action.top + 1 && format.right <= action.left + 1,
      hitTargets:[format, action].every(box => box.right - box.left >= 48 && box.bottom - box.top >= 48),
      gap:parseFloat(getComputedStyle(group.querySelector('ul')).rowGap),
      contrast:Math.min(...ratios),
      segmentOrderOk, segmentCornersOk, headingStatic,
      quietBlocks, visibleReasons: [...pattern.querySelectorAll('.vk-endorsement .vk-ui-action__note')]
        .filter(note => note.checkVisibility()).length,
      field:composer.querySelectorAll('textarea').length===1 && !!composer.querySelector('label[for]')
        && composer.querySelector('textarea').rows === 1 && !composer.querySelector('.vk-ui-field__help'),
      surface:getComputedStyle(composer).backgroundColor,
      bodyDistinct:getComputedStyle(nameEl).fontFamily!==getComputedStyle(body).fontFamily
        && Number(getComputedStyle(nameEl).fontWeight)>Number(getComputedStyle(body).fontWeight),
      time:!Number.isNaN(Date.parse(time.dateTime)) && disclosure?.getAttribute('aria-label')?.includes(time.title)
        && !!time.textContent.trim() && time.textContent!==time.title,
      rootSeg48:[rootEndorse, rootReply].every(b=>{const r=b.getBoundingClientRect();return r.width>=48 && r.height>=48;}),
      buttons:[...thread.querySelectorAll('button')].filter(b=>b.checkVisibility()).every(b=>{const r=b.getBoundingClientRect();return r.width>=44 && r.height>=44 && r.left>=0 && r.right<=innerWidth+1;})};
  })()`);
  const close = (a,b)=>Math.abs(a-b)<=1.5;
  const isDesktop = geometry.column;
  const expectedLeft = isDesktop ? geometry.nameLeft : geometry.avatarLeft;
  check(
    close(geometry.body.left, expectedLeft)
      && close(geometry.segment.left + geometry.segmentInset, expectedLeft)
      && close(geometry.group.left, geometry.composer.left)
      && (isDesktop ? close(geometry.group.left, expectedLeft)
        : geometry.group.left - expectedLeft >= 20 && geometry.group.left - expectedLeft <= 28)
      && close(geometry.group.right, geometry.root.right)
      && close(geometry.composer.right, geometry.root.right),
    `${scenario}: #976 reply lane and composer align on the root content column when the thread has room, else in the #616 gutter (${JSON.stringify(geometry)})`
  );
  const rootId = await page.eval("document.querySelector('.vk-discussion-root').id.slice(7)");
  await discussionReplyLane(page, rootId, { replies: 3, pageControl: true, composer: true });
  check(close(geometry.fieldPadLeft, geometry.fieldPadRight) && geometry.separate && geometry.hitTargets && close(geometry.gap, geometry.gapExpected), `${scenario}: symmetrical composer insets, separate 48px actions and #976 20px reply spacing`);
  check(geometry.headingStatic && geometry.segmentOrderOk && geometry.segmentCornersOk, `${scenario}: quiet heading, semantic oldest-first order and #976 text Ưng · Trả lời without a passive fill`);
  check(geometry.quietBlocks && geometry.visibleReasons === 0, `${scenario}: each target has an accessible reason and no passive warning takes space`);
  check(geometry.field && geometry.surface==='rgba(0, 0, 0, 0)' && geometry.rootSeg48 && geometry.buttons,
    `${scenario}: compact native field without an extra card, 48px root segment and >=44px targets`);
  check(geometry.readerAvatar === 44 && geometry.avatars.length > 1 && geometry.avatars.every((avatar, i) =>
    avatar.width === (i === 0 ? 44 : 32) && avatar.height === avatar.width &&
    avatar.radius >= avatar.width / 2 && avatar.stroke === 0 && close(avatar.gap, avatar.expectedGap) &&
    (avatar.timeTop >= avatar.identityBottom - 1
      ? close(avatar.timeLeft, avatar.nameLeft)
      : close(avatar.timeLeft - avatar.bylineRight, avatar.expectedGap))),
  `${scenario}: Reader header and comment circles, shared gap, timestamp track (${JSON.stringify(geometry.avatars)})`);
  check(geometry.bodyDistinct && geometry.time,
    `${scenario}: distinct name/body typography and relative display with absolute accessible time`);
  check(geometry.contrast>=4.5, `${scenario}: resolved body/metadata/field/button contrast >=4.5 (${geometry.contrast.toFixed(2)})`);
  if (width === 390 || width === 360 || width === 1440 || (width === 320 && scale === 200)) {
    const scroll = await page.eval('({x:scrollX,y:scrollY})');
    await page.eval(`document.querySelector('.vk-discussion-reply-composer').scrollIntoView({block:'start'})`);
    const currentTheme = await page.eval('document.documentElement.dataset.theme');
    await page.capture(`discussion-composer-${width}-${scale}-${currentTheme}`, {
      scenario: 'D2T-03-composer',
      requestedScene: { width, height: 900, scale, theme: currentTheme },
      textScaleLane: 'dom-override-geometry-only',
      requiredTargets: ['.vk-discussion-reply-composer', '.vk-feedback-composer'],
      boundary: 'intercepted-provider-contract-fixture-no-persistence',
      geometry,
    });
    await page.eval(`window.scrollTo({left:${scroll.x},top:${scroll.y},behavior:'instant'})`);
  }
}

async function checkDiscussionThemeFrames(page, theme) {
  const minimum = await page.eval(`(async () => {
    const field = document.querySelector('.vk-discussion-reply-composer textarea');
    const surface = field.closest('.vk-feedback-composer__compact');
    const segment = document.querySelector('.vk-discussion-action-segment[data-root="true"]');
    const toggle = segment.querySelector('.vk-ui-toggle__control');
    const reply = segment.querySelector('[id^="reply-to-"]');
    const targets = [[field, surface], [field, surface, '::placeholder'], [toggle, toggle], [reply, reply]];
    const luminance = color => {
      const rgb = color.match(/[0-9.]+/g).slice(0,3).map(Number).map(v => v/255)
        .map(v => v <= 0.04045 ? v/12.92 : ((v+0.055)/1.055)**2.4);
      return rgb[0]*0.2126 + rgb[1]*0.7152 + rgb[2]*0.0722;
    };
    const minima = targets.map(() => Infinity);
    // #976: the field and text actions are unfilled; use the first painted ancestor.
    const paint = el => { for (let n = el; n; n = n.parentElement) { const c = getComputedStyle(n).backgroundColor; if (c !== 'rgba(0, 0, 0, 0)') return c; } return 'rgb(255, 255, 255)'; };
    document.documentElement.dataset.theme = ${JSON.stringify(theme)};
    // Cover the first style update and the full 160 ms token in normal motion.
    const begin = performance.now();
    do {
      targets.forEach(([fg, bg, pseudo], index) => {
        const a = luminance(getComputedStyle(fg, pseudo).color);
        const b = luminance(paint(bg));
        minima[index] = Math.min(minima[index], (Math.max(a,b)+0.05)/(Math.min(a,b)+0.05));
      });
      await new Promise(requestAnimationFrame);
    } while (performance.now() - begin < 200);
    return minima;
  })()`);
  check(minimum.every(ratio => ratio >= 4.5),
    `discussion ${theme}: field text, placeholder, Ưng and Trả lời keep 4.5:1 through the theme change (${minimum.map(ratio => ratio.toFixed(2)).join(', ')})`);
}

async function captureDiscussionMatrix(page, name, anchor, boundary) {
  for (const theme of ['light', 'dark']) {
    if (name === 'contract-fixture-flat') await checkDiscussionThemeFrames(page, theme);
    else await page.eval(`document.documentElement.dataset.theme=${JSON.stringify(theme)}`);
    for (const width of [320, 360, 390, 834, 1024, 1280, 1440]) {
      await page.viewport(width, 900);
      await page.eval(`document.documentElement.style.fontSize=''; document.querySelector(${JSON.stringify(anchor)}).scrollIntoView({block:'start'})`);
      const ov100 = evaluateOverflowReport(await page.eval(buildOverflowInspectionScript({
        containers: ['.vk-discussion-root', '.vk-discussion-thread'],
      })));
      check(ov100.ok && await page.eval(`document.documentElement.scrollWidth<=innerWidth+1 && document.querySelectorAll('.vk-discussion-replies .vk-discussion-replies').length===0`),
        `${name}/${theme}/${width}: reflows without unintended overflow or a third reply tier (${ov100.reasons.join('; ')})`);
      await page.capture(`discussion-${name}-${width}-${theme}`, {
        scenario: 'D2T-03-responsive',
        state: `text100-${theme}`,
        boundary,
        build: BUILD_SHA,
        textScale: 100,
        requestedScene: { width, height: 900, scale: 100, theme },
        textScaleLane: 'dom-override-geometry-only',
        requiredTargets: [anchor],
        overflow: ov100,
      });
      if (name === 'contract-fixture-flat') {
        await discussionR5Geometry(page, width, 100, `${name}/${theme}/${width}`);
        if (width === 390) {
          await page.eval("document.documentElement.style.fontSize='150%'");
          await discussionR5Geometry(page, width, 150, `${name}/${theme}/${width}/150%`);
          await page.eval("document.documentElement.style.fontSize=''");
        }
      }
      if (width <= 390 || width >= 1280) {
        await page.eval(`document.documentElement.style.fontSize='200%'; document.querySelector(${JSON.stringify(anchor)}).scrollIntoView({block:'start'})`);
        const ov200 = evaluateOverflowReport(await page.eval(buildOverflowInspectionScript({
          containers: ['.vk-discussion-root', '.vk-discussion-thread'],
        })));
        check(ov200.ok && await page.eval(`document.documentElement.scrollWidth<=innerWidth+1`),
          `${name}/${theme}/${width}/200%: text reflows without unintended overflow (${ov200.reasons.join('; ')})`);
        if (name === 'contract-fixture-flat') await discussionR5Geometry(page, width, 200, `${name}/${theme}/${width}/200%`);
        await page.capture(`discussion-${name}-${width}-200-${theme}`, {
          scenario: 'D2T-03-large-text',
          state: `text200-${theme}`,
          boundary,
          build: BUILD_SHA,
          textScale: 200,
          requestedScene: { width, height: 900, scale: 200, theme },
          textScaleLane: 'dom-override-geometry-only',
          requiredTargets: [anchor],
          overflow: ov200,
        });
      }
    }
  }
  await page.eval(`document.documentElement.style.fontSize=''; delete document.documentElement.dataset.theme`);
  await page.viewport(1280);
}

async function prepareRestartPhase(page) {
  await page.viewport(1440, 900);
  await page.goto(`${args.base}/desk`);
  await page.waitFor("document.documentElement.dataset.hydrated === 'true' && document.querySelector('#create-draft')", 'restart fixture Desk');
  await page.click('#create-draft');
  await page.waitFor(EDITOR_READY, 'new restart fixture draft');
  await onlyForMe(page);
  await page.typeInBody(BODY);
  await page.waitStatus('saved');
  const workId = await page.eval("location.pathname.split('/').pop()");
  await page.waitFor(TAGS_READY, 'restart fixture tags');
  await page.waitFor("document.querySelector('#editor-panel-content').open", 'restart fixture options');
  await chooseTopicByKeyboard(page, 'Đô thị');
  await page.waitFor("document.querySelector('#work-tags-theme-0')?.textContent.includes('Đô thị')", 'restart fixture active tag selection');
  await page.click('#save');
  await page.waitStatus('saved', 'confirmed restart fixture text');
  await waitTagStatus(page, 'saved', 'confirmed restart fixture tag');
  const saved = await page.draft(workId);
  const tags = await draftTagsOf(page, workId);
  check(saved.version === 1 && saved.title === TITLE && saved.document.source === BODY &&
    tags.themes.map(tag => `${tag.label}:${tag.status}`).join() === 'Đô thị:active',
  'restart fixture text and active tag were persisted in real PostgreSQL');
  await page.reload();
  await page.waitFor(`${EDITOR_READY} && ${TAGS_READY} && document.querySelector('#work-tags-theme-0')`, 'reloaded restart fixture');
  check(await page.body() === BODY && (await chipLabels(page)).join() === 'Đô thị',
    'restart fixture restored text and active tag on a fresh page');
  await writeRestartState(page, workId);
}

async function afterRestartPhase(page) {
  const state = JSON.parse(readFileSync(args.state, 'utf8'));
  console.log('after server restart:');
  await publicFilterRecovery(page, { args, check }, 'đô-thị', 'retired');
  await page.goto(`${args.base}/desk/${state.workId}`);
  await page.waitFor(`${EDITOR_READY} && document.documentElement.dataset.hydrated === 'true'`, 'editor');
  check((await page.body()) === state.text, 'confirmed text survived the restart');
  check((await page.body()).startsWith('# ' + state.title + '\n'), 'title survived the restart');
  check((await page.eval(`document.querySelector('#editor-save-details').textContent`)).includes(`phiên bản ${state.version}`), 'version survived the restart');
  await retiredTagAfterRestart(page, state.workId);

  console.log('unsaved edit after restart keeps live buffer without export:');
  await holdEditorDebounce(page);
  await page.typeInBody(STANZA);
  const current = await page.body();
  check(current === state.text + STANZA, 'unsaved stanza typed after the restart');
  check(!await page.eval(`Boolean(document.querySelector('#export'))`), 'no export button after restart');
  check((await page.status()) === 'unsaved', 'typing after restart marks draft unsaved');
}

function removeChromeProfile(profile) {
  try {
    rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  } catch { /* Cleanup must not replace the browser result. */ }
}

let chrome;
let exitCode = 0;
let activePage;
try {
  mkdirSync(dirname(args.state), { recursive: true });
  chrome = await launchChrome();
  const cdp = new Cdp(chrome.url);
  await cdp.open();
  cdp.listeners.push(message => {
    if (message.method === 'Browser.downloadProgress' && message.params.state !== 'inProgress') {
      const { state, receivedBytes, totalBytes } = message.params;
      console.log(`  ..  browser download: ${state}, ${receivedBytes}/${totalBytes} bytes`);
    }
  });
  const page = await openPage(cdp);
  activePage = page;
  if (args.phase === 'cross-document-only') await searchTagHistoryAcrossDocuments(page, {args, check});
  else if (args.phase === 'discussion-only') await discussionReadingAndWrites(page);
  else if (args.phase === 'host-readiness') {
    const { product } = await cdp.send('Browser.getVersion');
    check(/^(?:Chrome|HeadlessChrome)\/[0-9]+(?:\.[0-9]+){3}$/.test(product), 'Chrome DevTools responds');
    await page.goto('data:text/html,<main>Chrome ready</main>');
    check(await page.eval("document.querySelector('main')?.getBoundingClientRect().height > 0"), 'Chrome renders a document');
  }
  else if (args.phase === 'production-edge') {
    const { productionEdge } = await import('../../../infra/cloudflare/production/browser.mjs');
    await productionEdge(page, { args, check });
  }
  else if (args.phase === 'reader-startup') {
    const { readerStartup } = await import('./reader-startup.mjs');
    await readerStartup(page, {args, check, newPage: () => openPage(cdp)});
  }
  else if (args.phase === 'desk-startup') {
    const { deskStartup } = await import('./desk-startup.mjs');
    await deskStartup(page, {args, check, newPage: () => openPage(cdp)});
  }
  else if (args.phase === 'document-budget') await documentBudget(page, { args, check });
  else if (args.phase === 'reader-document-budget') await readerLongDocumentBudget(page, { args, check, chromePid: chrome.child.pid });
  else if (args.phase === 'reader-intent-cost') await readerIntentCost(page, { args, check });
  else if (args.phase === 'perf-baseline') {
    await webPerfBaseline(page, { args, check });
    await hydrateSplit(page, { args, check });
  }
  else if (args.phase === 'reader-containment') await readerContainment(page, { args, check });
  else if (args.phase === 'reputation') {
    const { reputation } = await import('./reputation-smoke.mjs');
    await reputation(page, { args, check });
  }
  else if (args.phase === 'return-position') await discoveryReturnPosition(page, { args, check });
  else if (args.phase === 'select-chevron') await selectChevron(page);
  else if (args.phase === 'editor-chrome') await editorChrome(page);
  else if (args.phase === 'editor-images') await editorImages(page, { args, check, setEditorScene });
  else if (args.phase === 'editor-images-first-draft') {
    await firstDraftImages(page, { args, check });
    const journey = { args, check, setEditorScene, openPage: () => openPage(cdp) };
    await pictureJourney(page, journey, { name: 'desktop', width: 1280, height: 720, phone: false });
    await pictureJourney(page, journey, { name: 'phone', width: 390, height: 844, phone: true });
  }
  else if (args.phase === 'editor-images-faults') await pictureFaults(page, { args, check });
  else if (args.phase === 'editor-images-read-only') await picturesReadOnly(page, { args, check });
  else if (args.phase === 'editor-images-cost') await pictureCost(page, { args, check });
  else if (args.phase === 'editor-first-draft') await firstDraftFormat(page, { args, check });
  else if (args.phase === 'reader-guest-history') await readerGuestHistory(page, { args, check });
  else if (args.phase === 'main') await mainPhase(page);
  else if (args.phase === 'reader') await readerPhase(page);
  else if (args.phase === 'reader-bundle') {
    await readerRendering(page);
    check(await page.eval(`import('/pkg/vink-editor.js').then(runtime => typeof runtime.createEditor === 'function')`), 'the published editor module loads');
  }
  else if (args.phase === 'reader-tag-guest') await tagRecovery(page, { args, check }, 'anonymous');
  else if (args.phase === 'reader-views') {
    await workViewsE2E(page, { cdp, openPage: (isolated) => openPage(cdp, isolated), args, check });
  }
  else if (args.phase === 'discussion') await discussionPhase(page);
  else if (args.phase === 'comment-format-state') await commentFormatState(page, {args, check});
  else if (args.phase === 'comment-lifecycle') await commentLifecycle(page, {args, check});
  else if (args.phase === 'comment-keyboard-viewport') await commentKeyboardViewport(page, {args, check});
  else if (args.phase === 'appearance-shell') await appearanceShellPhase(page);
  else if (args.phase === 'legal-closed') await legalClosed(page, { args, check });
  else if (args.phase === 'legal-guest') await legalGuest(page, { args, check, textContrast });
  else if (args.phase === 'legal-member') await legalMember(page, { args, check });
  else if (args.phase === 'time-surfaces') {
    await page.viewport(1440, 900);
    await page.send('Emulation.setTimezoneOverride', {timezoneId:'America/Los_Angeles'});
    await page.send('Emulation.setEmulatedMedia', {features:[LIGHT_SYSTEM]});
    await page.send('Page.addScriptToEvaluateOnNewDocument', {source:"Date.now = () => Date.parse('2026-11-28T08:00:00Z')"});
    const gate = new DraftGate(page);
    gate.list = {body:{drafts:[
      {work_id:SAMPLE_WORK,title:'Mùa gió chướng',version:2,updated_at:'2026-11-27T18:30:00Z'},
      {work_id:'88888888-8888-4888-8888-000000000010',title:'Hiên nhà còn nắng',version:1,updated_at:'2026-11-28T07:57:00Z'},
    ]}};
    await gate.enable();
    try {
      await page.goto(args.base+'/desk');
      await page.waitFor("document.querySelectorAll('.vk-draft-row time').length===2 && !document.querySelector('.vk-draft-row time').innerText.includes('UTC')", 'Desk local presentation');
      await page.capture('time-desk',{scenario:'#619',target:'.vk-draft-row time'});
    } finally { await gate.disable(); }
    await notifications(page,{args,check});
  }
  else if (args.phase === 'reader-saved-time') {
    await page.viewport(1440, 900);
    await page.send('Emulation.setTimezoneOverride', {timezoneId:'Asia/Ho_Chi_Minh'});
    await page.send('Emulation.setEmulatedMedia', {features:[LIGHT_SYSTEM]});
    await page.send('Page.addScriptToEvaluateOnNewDocument', {source:"Date.now = () => Date.parse('2026-11-29T00:00:00Z')"});
    await page.goto(args.base + '/w/' + SAMPLE_WORK + '/mau-mua-tren-pho-cu');
    const saved = "document.querySelector('#save-work')";
    await page.waitFor(saved + "?.hasAttribute('aria-pressed') && " + saved + ".getAttribute('aria-busy') !== 'true'", 'fixture membership');
    if (await page.eval(saved + ".getAttribute('aria-pressed') === 'false'")) {
      await page.click('#save-work');
      await page.waitFor(saved + ".getAttribute('aria-pressed') === 'true'", 'saved Reader');
      await page.reload();
    }
    await page.waitFor(saved + "?.getAttribute('aria-pressed') === 'true'", 'saved state after navigation');
    await page.eval("scrollTo(0, 0)");
    await page.capture('reader-saved-time', {scenario:'#619', target:'.vk-work-byline__date'});
    console.log(await page.eval("({label:document.querySelector('.vk-work-byline__date time').innerText,instant:document.querySelector('.vk-work-byline__date time').dateTime,zone:Intl.DateTimeFormat().resolvedOptions().timeZone,now:Date.now()})"));
  }
  else if (args.phase === 'desk') await deskPhase(page);
  else if (args.phase === 'editor') {
    await editorPhase(page);
    await editorLifetime(page, {base: args.base, check, SaveGate, sleep});
    await editorAutosave(page, {base: args.base, check, openPage: () => openPage(cdp), SaveGate, sleep});
  }
  else if (args.phase === 'editor-format') await editorFormatPhase(page);
  else if (args.phase === 'restart-prepare') await prepareRestartPhase(page);
  else if (args.phase === 'public-storage') { /* exercised below, with profile reopen */ }
  else if (args.phase === 'after-restart') await afterRestartPhase(page);
  else if (args.phase === 'endorsement') await endorsementAsReader(page, { args, check, captureMatrix: captureDiscussionMatrix });
  else if (args.phase === 'review-withdrawn') {
    const staffContext = (await cdp.send('Target.createBrowserContext', { disposeOnDetach: true })).browserContextId;
    const enrolling = await openPage(cdp, staffContext);
    const ctx = { args, base: process.env.VINK_PUBLIC_ORIGIN, seen: new Set() };
    const { principal, staff: account } =
      await enterAdmin(enrolling, ctx, 'review-staff@example.test', 'Quản trị kiểm thử');
    execFileSync(process.env.VINK_E2E_APP_BIN, ['admin', 'add', principal, 'verify web O-17'], { env: process.env, stdio: 'pipe' });
    const staff = await openStaffSession(account, ctx);
    await page.send('Page.bringToFront');
    await reviewWithdrawnPage(page, { args, staff, check, openPage: () => openPage(cdp), captureMatrix: captureDiscussionMatrix });
    await markdownReader(page, { args, staff, check, textContrast });
  }
  else if (args.phase === 'auth') await authWeb(page, { args, check, openPage: (isolated) => openPage(cdp, isolated) });
  else if (args.phase === 'notifications' || args.phase === 'notification-time') await notifications(page, { args, check,
    checkBottomNavigation: async (page, route, scene) => {
      await bottomNavigationAnatomy(page, route, scene, true, eligibleBottomRoutes);
      await bottomNavigationAlignment(page, scene, 'Tài khoản', eligibleBottomRoutes);
    },
    checkSafeArea: page => bottomNavigationSafeArea(page, eligibleBottomRoutes),
  });
  else if (args.phase === 'reader-auth-closed') {
    await closedAccountAppearance(page, { args, check });
    await readerAuthClosed(page, { args, check });
  }
  else if (args.phase === 'web-push-startup') await webPushStartup(page, { args, check, openPage: isolated => openPage(cdp, isolated) });
  else if (args.phase === 'sketches') await sketches(page, {args, check});
  else if (args.phase === 'standalone') {
    await sketches(page, {args, check, csr: true});
    await standaloneDiscussionReply(cdp);
    await page.send('Page.bringToFront');
    await legalStandalone(page, { args, check, openPage: (isolated) => openPage(cdp, isolated) });
    await standalone(page, { args, check, openPage: (isolated) => openPage(cdp, isolated) });
    if (args['split-reference']) {
      const results = await measureStandalonePair(page, {
        args, openPage: isolated => openPage(cdp, isolated), reference: args['split-reference'],
      });
      console.log('WASM_SPLIT_PAIR ' + JSON.stringify(results));
    }
  }
  else if (args.phase === 'auth-password') await passwordAuth(page, { args, check, textContrast, openPage: (isolated) => openPage(cdp, isolated) });
  else if (args.phase === 'google-sign-in') await googleSignInChecks(page, { args, check, textContrast, openPage: (isolated) => openPage(cdp, isolated) });
  else if (args.phase === 'account-deletion') await accountDeletion(page, { args, check, openPage: (isolated) => openPage(cdp, isolated) });
  else if (args.phase === 'taxonomy-playground') await taxonomyPlayground(page,args);
  else if (args.phase === 'evaluator-message') await evaluatorMessage(page, args, isolated => openPage(cdp, isolated), textContrast);
  else if (args.phase === 'moderator-review') await moderatorReview(page, { args, check, openPage: (isolated) => openPage(cdp, isolated), textContrast });
  else if (args.phase === 'collections') await collections(page, { args, check, openPage: (isolated) => openPage(cdp, isolated) });
  else if (args.phase === 'publication-author') await publicationAuthor(page, { args, check, openPage: (isolated) => openPage(cdp, isolated), capture: (target, name, evidence) => target.capture(name, evidence) });
  else if (args.phase === 'admin-moderation') await adminModerationPhase(page, { args, check, openPage: (isolated) => openPage(cdp, isolated) });
  else if (args.phase === 'admin-feedback') await adminFeedbackPhase(page, { args, check, openPage: (isolated) => openPage(cdp, isolated) });
  else if (args.phase === 'admin-system') await adminSystemPhase(page, { args, check, openPage: (isolated) => openPage(cdp, isolated) });
  else if (args.phase === 'admin-analytics' || args.phase === 'admin-analytics-off') await adminAnalyticsPhase(page, { args, check, serving: args.phase === 'admin-analytics', openPage: (isolated) => openPage(cdp, isolated) });
  else if (args.phase === 'author-search') await authorSearch(page, {
    args, check, textContrast, openPage: isolated => openPage(cdp, isolated),
  });
  else if (args.phase === 'discovery-corpus') await discoveryCorpus(page, { args, check, textContrast });
  else if (args.phase === 'discovery-chip-geometry') await discoveryChipGeometry(page, { args, check });
  else if (args.phase === 'public-search') await publicReading(page);
  else if (args.phase === 'public-cache') await tracePublicReadLifecycle(page);
  else if (args.phase === 'author-works') await authorWorks(page, {args,check,DraftGate,sleep});
  else if (args.phase === 'desk-pagination') await draftPagination(page, {args, check, DraftGate, sleep});
  else if (args.phase === 'desk-return') await deskReturn(page, {args, check, DraftGate});
  else if (args.phase === 'desk-empty') await deskEmptyState(page, {args,check,DraftGate,textContrast});
  else if (args.phase === 'desk-guest' || args.phase === 'desk-guest-open') await deskGuest(page, {args,check}, args.phase === 'desk-guest-open');
  else if (args.phase === 'desk-empty-context') { await draftDashboard(page); await deskEmptyState(page, {args,check,DraftGate,textContrast}); }
  else if (args.phase === 'timestamp') await timestampPresentation(page);
  else if (args.phase === 'desk-layout') { await draftDashboard(page); await draftR6Hierarchy(page); await timestampPresentation(page); await publicReading(page); }
  else if (args.phase === 'bottom-navigation') await bottomNavigationRegression(page);
  else if (args.phase === 'appearance') await adaptiveShell(page);
  else if (args.phase === 'first-paint') {
    await page.goto(`${args.base}/me`);
    await page.waitFor(`document.documentElement.dataset.hydrated === 'true'`, 'appearance hydration');
    await appearanceFirstPaint(page);
  }
  else throw new Error(`unknown phase ${args.phase}`);
  if (args.phase === 'main' || args.phase === 'public-storage') {
    const state = await publicStorage(page, { args, check, openPage: () => openPage(cdp) });
    const stopped = new Promise(resolve => chrome.child.once('exit', resolve));
    chrome.child.kill(); await stopped;
    Object.assign(chrome, await launchChrome(chrome.profile));
    const reopenedCdp = new Cdp(chrome.url); await reopenedCdp.open();
    const reopened = await openPage(reopenedCdp); activePage = reopened;
    await storageReopened(reopened, args, check, state);
    check(reopened.errors.length === 0, 'reopened storage page has no console errors');
  }
  check(page.errors.length === 0, `no console errors or exceptions${page.errors.length ? `: ${page.errors.join(' | ')}` : ''}`);
  console.log(`browser-smoke: PASS (${args.phase})`);
} catch (error) {
  if (activePage && !['production-edge', 'host-readiness'].includes(args.phase)) {
    try {
      await activePage.capture('failure', { allowIncomplete: true, skipSceneValidation: true, state: 'failure-capture' });
      console.error('browser context:', await activePage.eval(`({ path: location.pathname, readyState: document.readyState, preferences: { ...document.documentElement.dataset }, active: { tag: document.activeElement?.tagName, id: document.activeElement?.id }, selectionLength: getSelection().toString().length, view: document.querySelector('.cm-editor')?.__vinkView, status: document.querySelector('[data-testid=save-status]')?.dataset.status, wasmPerf: performance.getEntriesByType('resource').filter(e => e.name.includes('/pkg/')).map(e => ({ name: e.name.split('/').pop(), dur: Math.round(e.duration), status: e.responseStatus, size: e.transferSize })), errors: ${JSON.stringify(activePage.errors)} })`));
    } catch { /* Preserve the original failure if the page itself crashed. */ }
  }
  console.error(`browser-smoke: FAIL ${error.message}`);
  exitCode = 1;
} finally {
  if (chrome) {
    // Chrome may still be writing its profile. Wait for the owned process before removal.
    const exited = chrome.child.exitCode !== null || chrome.child.signalCode !== null
      ? null : new Promise((resolve) => chrome.child.once('exit', resolve));
    chrome.child.kill();
    await Promise.race([exited, sleep(5000)]);
    removeChromeProfile(chrome.profile);
  }
}
process.exit(exitCode);
