import { chooseAppearance } from './appearance-menu.mjs';
import { confirmTwice, checkPending } from './confirm-dialog.mjs';
import { ledger, burst } from './profile-wake.mjs';
import { publicHeadMatrix } from './public-head.mjs';
import { splitJourney } from './web-split-performance.mjs';
// Product Web and v1 Collections across separate native sessions; direct visibility without review (#1201).
import { execFileSync } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { inflateSync } from 'node:zlib';
import { captureRequest, holdAnswer } from './auth-browser-network.mjs';
import { APPEARANCE_SETTLED, checkTabs } from './visual-evidence.mjs';
import { requestBytes } from './protobuf-request.mjs';
import { EDITOR_READY, fill, HYDRATED, openSettings } from './auth-smoke.mjs';
import { saveDraft } from './editor-panel.mjs';
import { replaceHeading } from './document.mjs';
import { openStaffSession } from './staff-session.mjs';
import { enter, enterAdmin } from './publication-author-smoke.mjs';

const OWN = '/api/v1/me/collections';
const QUEUE = '/api/v1/staff/moderation/collection-metadata';
const DESK = '/desk/collections';
const HIDDEN = 'Bản nháp không xuất hiện công khai';
const FIRST = 'Ánh đèn đầu ngõ';
const LAST = 'Buổi sớm ngoài hiên';
const NAME = 'Những ngã rẽ có mưa';
const CANDIDATE = 'Chữ mới công khai — ỹ ỷ ữ ợ';
const UI_CONTEXT = '[data-testid="collection-reader-context"]';
const MEMBER = '.vk-collections__member-title';
const contextHref = (work, id) => `/w/${work}?collection=${id}`;
const firstHref = (work, id) => '/w/' + work + '/anh-den-dau-ngo' + (id ? '?collection=' + id : '');
const detailHref = (id) => `/collections/${id}/nhung-nga-re-co-mua`;

async function request(page, path, { method = 'GET', body, principal, key } = {}) {
  const init = { method, cache: 'no-store', headers: {} };
  if (body !== undefined) {
    init.headers['content-type'] = 'application/json';
    init.body = JSON.stringify(body);
  }
  if (principal) init.headers['x-vink-expected-principal'] = principal;
  if (key) init.headers['idempotency-key'] = key;
  if (page.fetch) {
    const response = await page.fetch(path, init);
    return { status: response.status, cache: response.headers.get('cache-control'), etag: response.headers.get('etag'), body: await response.json().catch(() => null) };
  }
  return page.eval(`fetch(${JSON.stringify(path)}, ${JSON.stringify(init)}).then(async r => ({
    status:r.status, cache:r.headers.get('cache-control'), etag:r.headers.get('etag'),
    body:await r.json().catch(() => null)
  }))`);
}

async function accepted(page, path, init, expected = 200) {
  const result = await request(page, path, init);
  if (result.status !== expected) throw new Error(`${init?.method ?? 'GET'} ${path}: expected ${expected}, received ${result.status} ${result.body?.error?.code ?? ''}`);
  return result.body;
}

async function draft(page, title) {
  const created = await accepted(page, '/api/v1/drafts', { method: 'POST', body: {work_id: crypto.randomUUID(), document: {format: 'markdown', source: 'Mưa'}} }, 201);
  const saved = await accepted(page, '/api/v1/drafts/' + created.work_id, {
    method: 'PUT', body: { expected_version: created.version, document:{format:'markdown',source:'# '+title+'\n\nĐây là nội dung mẫu đi qua quyền đọc thật.'} },
  });
  return { id: created.work_id, version: saved.version };
}

async function publish(author, admin, work, form) {
  const tagsPath = `/api/v1/drafts/${work.id}/tags`;
  const tags = await accepted(author, tagsPath);
  const saved = await accepted(author, tagsPath, { method: 'PUT', body: { expected_version:tags.version, form, themes:[] } });
  const path = `/api/v1/works/${work.id}`;
  const state = await accepted(author, path + '/publication/state');
  const revision = await accepted(author, path + '/snapshots', {
    method: 'POST', body: {
      command_key:randomUUID(), expected_draft_version:work.version, expected_metadata_version:saved.version,
    },
  }, 201);
  await accepted(author, path + '/publication/request-public', { method:'POST', body:{
    command_key:randomUUID(), expected_generation:state.generation, revision_id:revision.revision_id,
  } });
  const queue = await accepted(admin, '/api/v1/staff/moderation/works/queue');
  const item = queue.find(item => item.revision_id === revision.revision_id);
  if (!item) throw new Error('Test publication revision is missing from the real human queue');
  const review = `/api/v1/staff/moderation/works/cases/${item.id}`;
  const claim = await accepted(admin, review + '/claim', { method:'POST', body:{ expected_version:item.version } });
  await accepted(admin, review + '/conclude', { method:'POST', body:{
    expected_version:claim.version, verdict:'approved', reason:'Verdict thử nghiệm #696 dành cho tác phẩm fixture',
  } });
}

function buttonExpression(label) {
  return `[...document.querySelectorAll('main button')].find(b => (b.getAttribute('aria-label') ?? b.innerText).trim() === ${JSON.stringify(label)} && b.checkVisibility() && !b.disabled && b.getAttribute('aria-disabled') !== 'true')`;
}

async function targetButton(page, label) {
  const button = buttonExpression(label);
  await page.waitFor(button, label);
  await page.eval(`(() => {
    document.querySelector('[data-collection-e2e]')?.removeAttribute('data-collection-e2e');
    (${button}).dataset.collectionE2e = 'action';
  })()`);
  return '[data-collection-e2e="action"]';
}

async function choose(page, label) {
  await page.click(await targetButton(page, label));
}

// #986: the message the App just confirmed, and where it sits.
async function snackbar(page) {
  return page.eval(`(() => {
    const bar = document.querySelector('.vk-collections--desk > .vk-ui-snackbar-host > .vk-ui-snackbar');
    if (!bar) return null;
    const box = bar.getBoundingClientRect();
    const column = document.querySelector('.vk-collections--desk').getBoundingClientRect();
    const nav = [...document.querySelectorAll('.vk-ui-bottom-nav')].find(el => el.checkVisibility());
    const active = document.activeElement?.closest('.vk-collections--desk') ? document.activeElement.getBoundingClientRect() : null;
    return { text: bar.querySelector('.vk-ui-snackbar__text')?.innerText,
      gap: (nav ? nav.getBoundingClientRect().top : innerHeight) - box.bottom, nav: !!nav,
      rem: parseFloat(getComputedStyle(document.documentElement).fontSize),
      centred: Math.abs((box.left + box.right) / 2 - (column.left + column.right) / 2) < 2,
      clear: !active || active.bottom <= box.top + 0.5 || active.top >= box.bottom - 0.5 || active.right <= box.left || active.left >= box.right };
  })()`);
}

async function expectSnackbar(page, text, check) {
  await page.waitFor(`document.querySelector('.vk-collections--desk .vk-ui-snackbar__text')?.innerText === ${JSON.stringify(text)}`, '#986 ' + text);
  await page.eval('new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
  const bar = await snackbar(page);
  const expectedGap = bar ? bar.rem * (bar.nav ? 1 : 1.5) : 0;
  check(bar && bar.text === text && bar.centred && bar.clear && Math.abs(bar.gap - expectedGap) <= 1,
    `#986 “${text}” sits ${bar?.nav ? '1rem above the bottom bar' : '1.5rem from the bottom'}, centred on the column, clear of focus (${JSON.stringify(bar)})`);
}

async function openCollection(page, name) {
  await page.waitFor(`[...document.querySelectorAll('.vk-collections__choice strong')].some(el =>
    el.checkVisibility() && el.innerText === ${JSON.stringify(name)})`, 'owner list link');
  const id = await page.eval(`[...document.querySelectorAll('.vk-collections__choice strong')].find(el =>
    el.checkVisibility() && el.innerText === ${JSON.stringify(name)}).closest('a').id`);
  const tone = await page.eval(`(() => { const mark = document.querySelector('#${id} > .vk-ui-avatar');
    return mark?.dataset.kind === 'collection' && mark.getAttribute('aria-hidden') === 'true'
      && Math.round(mark.getBoundingClientRect().width) === 52
      && Math.round(mark.getBoundingClientRect().height) === 68
      && mark.parentElement.getBoundingClientRect().height >= 100 ? mark.dataset.tone : null; })()`);
  if (!tone) throw new Error('#983 owner row has no decorative 52 × 68 cover');
  await page.click('#' + id);
  await page.waitFor(`document.querySelector('#edit-collection-heading')?.innerText === ${JSON.stringify(name)}`, 'owner detail');
  await page.waitFor(`(() => { const mark = document.querySelector('.vk-collections__mark > .vk-ui-avatar');
    return mark?.dataset.kind === 'collection' && mark.dataset.tone === ${JSON.stringify(tone)}
      && mark.getAttribute('aria-hidden') === 'true' && Math.round(mark.getBoundingClientRect().width) === 40; })()`,
    '#983 owner header keeps the row tone in a 40px collection mark');
}

// #990 (CHOICE-C): ⋮ Tùy chọn tuyển tập opens an anchored Menu on its first item, placed
// against ⋮ inside the viewport. Returns one line per item: label, then [disabled] and [danger]
// marks; — is the separator.
const OPTIONS = '#collection-options';
const OPTIONS_TRIGGER = '#collection-options-trigger';
async function openCollectionOptions(page) {
  await page.waitFor(`document.querySelector('${OPTIONS_TRIGGER}')?.checkVisibility()`, '#990 ⋮ Tùy chọn tuyển tập');
  // A viewport change closes the menu on the next frame's resize event: let it land first.
  await page.eval('new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)))');
  if (await page.eval(`document.querySelector('${OPTIONS_TRIGGER}').getAttribute('aria-expanded') !== 'true'`)) {
    await page.click(OPTIONS_TRIGGER);
  }
  await page.waitFor(`document.querySelector('${OPTIONS_TRIGGER}').getAttribute('aria-expanded') === 'true'
    && document.querySelector('${OPTIONS}')?.hasAttribute('data-placed')
    && document.activeElement === document.querySelector('${OPTIONS} [role=menuitem]')`,
    '#990 Tùy chọn opens its menu on the first item');
  const menu = await page.eval(`(() => {
    const t = document.querySelector('${OPTIONS_TRIGGER}'), list = document.querySelector('${OPTIONS}');
    const a = t.getBoundingClientRect(), m = list.getBoundingClientRect();
    const nav = [...document.querySelectorAll('.vk-ui-bottom-nav')].find(el => el.checkVisibility());
    const bottom = nav ? nav.getBoundingClientRect().top : innerHeight;
    const touching = list.dataset.side === 'above' ? Math.abs(m.bottom + 4 - a.top) <= 1.5 : Math.abs(m.top - 4 - a.bottom) <= 1.5;
    const items = [...list.children].map(el => el.getAttribute('role') === 'separator' ? '—'
      : el.innerText.trim() + (el.getAttribute('aria-disabled') === 'true' ? ' [disabled]' : '')
        + (el.dataset.tone === 'danger' ? ' [danger]' : ''));
    // #1019 (M4): every item leads with an icon so labels line up; delete is the trash.
    const icons = [...list.querySelectorAll('[role=menuitem]')].map(el => el.querySelector('.vk-ui-menu__icon svg[aria-hidden=true]')?.dataset.icon);
    const iconed = icons.every(Boolean) && icons.at(-1) === 'delete-outline';
    return {ok:touching && iconed && m.left >= 7.5 && m.right <= document.documentElement.clientWidth - 7.5 && m.top >= 7.5
      && m.bottom <= bottom - 7.5 && t.getAttribute('aria-haspopup') === 'menu' && t.getAttribute('aria-controls') === 'collection-options'
      && [...list.querySelectorAll('[role=menuitem]')].every(el => el.getBoundingClientRect().height >= 44),
      items, icons, trigger:[a.top, a.bottom, a.right], list:[m.top, m.bottom, m.left, m.right]};
  })()`);
  if (!menu.ok) throw Error('#990/#1019 options menu placement or icons ' + JSON.stringify(menu));
  return menu.items;
}

// #990 AC-01: the items, their order, disabled state and tone for one audience.
async function verifyOptions(page, expected, state, check, close = true) {
  const items = await openCollectionOptions(page);
  check(items.join(' | ') === expected.join(' | '), `#990 Tùy chọn ${state}: ${items.join(' | ')}`);
  if (close) {
    await page.key('Escape');
    await page.waitFor(`document.activeElement?.id === 'collection-options-trigger'
      && document.querySelector('${OPTIONS_TRIGGER}').getAttribute('aria-expanded') === 'false'`,
      '#990 Escape closes Tùy chọn and returns focus to ⋮');
  }
}

const OPTION_DELETE = 'Xóa tuyển tập… [danger]';
const DELETE = '#collection-delete-dialog';

// #989 (CHOICE-C): the anchored menu of one member row, open on its first item and placed
// against its ⋮, below it or flipped above, inside the viewport and above a bottom bar.
async function openMemberActions(page, title) {
  const label = 'Thao tác · ' + title;
  const trigger = await targetButton(page, label);
  // A viewport change closes the menu on the next frame's resize event: let it land first.
  await page.eval('new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)))');
  if (await page.eval(`document.querySelector('${trigger}').getAttribute('aria-expanded') !== 'true'`)) {
    await page.click(trigger);
  }
  await page.waitFor(`(() => { const t = ${buttonExpression(label)};
    const list = t && document.getElementById(t.getAttribute('aria-controls'));
    return t.getAttribute('aria-expanded') === 'true' && list?.hasAttribute('data-placed') && list.contains(document.activeElement); })()`,
    '#989 the member menu opens on its first item');
  const placed = await page.eval(`(() => {
    const t = ${buttonExpression(label)}, list = document.getElementById(t.getAttribute('aria-controls'));
    const a = t.getBoundingClientRect(), m = list.getBoundingClientRect();
    const nav = [...document.querySelectorAll('.vk-ui-bottom-nav')].find(el => el.checkVisibility());
    const bottom = nav ? nav.getBoundingClientRect().top : innerHeight;
    const side = list.dataset.side;
    const touching = side === 'above' ? Math.abs(m.bottom + 4 - a.top) <= 1.5 : Math.abs(m.top - 4 - a.bottom) <= 1.5;
    const roomBelow = bottom - a.bottom - 12;
    return {ok:touching && m.left >= 7.5 && m.right <= document.documentElement.clientWidth - 7.5 && m.top >= 7.5
      && m.bottom <= bottom - 7.5 && (side === 'above') === (m.height > roomBelow && a.top - 12 > roomBelow),
      side, trigger:[a.top, a.bottom, a.right], list:[m.top, m.bottom, m.left, m.right], bottom};
  })()`);
  if (!placed.ok) throw Error('#989 member menu placement ' + JSON.stringify(placed));
  return placed;
}

const memberItem = (id, label) =>
  `[...document.querySelectorAll('#collection-menu-${id} [role=menuitem]')].find(item => item.innerText.trim() === ${JSON.stringify(label)})`;

// #988 (CHOICE-E): the add dialog and its rows.
const ADD = '#collection-add-works';
const PICK_ROWS = `[...document.querySelectorAll('${ADD} .vk-collections__pick')]`;
const PICK_TITLES = `${PICK_ROWS}.map(row => row.querySelector('.vk-collections__pick-title').innerText)`;

async function openAddWorks(page) {
  await choose(page, 'Thêm tác phẩm');
  await page.waitFor(`document.querySelector('${ADD}')?.open && document.activeElement?.id === 'collection-add-works-title'`,
    '#988 Thêm tác phẩm opens the add dialog at its title');
}

async function addDialogClosed(page, how) {
  await page.waitFor(`!document.querySelector('${ADD}')?.open && document.activeElement?.id === 'collection-open-picker'`,
    `#988 ${how} closes the add dialog and returns focus to Thêm tác phẩm`);
}

// Widths, themes and text sizes for the open dialog with addable rows: no sideways scroll,
// 44px targets, AA text and 3:1 icons, a bottom sheet below 760px.
async function verifyAddDialog(page, check) {
  const original = await page.eval('({width:innerWidth, height:innerHeight, size:document.documentElement.style.fontSize})');
  try {
    for (const width of [320, 390, 1280]) {
      await page.viewport(width, 844);
      for (const theme of ['light', 'dark']) {
        await page.send('Emulation.setEmulatedMedia', {features:[
          {name:'prefers-color-scheme', value:theme}, {name:'prefers-reduced-motion', value:'reduce'},
        ]});
        for (const scale of [100, 200]) {
          await page.eval(`document.documentElement.style.fontSize = '${scale}%'`);
          // The tonal icon transitions both ink and surface on a theme change.
          await page.waitFor(`innerWidth === ${width} && parseFloat(getComputedStyle(document.documentElement).fontSize) === ${scale * .16}
            && matchMedia('(prefers-color-scheme: ${theme})').matches && ${APPEARANCE_SETTLED}`,
            'add dialog viewport, root text scale and settled theme colors');
          const m = await page.eval(`(() => {
            const dialog = document.querySelector('${ADD}');
            const box = dialog.getBoundingClientRect();
            const lum = color => color.match(/[0-9.]+/g).slice(0,3).map(Number).map(n => n/255)
              .map(n => n <= .04045 ? n/12.92 : ((n+.055)/1.055)**2.4)
              .reduce((sum, v, i) => sum + v*[.2126,.7152,.0722][i], 0);
            const ratio = (ink, surface) => {
              const [dark, light] = [lum(ink), lum(surface)].sort((a,b) => a-b);
              return (light+.05)/(dark+.05);
            };
            const surface = getComputedStyle(dialog).backgroundColor;
            const plus = document.querySelector('${ADD} .vk-collections__pick .vk-ui-icon-button');
            const buttons = [...dialog.querySelectorAll('button')].filter(el => el.checkVisibility());
            return {
              fits: dialog.scrollWidth <= dialog.clientWidth + 1 && box.left >= -1 && box.right <= document.documentElement.clientWidth + 1,
              targets: buttons.every(el => { const r = el.getBoundingClientRect(); return r.width >= 44 && r.height >= 44; }),
              sheet: ${width} < 760 ? Math.abs(box.bottom - document.documentElement.clientHeight) <= 1 && box.width >= document.documentElement.clientWidth - 1 : box.bottom < document.documentElement.clientHeight - 1,
              title: ratio(getComputedStyle(document.querySelector('${ADD} .vk-collections__pick-title')).color, surface),
              label: ratio(getComputedStyle(document.querySelector('#collection-add-list-label')).color, surface),
              plus: ratio(getComputedStyle(plus).color, getComputedStyle(plus).backgroundColor),
            };
          })()`);
          if (!m.fits || !m.targets || !m.sheet || !(m.title >= 4.5) || !(m.label >= 4.5) || !(m.plus >= 3)) {
            throw Error('#988 add dialog ' + JSON.stringify({width, theme, scale, m}));
          }
        }
      }
    }
    check(true, '#988 the add dialog fits 320/390/1280 × light/dark × 100/200% with 44px targets, AA text, 3:1 add icons and a bottom sheet below 760px');
  } finally {
    await page.eval(`document.documentElement.style.fontSize = ${JSON.stringify(original.size)}`);
    await page.send('Emulation.setEmulatedMedia', {features:[]});
    await page.viewport(original.width, original.height);
  }
}

async function verifyCreateHeader(page, check) {
  const original = await page.eval('({width:innerWidth, height:innerHeight, size:document.documentElement.style.fontSize})');
  const lightGeometry = new Map();
  const ax = await page.send('Accessibility.getFullAXTree');
  check(ax.nodes.filter(n => n.role?.value === 'button' && n.name?.value === 'Tạo tuyển tập').length === 1,
    'owner has one named create action in the accessibility tree');
  await page.eval("document.querySelector('.vk-collections--desk .vk-ui-back-link').focus()");
  await page.key('Tab');
  check(await page.eval("document.activeElement?.id === 'new-collection' && document.activeElement.matches(':focus-visible')"),
    'Tab from Back reaches the visible create action');
  try {
    for (const width of [320, 390, 834, 1280]) {
      await page.viewport(width, 900);
      for (const theme of ['light', 'dark']) {
        await page.send('Emulation.setEmulatedMedia', {features:[
          {name:'prefers-color-scheme', value:theme}, {name:'prefers-reduced-motion', value:'reduce'},
        ]});
        for (const scale of [100, 150, 200]) {
          await page.eval(`document.documentElement.style.fontSize = ${JSON.stringify(scale === 100 ? '' : scale+'%')};
            document.querySelector('.vk-collections__owner-heading').scrollIntoView({block:'center'});
            new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)))`);
          // Chrome may apply rem-dependent layout a frame after the root font changes.
          await page.waitFor(`(() => {
            const header = document.querySelector('.vk-collections__owner-heading');
            const gap = header.querySelector('button').getBoundingClientRect().left -
              header.querySelector('h1').getBoundingClientRect().right;
            return innerWidth === ${width} && parseFloat(getComputedStyle(document.documentElement).fontSize) === ${16*scale/100}
              && Math.abs(gap - parseFloat(getComputedStyle(header).columnGap)) <= 1
              && matchMedia('(prefers-color-scheme: ${theme})').matches;
          })()`, 'requested owner viewport, theme and text layout');
          await page.capture(`collections-cta-${width}-${theme}-${scale}`, {
            scenario:'collections-owner-cta', boundary:'Product Web owner via Desk; App/Identity/PostgreSQL',
            textScale:scale, textScaleLane:scale===100?'default-100':'dom-override-geometry-only',
            requiredTargets:['#desk-collections-title','#new-collection'],
          });
          const metrics = await page.eval(`(() => {
            const header = document.querySelector('.vk-collections__owner-heading');
            const title = header.querySelector('h1'), btn = header.querySelector('#new-collection');
            const label = btn.querySelector('.vk-ui-button__label'), icon = btn.querySelector('svg');
            const row = header.getBoundingClientRect(), t = title.getBoundingClientRect(), b = btn.getBoundingClientRect();
            const range = document.createRange();
            range.selectNodeContents(label);
            const lines = [...range.getClientRects()];
            return {edge:row.right-b.right, gap:b.left-t.right, centerDelta:Math.abs((b.top+b.bottom-t.top-t.bottom)/2),
              hit:Math.min(b.width,b.height), font:parseFloat(getComputedStyle(document.documentElement).fontSize),
              fits:document.documentElement.scrollWidth <= innerWidth+1 && b.bottom <= innerHeight && b.top >= 0 &&
                title.scrollWidth <= title.clientWidth+1 && lines.length > 0 && lines.every(r =>
                  r.left >= b.left-1 && r.right <= b.right+1 && r.top >= b.top-1 && r.bottom <= b.bottom+1),
              leading:icon.dataset.icon === 'add' && icon.getBoundingClientRect().right <= lines[0].left+1,
              tonal:btn.classList.contains('vk-ui-button--tonal'), focus:document.activeElement === btn};
          })()`);
          if (Math.abs(metrics.edge)>1 || metrics.gap<0 || metrics.centerDelta>1 || metrics.hit<44 ||
              metrics.font!==16*scale/100 || !metrics.fits || !metrics.leading || !metrics.tonal || !metrics.focus) {
            throw Error('owner create header '+JSON.stringify({width,theme,scale,metrics}));
          }
          const key = width + '/' + scale;
          if (theme === 'light') {
            lightGeometry.set(key, metrics);
          } else {
            const light = lightGeometry.get(key);
            check(Math.abs(metrics.hit-light.hit)<=1 && Math.abs(metrics.gap-light.gap)<=1,
              'create header preserves geometry across themes at '+key+' '+JSON.stringify({light, dark:metrics}));
          }
          console.log('Collections CTA', JSON.stringify({width,theme,scale,...metrics}));
        }
      }
    }
  } finally {
    await page.eval(`document.documentElement.style.fontSize = ${JSON.stringify(original.size)}`);
    await page.send('Emulation.setEmulatedMedia',{features:[]});
    await page.viewport(original.width,original.height);
  }
}

async function verifyEmptyDetail(page, check) {
  const original = await page.eval('({width:innerWidth, height:innerHeight, size:document.documentElement.style.fontSize})');
  await page.eval("document.getElementById('collection-index-back').focus()");
  await page.key('Tab');
  await page.waitFor("document.activeElement?.id === 'collection-edit-button' && document.activeElement.matches(':focus-visible')",
    'Tab reaches the detail edit control with visible focus');
  try {
    for (const width of [320, 390, 834, 1280]) {
      await page.viewport(width, 900);
      for (const theme of ['light', 'dark']) {
        await page.send('Emulation.setEmulatedMedia', {features:[
          {name:'prefers-color-scheme', value:theme}, {name:'prefers-reduced-motion', value:'reduce'},
        ]});
        for (const scale of [100, 150, 200]) {
          await page.eval(`document.documentElement.style.fontSize = '${scale}%'`);
          await page.waitFor(`innerWidth === ${width} && parseFloat(getComputedStyle(document.documentElement).fontSize) === ${scale * .16}`,
            'detail viewport and root text scale');
          const measurement = await page.eval(`(() => {
            const controls = [...document.querySelectorAll('.vk-collections__detail button')].filter(el => el.checkVisibility());
            const heading = document.querySelector('#edit-collection-heading').getBoundingClientRect();
            const tools = document.querySelector('.vk-collections__detail-tools').getBoundingClientRect();
            const lum = color => color.match(/[0-9.]+/g).slice(0,3).map(Number).map(n => n/255)
              .map(n => n <= .04045 ? n/12.92 : ((n+.055)/1.055)**2.4)
              .reduce((sum, v, i) => sum + v*[.2126,.7152,.0722][i], 0);
            const ratio = (ink, surface) => {
              const [dark, light] = [lum(ink), lum(surface)].sort((a,b) => a-b);
              return (light+.05)/(dark+.05);
            };
            const status = document.querySelector('.vk-collections__detail-status');
            const surface = getComputedStyle(document.body).backgroundColor;
            const edit = getComputedStyle(document.querySelector('#collection-edit-button'));
            const add = getComputedStyle(document.querySelector('#collection-open-picker'));
            return {fits:document.documentElement.scrollWidth <= innerWidth+1 && heading.right <= tools.left+1,
              targets:controls.every(el => { const {x,right,width,height} = el.getBoundingClientRect();
                return width >= 44 && height >= 44 && x >= -1 && right <= innerWidth+1; }),
              textContrast:ratio(getComputedStyle(status).color, surface),
              iconContrast:ratio(edit.color, surface), focusContrast:ratio(edit.outlineColor, surface),
              actionContrast:ratio(add.color,add.backgroundColor)};
          })()`);
          if (!measurement.fits || !measurement.targets || !(measurement.textContrast >= 4.5) ||
              !(measurement.actionContrast >= 4.5) || !(measurement.iconContrast >= 3) || !(measurement.focusContrast >= 3)) {
            throw Error('collection empty detail ' + JSON.stringify({width, theme, scale, measurement}));
          }
        }
      }
    }
    check(true, 'empty detail fits all 24 width/theme/text combinations with 44px controls, AA text contrast and 3:1 icon and focus contrast');
  } finally {
    await page.eval(`document.documentElement.style.fontSize = ${JSON.stringify(original.size)}`);
    await page.send('Emulation.setEmulatedMedia', {features:[]});
    await page.viewport(original.width, original.height);
  }
}

// 8-bit RGB/RGBA, non-interlaced PNG as Chrome's captureScreenshot writes it.
function pngPixels(png) {
  let at = 8, width = 0, height = 0, channels = 0;
  const data = [];
  while (at < png.length) {
    const size = png.readUInt32BE(at), type = png.toString('ascii', at + 4, at + 8);
    const body = png.subarray(at + 8, at + 8 + size);
    if (type === 'IHDR') {
      width = body.readUInt32BE(0); height = body.readUInt32BE(4);
      if (body[8] !== 8 || body[12] !== 0 || ![2, 6].includes(body[9])) throw Error('unsupported PNG ' + JSON.stringify([...body]));
      channels = body[9] === 6 ? 4 : 3;
    } else if (type === 'IDAT') data.push(body);
    at += 12 + size;
  }
  const raw = inflateSync(Buffer.concat(data)), stride = width * channels;
  const out = Buffer.alloc(height * stride);
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (stride + 1)], line = raw.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1));
    for (let i = 0; i < stride; i++) {
      const a = i >= channels ? out[y * stride + i - channels] : 0, b = y ? out[(y - 1) * stride + i] : 0;
      const c = i >= channels && y ? out[(y - 1) * stride + i - channels] : 0;
      const p = a + b - c, [pa, pb, pc] = [Math.abs(p - a), Math.abs(p - b), Math.abs(p - c)];
      const predictor = [0, a, b, (a + b) >> 1, pa <= pb && pa <= pc ? a : pb <= pc ? b : c][filter];
      out[y * stride + i] = (line[i] + predictor) & 255;
    }
  }
  return { width, height, channels, pixels: out };
}

// #984: the review captures painted “Tuyển tập” in the dark theme's on-surface ink
// (240,231,248) on the light page (239,232,246) right after a dark → light switch, while every
// computed style was correct. Computed colour alone cannot see that, so read the painted pixels
// of the title's text box after each switch in both directions.
async function verifyTitleInk(page, check, state) {
  const original = await page.eval('({ width: innerWidth, height: innerHeight })');
  const titleSelector = state === 'creating' ? '#collection-create-title' : '#desk-collections-title';
  const expectedTitle = state === 'creating' ? 'Tạo tuyển tập' : 'Tuyển tập';
  try {
    for (const width of [320, 390, 1280]) {
      await page.viewport(width, 900);
      for (const theme of ['dark', 'light']) {
        await page.send('Emulation.setEmulatedMedia', {features:[
          {name:'prefers-color-scheme', value:theme}, {name:'prefers-reduced-motion', value:'reduce'},
        ]});
        const box = await page.eval(`(async () => {
          const title = document.querySelector('${titleSelector}');
          if (!title?.checkVisibility()) return null;
          title.scrollIntoView({block:'center'});
          await new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)));
          const range = document.createRange();
          range.selectNodeContents(title);
          const r = range.getBoundingClientRect();
          const parse = value => value.match(/[0-9.]+/g).slice(0, 3).map(Number);
          return {x:r.x, y:r.y, width:r.width, height:r.height, text:title.innerText.trim(),
            ink:parse(getComputedStyle(title).color), page:parse(getComputedStyle(title.closest('dialog') ?? document.body).backgroundColor),
            dark:matchMedia('(prefers-color-scheme: dark)').matches,
            titles:[...document.querySelectorAll('main h1')].filter(el => el.checkVisibility()).length};
        })()`);
        const where = `${state} ${width}px ${theme}`;
        if (!box || box.text !== expectedTitle || box.titles !== 1 || box.width < 1 || box.dark !== (theme === 'dark')) {
          throw Error('#984 title missing at ' + where + ' ' + JSON.stringify(box));
        }
        const { data } = await page.send('Page.captureScreenshot', {format:'png', captureBeyondViewport:false,
          clip:{x:box.x, y:box.y, width:box.width, height:box.height, scale:1}});
        const { width: w, height: h, channels, pixels } = pngPixels(Buffer.from(data, 'base64'));
        const near = (i, rgb, limit) => Math.hypot(pixels[i] - rgb[0], pixels[i + 1] - rgb[1], pixels[i + 2] - rgb[2]) <= limit;
        let ink = 0;
        for (let i = 0; i < w * h * channels; i += channels) if (near(i, box.ink, 40)) ink++;
        const lum = rgb => rgb.map(n => n / 255).map(n => n <= .04045 ? n / 12.92 : ((n + .055) / 1.055) ** 2.4)
          .reduce((sum, v, i) => sum + v * [.2126, .7152, .0722][i], 0);
        const [low, high] = [lum(box.ink), lum(box.page)].sort((a, b) => a - b);
        const contrast = (high + .05) / (low + .05);
        // Glyph strokes of a 22–28px title cover well over 3% of their text box.
        if (contrast < 4.5 || ink < w * h * .03) {
          const diagnosis = await page.eval(`(async () => {
            const title = document.querySelector('${titleSelector}');
            const chain = () => { const out = []; for (let el = title; el; el = el.parentElement) out.push(el.tagName + ' ' + getComputedStyle(el).color); return out; };
            const animations = () => document.getAnimations().map(a => ({kind:a.constructor.name, property:a.transitionProperty ?? a.animationName,
              target:a.effect?.target?.tagName + '#' + (a.effect?.target?.id ?? '') + '.' + String(a.effect?.target?.className ?? '').slice(0, 40),
              state:a.playState, time:a.currentTime})).slice(0, 12);
            const first = {chain:chain(), animations:animations()};
            await new Promise(done => setTimeout(done, 1000));
            await new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)));
            return {first, later:{chain:chain(), animations:animations()}};
          })()`);
          throw Error('#984 title ink does not match the theme at ' + where + ' ' + JSON.stringify({...box, contrast, inkPixels:ink, area:w * h, diagnosis}));
        }
      }
    }
    check(true, `#984 Tuyển tập title is painted in the theme ink at 320/390/1280 × dark→light→dark (${state})`);
  } finally {
    await page.send('Emulation.setEmulatedMedia', {features:[]});
    await page.viewport(original.width, original.height);
  }
}

async function captureCollectionRegion(page, name, anchor, prepare) {
  const original = await page.eval('({ width: innerWidth, height: innerHeight })');
  for (const width of [390, 1280]) {
    await page.viewport(width, 900);
    for (const theme of ['light', 'dark']) {
      await page.send('Emulation.setEmulatedMedia', {features:[
        {name:'prefers-color-scheme', value:theme},
        {name:'prefers-reduced-motion', value:'reduce'},
      ]});
      await page.eval(`document.querySelector(${JSON.stringify(anchor)}).scrollIntoView({block:'start'});`
        + 'new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)))');
      if (prepare) await prepare();
      if (name === 'read-error') {
        const measurement = await page.eval(`(() => {
          const target = [...document.querySelectorAll('main button')].find(el => el.innerText.trim() === 'Thử lại');
          const style = getComputedStyle(target);
          const lum = color => color.match(/[0-9.]+/g).slice(0,3).map(Number).map(n => n/255)
            .map(n => n <= .04045 ? n/12.92 : ((n+.055)/1.055)**2.4)
            .reduce((sum, v, i) => sum + v*[.2126,.7152,.0722][i], 0);
          const values = [lum(style.color),lum(style.backgroundColor)].sort((a,b) => a-b);
          return {ratio:(values[1]+.05)/(values[0]+.05), glyph:target.querySelector('svg')?.dataset.icon,
            count:[...document.querySelectorAll('main h1')].filter(el => el.checkVisibility()).length,
            back:document.querySelector('main .vk-ui-back-link svg')?.dataset.icon,
            add:document.querySelector('#new-collection svg')?.dataset.icon};
        })()`);
        if (measurement.ratio < 4.5 || measurement.glyph !== 'refresh' || measurement.add !== 'add' ||
            measurement.back !== 'arrow-back' || measurement.count !== 1) {
          throw Error('owner recovery ' + JSON.stringify(measurement));
        }
        console.log('Collections recovery', width, theme, JSON.stringify(measurement));
      }
      await page.capture(`collections-${name}-${width}-${theme}`, {
        scenario:'collections-' + name, boundary:'Product Web, App, Identity and scratch PostgreSQL',
      });
    }
  }
  await page.send('Emulation.setEmulatedMedia', {features:[]});
  await page.viewport(original.width, original.height);
}

// Exercise native input, history and touch paths while the real owner form is mounted.
async function verifyCreateDismissal(page, check) {
  const name = '#new-collection-name';
  const draftName = 'Bên hiên mưa – chữ Việt'.normalize('NFD');
  const original = await page.eval('({width:innerWidth,height:innerHeight})');
  const writes = captureRequest(page, 'POST', OWN);
  const keep = async how => {
    await page.waitFor("document.querySelector('#collection-discard')?.matches(':modal')", how + ' asks before discarding');
    await choose(page, 'Tiếp tục nhập');
    await page.waitFor(`location.pathname === '${DESK}' && document.querySelector('#collection-create')?.matches(':modal')
      && !document.querySelector('#collection-discard').open && document.querySelector('${name}').value === ${JSON.stringify(draftName)}`,
      how + ' preserves decomposed Vietnamese and stays on the owner list');
  };
  try {
    await page.eval(`(() => {
      const field = document.querySelector('${name}');
      field.focus();
      field.dispatchEvent(new CompositionEvent('compositionstart', {bubbles:true}));
      field.value = ${JSON.stringify(draftName)};
      field.dispatchEvent(new InputEvent('input', {bubbles:true, isComposing:true}));
      field.form.requestSubmit();
    })()`);
    await page.eval(`document.querySelector('${name}').dispatchEvent(new CompositionEvent('compositionend', {bubbles:true}))`);
    await page.click('#collection-create-close');
    await keep('X');
    await page.viewport(1280, 900);
    for (const type of ['mousePressed', 'mouseReleased']) {
      await page.send('Input.dispatchMouseEvent', {type, button:'left', clickCount:1, x:2, y:2});
    }
    await keep('backdrop');
    await page.viewport(390, 844);
    await page.send('Emulation.setTouchEmulationEnabled', {enabled:true, maxTouchPoints:1});
    try {
      await swipeSheet(page, '#collection-create-title');
      await keep('swipe');
    } finally {
      await page.send('Emulation.setTouchEmulationEnabled', {enabled:false});
    }
    await page.eval('history.back()');
    await keep('Back');
    check(writes.count() === 0, 'composition and canceled dismissals send no create command');
    // Submit a value rejected by the real App while the UTF-8 byte budget still fits.
    const invalid = draftName + '\0';
    await page.eval(`(() => {
      const field = document.querySelector('${name}');
      field.value = ${JSON.stringify(invalid)};
      field.dispatchEvent(new InputEvent('input', {bubbles:true}));
    })()`);
    await choose(page, 'Tạo');
    await page.waitFor(`[...document.querySelectorAll('#collection-create [role=alert]')].some(alert => alert.innerText.includes('Tên tuyển tập chưa hợp lệ'))
      && document.querySelector('${name}').getAttribute('aria-invalid') === 'true'
      && document.querySelector('#new-collection-description').getAttribute('aria-invalid') !== 'true'
      && !document.querySelector('${name}').readOnly && document.querySelector('${name}').value === ${JSON.stringify(invalid)}`,
      'validation failure marks the name field and keeps the rejected text editable in the open dialog');
    check(writes.count() === 1, 'only the explicit creation attempt reached the App');
  } finally {
    writes.close();
    await page.viewport(original.width, original.height);
  }
}

async function swipeSheet(page, title) {
  const start = await page.eval(`(() => { const r = document.querySelector('${title}').getBoundingClientRect();
    return {x:r.x + 20, y:r.y + r.height / 2}; })()`);
  await page.send('Input.dispatchTouchEvent', {type:'touchStart', touchPoints:[start]});
  for (const dy of [30, 60, 100, 140]) {
    await page.send('Input.dispatchTouchEvent', {type:'touchMove', touchPoints:[{x:start.x, y:start.y + dy}]});
  }
  await page.send('Input.dispatchTouchEvent', {type:'touchEnd', touchPoints:[]});
}

async function metadataLayouts(page, check, prefix) {
  const original = await page.eval(`({width:innerWidth, height:innerHeight,
    font:document.documentElement.style.fontSize, theme:document.documentElement.dataset.theme ?? null})`);
  const name = `#${prefix}-name`, description = `#${prefix}-description`;
  for (const width of [320, 390, 834, 1440]) for (const theme of ['light', 'dark']) for (const scale of [100, 200]) {
    await page.viewport(width, 900);
    const fields = await page.eval(`(async () => {
      const root = document.documentElement;
      root.dataset.theme = ${JSON.stringify(theme)};
      root.style.fontSize = '${scale}%';
      await document.fonts.ready;
      await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
      return [${JSON.stringify(name)}, ${JSON.stringify(description)}].map(selector => {
        const field = document.querySelector(selector);
        const frame = field.form.getBoundingClientRect();
        const bounds = field.getBoundingClientRect();
        const label = field.labels[0]?.getBoundingClientRect();
        const dialog = field.closest('dialog');
        const sheet = dialog?.getBoundingClientRect();
        const placement = !dialog || (dialog.matches(':modal') && (innerWidth < 760
          ? Math.abs(sheet.bottom - innerHeight) <= 1 : Math.abs(sheet.left - (innerWidth - sheet.right)) <= 1));
        return {height: bounds.height,
          fits: placement && label?.bottom <= bounds.top + 1 && bounds.left >= frame.left && bounds.right <= frame.right &&
            root.scrollWidth <= root.clientWidth + 1};
      });
    })()`);
    check(fields.every(field => field.fits && field.height >= 44),
      `#921 ${prefix} metadata fits at ${width}px ${theme} ${scale}% ${JSON.stringify(fields)}`);
    await page.eval(`document.querySelector(${JSON.stringify(name)}).scrollIntoView({block:'center'});`);
    await page.capture(`${prefix}-metadata-${width}-${theme}-${scale}`, {textScale: scale, requiredTargets: [name]});
  }
  await page.viewport(original.width, original.height);
  await page.eval(`document.documentElement.style.fontSize = ${JSON.stringify(original.font)};
    ${original.theme ? 'document.documentElement.dataset.theme = ' + JSON.stringify(original.theme) : 'delete document.documentElement.dataset.theme'}`);
}

async function assertReader(page, path, expected, excluded) {
  await page.goto(path);
  await page.waitFor(expected, 'authorized Reader projection');
  if (excluded) await page.waitFor(`!document.body.innerText.includes(${JSON.stringify(excluded)})`, 'excluded content');
}

async function documentAt(base, path) {
  const reply = await fetch(base + path, { cache:'no-store' });
  return { status:reply.status, cache:reply.headers.get('cache-control'), html:await reply.text() };
}

function wasmTiming(page) {
  return page.eval(`performance.getEntriesByType('resource')
    .filter(entry => new URL(entry.name).pathname.endsWith('.wasm'))
    .map(entry => ({ bytes:entry.encodedBodySize, transferBytes:entry.transferSize, durationMs:Math.round(entry.duration) }))`);
}

async function checkOwnerTitleBatch(author, { base, owner, work, check }) {
  const name = 'Tuyển tập kiểm tra tựa đề theo lô';
  const receipt = await accepted(author, OWN, { method:'POST', principal:owner, key:randomUUID(),
    body:{ name, description:null } }, 201);
  const path = OWN + '/' + receipt.collection_id;
  const add = id => accepted(author, path + '/commands', { method:'POST', principal:owner, key:randomUUID(),
    body:{ command:'add', work_id:id } });
  await add(work.id);

  const reads = [];
  const record = (event) => {
    if (event.sessionId !== author.sessionId || event.method !== 'Network.requestWillBeSent') return;
    const { request } = event.params;
    const pathname = new URL(request.url).pathname;
    if (request.method === 'GET' && (pathname === path || pathname.startsWith('/api/v1/drafts/'))) {
      reads.push(pathname);
    }
  };
  const open = async (expected, total) => {
    await author.goto(base + DESK);
    reads.length = 0;
    await author.waitFor(`[...document.querySelectorAll('.vk-collections__choice')].some(row =>
      row.querySelector('strong')?.innerText === ${JSON.stringify(name)}
      && row.querySelector('.vk-collections__description')?.innerText === '${total} tác phẩm')`,
      'the owner list shows the work count for an absent description');
    await openCollection(author, name);
    await author.waitFor(`[...document.querySelectorAll('${MEMBER}')].map(row => row.innerText).join() ===
      ${JSON.stringify(expected.join())}`, 'the authorized detail renders all visible titles');
    check(reads.length === 1 && reads[0] === path,
      `owner detail at ${expected.length} visible rows makes one GET and zero per-work draft GETs`);
  };

  author.cdp.listeners.push(record);
  try {
    await open([HIDDEN], 1);

    // Save through the actual editor, then verify the owner detail projects the
    // new title when reopened. This also exercises draft save/return navigation.
    const title = 'Tựa đề riêng lưu từ Editor — Những cơn mưa rất muộn trên con đường về phố cũ'.normalize('NFD');
    await author.goto(base + '/desk/' + work.id);
    await author.waitFor(EDITOR_READY, 'real editor opens the collection member draft');
    const before = await accepted(author, '/api/v1/drafts/' + work.id);
    await replaceHeading(author, title);
    const paragraph = '\n\nKhổ thử được giữ nguyên.';
    await author.typeInBody(paragraph);
    await saveDraft(author);
    await author.waitStatus('saved');
    const saved = await accepted(author, '/api/v1/drafts/' + work.id);
    check(saved.version > before.version && saved.title === title.normalize('NFC') &&
      saved.document.source === before.document.source.replace(/^# .*/, '# '+title) + paragraph,
      'Editor saves the new Vietnamese title and exact paragraph to the real App');
    await author.click('#back-to-desk');
    await author.waitFor("location.pathname === '/desk'", 'saved Editor returns to Bàn viết');

    const more = [];
    for (let index = 0; index < 12; index++) {
      const member = `Mục trong lô số ${index + 1}`;
      more.push(member);
      await add((await draft(author, member)).id);
    }
    await open([saved.title, ...more.slice(0, 11)], 1 + more.length);
    // #988: twelve recent works, then “Xem thêm” continues the same list from its cursor.
    await openAddWorks(author);
    await author.waitFor(`${PICK_ROWS}.length === 12 && !!document.querySelector('#collection-add-more')`,
      '#988 the first dialog page holds twelve recent works and offers Xem thêm');
    const firstPage = await author.eval(PICK_TITLES);
    check(firstPage.join() === [...more].reverse().join(), '#988 Gần đây starts with the newest works: ' + JSON.stringify(firstPage));
    await choose(author, 'Xem thêm');
    await author.waitFor(`${PICK_ROWS}.length === 15 && !document.querySelector('#collection-add-more')`, '#988 Xem thêm appends the last page');
    const pages = await author.eval(`(() => {
      const rows = ${PICK_ROWS};
      return { titles: ${PICK_TITLES}, focus: rows.indexOf(document.activeElement?.closest('.vk-collections__pick')),
        states: rows.slice(0, 12).every(row => row.querySelector('.vk-collections__pick-state')?.innerText.trim() === 'Đã có trong tuyển tập') };
    })()`);
    check(pages.titles.slice(0, 12).join() === firstPage.join() && new Set(pages.titles).size === 15 && pages.focus === 12 && pages.states,
      '#988 the appended page keeps the loaded rows, focus moves to its first row and members read Đã có trong tuyển tập ' + JSON.stringify(pages));
    await author.eval("document.querySelector('#collection-add-works-title').focus()");
    await author.key('Escape');
    await addDialogClosed(author, 'Escape after paging');
    await author.viewport(320, 850);
    await author.eval("document.documentElement.style.fontSize='200%'");
    // The App stores NFC titles. Exercise decomposed glyph layout on the same rendered row.
    await author.eval(`document.querySelector('${MEMBER}').textContent = ${JSON.stringify(title)}`);
    await author.eval(`document.querySelector('${MEMBER}').scrollIntoView({block:'start'});`
      + 'new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)))');
    check(await author.eval(`(() => {
      const el = document.querySelector('${MEMBER}'), box = el.getBoundingClientRect();
      return document.documentElement.scrollWidth <= innerWidth + 1 && box.left >= 0 &&
        box.top >= -1 && box.top < innerHeight / 2 && box.right <= innerWidth + 1 &&
        box.width >= el.closest('li').clientWidth * .8 && el.scrollHeight <= el.clientHeight + 1;
    })()`), 'long NFD member reflows without clipping on the narrowest large-text lane');
    await author.capture('collections-long-nfd-320-200', {scenario:'collections-owner-stress',
      boundary:'real owner row with equivalent NFD label injected for geometry',textScaleLane:'dom-override-geometry-only',textScale:200});
    await author.eval(`document.querySelector('${MEMBER}').textContent = ${JSON.stringify(saved.title)}`);
    await author.eval("document.documentElement.style.removeProperty('font-size')");

    await choose(author, 'Trang tác phẩm sau');
    await author.waitFor(`[...document.querySelectorAll('${MEMBER}')].map(row => row.innerText).join() ===
      ${JSON.stringify(more[11])}`, 'thirteenth member renders from the same owner response');
    check(reads.length === 1, 'moving to the second owner page issues no title or detail GET');
    await openMemberActions(author, more[11]);
    await choose(author, 'Lên');
    await author.waitFor(`document.querySelectorAll('${MEMBER}').length === 12 && [...document.querySelectorAll('${MEMBER}')].at(-1).innerText === ${JSON.stringify(more[11])}`, 'cross-page move follows the confirmed member onto the first page');
    await author.waitFor(`document.activeElement?.getAttribute('aria-label') === ${JSON.stringify('Thao tác · ' + more[11])}`, 'cross-page focus returns to the same work');
  } finally {
    author.cdp.listeners = author.cdp.listeners.filter(listener => listener !== record);
  }
}

// #990 (CHOICE-D): Xóa tuyển tập… opens an alert Dialog that names what goes and what stays.
// Hủy takes the focus, Escape and Hủy return it to ⋮, nothing dismisses it while the App answers,
// and a lost answer keeps it open to retry the same intent.
async function verifyDelete(page, { id, check }) {
  const openDelete = async () => {
    await openCollectionOptions(page);
    await choose(page, 'Xóa tuyển tập…');
    await page.waitFor(`document.querySelector('${DELETE}')?.open && document.activeElement?.id === 'collection-cancel-delete'`,
      '#990 Xóa tuyển tập… opens the delete Dialog on Hủy');
  };
  const closed = how => page.waitFor(`!document.querySelector('${DELETE}')?.open && document.activeElement?.id === 'collection-options-trigger'`,
    `#990 ${how} closes the delete Dialog and returns focus to ⋮ Tùy chọn`);
  await verifyOptions(page, ['Chuyển sang Công khai', '—', OPTION_DELETE], 'while private', check);
  await openDelete();
  const anatomy = await page.eval(`(() => {
    const dialog = document.querySelector('${DELETE}');
    const actions = [...dialog.querySelectorAll('.vk-ui-dialog__actions button')];
    return {role:dialog.getAttribute('role'), title:dialog.querySelector('.vk-ui-dialog__title').innerText,
      scope:document.getElementById(dialog.getAttribute('aria-describedby'))?.innerText,
      actions:actions.map(b => b.innerText.trim() + ':' + [...b.classList].find(c => c.startsWith('vk-ui-button--'))),
      targets:actions.every(b => { const r = b.getBoundingClientRect(); return r.width >= 44 && r.height >= 44; }),
      icon:(() => {
        const tile = dialog.querySelector('.vk-ui-dialog__icon'), title = dialog.querySelector('.vk-ui-dialog__title');
        if (!tile) return null;
        const r = tile.getBoundingClientRect(), t = title.getBoundingClientRect();
        return {glyph:tile.querySelector('svg')?.dataset.icon, tone:tile.dataset.tone, hidden:tile.getAttribute('aria-hidden'),
          above:r.bottom <= t.top + 0.5, size:[Math.round(r.width), Math.round(r.height)],
          paint:[getComputedStyle(tile).backgroundColor, getComputedStyle(tile).color]};
      })(),
      quiet:!dialog.querySelector('.vk-ui-dialog__content')?.checkVisibility()};
  })()`);
  check(anatomy.role === 'alertdialog' && anatomy.title === `Xóa “${CANDIDATE}”?`
    && anatomy.scope === 'Tuyển tập và thứ tự bị xóa. 2 tác phẩm vẫn còn trên Bàn viết.'
    && anatomy.actions.join() === 'Hủy:vk-ui-button--text,Xóa tuyển tập:vk-ui-button--danger' && anatomy.targets && anatomy.quiet
    && anatomy.icon?.glyph === 'delete-outline' && anatomy.icon.tone === 'danger' && anatomy.icon.hidden === 'true'
    && anatomy.icon.above && anatomy.icon.size.join() === '44,44' && anatomy.icon.paint[0] !== anatomy.icon.paint[1],
    '#990/#1019 the alert Dialog shows the decorative trash tile above Xóa “<tên>”?, says the order goes and the 2 works stay, then Hủy (text) and Xóa tuyển tập (error fill): '
    + JSON.stringify(anatomy));
  await captureCollectionRegion(page, 'owner-delete-r4', '#collection-delete-dialog-title');
  {
    const original = await page.eval('({width:innerWidth, height:innerHeight, size:document.documentElement.style.fontSize})');
    try {
      for (const width of [320, 390]) {
        await page.viewport(width, 700);
        for (const scale of [100, 200]) {
          await page.eval(`document.documentElement.style.fontSize = '${scale}%'`);
          await page.waitFor(`innerWidth === ${width} && parseFloat(getComputedStyle(document.documentElement).fontSize) === ${scale * .16}`,
            'delete Dialog viewport and root text scale');
          const fit = await page.eval(`(() => {
            const dialog = document.querySelector('${DELETE}'), box = dialog.getBoundingClientRect();
            const buttons = [...dialog.querySelectorAll('.vk-ui-dialog__actions button')].map(b => b.getBoundingClientRect());
            return {ok:box.left >= 0 && box.right <= document.documentElement.clientWidth + 0.5 && dialog.scrollWidth <= dialog.clientWidth + 1
              && buttons.every(r => r.left >= box.left - 0.5 && r.right <= box.right + 0.5 && r.height >= 44 && r.width >= 44),
              box:[box.left, box.right], view:document.documentElement.clientWidth};
          })()`);
          if (!fit.ok) throw Error('#990 delete Dialog reflow ' + JSON.stringify({ width, scale, fit }));
        }
      }
      check(true, '#990 the delete Dialog fits 320 and 390 CSS px at 100% and 200% text with 44px actions');
    } finally {
      await page.eval(`document.documentElement.style.fontSize = ${JSON.stringify(original.size)}`);
      await page.viewport(original.width, original.height);
    }
  }
  await page.waitFor("document.activeElement?.id === 'collection-cancel-delete'", '#990 Hủy keeps the focus through the layout checks');
  await page.key('Escape');
  await closed('Escape');
  await openDelete();
  await choose(page, 'Hủy');
  await closed('Hủy');

  const path = OWN + '/' + id + '/commands';
  const intents = [];
  const record = (event) => {
    if (event.sessionId !== page.sessionId || event.method !== 'Network.requestWillBeSent') return;
    const { request } = event.params;
    if (new URL(request.url).pathname !== path || request.method !== 'POST') return;
    const key = Object.entries(request.headers).find(([name]) => name.toLowerCase() === 'idempotency-key')?.[1];
    intents.push({ key, payload:requestBytes(request)?.toString('base64') });
  };
  page.cdp.listeners.push(record);
  try {
    await openDelete();
    const lost = await holdAnswer(page, 'POST', path);
    await confirmTwice(page, 'collection-delete-dialog', check);
    check(await lost.held() === 200, '#990 the App commits the delete before CDP drops its answer');
    check(await page.eval(`document.querySelector('${DELETE}').open
      && ['#collection-cancel-delete', '#collection-confirm-delete'].every(id => document.querySelector(id).getAttribute('aria-disabled') === 'true')
      && document.querySelector('[data-testid=collection-delete-status]')?.innerText.includes('Đang xóa')`),
      '#990 while the App answers, Hủy and Xóa tuyển tập are locked and the Dialog says Đang xóa…');
    await checkPending(page, 'collection-delete-dialog', check);
    await lost.finish(true);
    await page.waitFor(`document.querySelector('${DELETE}').open
      && document.querySelector('[data-testid=collection-delete-status] [role=alert]')?.innerText.startsWith('Chưa xác nhận')
      && !!document.querySelector('#collection-delete-retry')
      && document.querySelector('#collection-confirm-delete').getAttribute('aria-disabled') === 'true'`,
      '#990 a lost answer keeps the Dialog open with its error and Thử lại thao tác');
    check(intents.length === 1, '#990 one delete reached the App before the retry');
    await page.click('#collection-delete-retry');
    await page.waitFor("!location.search && document.activeElement?.id === 'desk-collections-title' && document.querySelector('main').innerText.includes('Bạn chưa có tuyển tập.')",
      '#990 the confirmed delete returns to the refreshed index and focuses its title');
    check(intents.length === 2 && Boolean(intents[0].key && intents[0].payload)
      && intents[0].key === intents[1].key && intents[0].payload === intents[1].payload,
      '#990 retry repeats the exact delete key and payload');
    check(await page.eval(`!document.querySelector('${DELETE}') && !document.querySelector('#collection-settings')`),
      '#990 the Dialog leaves with the detail and no inline options region remains');
  } finally {
    page.cdp.listeners = page.cdp.listeners.filter(item => item !== record);
  }
}

async function seatAdmin(principal, account, ctx) {
  execFileSync(process.env.VINK_E2E_APP_BIN, ['admin', 'add', principal, 'verify web #696 test-only admin'], { env:process.env, stdio:'pipe' });
  const staff = await openStaffSession(account, ctx);
  const automation = await accepted(staff, '/api/v1/staff/moderation/automation');
  if (automation.mode !== 'paused') {
    await accepted(staff, '/api/v1/staff/moderation/automation/mode', { method:'POST', body:{
      expected_version:automation.version, mode:'paused', reason:'verify web #696 test verdicts only',
    } });
  }
  return staff;
}

export async function collections(author, { args, check, openPage }) {
  const base = args.base;
  const csr = process.env.VINK_PRODUCT_CSR;
  const ctx = { args, base, seen:new Set() };
  const isolated = async () => openPage((await author.cdp.send('Target.createBrowserContext', { disposeOnDetach:false })).browserContextId);
  const adminProduct = await isolated();
  const guest = await isolated();
  const standalone = await isolated();
  await author.send('Network.setCacheDisabled', { cacheDisabled:true });
  await standalone.send('Network.setCacheDisabled', { cacheDisabled:true });
  const owner = await enter(author, ctx, 'collections-owner@example.test', 'Tác giả tuyển tập');
  const firstHydrateWasm = await wasmTiming(author);
  await author.send('Network.setCacheDisabled', { cacheDisabled:false });
  const { principal: reviewer, staff: adminAccount } =
    await enterAdmin(adminProduct, ctx, 'collections-moderator@example.test', 'Người duyệt thử nghiệm');
  const admin = await seatAdmin(reviewer, adminAccount, ctx);
  const ownHandle = await accepted(author, '/api/v1/me/handle');
  const handle = ownHandle.setup_complete ? ownHandle.handle : (await accepted(author, '/api/v1/me/handle', {
    method:'POST', body:{ principal_id:owner, command_id:randomUUID(), expected_version:ownHandle.version, intent:'setup', handle:'tap-viet-thu' },
  })).handle;
  const formTag = (await accepted(author, '/api/v1/tags')).tags.find(tag => tag.label === 'Tản văn');
  const form = formTag.tag_id;
  const first = await draft(author, FIRST);
  const hidden = await draft(author, HIDDEN);
  const last = await draft(author, LAST);
  await publish(author, admin, first, form);
  await publish(author, admin, last, form);

  await author.goto(base + '/desk');
  await author.waitFor(`${HYDRATED} && document.querySelector('a[href="${DESK}"]')`, 'real Bàn viết collection entry');
  check(await author.eval(`!!document.querySelector('a#desk-collections[href="${DESK}"]:not([target]):not([rel])')`),
    'the collection LinkButton keeps the caller ID and a native same-tab address');
  await author.checkNewTabs('#desk-collections', base + DESK);
  await author.click('#desk-collections');
  await author.waitFor("document.querySelector('#new-collection')", 'regular click enters collections');
  await author.eval('history.back()');
  await author.waitFor("location.pathname === '/desk' && document.querySelector('#desk-collections')", 'native Back returns to Desk');
  const initialRead = await holdAnswer(author, 'GET', OWN);
  await author.click(`a[href="${DESK}"]`);
  check(await initialRead.held() === 200, 'the authorized owner list responds before the test drops its first answer');
  await author.waitFor("document.querySelector('.vk-pending-list [data-shown=true] .vk-ui-skeleton--row')?.checkVisibility()", 'initial owner read exposes its gated loading indicator');
  await captureCollectionRegion(author, 'owner-loading', '#desk-collections-title');
  await initialRead.finish(true);
  await author.waitFor(buttonExpression('Thử lại'), 'recoverable read error on entering from Bàn viết');
  await captureCollectionRegion(author, 'read-error', '#desk-collections-title');
  const retryRead = await holdAnswer(author, 'GET', OWN);
  let retryCount = 0;
  const countRetry = event => {
    if (event.sessionId === author.sessionId && event.method === 'Network.requestWillBeSent' &&
        event.params.request.method === 'GET' && new URL(event.params.request.url).pathname === OWN) retryCount++;
  };
  author.cdp.listeners.push(countRetry);
  try {
    await author.eval(`(() => { const retry = ${buttonExpression('Thử lại')}; retry.click(); retry.click(); })()`);
    check(await retryRead.held() === 200, 'the recovery GET reaches the real App');
    await choose(author, 'Tạo tuyển tập');
    await author.waitFor("!document.querySelector('#new-collection')?.checkVisibility() && document.querySelector('#new-collection-name')",
      '#985 opening create form hides the header button');
    await fill(author, '#new-collection-name', 'Tên đang nhập');
    await retryRead.finish(false, true);
    await author.waitFor("!document.querySelector('main').innerText.includes('Không tải được tuyển tập') && !document.querySelector('main').innerText.includes('Đang tải danh sách')", 'real read recovers while create form stays open');
    check(await author.eval("!document.querySelector('main').innerText.includes('Bạn chưa có tuyển tập.')"),
      '#985 open create form replaces the empty state');
    check(retryCount === 1 && await author.eval("document.activeElement?.id === 'new-collection-name'"),
      'two retry clicks issue one GET and its completion preserves focus in the form');
  } finally {
    author.cdp.listeners = author.cdp.listeners.filter(item => item !== countRetry);
  }
  check(await author.eval("document.querySelector('#new-collection-name')?.value === 'Tên đang nhập'"), 'read retry retains the expanded form and its value');
  await author.key('Escape');
  await author.waitFor("document.querySelector('#collection-discard')?.open", 'Escape protects unfinished text');
  await choose(author, 'Tiếp tục nhập');
  await author.waitFor("document.activeElement?.id === 'new-collection-name' && document.activeElement.value === 'Tên đang nhập'", 'discard cancellation restores the name and focus');
  await verifyCreateDismissal(author, check);
  await choose(author, 'Hủy');
  const discardWrites = captureRequest(author, 'POST', OWN);
  await author.eval(`window.discardCount = 0;
    document.getElementById('collection-create').addEventListener('close', () => window.discardCount++)`);
  await confirmTwice(author, 'collection-discard', check);
  await author.waitFor("document.querySelector('main').innerText.includes('Bạn chưa có tuyển tập.') && document.activeElement?.id === 'new-collection'",
    '#985 cancel restores the empty state and returns focus to the header create button');
  await author.waitFor('window.discardCount === 1', 'the create dialog closes once');
  check(discardWrites.count() === 0, 'discard is local and never creates a collection');
  discardWrites.close();
  check(await author.eval("!!document.querySelector('svg[data-illustration=collections][aria-hidden=true]')"),
    'the empty collection index reuses the decorative stack of books');
  await captureCollectionRegion(author, 'empty', '#desk-collections-title');
  await verifyTitleInk(author, check, 'empty');
  await verifyCreateHeader(author, check);
  await author.key('Enter');
  await author.waitFor("!document.querySelector('#new-collection')?.checkVisibility() && document.querySelector('#new-collection-name') && !document.querySelector('main').innerText.includes('Bạn chưa có tuyển tập.')",
    '#985 keyboard opens the create form, hides the header button and replaces the empty state');
  await verifyTitleInk(author, check, 'creating');
  check(await author.eval("document.activeElement?.id === 'new-collection-name'"), '#984 title checks leave focus in the create form');
  check(await author.eval(`(() => {
    const form = document.querySelector('#new-collection-name')?.form;
    const buttons = form ? [...form.querySelectorAll('button')] : [];
    return buttons.length === 2
      && buttons[1].classList.contains('vk-ui-button--filled') && buttons[1].innerText.trim() === 'Tạo'
      && buttons[1].getAttribute('aria-disabled') === 'true'
      && form.closest('dialog')?.open && form.querySelector('input').getAttribute('aria-required') === 'true'
      && form.querySelector('.vk-ui-field__required')?.innerText.trim() === '*'
      && buttons[0].classList.contains('vk-ui-button--text') && buttons[0].innerText.trim() === 'Hủy';
  })()`), '#985 create form has one Filled submit and one Text cancel button');
  await fill(author, '#new-collection-name', NAME);
  await fill(author, '#new-collection-description', 'Một nhóm tản văn về những buổi mưa ở phố.');
  await captureCollectionRegion(author, 'create', '#new-collection-name');
  await metadataLayouts(author, check, 'new-collection');
  const lost = await holdAnswer(author, 'POST', OWN);
  await choose(author, 'Tạo');
  check(await lost.held() === 201, 'the actual App commits the create before the simulated lost response');
  check(await author.eval(`!document.querySelector('#new-collection')?.checkVisibility()
    && ['#new-collection-name', '#new-collection-description'].every(selector => {
      const field = document.querySelector(selector);
      return field?.readOnly && !field.disabled;
    })
    && [...document.querySelector('#new-collection-name').form.querySelectorAll('button')].every(button => button.getAttribute('aria-disabled') === 'true')`),
    '#985 create form inputs and actions are locked while the commit reply is pending');
  await lost.finish(true);
  await author.waitFor("document.querySelector('#collection-retry-write')?.checkVisibility()", 'lost create response offers reconciliation');
  await author.key('Escape');
  check(await author.eval(`document.querySelector('#collection-create').open && !document.querySelector('#collection-discard').open
    && document.querySelector('#new-collection-name').value === ${JSON.stringify(NAME)}`), 'uncertain create stays locked with the original text');
  await choose(author, 'Thử lại thao tác');
  await author.waitFor("document.querySelector('[data-testid=collection-audience]')?.innerText === 'Chỉ mình tôi'", 'private default after idempotent retry');
  await expectSnackbar(author, 'Đã tạo tuyển tập', check);
  const saved = await accepted(author, OWN);
  check(saved.items.length === 1 && saved.items[0].name === NAME && saved.items[0].member_count === 0, 'the real receipt retry leaves one private collection');
  const id = saved.items[0].collection_id;
  const publicApi = '/api/v1/collections/' + id;
  check((await documentAt(base, detailHref(id))).status === 404, 'private SSR detail is missing');
  check((await request(adminProduct, OWN + '/' + id)).status === 404, 'a second authenticated principal cannot read the owner detail');
  check((await request(adminProduct, '/api/v1/author/works', { principal:owner })).status === 403, 'the picker refuses a crossed confirmed principal');
  const ownerHtml = await author.eval(`fetch('${DESK}', {cache:'no-store'}).then(async reply => ({
    cache:reply.headers.get('cache-control'), html:await reply.text()
  }))`);
  check(ownerHtml.cache === 'no-store' && !ownerHtml.html.includes(NAME) && !ownerHtml.html.includes(id), 'private workbench HTML carries no owner data');

  const ownerHref = DESK + '?bo=' + id;
  const ownerRow = '#collection-row-' + id;
  await author.waitFor("document.querySelector('#collection-open-picker')?.getAttribute('aria-disabled') !== 'true'", 'detail is ready for actions');
  check(await author.eval(`location.pathname + location.search === ${JSON.stringify(ownerHref)}
    && [...document.querySelectorAll('main h1')].filter(el => el.checkVisibility()).length === 1
    && !document.querySelector('#new-collection')?.checkVisibility()
    && !document.querySelector('#edit-collection-name') && !document.querySelector('#collection-settings')
    && !document.querySelector('${DELETE}')?.open && !!(${buttonExpression('Thêm tác phẩm')})`),
    'empty detail has one heading and one main action; management is closed and there is no inline options region');
  await verifyEmptyDetail(author, check);
  await author.waitFor("!document.querySelector('.vk-ui-snackbar')", 'the acknowledged create message expires');
  await captureCollectionRegion(author, 'owner-empty-detail', '#edit-collection-heading');
  await choose(author, 'Về Tuyển tập');
  await author.waitFor(`!location.search && document.activeElement?.matches('${ownerRow}')`, 'in-app Back restores the same list row');
  check(await author.eval(`document.querySelector('${ownerRow} .vk-collections__description')?.textContent === 'Một nhóm tản văn về những buổi mưa ở phố.'`),
    'description takes precedence over the zero count');
  await choose(author, 'Tạo tuyển tập');
  await author.waitFor("document.querySelector('#collection-create')?.matches(':modal') && document.activeElement?.id === 'new-collection-name'", 'existing list is behind the modal');
  await author.key('Escape');
  await author.waitFor("!document.querySelector('#collection-create').open && !document.querySelector('#collection-discard').open", 'empty create closes without a discard prompt');
  await verifyTitleInk(author, check, 'with a collection');
  await author.eval('history.forward()');
  await author.waitFor(`location.search === '?bo=${id}' && document.activeElement?.id === 'edit-collection-heading'`,
    'Forward restores the detail and heading');
  await author.eval('history.back()');
  await author.waitFor(`!location.search && document.activeElement?.matches('${ownerRow}')`, 'browser Back restores the same list row');
  await author.goto(base + ownerHref);
  await author.waitFor("document.querySelector('[data-testid=collection-audience]')?.innerText === 'Chỉ mình tôi'", 'direct owner detail resolves after hydration');
  const deepLinkHtml = await documentAt(base, ownerHref);
  check(deepLinkHtml.cache === 'no-store' && !deepLinkHtml.html.includes(NAME), 'owner deep-link SSR carries no private title');
  await captureCollectionRegion(author, 'owner-options-r4', '#edit-collection-heading', () => openCollectionOptions(author));
  await verifyOptions(author, ['Chuyển sang Công khai', '—', OPTION_DELETE], 'while private', check);

  // #988 (CHOICE-E): Thêm tác phẩm opens a Dialog with search, Gần đây and one + per work.
  const workReads = [];
  const recordWorks = (event) => {
    if (event.sessionId !== author.sessionId || event.method !== 'Network.requestWillBeSent') return;
    const url = new URL(event.params.request.url);
    if (event.params.request.method === 'GET' && url.pathname === '/api/v1/author/works') workReads.push(url.searchParams);
  };
  const addPath = OWN + '/' + id + '/commands';
  const addIntents = [];
  const recordAdd = (event) => {
    if (event.sessionId !== author.sessionId || event.method !== 'Network.requestWillBeSent') return;
    const { request } = event.params;
    if (new URL(request.url).pathname !== addPath || request.method !== 'POST') return;
    const key = Object.entries(request.headers).find(([name]) => name.toLowerCase() === 'idempotency-key')?.[1];
    addIntents.push({ key, payload:requestBytes(request)?.toString('base64') });
  };
  author.cdp.listeners.push(recordWorks, recordAdd);
  try {
    check(await author.eval(`(() => { const add = document.querySelector('#collection-open-picker');
      return add.getAttribute('aria-haspopup') === 'dialog' && !add.hasAttribute('aria-expanded'); })()`),
      '#988 Thêm tác phẩm announces a dialog, not an inline disclosure');
    await openAddWorks(author);
    await author.waitFor(`${PICK_TITLES}.length === 3`, '#988 Gần đây lists the three owner works');
    check(await author.eval(`(() => {
      const adds = [...document.querySelectorAll('${ADD} .vk-collections__pick .vk-ui-icon-button')];
      return document.querySelector('#collection-add-list-label')?.innerText === 'Gần đây'
        && document.querySelector('#collection-add-close')?.getAttribute('aria-label') === 'Đóng'
        && document.querySelector('#collection-add-search')?.labels?.[0]?.textContent === 'Tìm tác phẩm của bạn'
        && adds.length === 3 && adds.every(b => b.dataset.surface === 'tonal')
        && adds.map(b => b.getAttribute('aria-label')).sort().join() === ${JSON.stringify([FIRST, HIDDEN, LAST].map(t => 'Thêm · ' + t).sort().join())}
        && !document.querySelector('#collection-picker-title');
    })()`), '#988 the dialog has a Đóng X, a labelled search, Gần đây and one tonal + named per work');
    check(workReads.length === 1 && workReads[0].get('sort') === 'recent' && workReads[0].get('q') === '',
      '#988 Gần đây reads the owner works newest first without a query: ' + workReads.map(String).join(' | '));
    await captureCollectionRegion(author, 'add-dialog', '#collection-add-works-title');
    await verifyAddDialog(author, check);

    await author.eval("document.querySelector('#collection-add-search').focus()");
    const typed = workReads.length;
    for (const text of ['s', 'ớ', 'm']) await author.send('Input.insertText', { text });
    await author.waitFor(`document.querySelector('#collection-add-list-label')?.innerText === 'Kết quả' && ${PICK_TITLES}.join() === ${JSON.stringify(LAST)}`,
      '#988 typing searches the owner works by q');
    check(workReads.length === typed + 1 && workReads.at(-1).get('q') === 'sớm' && workReads.at(-1).get('sort') === 'recent',
      '#988 three quick keystrokes make one debounced search: ' + workReads.slice(typed).map(String).join(' | '));
    await choose(author, 'Xóa chữ tìm');
    await author.waitFor(`document.querySelector('#collection-add-list-label')?.innerText === 'Gần đây' && ${PICK_TITLES}.length === 3
      && document.activeElement?.id === 'collection-add-search'`, '#988 clearing the search returns to Gần đây with focus in the field');
    const composed = workReads.length;
    await author.send('Input.imeSetComposition', { text:'m', selectionStart:1, selectionEnd:1 });
    await author.send('Input.imeSetComposition', { text:'mư', selectionStart:2, selectionEnd:2 });
    await author.eval('new Promise(resolve => setTimeout(resolve, 700))');
    check(workReads.length === composed && await author.eval(`document.querySelector('#collection-add-list-label')?.innerText === 'Gần đây'
      && ${PICK_TITLES}.length === 3`), '#988 an open Vietnamese IME composition does not search');
    await author.send('Input.insertText', { text:'mưa' });
    await author.waitFor(`document.querySelector('${ADD} .vk-collections__pick-empty')?.innerText === 'Không có tác phẩm nào khớp “mưa”.' && ${PICK_TITLES}.length === 0`,
      '#988 the committed composition searches once and names the miss');
    check(workReads.length === composed + 1 && workReads.at(-1).get('q') === 'mưa'
      && await author.eval(`document.activeElement?.id === 'collection-add-search' && document.activeElement.value === 'mưa'`),
      '#988 the composed query keeps its text and focus');
    await author.eval("document.querySelector('#collection-add-works-title').focus()");
    await author.key('Escape');
    await addDialogClosed(author, 'Escape');

    await openAddWorks(author);
    await author.waitFor(`${PICK_TITLES}.length === 3 && document.querySelector('#collection-add-search').value === ''`,
      '#988 each opening starts again at Gần đây without the earlier query');
    const lostAdd = await holdAnswer(author, 'POST', addPath);
    await choose(author, 'Thêm · ' + FIRST);
    check(await lostAdd.held() === 200, '#988 the App commits the first add before CDP drops its answer');
    check(await author.eval(`(() => {
      const adds = [...document.querySelectorAll('${ADD} .vk-collections__pick .vk-ui-icon-button')];
      return adds.length === 3 && adds.every(b => b.getAttribute('aria-disabled') === 'true')
        && document.querySelector('[data-testid=collection-add-status]')?.innerText.includes('Đang thêm');
    })()`), '#988 a pending add locks the add button of every row');
    await author.eval(`document.querySelector('#collection-add-${first.id}').click()`);
    await lostAdd.finish(true);
    await author.waitFor(`document.querySelector('${ADD}').open
      && document.querySelector('[data-testid=collection-add-status] [role=alert]')?.innerText.startsWith('Chưa xác nhận')
      && !!document.querySelector('#collection-add-retry')`, '#988 a lost answer keeps the dialog open and offers the same add again');
    check(addIntents.length === 1, '#988 a press on a locked row sends nothing');
    await author.click('#collection-add-retry');
    await author.waitFor(`document.querySelector('#collection-add-state-${first.id}')?.innerText.trim() === 'Đã thêm'
      && !document.querySelector('#collection-add-${first.id}')`, '#988 the confirmed add turns its row into ✓ Đã thêm');
    await author.waitFor(`document.activeElement?.id === 'collection-add-state-${first.id}'`, '#988 focus stays on the confirmed row');
    check(addIntents.length === 2 && Boolean(addIntents[0].key && addIntents[0].payload)
      && addIntents[0].key === addIntents[1].key && addIntents[0].payload === addIntents[1].payload,
      '#988 retry repeats the exact add key and payload');
    for (const [work, title] of [[hidden, HIDDEN], [last, LAST]]) {
      await choose(author, 'Thêm · ' + title);
      await author.waitFor(`document.querySelector('#collection-add-state-${work.id}')?.innerText.trim() === 'Đã thêm'
        && document.activeElement?.id === 'collection-add-state-${work.id}'`, '#988 the add of ' + title + ' is confirmed in its row');
    }
    check(await author.eval("!document.querySelector('.vk-ui-snackbar')"), '#988 rows confirm each add, with no snackbar behind the scrim');
    await author.click('#collection-add-close');
    await addDialogClosed(author, 'the X');
    await author.waitFor(`[...document.querySelectorAll('${MEMBER}')].map(row => row.innerText).join() === ${JSON.stringify([FIRST, HIDDEN, LAST].join())}`,
      '#988 the list shows the three confirmed members');

    await openAddWorks(author);
    await author.waitFor(`${PICK_ROWS}.length === 3 && ${PICK_ROWS}.every(row =>
      row.querySelector('.vk-collections__pick-state')?.innerText.trim() === 'Đã có trong tuyển tập' && !row.querySelector('button'))`,
      '#988 members already in the collection show ✓ Đã có trong tuyển tập without a button');
    const size = await author.eval('({width:innerWidth, height:innerHeight})');
    await author.viewport(390, 844);
    await author.send('Emulation.setTouchEmulationEnabled', { enabled:true, maxTouchPoints:1 });
    try {
      await swipeSheet(author, '#collection-add-works-title');
      await addDialogClosed(author, 'a downward swipe on the sheet');
    } finally {
      await author.send('Emulation.setTouchEmulationEnabled', { enabled:false });
      await author.viewport(size.width, size.height);
    }
  } finally {
    author.cdp.listeners = author.cdp.listeners.filter(listener => listener !== recordWorks && listener !== recordAdd);
  }
  const order = async () => (await accepted(author, OWN + '/' + id)).members.map(member => member.work_id);
  check((await order()).join() === [first.id, hidden.id, last.id].join(), 'new private and public works append in the same order');
  const statuses = await author.eval(`[...document.querySelectorAll('.vk-collections__member')].map(row => {
    const line = row.querySelector('.vk-collections__member-status');
    const title = row.querySelector('${MEMBER}').getBoundingClientRect();
    return line && {text:line.innerText.trim(), icon:line.querySelector('svg[aria-hidden=true]')?.dataset.icon,
      size:Math.round(line.querySelector('svg').getBoundingClientRect().width / parseFloat(getComputedStyle(document.documentElement).fontSize) * 16),
      under:line.getBoundingClientRect().top >= title.bottom - 1 && Math.abs(line.getBoundingClientRect().left - title.left) <= 1};
  })`);
  const tones = await author.eval(`(() => {
    const color = selector => getComputedStyle(document.querySelector(selector)).color;
    return {title:color('#edit-collection-heading'), description:color('.vk-collections__detail-description'), status:color('.vk-collections__detail-status')};
  })()`);
  check(tones.description === tones.title && tones.status !== tones.description,
    'the description reads as content, above a quieter count and audience line ' + JSON.stringify(tones));
  check(JSON.stringify(statuses) === JSON.stringify([null, {text:'Chỉ mình tôi', icon:'lock-outline', size:16, under:true}, null]),
    'only the work the public cannot read has a status line, under its title ' + JSON.stringify(statuses));
  await captureCollectionRegion(author, 'members', '#collection-members-title');
  {
    const hierarchy = await author.eval(`(() => {
      const h1 = document.querySelector('#edit-collection-heading'), h2 = document.querySelector('#collection-members-title');
      const add = document.querySelector('#collection-open-picker');
      const size = el => parseFloat(getComputedStyle(el).fontSize);
      const mid = el => { const r = el.getBoundingClientRect(); return (r.top + r.bottom) / 2; };
      const titles = [...document.querySelectorAll('${MEMBER}')];
      const status = document.querySelector('.vk-collections__detail-status');
      return {h2:h2.innerText.trim(), sameRow:h2.parentElement === add.closest('.vk-collections__members-heading') && Math.abs(mid(h2) - mid(add)) <= 2,
        tonal:add.classList.contains('vk-ui-button--tonal') && add.querySelector('svg')?.dataset.icon === 'add'
          && add.getAttribute('aria-haspopup') === 'dialog',
        steps:size(h1) > size(h2) && size(h2) > size(titles[0]) - .5,
        regular:titles.length === 3 && titles.every(el => Number(getComputedStyle(el).fontWeight) <= 400),
        grips:document.querySelectorAll('.vk-collections__member .vk-collections__grip').length === 3,
        status:status.innerText.replace(/\\s+/g, ' ').trim()};
    })()`);
    check(hierarchy.h2 === 'Tác phẩm' && hierarchy.sameRow && hierarchy.tonal && hierarchy.steps && hierarchy.regular &&
      hierarchy.grips && hierarchy.status === '3 tác phẩm · Chỉ mình tôi',
      '#987 name, section title and regular member titles step down; tonal Thêm tác phẩm shares the heading row ' + JSON.stringify(hierarchy));
  }
  await openMemberActions(author, FIRST);
  check(await author.eval(`${memberItem(first.id, 'Lên')}.getAttribute('aria-disabled') === 'true'
    && !${memberItem(first.id, 'Xuống')}.hasAttribute('aria-disabled')`), 'first member cannot move up');
  await author.key('Escape');
  await author.waitFor(`document.activeElement?.id === 'collection-menu-${first.id}-trigger' && document.getElementById('collection-menu-${first.id}').hidden`,
    '#989 Escape closes the member menu and returns focus to its ⋮');
  await openMemberActions(author, LAST);
  check(await author.eval(`${memberItem(last.id, 'Xuống')}.getAttribute('aria-disabled') === 'true'`), 'last member cannot move down');
  check(await author.eval(`(() => {
    const parts = [...document.querySelectorAll('#collection-menu-${last.id} > *')];
    return parts.map(el => el.getAttribute('role') + ':' + el.innerText.trim()).join('|') === 'menuitem:Lên|menuitem:Xuống|separator:|menuitem:Bỏ khỏi tuyển tập'
      && parts.at(-1).dataset.tone === 'danger' && getComputedStyle(parts.at(-1)).color !== getComputedStyle(parts[0]).color;
  })()`), '#989 the member menu lists Lên, Xuống, a separator and an error-toned Bỏ khỏi tuyển tập');
  const ax = await author.send('Accessibility.getFullAXTree');
  check(ax.nodes.some(node => node.role?.value === 'menu' && node.name?.value === 'Thao tác · ' + LAST)
    && ax.nodes.some(node => node.role?.value === 'menuitem' && node.name?.value === 'Lên'),
    'the rendered accessibility tree names the member menu by its work, and its items');
  await author.key('Escape');
  const dragState = await author.eval(`(() => {
    const rows = document.querySelectorAll('.vk-collections__member:has(.vk-collections__grip)');
    const payload = new DataTransfer();
    const grip = rows[2].querySelector('.vk-collections__grip');
    grip.dispatchEvent(new DragEvent('dragstart',{bubbles:true,dataTransfer:payload}));
    return new Promise(done => requestAnimationFrame(() => {
      const style = getComputedStyle(rows[2]);
      const state = {marked:rows[2].classList.contains('vk-collections__member--dragging'), outline:style.outlineStyle,
        title:rows[2].querySelector('.vk-collections__member-title').innerText};
      grip.dispatchEvent(new DragEvent('dragend',{bubbles:true,dataTransfer:payload}));
      requestAnimationFrame(() => done({...state, after:rows[2].classList.contains('vk-collections__member--dragging')
        || rows[2].innerText.includes('đang kéo')}));
    }));
  })()`);
  check(dragState.marked && dragState.outline === 'dashed' && dragState.title === LAST + ' · đang kéo' && !dragState.after,
    '#989 a dragged row is tonal, dashed and titled “· đang kéo” until the drag ends ' + JSON.stringify(dragState));
  await author.eval(`(() => {
    const rows = document.querySelectorAll('.vk-collections__member:has(.vk-collections__grip)');
    const payload = new DataTransfer();
    rows[2].querySelector('.vk-collections__grip').dispatchEvent(new DragEvent('dragstart',{bubbles:true,dataTransfer:payload}));
    rows[1].dispatchEvent(new DragEvent('drop',{bubbles:true,cancelable:true,dataTransfer:payload}));
  })()`);
  await author.waitFor(`[...document.querySelectorAll('${MEMBER}')][1]?.innerText === ${JSON.stringify(LAST)}`, 'browser drag events reorder through the real App');
  await openMemberActions(author, LAST);
  await choose(author, 'Xuống');
  await author.waitFor(`[...document.querySelectorAll('${MEMBER}')][2]?.innerText === ${JSON.stringify(LAST)}`, 'restore order for keyboard test');
  await expectSnackbar(author, 'Đã đổi thứ tự', check);
  await choose(author, 'Sửa tên và mô tả');
  await author.waitFor("document.querySelector('#edit-collection-name') && !document.querySelector('.vk-ui-snackbar')", '#986 opening an edit clears the previous message');
  await choose(author, 'Hủy');
  // Hủy hands focus back to Sửa tên và mô tả on the next frame; wait for it before moving on.
  await author.waitFor("!document.querySelector('#edit-collection-name') && document.activeElement?.id === 'collection-edit-button'",
    'edit closed again and focus is back on Sửa tên và mô tả');
  await author.eval(`document.getElementById('collection-menu-${last.id}-trigger').focus()`);
  await author.key('Enter');
  await author.waitFor(`document.activeElement?.getAttribute('role') === 'menuitem' && document.activeElement.innerText.trim() === 'Lên'
    && !!document.activeElement.closest('#collection-menu-${last.id}')`, '#989 Enter on ⋮ opens the menu on Lên');
  await author.key('Enter');
  await author.waitFor(`[...document.querySelectorAll('${MEMBER}')][1]?.innerText === ${JSON.stringify(LAST)}`, 'keyboard move is rendered after confirmed reorder');
  await author.waitFor(`document.activeElement?.id === 'collection-menu-${last.id}-trigger'`, '#989 after the row moves, focus is on the ⋮ of the same work');
  await author.viewport(390, 900);
  await openMemberActions(author, LAST);
  const touch = await targetButton(author, 'Xuống');
  await author.send('Emulation.setTouchEmulationEnabled', { enabled:true, maxTouchPoints:1 });
  const point = await author.eval(`(() => { const r = document.querySelector('${touch}').getBoundingClientRect(); return {x:r.x+r.width/2,y:r.y+r.height/2}; })()`);
  await author.send('Input.dispatchTouchEvent', { type:'touchStart', touchPoints:[point] });
  await author.send('Input.dispatchTouchEvent', { type:'touchEnd', touchPoints:[] });
  await author.waitFor(`[...document.querySelectorAll('${MEMBER}')][2]?.innerText === ${JSON.stringify(LAST)}`, 'touch move is persisted');
  await author.send('Emulation.setTouchEmulationEnabled', { enabled:false });
  // A historical receipt acknowledges the original reorder; a second tab is free to write
  // a newer order before retry. Fail only the first real response, after App committed it.
  const sibling = await openPage();
  await sibling.goto(base + '/health/live');
  await author.send('Page.bringToFront');
  const commands = OWN + '/' + id + '/commands';
  const intents = [];
  const recordIntent = (event) => {
    if (event.sessionId !== author.sessionId || event.method !== 'Network.requestWillBeSent') return;
    const { request } = event.params;
    if (new URL(request.url).pathname !== commands || request.method !== 'POST') return;
    const key = Object.entries(request.headers).find(([name]) => name.toLowerCase() === 'idempotency-key')?.[1];
    intents.push({ key, payload:requestBytes(request)?.toString('base64') });
  };
  author.cdp.listeners.push(recordIntent);
  try {
    const answer = await holdAnswer(author, 'POST', commands);
    await openMemberActions(author, LAST);
    await choose(author, 'Lên');
    check(await answer.held() === 200, 'the App commits a reorder before CDP drops its answer');
    check(await author.eval(`[...document.querySelectorAll('${MEMBER}')].map(row => row.innerText).join() === ${JSON.stringify([FIRST,HIDDEN,LAST].join())}`), 'local order stays committed-to-view until ACK arrives');
    await author.eval(`${memberItem(last.id, 'Lên')}.click()`);
    check(intents.length === 1, 'a duplicate click while the response is held issues no second command');
    const committed = await accepted(sibling, OWN + '/' + id);
    check(committed.members.map(member => member.work_id).join() === [first.id,last.id,hidden.id].join(),
      'another tab reads the committed first order while the first reply is held');
    await accepted(sibling, commands, { method:'POST', principal:owner, key:randomUUID(), body:{
      command:'reorder', expected_order_version:committed.order_version, work_ids:[hidden.id,first.id,last.id],
    } });
    await answer.finish(true);
    await choose(author, 'Thử lại thao tác');
    await author.waitFor(`[...document.querySelectorAll('${MEMBER}')].map(row => row.innerText).join() ===
      ${JSON.stringify([HIDDEN,FIRST,LAST].join())}`, 'receipt retry reads and renders the newer order from another tab');
    const current = await accepted(sibling, OWN + '/' + id);
    check(intents.length === 2 && Boolean(intents[0].key && intents[0].payload) &&
      intents[0].key === intents[1].key && intents[0].payload === intents[1].payload &&
      current.order_version === committed.order_version + 1,
      'retry repeats the exact key and payload, with one newer committed order and no restoration');
  } finally {
    author.cdp.listeners = author.cdp.listeners.filter(listener => listener !== recordIntent);
  }
  const previous = await accepted(sibling, OWN + '/' + id);
  await accepted(sibling, commands, {method:'POST', principal:owner, key:randomUUID(), body:{
    command:'reorder', expected_order_version:previous.order_version, work_ids:[first.id,hidden.id,last.id],
  }});
  // #989 AC-04: the conflict re-read fails first (read failure, no notice), then succeeds.
  const reread = await holdAnswer(author, 'GET', OWN + '/' + id);
  await openMemberActions(author, LAST);
  await choose(author, 'Lên');
  check(await reread.held() === 200, '#989 the stale reorder makes the editor re-read the collection');
  await reread.finish(true);
  await author.waitFor(`document.querySelector('main').innerText.includes('Chưa tải được tuyển tập.')
    && !document.querySelector('[data-testid=collection-order-notice]')
    && !document.querySelector('[data-testid=collection-write-status] [role=alert]')`, '#989 a failed re-read shows the read failure, not the order notice');
  await choose(author, 'Thử lại');
  await author.waitFor(`document.querySelector('[data-testid=collection-order-notice]')?.innerText.includes('Thứ tự đã đổi ở nơi khác. Danh sách đã cập nhật.')
    && [...document.querySelectorAll('${MEMBER}')].map(row => row.innerText).join() === ${JSON.stringify([FIRST,HIDDEN,LAST].join())}`,
    '#989 the re-read list carries the order notice');
  check(await author.eval(`(() => {
    const notice = document.querySelector('[data-testid=collection-order-notice]');
    const heading = document.querySelector('.vk-collections__members-heading');
    const list = document.querySelector('.vk-collections__detail ol.vk-collections__items');
    return !!(heading.compareDocumentPosition(notice) & Node.DOCUMENT_POSITION_FOLLOWING)
      && !!(notice.compareDocumentPosition(list) & Node.DOCUMENT_POSITION_FOLLOWING)
      && !!notice.closest('[role=status]') && !document.querySelector('[data-testid=collection-write-status] [role=alert]');
  })()`), '#989 the notice sits between Tác phẩm and the list, in a status region, with no error line');
  await captureCollectionRegion(author, 'conflict', '#collection-members-title');
  await author.click('#collection-order-notice-close');
  await author.waitFor(`!document.querySelector('[data-testid=collection-order-notice]') && document.activeElement?.id === 'collection-members-title'`,
    '#989 closing the notice returns focus to Tác phẩm');

  await author.send('Emulation.setEmulatedMedia', { features:[{name:'prefers-color-scheme',value:'light'}] });
  await author.eval("document.querySelector('#collection-members-title').scrollIntoView({block:'start'})");
  // #989 AC-01: the last row just above the bottom bar opens its menu upwards.
  await author.viewport(390, 520);
  const room = await author.eval(`(() => {
    const t = document.getElementById('collection-menu-${last.id}-trigger');
    const nav = [...document.querySelectorAll('.vk-ui-bottom-nav')].find(el => el.checkVisibility());
    const bottom = nav ? nav.getBoundingClientRect().top : innerHeight;
    scrollBy(0, t.getBoundingClientRect().bottom - (bottom - 16));
    t.focus({preventScroll:true});
    return {below:bottom - t.getBoundingClientRect().bottom, nav:!!nav};
  })()`);
  await author.key('Enter');
  const bottomMenu = await openMemberActions(author, LAST);
  check(bottomMenu.side === 'above' && room.nav, '#989 next to the bottom bar the member menu opens above its ⋮ ' + JSON.stringify({room, bottomMenu}));
  check(await author.eval(`(() => {
    const row = document.querySelector('.vk-collections__member:has([aria-expanded="true"])');
    const controls = [...row.querySelectorAll('button')];
    return controls.length === 4 && controls.every(el => {
      const {width,height} = el.getBoundingClientRect();
      return width >= 44 && height >= 44;
    });
  })()`), 'mobile trigger, move and removal actions each have a 44px target');
  await captureCollectionRegion(author, 'actions', '#collection-members-title', () => openMemberActions(author, LAST));
  await openMemberActions(author, LAST);
  await author.key('Escape');
  await author.waitFor(`document.activeElement?.getAttribute('aria-label') === ${JSON.stringify('Thao tác · ' + LAST)} && document.activeElement.getAttribute('aria-expanded') === 'false'`, 'Escape closes the menu and returns focus');
  await author.capture('collections-owner-mobile-light', { scenario:'collections-owner', boundary:'Product Web, App, Identity, PostgreSQL; CDP touch' });

  await author.goto(base + '/me');
  await openSettings(author);
  await chooseAppearance(author, 'theme', 'dark');
  await chooseAppearance(author, 'text', 125);
  await author.waitFor("document.documentElement.dataset.theme === 'dark' && document.documentElement.dataset.text === '125'", 'dark theme and large text set through Tài khoản');
  await author.viewport(320, 850);
  await author.goto(base + DESK);
  await openCollection(author, NAME);
  await choose(author, 'Sửa tên và mô tả');
  await author.waitFor("document.querySelector('#edit-collection-name') && document.documentElement.dataset.text === '125'", 'large text persists on the owner route');
  check(await author.eval('document.documentElement.scrollWidth <= innerWidth + 1'), 'owner form and controls reflow at the real 125% setting');
  await author.eval("document.querySelector('#edit-collection-heading').scrollIntoView()");
  await author.capture('collections-owner-mobile-dark-125', {
    scenario:'collections-owner', boundary:'Product Web, App, Identity, PostgreSQL; real appearance controls',
    textScaleLane:'app-appearance-control', textScale:125,
  });
  await author.eval("document.documentElement.style.fontSize = '200%'");
  await author.waitFor("getComputedStyle(document.documentElement).fontSize === '32px'", '200% geometry stress');
  check(await author.eval(`document.documentElement.scrollWidth <= innerWidth + 1 &&
    [...document.querySelectorAll('.vk-collections__form input, .vk-collections__form textarea')].every(el => {
      const rect = el.getBoundingClientRect();
      return rect.left >= 0 && rect.right <= innerWidth + 1;
    })`), 'owner edit reflows at 320 CSS px and 200% text');
  await author.capture('collections-owner-mobile-dark-200', {
    scenario:'collections-owner-stress', boundary:'Product Web browser DOM geometry override',
    textScaleLane:'dom-override-geometry-only', textScale:200,
  });
  await author.eval("document.documentElement.style.removeProperty('font-size')");
  await author.viewport(1280, 1000);
  await choose(author, 'Hủy');

  // A lost public-switch response may be retried after another tab has made the collection private.
  intents.length = 0;
  author.cdp.listeners.push(recordIntent);
  try {
    const lostSwitch = await holdAnswer(author, 'POST', commands);
    await openCollectionOptions(author);
    await choose(author, 'Chuyển sang Công khai');
    check(await lostSwitch.held() === 200 && !(await snackbar(author)),
      'no public confirmation while the receipt is missing');
    const published = await accepted(sibling, OWN + '/' + id);
    check(published.audience === 'public', 'another tab sees the committed public switch');
    await accepted(sibling, commands, { method:'POST', principal:owner, key:randomUUID(), body:{
      command:'set_audience', expected_metadata_version:published.metadata_version, audience:'private',
    } });
    await lostSwitch.finish(true);
    const freshDetail = await holdAnswer(author, 'GET', OWN + '/' + id);
    await choose(author, 'Thử lại thao tác');
    check(await freshDetail.held() === 200 && !(await snackbar(author)),
      'the replayed receipt alone does not confirm an audience');
    await freshDetail.finish();
    await expectSnackbar(author, 'Lệnh trước đã xử lý. Hiện tuyển tập đang ở Chỉ mình tôi.', check);
    check(intents.length === 2 && Boolean(intents[0].key && intents[0].payload) &&
      intents[0].key === intents[1].key && intents[0].payload === intents[1].payload &&
      (await fetch(base + '/api/v1/collections/' + id)).status === 404,
      'the same switch key and payload replay without reopening the private collection');
  } finally {
    author.cdp.listeners = author.cdp.listeners.filter(listener => listener !== recordIntent);
    await sibling.send('Page.close');
  }
  await openCollectionOptions(author);
  await choose(author, 'Chuyển sang Công khai');
  await author.waitFor("document.querySelector('[data-testid=collection-audience]')?.innerText === 'Công khai'", 'direct public switch confirmed after detail re-read');
  await expectSnackbar(author, 'Đã chuyển sang Công khai', check);
  await verifyOptions(author, ['Chuyển về Chỉ mình tôi', '—', OPTION_DELETE], 'once public', check);
  check(await author.eval(`(() => {
    const status = document.querySelector('.vk-collections__detail-status');
    const label = status.querySelector('[data-testid=collection-audience]');
    return !label.classList.contains('vk-collections__review-chip')
      && /^\\d+ tác phẩm · Công khai$/.test(status.innerText.trim());
  })()`), '#1201 public status line shows plain “N tác phẩm · Công khai” with no review chip');
  await author.capture('collections-public-r4-dark', {
    scenario:'collections-public-status', boundary:'Product Web, App, Identity, PostgreSQL; real appearance controls',
  });
  check((await request(author, QUEUE)).status === 404, 'retired Staff collection queue returns 404 for Product session');
  check((await request(adminProduct, QUEUE)).status === 404, 'retired Staff collection queue returns 404 without Staff cookie');
  check((await request(admin, QUEUE)).status === 404, 'retired Staff collection queue returns 404 even for seated Staff Admin');
  check((await request(admin, QUEUE + '/decisions', { method:'POST', principal:reviewer, body:{} })).status === 404, 'retired Staff decision route returns 404 even for seated Staff Admin');
  check((await request(adminProduct, '/api/v1/moderation/collection-metadata')).status === 404, 'the old queue path is retired');
  const currentMeta = await accepted(author, OWN + '/' + id);
  check((await request(author, OWN + '/' + id + '/commands', { method:'POST', principal:owner, key:randomUUID(),
    body:{ command:'request_public', expected_metadata_version:currentMeta.metadata_version } })).status === 422, 'retired request_public is refused with 422');
  check((await request(author, OWN + '/' + id + '/commands', { method:'POST', principal:owner, key:randomUUID(),
    body:{ command:'make_private' } })).status === 422, 'retired make_private is refused with 422');
  check((await request(author, OWN + '/' + id + '/commands', { method:'POST', principal:owner, key:randomUUID(),
    body:{ command:'edit', expected_metadata_version:currentMeta.metadata_version, name:'Không hợp lệ' } })).status === 422, 'legacy edit without expected_audience is refused with 422');
  await publicHeadMatrix(guest, base, {
    work: '/w/' + first.id + '/anh-den-dau-ngo', profile: '/@' + handle,
    collection: detailHref(id), tag: '/tags/' + formTag.tag_id + '/tan-van',
  }, check);
  await guest.waitFor(`${HYDRATED} && document.querySelector('#collection-title')?.innerText === ${JSON.stringify(NAME)}`, 'public collection');
  await guest.viewport(1280, 900);
  await guest.send('Emulation.setEmulatedMedia', { features:[{name:'prefers-color-scheme',value:'light'}] });
  check(await guest.eval('document.documentElement.scrollWidth <= innerWidth + 1'), 'public collection fits the desktop viewport');
  check(await guest.eval(`(() => {
    const mark = document.querySelector('.vk-collections__title-row > .vk-ui-avatar');
    const box = mark?.getBoundingClientRect();
    return mark?.dataset.kind === 'collection' && mark.getAttribute('aria-hidden') === 'true' && !mark.hasAttribute('role')
      && mark.textContent.trim().length > 0 && Math.round(box.width) === 40 && getComputedStyle(mark).borderRadius !== '9999px'
      && mark.nextElementSibling?.id === 'collection-title';
  })()`), '#983 public header shows a decorative 40px collection mark beside the title');
  await guest.capture('collections-detail-desktop-light', { scenario:'collections-detail', boundary:'Product Web SSR/hydration, App and PostgreSQL' });
  await captureCollectionRegion(guest, 'public', '#collection-title');
  const html = await documentAt(base, detailHref(id));
  check(html.status === 200 && html.cache === 'no-store' && html.html.includes(FIRST) && !html.html.includes(HIDDEN) && !html.html.includes(hidden.id), 'SSR body and hydration payload contain only readable work facts');
  const wire = await request(guest, publicApi);
  check(wire.cache === 'no-store' && wire.etag === null && wire.body.readable_count === 2 && wire.body.members.items.map(item => item.work_id).join() === [first.id,last.id].join(), 'the shared public wire projection is bounded and filtered');
  const profile = await documentAt(base, '/@' + handle);
  check(profile.status === 200 && profile.html.includes(NAME), 'the authorized collection is rendered on its author profile');
  const listing = profile.html.slice(profile.html.indexOf('vk-collections__listing')).split('</li>')[0];
  const mark = listing.match(/<span[^>]*class="vk-ui-avatar[^"]*"[^>]*>/)?.[0] ?? '';
  const profileMark = mark.includes('vk-ui-avatar--list') && mark.includes('data-kind="collection"')
    && mark.includes('aria-hidden="true"') && listing.indexOf(mark) < listing.indexOf(NAME);
  check(profileMark, '#983 profile collection rows render a decorative 36px collection mark before the name in SSR'
    + (profileMark ? '' : ` (${listing.slice(0, 400)})`));
  const selectedHtml = await documentAt(base, contextHref(first.id, id));
  check(selectedHtml.status === 200 && selectedHtml.cache === 'no-store' &&
    selectedHtml.html.includes('Bài 1 / 2') && selectedHtml.html.includes(contextHref(last.id,id)) &&
    !selectedHtml.html.includes(hidden.id), 'no-JS SSR Reader matches the authorized filtered context');
  const unknownContext = randomUUID();
  const invalidHtml = await documentAt(base, contextHref(first.id, unknownContext));
  check(invalidHtml.status === 200 && !invalidHtml.html.includes(unknownContext) &&
    !invalidHtml.html.includes('data-testid="collection-reader-context"'), 'invalid SSR context publishes no requested ID or navigation');
  await guest.click(`a[href="${firstHref(first.id, id)}"]`);
  await guest.waitFor(`location.search.includes(${JSON.stringify(id)}) && document.querySelector('${UI_CONTEXT}')?.innerText.includes('Bài 1 / 2')`, 'hydrated Reader selected context');
  await captureCollectionRegion(guest, 'reader', UI_CONTEXT);
  await guest.click(`${UI_CONTEXT} a[rel=next]`);
  await guest.waitFor(`location.pathname.endsWith(${JSON.stringify(last.id)}) && document.querySelector('${UI_CONTEXT}')?.innerText.includes('Bài 2 / 2')`, 'next skips the private draft');
  check(await guest.eval(`document.querySelector('${UI_CONTEXT} a[rel=prev]')?.getAttribute('href') === ${JSON.stringify(contextHref(first.id,id))}`), 'previous remains in that same context');
  await assertReader(guest, base + firstHref(first.id), `document.querySelector('#collections-title')?.innerText === 'Tuyển tập liên quan'`);
  check(await guest.eval(`!document.querySelector('${UI_CONTEXT}')`), 'standalone Reader does not choose a collection');

  await standalone.goto(csr + detailHref(id));
  await standalone.waitFor(`document.querySelector('#collection-title')?.innerText === ${JSON.stringify(NAME)}`,
    'public collection deep link in CSR');
  await (await splitJourney(standalone)).expect('public collection', 'collection');
  await standalone.send('Page.bringToFront');
  await standalone.eval("performance.clearResourceTimings(); window.linkNode = document.querySelector('.vk-collections__items a'); linkNode.focus()");
  await standalone.eval(burst);
  await standalone.waitFor(`(${ledger}).some(r => r.endpoint === 'collections/:id')`, 'collection rechecked');
  await new Promise(resolve => setTimeout(resolve, 350));
  const collectionReads = await standalone.eval(ledger);
  console.log('1121 collection', JSON.stringify(collectionReads));
  check(collectionReads.filter(r => r.endpoint === 'collections/:id').length === 1 &&
    await standalone.eval('document.activeElement === linkNode && linkNode.isConnected'), 'collection revalidates without replacing a focused item');
  await standalone.send('Network.setBlockedURLs', {urls:[csr + publicApi]});
  try {
    await standalone.eval(burst);
    await standalone.waitFor("document.querySelector('#collections-refresh-error button')", 'collection refresh offers inline retry');
    check(await standalone.eval('document.activeElement === linkNode && linkNode.isConnected'), 'temporary outage retains the authorized list');
  } finally {
    await standalone.send('Network.setBlockedURLs', {urls:[]});
  }
  await standalone.click('#collections-refresh-error button');
  await standalone.waitFor("linkNode.isConnected && !document.querySelector('#collections-refresh-error')", 'collection retry succeeds');

  await standalone.send('Emulation.setEmulatedMedia', { features:[{ name:'prefers-color-scheme', value:'dark' }, { name:'prefers-reduced-motion', value:'reduce' }] });
  await standalone.viewport(320, 850);
  await assertReader(standalone, csr + firstHref(first.id,id), `document.documentElement.dataset.renderMode === 'csr' && document.querySelector('${UI_CONTEXT}')?.innerText.includes('Bài 1 / 2')`, HIDDEN);
  await standalone.eval("document.documentElement.style.fontSize = '150%'; document.querySelector('[data-testid=collection-reader-context]').scrollIntoView({block:'center'})");
  check(await standalone.eval('document.documentElement.scrollWidth <= innerWidth + 1'), 'dark narrow Reader reflows at 150% root font override');
  await standalone.capture('collections-reader-csr-mobile-dark', { scenario:'collections-reader', boundary:'standalone CSR, real App, PostgreSQL; CDP media and root-font override' });

  // Revoke a public work without touching collection membership. The visible index/count must
  // change both in a fresh server document and on a mounted Reader when its tab wakes.
  const lastStatePath = `/api/v1/works/${last.id}/publication`;
  const readingSelection = await standalone.eval(`(() => {
    const paper = document.querySelector('#reader-paper');
    const text = document.createTreeWalker(paper, NodeFilter.SHOW_TEXT);
    let node;
    while ((node = text.nextNode()) && !node.textContent.trim()) {}
    const range = document.createRange();
    range.selectNodeContents(node);
    const selection = getSelection();
    selection.removeAllRanges();
    selection.addRange(range);
    window.__collectionPaper = paper;
    window.__collectionFocus = document.activeElement;
    return selection.toString();
  })()`);
  const lastState = await accepted(author, lastStatePath + '/state');
  await accepted(author, lastStatePath + '/set-private', {
    method:'POST', body:{ command_key:randomUUID(), expected_generation:lastState.generation },
  });
  const filtered = await accepted(guest, publicApi);
  check(filtered.readable_count === 1 && filtered.members.items[0]?.work_id === first.id, 'withdrawing a work removes it and updates counts immediately');
  await standalone.send('Page.bringToFront');
  await standalone.eval("window.dispatchEvent(new Event('focus'))");
  await standalone.waitFor(`document.querySelector('${UI_CONTEXT}')?.innerText.includes('Bài 1 / 1') &&
    !document.querySelector('${UI_CONTEXT} a[rel=next]')`, 'mounted standalone Reader removes the revoked next link after revalidation');

  check(Boolean(readingSelection) && await standalone.eval(`document.querySelector('#reader-paper') === window.__collectionPaper
    && document.activeElement === window.__collectionFocus && getSelection().toString() === ${JSON.stringify(readingSelection)}`),
    'refreshing the filtered context preserves the Reader node, active element and text selection');

  await choose(author, 'Sửa tên và mô tả');
  await author.waitFor("document.activeElement?.id === 'edit-collection-name'", 'owner edit field receives focus');
  await author.send('Page.bringToFront');
  await metadataLayouts(author, check, 'edit-collection');
  const paddedName = '\u00a0' + NAME + ' ';
  await fill(author, '#edit-collection-name', paddedName);
  await choose(author, 'Về Tuyển tập');
  await author.waitFor(`document.querySelector('#edit-collection-name')?.value === ${JSON.stringify(paddedName)}
    && document.querySelector('main').innerText.includes('Hãy lưu hoặc hủy')`,
    'Back preserves an edit consisting only of surrounding Unicode spaces');
  await fill(author, '#edit-collection-name', 'Chữ chưa lưu — ỹ ỷ ữ ợ');
  await choose(author, 'Về Tuyển tập');
  await author.waitFor("location.search.startsWith('?bo=') && document.querySelector('#edit-collection-name')?.value === 'Chữ chưa lưu — ỹ ỷ ữ ợ'",
    'Back keeps an unacknowledged metadata edit');
  await choose(author, 'Hủy');
  await author.waitFor("document.activeElement?.id === 'collection-edit-button' && !document.querySelector('#edit-collection-name')",
    'Cancel closes the edit and restores focus');
  check((await accepted(author, OWN + '/' + id)).name === NAME, 'Cancel leaves the real App metadata untouched');
  await choose(author, 'Sửa tên và mô tả');
  await author.eval(`(() => {
    const field = document.getElementById('edit-collection-name');
    field.focus();
    field.dispatchEvent(new CompositionEvent('compositionstart', {bubbles:true}));
    field.value = ${JSON.stringify(CANDIDATE.normalize('NFD'))};
    field.dispatchEvent(new InputEvent('input', {bubbles:true,isComposing:true}));
    field.form.requestSubmit();
  })()`);
  check((await accepted(author, OWN + '/' + id)).name === NAME, 'submitting during Vietnamese IME composition leaves persisted metadata unchanged');
  await author.eval("document.getElementById('edit-collection-name').dispatchEvent(new CompositionEvent('compositionend',{bubbles:true}))");
  await fill(author, '#edit-collection-name', CANDIDATE);
  const lostEdit = await holdAnswer(author, 'POST', OWN + '/' + id + '/commands');
  await choose(author, 'Lưu tên và mô tả');
  check(await lostEdit.held() === 200, 'the App commits metadata before the simulated lost response');
  check(await author.eval(`document.querySelector('#edit-collection-name')?.value === ${JSON.stringify(CANDIDATE)}
    && !document.querySelector('.vk-ui-snackbar')`), 'unacknowledged edit keeps the form and gives no success feedback');
  check(await author.eval(`['#edit-collection-name', '#edit-collection-description'].every(selector => {
    const field = document.querySelector(selector);
    return field?.readOnly && !field.disabled;
  })`), '#921 pending metadata edit keeps the native fields selectable and read-only');
  await lostEdit.finish(true);
  await choose(author, 'Thử lại thao tác');
  await author.waitFor(`document.querySelector('[data-testid=collection-audience]')?.innerText === 'Công khai' && document.querySelector('#edit-collection-heading')?.innerText === ${JSON.stringify(CANDIDATE)} && !document.querySelector('#edit-collection-name')`,
    'authoritative ACK closes editing, keeps Công khai and updates metadata immediately');
  await expectSnackbar(author, 'Đã lưu tên và mô tả', check);
  const oldSlugRes = await fetch(base + detailHref(id), { redirect: 'manual' });
  const updatedLocation = oldSlugRes.headers.get('location') ?? '';
  check(oldSlugRes.status === 301 && updatedLocation.startsWith(`/collections/${id}/`) && updatedLocation !== detailHref(id),
    'renamed public collection redirects the old slug to the new canonical slug');
  const legacy = await fetch(base + '/bo-suu-tap/' + id, { redirect:'manual' });
  check(legacy.status === 301 && legacy.headers.get('location') === updatedLocation,
    'legacy URL follows the renamed collection');
  const publicSitemap = await fetch(base + '/sitemap-collections.xml');
  check(publicSitemap.status === 200 && (await publicSitemap.text()).includes(updatedLocation),
    'the public sitemap includes the renamed collection');
  const updatedHtml = await documentAt(base, updatedLocation);
  check(updatedHtml.status === 200 && updatedHtml.html.includes(CANDIDATE), 'renamed public collection renders updated metadata immediately');
  check((await request(admin, QUEUE + '/decisions', { method:'POST', principal:reviewer, body:{} })).status === 404, 'retired decision endpoint returns 404');

  await verifyOptions(author, ['Chuyển về Chỉ mình tôi', '—', OPTION_DELETE],
    'while public after immediate edit', check, false);
  await choose(author, 'Chuyển về Chỉ mình tôi');
  await author.waitFor("document.querySelector('[data-testid=collection-audience]')?.innerText === 'Chỉ mình tôi'", 'author withdrawal confirmed');
  await expectSnackbar(author, 'Đã chuyển về Chỉ mình tôi', check);
  const closedOld = await fetch(base + detailHref(id), { redirect: 'manual' });
  const closedBody = await closedOld.text();
  check(closedOld.status === 404 && !closedOld.headers.get('location') && !closedBody.includes(NAME) && !closedBody.includes(CANDIDATE),
    'switching to private returns 404 without revealing Location or name');
  const closedLegacy = await fetch(base + '/bo-suu-tap/' + id, { redirect:'manual' });
  check(closedLegacy.status === 404 && !closedLegacy.headers.has('location') && !(await closedLegacy.text()).includes(CANDIDATE),
    'legacy URL hides private metadata and the canonical slug');
  const closedSitemap = await fetch(base + '/sitemap-collections.xml');
  const closedSitemapBody = await closedSitemap.text();
  check([200, 404].includes(closedSitemap.status) && !closedSitemapBody.includes(id) && !closedSitemapBody.includes(CANDIDATE),
    'private collection is absent from sitemap-collections.xml');
  await assertReader(guest, base + firstHref(first.id,id), "document.querySelector('#reader-paper')", NAME);
  check(await guest.eval(`!document.querySelector('${UI_CONTEXT}')`), 'closed context falls back to independent Reader');
  await openMemberActions(author, HIDDEN);
  await choose(author, 'Bỏ khỏi tuyển tập');
  await author.waitFor(`![...document.querySelectorAll('${MEMBER}')].some(row => row.innerText === ${JSON.stringify(HIDDEN)})`, 'member removal');
  await author.waitFor(`document.activeElement?.id === 'collection-menu-${last.id}-trigger'`, '#989 removal moves focus to the ⋮ of the row now in its place');
  await expectSnackbar(author, 'Đã bỏ khỏi tuyển tập', check);
  await verifyDelete(author, { id, check });
  await expectSnackbar(author, 'Đã xóa tuyển tập', check);
  check((await request(author, OWN + '/' + id)).status === 404 && (await request(author, '/api/v1/drafts/' + hidden.id)).status === 200
    && (await request(guest, '/api/v1/works/' + first.id + '/publication')).status === 200, 'deleting a collection preserves its WorkIds and publication independently');
  await checkOwnerTitleBatch(author, { base, owner, work:hidden, check });
  // Public empty is a valid 200. More than one API page exercises cursor, sort and the
  // bounded browser load against a real database. The backend query plan is measured separately.
  const corpus = [];
  for (let index = 0; index < 21; index++) {
    const receipt = await accepted(author, OWN, { method:'POST', principal:owner, key:randomUUID(),
      body:{ name:`Tập thử nghiệm ${String(index + 1).padStart(2, '0')}`, description:null } }, 201);
    const item = await accepted(author, OWN + '/' + receipt.collection_id);
    await accepted(author, OWN + '/' + receipt.collection_id + '/commands', { method:'POST',
      principal:owner, key:randomUUID(), body:{ command:'set_audience', expected_metadata_version:item.metadata_version, audience:'public' } });
    corpus.push(receipt.collection_id);
  }
  // Deliver a stale cursor to the real App on owner page two. Only the request URL
  // is changed; the invalid-cursor response, restart and first page come from the API.
  await author.goto(base + DESK);
  await author.waitFor(buttonExpression('Trang tiếp'), 'owner corpus has a second page');
  const staleCursor = event => {
    if (event.sessionId !== author.sessionId || event.method !== 'Fetch.requestPaused') return;
    const {request, requestId} = event.params;
    const url = new URL(request.url);
    if (request.method === 'GET' && url.pathname === OWN && url.searchParams.has('cursor')) {
      url.searchParams.set('cursor', 'expired-cursor-fixture');
      void author.send('Fetch.continueRequest', {requestId, url:url.href});
    } else void author.send('Fetch.continueRequest', {requestId});
  };
  author.cdp.listeners.push(staleCursor);
  await author.send('Fetch.enable', {patterns:[{urlPattern:`*${OWN}?*`,requestStage:'Request'}]});
  try {
    await choose(author, 'Trang tiếp');
    await author.waitFor("document.querySelector('main').innerText.includes('Danh sách đã thay đổi.')", 'App invalid cursor offers restart');
  } finally {
    author.cdp.listeners = author.cdp.listeners.filter(item => item !== staleCursor);
    await author.send('Fetch.disable');
  }
  await choose(author, 'Về trang đầu');
  await author.waitFor("document.querySelectorAll('.vk-collections__choice').length === 20", 'restart returns to the first authorized owner page');

  const empty = await documentAt(base, detailHref(corpus[0]));
  check(empty.status === 200 && empty.html.includes('0 tác phẩm') &&
    empty.html.includes('data-illustration="collections"'), 'public empty collection has count zero and artwork in SSR');
  const profilePath = '/api/v1/authors/' + handle + '/collections';
  const head = await accepted(guest, profilePath);
  const tail = await accepted(guest, profilePath + '?cursor=' + encodeURIComponent(head.next_cursor));
  check(head.items.length === 20 && tail.items.length === 1 &&
    new Set([...head.items,...tail.items].map(item => item.collection_id)).size === 21, 'profile cursor is bounded to 20 and has no duplicate results');
  const profileSsr = await documentAt(base, '/@' + handle);
  check(profileSsr.status === 200 && await guest.eval(`(() => {
    const doc = new DOMParser().parseFromString(${JSON.stringify(profileSsr.html)}, 'text/html');
    return ['works', 'collections'].every(key => {
      const tab = doc.getElementById('author-' + key + '-tab');
      const panel = doc.getElementById('author-' + key + '-panel');
      return tab?.role === 'tab' && panel?.role === 'tabpanel' && tab.getAttribute('aria-controls') === panel.id
        && panel.getAttribute('aria-labelledby') === tab.id;
    }) && !!doc.querySelector('#author-collections-panel a[href]');
  })()`), 'SSR exposes author tabs, panels and collection links without WASM');
  await guest.goto(base + '/@' + handle);
  await guest.waitFor(`${HYDRATED} && document.querySelectorAll('#collections-title + ul > li').length === 20`, 'profile first page SSR and hydration');
  await guest.waitFor("document.querySelector('#author-collections-tab').textContent.includes('(20+)')", 'bounded count on the first page');
  check(await guest.eval(`document.querySelector('#author-works-tab').ariaSelected === 'true' &&
    document.querySelector('#author-collections-panel').hidden`), 'works are selected initially');
  await checkTabs(guest, check, '.vk-profile-tabs', [
    ['author-works-tab', 'author-works-panel'], ['author-collections-tab', 'author-collections-panel'],
  ]);
  await guest.click('#author-works-tab');
  await guest.eval(`window.firstCollection = document.querySelector('#collections-title + ul');
    document.querySelector('#author-works-tab').dispatchEvent(new KeyboardEvent('keydown', {key:'ArrowRight', bubbles:true}))`);
  await guest.waitFor("document.activeElement.id === 'author-collections-tab' && !document.querySelector('#author-collections-panel').hidden && document.querySelector('#author-works-panel').hidden", 'keyboard selects and focuses collections');
  await guest.click('#author-works-tab');
  await guest.click('#author-collections-tab');
  check(await guest.eval("window.firstCollection === document.querySelector('#collections-title + ul')"), 'switching tabs retains the loaded list');
  await captureCollectionRegion(guest, 'profile', '#author-collections-tab');
  const nextPage = '#collections-title ~ nav a[href*="collection-cursor="]';
  const nextHref = await guest.eval(`document.querySelector('${nextPage}')?.getAttribute('href')`);
  check((await documentAt(base, nextHref)).status === 200, 'the continuation works as a server document without JavaScript');
  await guest.click(nextPage);
  await guest.waitFor("document.querySelectorAll('#collections-title + ul > li').length === 1", 'browser receives and renders the second authorized page');
  await guest.click(`#collections-title ~ nav a[href="/@${handle}"]`);
  await guest.waitFor("document.querySelectorAll('#collections-title + ul > li').length === 20", 'browser returns to the first page');
  // The canonical cursor and the legacy link must select the same authorized page.
  const canonicalPage = nextHref.replace('collection-cursor=', 'trang-bo-suu-tap=');
  await guest.goto(base + canonicalPage);
  await guest.waitFor("document.documentElement.dataset.hydrated === 'true' && !document.querySelector('#author-collections-panel').hidden && document.querySelectorAll('#collections-title + ul > li').length === 1",
    'canonical cursor opens the authorized continuation');
  const priorPage = await holdAnswer(guest, 'GET', profilePath, url => url.searchParams.has('cursor'));
  await guest.eval(burst);
  check(await priorPage.held() === 200, 'canonical cursor revalidates the second page');
  try {
    await guest.click(`#collections-title ~ nav a[href="/@${handle}"]`);
    await guest.waitFor("document.querySelectorAll('#collections-title + ul > li').length === 20", 'first page replaces the pending cursor');
  } finally {
    await priorPage.finish(false, true);
  }
  check(await guest.eval("document.querySelectorAll('#collections-title + ul > li').length === 20"),
    'late response from the previous cursor cannot replace the first page');
  const samples = [];
  for (let index = 0; index < 5; index++) {
    const start = performance.now();
    const response = await fetch(base + profilePath, { cache:'no-store' });
    await response.arrayBuffer();
    check(response.ok, 'warm profile list measurement reached the real App');
    samples.push(performance.now() - start);
  }
  const standaloneWasm = await wasmTiming(standalone);
  const reopenedHydrateWasm = await wasmTiming(author);
  check([firstHydrateWasm, standaloneWasm, reopenedHydrateWasm].every(records => records.length === 1) &&
    [firstHydrateWasm, standaloneWasm].every(records => records[0].bytes > 0),
    'Resource Timing records both WASM hosts with transferred payload in the cache-disabled cases');
  console.log('Collections measurements (loopback, 21 empty public collections, five warm list GETs, browser Resource Timing): ' +
    JSON.stringify({ profileFirstPageMs:samples.map(ms => Math.round(ms * 10) / 10),
      firstHydrateWasm, reopenedHydrateWasm, standaloneWasm }));
  console.log('Collections: real HTTP, App/Identity/PostgreSQL, Product Web SSR/hydration/CSR; direct audience switching without metadata review (#1201).');
}
