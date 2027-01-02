// Real-stack Chromium verification for Issue #882 (Vink Admin: Works review policy, MOD-14
// emergency stop, system status and the cross-case audit) against live `vink-app`,
// `vink-identity`, the loopback `admin-host` and a dedicated scratch PostgreSQL
// (`vink_admin_system_scratch_web`). No real AI provider: the App's evaluator readiness is read.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { STANDING, mailedCode, fill, openAccount, openSettings, q, signOut } from './auth-smoke.mjs';
import { captureRequest } from './auth-browser-network.mjs';
import { ageStaffSessions, expireStaffSessions } from './staff-session.mjs';
import { Wire, call, post, enter, enterAdmin } from './publication-author-smoke.mjs';
import { setInput, staffSignInFull } from './admin-moderation-smoke.mjs';
import { dialogFits, dialogSays } from './admin-dialog.mjs';

const AUTOMATION = '/api/v1/staff/moderation/automation';
const MODE = AUTOMATION + '/mode';
const STATUS = '/api/v1/staff/system/status';
const AUDIT = '/api/v1/staff/system/audit';
const PROTOBUF = 'application/protobuf';
const REASON = 'verify web #882';

const frame = (page) => page.eval('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');
const settled = "document.querySelector('#automation-status')?.dataset.reading === 'false'";
const panel = (page) => page.eval(`(() => {
  const d = (id, key) => document.getElementById(id)?.dataset[key] ?? null;
  return {
    mode: d('automation-mode', 'mode'), version: Number(d('automation-mode', 'version')),
    policy: d('automation-mode', 'policy'), readiness: d('automation-mode', 'readiness'),
    routing: d('automation-mode', 'routing'),
    text: document.getElementById('automation-mode')?.textContent ?? '',
    note: document.getElementById('automation-note')?.textContent.trim() ?? '',
    notice: document.getElementById('mod-automation-notice')?.textContent ?? '',
  };
})()`);
const binaryAnswer = (wire, path, status) => wire.responses.some((r) =>
  r.path === path && r.status === status && r.contentType === PROTOBUF && r.cache === 'no-store');

// The first read of Nhật ký: rows to come, and a status line that only assistive technology meets.
const AUDIT_WAITING = `(() => {
  const line = document.querySelector('#audit-summary');
  return { rows: Boolean(document.querySelector('#audit-results .vk-ui-skeleton')?.checkVisibility({ opacityProperty: true })),
    said: line.textContent.trim(), role: line.getAttribute('role'), seen: line.getBoundingClientRect().width > 1 };
})()`;
// On a wide page the search and its three chips stand on one line and nothing offers to clear them yet.
const AUDIT_FIELDS = `(() => {
  const fields = ['audit-actor', 'audit-action-trigger', 'audit-target-trigger', 'audit-days'].map((id) => {
    const el = document.getElementById(id), box = el.getBoundingClientRect();
    return { id, middle: (box.top + box.bottom) / 2, chip: el.matches('.vk-ui-chip[aria-expanded="false"]:not([data-selected])') };
  });
  const lines = fields.map((field) => field.middle);
  return { shared: fields.slice(1).every((field) => field.chip) && !document.querySelector('#audit-reset, #audit-days-panel'),
    level: Math.max(...lines) - Math.min(...lines) < 0.5, fields };
})()`;
// The shared back link: a real link, named by its destination, with one drawn arrow.
const backLink = (id) => `(() => {
  const link = document.getElementById('${id}');
  return { tag: link.tagName, href: link.getAttribute('href'), name: link.getAttribute('aria-label'),
    shared: link.classList.contains('vk-ui-back-link'), arrows: link.querySelectorAll('svg').length + (link.textContent.match(/←/g)?.length ?? 0) };
})()`;

async function checkNoOverflow(page, label, check) {
  for (const width of [320, 390, 834, 1280, 1440]) {
    await page.viewport(width, 844);
    await frame(page);
    const fits = await page.eval(`innerWidth === ${width} && document.documentElement.scrollWidth <= innerWidth`);
    check(fits, `#882 ${label} fits without horizontal overflow at ${width}px`);
  }
  await page.viewport(1440, 900);
}

const INTENT_COPY = {
  '#automation-pause': { title: 'Dừng tự động duyệt?', consequence: 'Mọi bài sẽ chờ người duyệt.' },
  '#automation-resume': { title: 'Chạy lại tự động duyệt?', consequence: 'Chỉ áp dụng cho bài gửi từ giờ.' },
  '#automation-policy-change': { title: 'Đổi chế độ duyệt tác phẩm', consequence: 'Chỉ áp dụng cho bài gửi từ giờ.' },
};

/** One picture on a phone and on a wide page, for states that the layout loops never reach. */
async function captureState(page, state) {
  for (const width of [390, 1280]) {
    await page.viewport(width, 900);
    await frame(page);
    await page.capture(`admin-1353-${state}-${width}x900-light`, { scenario: '#1353-admin-states', state,
      requestedScene: { width, height: 900, scale: 100, theme: 'system' } });
  }
  await page.viewport(1440, 900);
}

async function confirmIntent(page, button, what, stepUp, check, policy = null) {
  await page.click(button);
  await dialogSays(page, 'automation-confirm', { ...INTENT_COPY[button], label: 'Lý do nội bộ', max: 240 }, check);
  if (policy) {
    // The dialog opens at the current policy, which it cannot submit unchanged.
    await page.click(`label[for=automation-policy-option-${policy}]`);
    await page.waitFor(`document.querySelector('#automation-policy-option-${policy}')?.checked`, `policy ${policy} chosen`);
  }
  const body = await page.eval("({ ...document.querySelector('#automation-confirm-body')?.dataset })");
  assert.equal(body.stepUp, stepUp ? 'true' : 'false', `${what}: step-up expectation`);
  // One frame asks every question; only the emergency stop is drawn as a danger.
  const look = await page.eval(`(() => {
    const dialog = document.getElementById('automation-confirm');
    return { warned: dialog.querySelector('.vk-ui-dialog__icon')?.dataset.tone ?? null,
      danger: document.getElementById('automation-confirm-action').classList.contains('vk-ui-button--danger'),
      underline: Boolean(document.getElementById('automation-reason').closest('.vk-ui-field--underline')) };
  })()`);
  const stop = button === '#automation-pause';
  check(look.warned === (stop ? 'danger' : null) && look.danger === stop && look.underline,
    `${what}: only the emergency stop carries the warning tile and the red button ${JSON.stringify(look)}`);
  await frame(page);
  if (what === 'cancelled hybrid') await dialogFits(page, 'automation-confirm', check);
  if (what === 'pause') await captureState(page, 'dung-khan');
  await setInput(page, '#automation-reason', `${REASON} ${what}`);
  await page.click('#automation-confirm-action');
}

async function reauthenticate(page, account, ctx, check, { task, act }) {
  await page.waitFor("Boolean(document.querySelector('#reauth-dialog')?.open) && " + q('#reauth-password'), 'reauth password step');
  const [width, height, fontSize] = await page.eval('[innerWidth, innerHeight, document.documentElement.style.fontSize]');
  try {
    await page.viewport(320, 900);
    await page.eval("document.documentElement.style.fontSize = '200%'");
    await frame(page);
    const geometry = await page.eval(`(() => {
      const root = document.documentElement;
      const dialog = document.getElementById('reauth-dialog');
      const control = document.getElementById('reauth-password').parentElement;
      const center = (element) => {
        const bounds = element.getBoundingClientRect();
        return bounds.y + bounds.height / 2;
      };
      return {
        pageOverflow: root.scrollWidth - root.clientWidth,
        dialogOverflow: dialog.scrollWidth - dialog.clientWidth,
        revealOffset: Math.abs(center(control.querySelector('.vk-ui-field__reveal button')) -
          center(document.getElementById('reauth-password'))),
      };
    })()`);
    check(geometry.pageOverflow === 0 && geometry.dialogOverflow === 0 && geometry.revealOffset <= 1,
      `#920: reauth at 320px and 200% text fits the layout viewport and keeps the reveal button on the line of the password (${JSON.stringify(geometry)})`);
  } finally {
    await page.viewport(width, height);
    await page.eval(`document.documentElement.style.fontSize = ${JSON.stringify(fontSize)}`);
  }
  await frame(page);
  await dialogFits(page, 'reauth-dialog', check);
  const shown = await page.eval(`({ title: document.querySelector('#reauth-dialog h2').textContent.trim(),
    task: document.querySelector('#reauth-dialog .vk-ui-dialog__context').textContent.trim(), button: document.querySelector('#reauth-submit').innerText.trim(),
    steps: document.querySelectorAll('#reauth-dialog .vk-ui-compact-stepper').length })`);
  check(shown.title === 'Xác thực lại' && shown.task === 'Để tiếp tục: ' + task && shown.button === 'Tiếp tục' && shown.steps === 0,
    '#1353 AC-06: the second sign-in names the waiting operation ' + JSON.stringify(shown));
  check(await page.eval(`(() => {
    const fields = document.querySelectorAll('#reauth-dialog input:not([readonly]):not([type=hidden])');
    return fields.length === 1 && fields[0].id === 'reauth-password' && fields[0].type === 'password';
  })()`), '#1476 AC-02: Staff step-up asks for the password only before the code');
  await fill(page, '#reauth-password', account.password);
  await page.click('#reauth-submit');
  await page.waitFor(q('#reauth-code'), 'reauth code step');
  check(await page.eval(`(() => {
    const code = document.querySelector('#reauth-code'), expires = document.querySelector('#reauth-expires');
    return document.querySelector('#reauth-dialog h2').textContent.trim() === 'Nhập mã email' &&
      document.querySelector('#reauth-dialog .vk-ui-dialog__context').textContent.trim() === 'Mã 6 chữ số đã gửi tới email của bạn.' &&
      /^Hết hạn lúc \\d\\d:\\d\\d$/.test(expires?.textContent.trim()) && code.getAttribute('aria-describedby').split(' ').includes(expires.id) &&
      Boolean(document.querySelector('#reauth-back')) && document.querySelector('#reauth-code-submit').innerText.trim() === ${JSON.stringify(act)};
  })()`),
    '#1353 AC-06: the code step finishes with the operation itself');
  await dialogFits(page, 'reauth-dialog', check);
  await fill(page, '#reauth-code', await mailedCode(ctx.args.outbox, account.email, ctx.seen));
  await page.click('#reauth-code-submit');
  await page.waitFor("!document.querySelector('#reauth-dialog')?.open", 'reauth dialog closes');
}

// The same step-up without measuring the dialog: the Web gives up on a held answer after 30 s.
async function signInAgain(page, account, ctx) {
  await page.waitFor("Boolean(document.querySelector('#reauth-dialog')?.open) && " + q('#reauth-password'), 'reauth password step');
  await fill(page, '#reauth-password', account.password);
  await page.click('#reauth-submit');
  await page.waitFor(q('#reauth-code'), 'reauth code step');
  await fill(page, '#reauth-code', await mailedCode(ctx.args.outbox, account.email, ctx.seen));
  await page.click('#reauth-code-submit');
  await page.waitFor("!document.querySelector('#reauth-dialog')?.open", 'reauth dialog closes');
}

/** Wrong codes until Identity closes the challenge: the dialog says so, keeps naming the operation
 *  and starts again from the password. */
async function exhaustCode(page, account, ctx, check, task) {
  await page.waitFor(q('#reauth-password'), 'reauth password step before wrong codes');
  await fill(page, '#reauth-password', account.password);
  await page.click('#reauth-submit');
  await page.waitFor(q('#reauth-code'), 'reauth code step before wrong codes');
  const code = await mailedCode(ctx.args.outbox, account.email, ctx.seen);
  const wrong = [...code].map((digit) => (Number(digit) + 1) % 10).join('');
  const expired = "document.querySelector('#reauth-dialog h2').textContent.trim() === 'Mã đã hết hạn'";
  let tries = 0;
  while (!(await page.eval(expired))) {
    assert.ok(++tries <= 6, 'Identity closes the challenge after a few wrong codes');
    await fill(page, '#reauth-code', wrong);
    await page.click('#reauth-code-submit');
    await page.waitFor(`${expired} || (document.querySelector('#reauth-code')?.getAttribute('aria-invalid') === 'true' && document.querySelector('#reauth-code-submit').getAttribute('aria-disabled') !== 'true')`, 'the wrong code is refused');
  }
  await page.waitFor("document.activeElement?.id === 'reauth-new-code'", 'focus moves to “Lấy mã mới”');
  check(await page.eval(`document.querySelector('#reauth-dialog .vk-ui-dialog__context').textContent.trim() === ${JSON.stringify('Để tiếp tục: ' + task)} && !document.querySelector('#reauth-code')`),
    `#1353 AC-06: a closed code (${tries} wrong) still names the operation and offers a new one`);
  await captureState(page, 'ma-het-han');
  await page.click('#reauth-new-code');
  await page.waitFor(q('#reauth-password') + " && document.activeElement?.id === 'reauth-password'", 'a new code starts from the password');
}

async function allAudit(page, query) {
  const items = [];
  let cursor = null;
  do {
    const res = await call(page, `${AUDIT}?${query}&limit=100${cursor ? `&cursor=${cursor}` : ''}`);
    assert.equal(res.status, 200, `audit read ${JSON.stringify(res.body)}`);
    items.push(...res.body.items);
    cursor = res.body.next_cursor;
  } while (cursor);
  return items;
}

const auditSummary = (page) => page.eval("document.querySelector('#audit-summary')?.textContent.trim() ?? ''");
const auditRows = (page) => page.eval(`[...document.querySelectorAll('#audit-list [data-audit-row]')].map((li) => {
  return {
    action: li.dataset.auditAction,
    at: li.querySelector('time')?.dateTime,
    actorId: li.dataset.auditActorId ?? null,
    targetId: li.dataset.auditTargetId ?? null,
    legacy: li.dataset.auditLegacy,
    text: li.innerText,
  };
})`);
const auditLoaded = "/^Đã tải/.test(document.querySelector('#audit-summary')?.textContent.trim() ?? '')";

// Read the URL Chrome actually sent. The two midnights can have different offsets.
async function auditCalendar(page, wire, check) {
  const zone = (timezoneId) => page.send('Emulation.setTimezoneOverride', { timezoneId });
  const written = (day) => day.split('-').reverse().join('/');
  const choose = async (day, from, until) => {
    await setInput(page, '#audit-days-from', written(day));
    await setInput(page, '#audit-days-until', written(day));
    await page.waitFor(auditLoaded, 'audit for ' + day);
    const bounds = await page.eval(`(() => {
      const last = performance.getEntriesByType('resource')
        .filter(entry => new URL(entry.name).pathname === '${AUDIT}').at(-1);
      const params = new URL(last.name).searchParams;
      return [params.get('from'), params.get('until'), params.get('cursor')];
    })()`);
    assert.deepEqual(bounds, [from, until, null], 'local midnights for ' + day);
  };
  try {
    await zone('America/New_York');
    await page.click('#audit-days');
    await choose('2024-03-10', '2024-03-10T05:00:00Z', '2024-03-11T04:00:00Z');
    await choose('2024-11-03', '2024-11-03T04:00:00Z', '2024-11-04T05:00:00Z');
    check(true, 'Nhật ký includes all 23 or 25 hours on the two DST changes');

    // Samoa skipped Friday. Thursday still ends at the first instant of Saturday.
    await zone('Pacific/Apia');
    await choose('2011-12-29', '2011-12-29T10:00:00Z', '2011-12-30T10:00:00Z');
    const before = wire.count('GET', AUDIT);
    await setInput(page, '#audit-days-until', written('2011-12-30'));
    await page.key('Enter');
    await frame(page);
    check(wire.count('GET', AUDIT) === before && await page.eval(
      "document.activeElement?.id === 'audit-days-until' && document.activeElement.getAttribute('aria-invalid') === 'true'"),
      'a missing local day is rejected in the field without sending an audit request');

    // Another zone stands in for midnight: “Hôm nay” then starts at another instant.
    const begins = `performance.getEntriesByType('resource').map(entry => new URL(entry.name))
      .filter(url => url.pathname === '${AUDIT}').at(-1).searchParams.get('from')`;
    await page.click('#audit-days-today');
    await page.waitFor(`${auditLoaded} && document.activeElement.id === 'audit-days' && ${begins}`, 'today is read');
    const today = await page.eval(begins);
    await zone('America/New_York');
    await page.click('#audit-reload');
    await page.waitFor(`${auditLoaded} && ${begins} !== ${JSON.stringify(today)}`, 'Đọc lại works out today again');
    check(await page.eval("document.activeElement.id === 'audit-reload'"), 'Đọc lại reads today’s day and keeps focus');
    await page.click('#audit-days');
  } finally {
    await zone('');
  }
  await page.click('#audit-days-week');
  await page.waitFor(`${auditLoaded} && document.activeElement.id === 'audit-days' && document.querySelector('#audit-reset')`,
    'choosing the week refreshes and returns focus');
  await page.click('#audit-reset');
  await page.waitFor(`${auditLoaded} && document.activeElement.id === 'audit-heading' && !document.querySelector('#audit-reset')`,
    'clearing the week returns focus to the title');
}

// One choice of a filter chip: open its list and take the item of that key.
async function chooseFilter(page, id, key) {
  const item = `document.querySelector('#${id} [data-key=${JSON.stringify(key)}]')`;
  await page.click(`#${id}-trigger`);
  await page.waitFor(`${item}?.checkVisibility()`, `${id} choices`);
  await page.eval(`${item}.click()`);
  await page.waitFor(`document.activeElement?.id === '${id}-trigger'`, `${id} returns focus to its chip`);
}

// A click and the DOM becoming ready are timed in the browser. Resource Timing reports the
// duration of the corresponding loopback request separately.
async function measure(page, selector, ready, operation, path, samples) {
  await page.eval(`(() => {
    const button = document.querySelector(${JSON.stringify(selector)});
    window.adminQualificationTiming = new Promise(resolve => {
      const controller = new AbortController();
      let started;
      const finish = value => {
        clearTimeout(timeout);
        controller.abort();
        observer.disconnect();
        resolve(value);
      };
      const observer = new MutationObserver(() => {
        if (${ready}) finish({ started, visible: performance.now() });
      });
      const timeout = setTimeout(() => finish(null), 35000);
      button.addEventListener('click', () => {
        started = performance.now();
        observer.observe(document.body, { subtree: true, attributes: true, childList: true, characterData: true });
      }, { capture: true, once: true, signal: controller.signal });
    });
  })()`);
  await page.click(selector);
  const sample = await page.eval(`(async () => {
    const timing = await window.adminQualificationTiming;
    delete window.adminQualificationTiming;
    if (!timing) return null;
    await new Promise(requestAnimationFrame);
    const entries = performance.getEntriesByType('resource').filter(entry =>
      entry.startTime >= timing.started && new URL(entry.name).pathname === ${JSON.stringify(path)});
    return { requestMs: entries.map(entry => Number(entry.duration.toFixed(1))),
      visibleMs: Number((timing.visible - timing.started).toFixed(1)) };
  })()`);
  assert.ok(sample?.requestMs.length > 0, operation + ': expected an actual request and a visible result');
  samples.push({ operation, ...sample });
}

async function captureAdmin(page, scene, check) {
  // Keep the same Staff session and data for each viewport, including the sections
  // below the fold on a phone. Text size is a DOM override, not an OS setting.
  const sections = [['', '#admin-page-title']];
  if (scene === 'he-thong') sections.push(['-van-hanh', '#system-status']);
  if (scene === 'nhat-ky') sections.push(['-ngay', '#audit-days'], ['-su-kien', '#audit-list li']);
  try {
    for (const width of [320, 390, 834, 1280, 1440]) {
      await page.viewport(width, 900);
      let titleSize;
      for (const scale of [100, 200]) {
        await page.eval(scale === 200
          ? "document.documentElement.style.fontSize = '200%'"
          : "document.documentElement.style.removeProperty('font-size')");
        const surfaces = [];
        for (const theme of ['light', 'dark']) {
          await page.send('Emulation.setEmulatedMedia', {
            features: [{ name: 'prefers-color-scheme', value: theme },
              { name: 'prefers-reduced-motion', value: 'reduce' }],
          });
          await frame(page);
          surfaces.push(await page.eval('getComputedStyle(document.body).backgroundColor'));
          for (const [suffix, target] of sections) {
            await page.eval(suffix
              ? `document.querySelector(${JSON.stringify(target)}).scrollIntoView({block: 'center', behavior: 'instant'})`
              : 'window.scrollTo(0, 0)');
            await frame(page);
            const variant = scale === 200 ? 'text200-' : '';
            const context = await page.capture(`admin-883-${scene}${suffix}-${width}x900-${variant}${theme}`, {
              scenario: '#883-admin-cross-group',
              state: scale === 200 ? 'active-staff-text200' : 'active-staff',
              requestedScene: { width, height: 900, scale, theme: 'system' },
              emulatedColorScheme: theme,
              target,
              ...(scale === 200 ? { textScaleLane: 'dom-override-geometry-only' } : {}),
              boundary: 'Admin CSR · App + Identity + PostgreSQL scratch',
            });
            check(context.effectiveTheme === theme, `#929 ${scene}${suffix} uses ${theme} at ${width}px/${scale}%`);
          }
        }
        check(surfaces[0] !== surfaces[1], `#883 ${scene} renders different surfaces at ${width}px/${scale}%`);
        const layout = await page.eval(`(() => {
          const root = document.documentElement;
          const title = document.querySelector('#admin-page-title');
          return { title: Boolean(title?.getClientRects().length),
            titleSize: title ? parseFloat(getComputedStyle(title).fontSize) : null,
            rootFont: getComputedStyle(root).fontSize, width: innerWidth, scrollWidth: root.scrollWidth };
        })()`);
        if (scene === 'nhat-ky' && scale === 200 && width <= 390) {
          check(await page.eval(`(() => {
            const label = document.getElementById('audit-actor').labels[0];
            return label.textContent.trim() === 'Người thực hiện' && label.clientHeight > 1 &&
              getComputedStyle(label).clipPath === 'none' && label.scrollWidth <= label.clientWidth &&
              label.scrollHeight <= label.clientHeight;
          })()`), `Nhật ký shows the full actor label at ${width}px/200%`);
        }
        if (scale === 100) titleSize = layout.titleSize;
        check(layout.title && layout.scrollWidth <= layout.width &&
          (scale === 100 || (layout.rootFont === '32px' && layout.titleSize > titleSize)),
        `#883 ${scene} ${width}px at ${scale}% root text (heading ${layout.titleSize}px, scroll width ${layout.scrollWidth}px)`);
      }
    }
  } finally {
    await page.eval("document.documentElement.style.removeProperty('font-size'); window.scrollTo(0, 0)");
    await page.send('Emulation.setEmulatedMedia', { features: [] });
    await page.viewport(1440, 900);
    await frame(page);
  }
}

// #1353 AC-04 on the real directory: nothing is asked while an input method composes, a short
// text asks nothing, a late answer to an older text shows nothing, and arrows plus Enter choose.
/** `wire` is the page's own interceptor, already paused on the member directory: two on one page
 *  would release each other's held answers. */
async function pickActorByKeyboard(page, wire, person, check) {
  const MEMBERS = '/api/v1/staff/members';
  const input = "document.querySelector('#audit-actor')";
  const typed = (text) => setInput(page, '#audit-actor', text);
  const quiet = () => page.eval('new Promise(r => setTimeout(r, 600))');
  const options = "document.querySelectorAll('#audit-actor-options [role=option]').length";
  const asked = wire.count('GET', MEMBERS);
  await typed('Q');
  await quiet();
  await page.eval(`${input}.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true }))`);
  await typed('Quản tri');
  await quiet();
  check(wire.count('GET', MEMBERS) === asked, '#1353 AC-04: one letter and a composition in progress ask nothing');

  // The answer to the first text is held while a second text is typed and answered.
  wire.holdResponse = { method: 'GET', suffix: MEMBERS };
  await page.eval(`${input}.dispatchEvent(new CompositionEvent('compositionend', { bubbles: true, data: 'trị' }))`);
  await typed('Thành viên 883');
  await wire.heldAnswer();
  wire.holdResponse = null;
  await typed('Quản trị Hai');
  await page.waitFor(`${options} > 0`, 'people for the newer text');
  const ids = () => page.eval("[...document.querySelectorAll('#audit-actor-options [role=option]')].map(el => el.dataset.person)");
  const before = await ids();
  await wire.releaseAnswer();
  await quiet();
  check(before.includes(person) && JSON.stringify(await ids()) === JSON.stringify(before),
    '#1353 AC-04: a late answer to the older text replaces nothing');

  const closed = await page.eval(`({ role: ${input}.getAttribute('role'), expanded: ${input}.getAttribute('aria-expanded'),
    list: document.getElementById(${input}.getAttribute('aria-controls'))?.getAttribute('role'), active: ${input}.getAttribute('aria-activedescendant') })`);
  check(closed.role === 'combobox' && closed.expanded === 'true' && closed.list === 'listbox' && closed.active === null,
    '#1353 AC-04: the field is a combobox over a listbox and marks nobody by itself ' + JSON.stringify(closed));
  await page.key('Escape');
  check(await page.eval(`${options} === 0 && document.activeElement?.id === 'audit-actor' && ${input}.value === 'Quản trị Hai'`),
    '#1353 AC-04: Escape closes the list and keeps the text');

  await typed('Quản trị Hai ');
  await page.waitFor(`${options} > 0`, 'the list again');
  for (let step = 0; step <= before.length; step++) {
    await page.key('ArrowDown');
    const marked = await page.eval(`document.getElementById(${input}.getAttribute('aria-activedescendant'))?.dataset.person ?? null`);
    if (marked === person) break;
  }
  await page.key('Enter');
  await page.waitFor(`document.querySelector('#audit-actor-chosen')?.dataset.person === ${JSON.stringify(person)} && document.activeElement?.id === 'audit-actor-clear'`,
    'Enter chooses the marked person and focus stays in the filter');
  check(true, '#1353 AC-04: arrows and Enter choose one person');

  // Dropping the choice returns to the field; a whole ID is read directly.
  await page.key('Enter');
  await page.waitFor("document.activeElement?.id === 'audit-actor'", 'the field is back with focus');
  const searches = wire.count('GET', MEMBERS);
  await typed(person);
  await page.waitFor(`${options} === 1`, 'the person behind a pasted ID');
  check(wire.count('GET', MEMBERS + '/' + person) === 1 && wire.count('GET', MEMBERS) === searches,
    '#1353 AC-04: a pasted ID reads that one member');
  await page.key('ArrowDown');
  await page.key('Enter');
  await page.waitFor(`document.querySelector('#audit-actor-chosen')?.dataset.person === ${JSON.stringify(person)}`, 'chosen by ID');
}

async function crossGroupQualification(staff, staff2, reporter, { origin, account, admin, principal, ctx, check }) {
  const samples = [];
  const reason = 'Hành trình liên nhóm #883 [Mẫu]';
  const created = await post(reporter, '/api/v1/reports', {
    kind: 'account_privacy_tech', target_id: null, reason: 'technical',
    details: 'Tài khoản thử cần kiểm tra phản hồi.', command_key: 'admin-cross-group-883',
  });
  assert.equal(created.status, 200, '#883 sample feedback submitted on Product');
  const reportId = created.body.report_id;
  const feedbackPath = '/api/v1/staff/feedback/' + reportId;
  const memberPath = '/members/' + principal;

  // Start with an anonymous Staff deep link. Complete both factors in the browser and check that
  // this exact route opens before using the rail to move across the remaining groups.
  await staff.goto(origin + memberPath);
  await staffSignInFull(staff, account, ctx, 'cross-group deep link');
  await staff.waitFor(`location.pathname === '${memberPath}' && ${q('#action-appoint')}`, 'deep-link member profile');
  await staff.click('#action-appoint');
  await staff.waitFor("Boolean(document.querySelector('#member-action-dialog')?.open)", 'appointment dialog');
  await staff.click('label[for=member-action-term-30d]');
  await setInput(staff, '#member-action-reason', reason);
  await measure(staff, '#member-action-confirm',
    "document.querySelector('#moderator-status')?.innerText.includes('Tới ')",
    'member-appointment', '/api/v1/staff/members/' + principal + '/moderator', samples);
  const members = await call(staff2, '/api/v1/staff/members?q=' + encodeURIComponent('Thành viên 883'));
  const member = members.body?.items?.find(item => item.principal_id === principal);
  check(members.status === 200 && member?.is_moderator && !member.admin_seat && Boolean(member.appointment_id),
    '#883 independent Staff read sees the persisted Moderator appointment and no Admin seat');
  await captureAdmin(staff, 'thanh-vien', check);

  // The appointed member can use the Product moderation API, while a browser tab carrying that
  // Product session must still see the separate Staff sign-in surface.
  const productQueue = await call(reporter, '/api/v1/moderation/works/queue');
  await reporter.goto(origin + '/moderation');
  await reporter.waitFor(q('#staff-sign-in-email'), 'Product Moderator sees the Staff sign-in gate');
  check(productQueue.status === 200 && !(await reporter.eval(q('#admin-shell'))),
    '#883 an appointed Product Moderator has a Product queue but no Staff shell');

  const group = async (name, ready) => {
    const link = `#admin-rail [data-destination=${name}]`;
    await staff.eval(`document.querySelector(${JSON.stringify(link)}).focus()`);
    await staff.key('Enter');
    await staff.waitFor(ready, name + ' after rail navigation');
  };
  await group('moderation', "location.pathname === '/moderation' && " + settled);
  const previous = (await panel(staff)).version;
  await confirmIntent(staff, '#automation-pause', 'cross-group pause', false, check);
  await staff.waitFor(settled + " && document.getElementById('automation-mode')?.dataset.mode === 'paused'", 'cross-group pause visible');
  const paused = await call(staff2, AUTOMATION);
  check(paused.status === 200 && paused.body.mode === 'paused' && paused.body.version === previous + 1,
    '#883 a second Staff session reads the saved emergency pause');
  await captureAdmin(staff, 'kiem-duyet', check);
  await confirmIntent(staff, '#automation-resume', 'cross-group resume', true, check);
  await staff.waitFor(settled + " && document.getElementById('automation-mode')?.dataset.mode === 'enabled'", 'resume for system checks');

  const row = '#fb-item-' + reportId;
  const dismissed = "document.querySelector('#fb-status')?.dataset.fbStatus === 'dismissed'";
  await group('feedback', "location.pathname === '/feedback' && " + q(row));
  await staff.click(row);
  await staff.waitFor(q('#fb-resolve-reason') + ' && ' + q('#fb-action-dismissed'), 'inline feedback conclusion from the list');
  await setInput(staff, '#fb-resolve-reason', reason);
  await measure(staff, '#fb-action-dismissed', dismissed,
    'feedback-resolution', feedbackPath + '/resolve', samples);
  const report = await call(staff2, feedbackPath);
  check(report.status === 200 && report.body.status === 'dismissed' && report.body.version === 2 &&
    report.body.staff.history.length === 1 && report.body.staff.history[0].actor_id === admin,
    '#883 independent Staff read sees one persisted feedback resolution by the signed-in Admin');
  await captureAdmin(staff, 'phan-hoi', check);
  await staff.eval('history.back()');
  await staff.waitFor(`location.pathname === '/feedback' && document.activeElement?.id === '${row.slice(1)}'`,
    'Back restores the feedback row focus');
  check(true, '#883 browser Back restores focus to the feedback row');

  await group('system', "location.pathname === '/system' && " + q('#system-status-facts'));
  // The facts are on the page before their first read answers.
  await staff.waitFor("document.querySelector('#system-status-facts')?.dataset.read === 'ready'", 'Hệ thống has read its facts');
  const status = await call(staff2, STATUS);
  const shown = await staff.eval("document.querySelector('#system-status-facts').dataset.version");
  check(status.status === 200 && status.body.automation.version === paused.body.version + 1 &&
    shown === String(status.body.automation.version),
    '#883 Hệ thống reads the same saved automation version ' + JSON.stringify({ paused: paused.body.version, saved: status.body?.automation?.version, shown }));
  await captureAdmin(staff, 'he-thong', check);

  await staff.click('#system-audit-link');
  await staff.waitFor("location.pathname === '/system/audit-log' && " + auditLoaded, 'cross-group audit');
  const events = await allAudit(staff2, 'actor=' + admin);
  const expected = [
    ['moderator_appointed', member.appointment_id],
    ['automation_paused', null],
    ['report_dismissed', reportId],
  ];
  const visible = await auditRows(staff);
  for (const [action, targetId] of expected) {
    const apiMatches = events.filter(event =>
      event.action_kind === action && event.actor_id === admin && event.target_id === targetId);
    const uiMatches = visible.filter(row =>
      row.action === action && row.actorId === admin && row.targetId === targetId);
    check(apiMatches.length === 1 && uiMatches.length === 1,
      `#883 Nhật ký matches ${action} for actor ${admin}, target ${targetId ?? 'none'} ` +
      `(API ${apiMatches.length}, DOM ${uiMatches.length})`);
  }
  await captureAdmin(staff, 'nhat-ky', check);

  const allEvents = await allAudit(staff2, '');
  const rowCount = "document.querySelectorAll('#audit-list [data-audit-row]').length";
  const readNext = () => staff.click('#audit-more-btn');
  await readNext();
  await staff.waitFor(`${auditLoaded} && ${rowCount} > 25`, 'second audit page warm-up');
  for (let sample = 0; sample < 3; sample++) {
    // Choosing the same days again reads the first page again.
    await staff.click('#audit-days');
    await staff.waitFor(q('#audit-days-any'), 'the day choices');
    await measure(staff, '#audit-days-any', `${auditLoaded} && ${rowCount} === 25`,
      'audit-first-page', AUDIT, samples);
    await measure(staff, '#audit-more-btn', `${auditLoaded} && ${rowCount} > 25`,
      'audit-next-page', AUDIT, samples);
  }
  console.log('#883 timing ' + JSON.stringify({ engine: await staff.eval('navigator.userAgent'),
    auditRows: allEvents.length, auditPageSize: 25, feedbackRows: 1, samples }));
}

// The two staff accounts and their seats already produced member and audit rows.
// Keep the real session and serve empty protobuf pages only for those two successful reads.
async function emptyLists(page, origin, check) {
  const listener = ({ sessionId, method, params }) => {
    if (sessionId !== page.sessionId || method !== 'Fetch.requestPaused') return;
    const { requestId, request, responseStatusCode } = params;
    if (responseStatusCode !== 200 || request.method !== 'GET') {
      return page.send('Fetch.continueRequest', { requestId });
    }
    return page.send('Fetch.fulfillRequest', {
      requestId, responseCode: 200, body: '',
      responseHeaders: [{ name: 'Content-Type', value: PROTOBUF }, { name: 'Cache-Control', value: 'no-store' }],
    });
  };
  page.cdp.listeners.push(listener);
  try {
    await page.viewport(1440, 900);
    const widthInRem = () => page.eval(`parseFloat(getComputedStyle(document.querySelector('.vk-admin-main')).maxInlineSize)
      / parseFloat(getComputedStyle(document.documentElement).fontSize)`);
    await page.goto(origin + '/system/analytics');
    await page.waitFor(q('#analytics-page'), 'analytics page');
    check(await widthInRem() === 64, 'Thống kê keeps its 64rem width');
    await page.send('Fetch.enable', { patterns: ['/api/v1/staff/members', AUDIT].map(path =>
      ({ urlPattern: origin + path + '*', requestStage: 'Response' })) });
    for (const [route, group, tabs] of [
      ['/moderation', 'mod', [['works', 'description-outline'], ['comments', 'chat-bubble-outline'], ['appeals', 'balance']]],
      ['/feedback', 'fb', [['feedback', 'mail'], ['escalated', 'flag-outline']]],
      ['/members', 'members', [[null, 'group']]],
      ['/system/audit-log', 'audit', [[null, 'history']]],
    ]) {
      await page.goto(origin + route);
      if (group === 'mod') await page.waitFor(settled, 'automation before measuring the queue');
      for (const [index, [tab, icon]] of tabs.entries()) {
        if (index) await page.click(`#${group}-tab-${tab}`);
        const root = `#${group}-results`;
        await page.waitFor(q(`${root} [data-icon="${icon}"]`), `#1444 ${tab ?? group} empty icon`);
        if (group === 'members') check(await widthInRem() === 64, 'Thành viên keeps its 64rem width');
        if (group === 'audit') check(await widthInRem() === 64, 'Nhật ký uses the 64rem width of the other lists');
        await page.eval('document.fonts.ready');
        await frame(page);
        const layout = await page.eval(`(() => {
          const results = document.querySelector('${root}');
          const top = results.querySelector('[data-icon]').parentElement.getBoundingClientRect();
          const panel = results.querySelector('.vk-ui-panel, .vk-admin-page-state');
          const end = panel.lastElementChild.getBoundingClientRect().bottom;
          const box = results.getBoundingClientRect();
          const lookup = document.querySelector('#mod-lookup-form');
          const statuses = document.querySelectorAll('#${group}-summary[role=status], ${root} [role=status]');
          return {
            one: [...statuses].filter(el => el.textContent.trim()).length === 1,
            size: top.width === 60 && top.height === 60,
            fits: lookup ? lookup.getBoundingClientRect().bottom <= innerHeight
              : Math.abs(top.top + end - box.top - box.bottom) < 2 && box.bottom >= innerHeight - 40,
          };
        })()`);
        check(layout.one && layout.size && layout.fits,
          `#1444 ${tab ?? group}: one empty status, 60px icon tile and available height (${JSON.stringify(layout)})`);
      }
    }
  } finally {
    await page.send('Fetch.disable');
    page.cdp.listeners = page.cdp.listeners.filter(item => item !== listener);
    await page.send('Page.close');
  }
}

// #1355 AC-08: keep the first Admin's Product tab and cookie jar across the Staff journey.
async function signBackIn(page, ctx, account, principal, check) {
  const { handle } = (await call(page, '/api/v1/me/profile')).body;
  assert.ok(principal && handle, 'registered member has a principal and a public handle');
  const logout = await signOut(page, ctx.base);
  check(logout.includes(204) && (await call(page, '/api/v1/auth/session')).body.state === 'anonymous',
    '#1476 AC-01: the registration session was revoked before login');
  await openAccount(page, ctx.base, 'anonymous');

  // Use this member's actual handle, not a made-up example. Even a direct request
  // bypassing browser validation must not distinguish these three failures.
  const login = '/api/v1/auth/login';
  const requests = captureRequest(page, 'POST', login);
  try {
    await fill(page, '#password-login-email', '@' + handle);
    await fill(page, '#password-login-password', account.password);
    await page.click('#password-login-submit');
    await page.waitFor("document.querySelector('#password-login-email-error')?.textContent.includes('Email chưa đúng')",
      'reject the public handle locally');
    check(requests.count() === 0, '#1476 AC-04: Web never sends the public handle');
  } finally { requests.close(); }

  const errors = [];
  for (const email of [account.email, 'unknown-1476@example.test', '@' + handle]) {
    const { status, body } = await post(page, login, { email, password: 'wrong-password-1476' });
    assert.equal(status, 401);
    assert.equal(body.error.code, 'invalid_credentials');
    errors.push(body.error);
  }
  check(errors.every(error => error.message && error.message === errors[0].message),
    '#1476 AC-04: identical refusals for known email, unknown email and real handle');

  await fill(page, '#password-login-email', account.email);
  await fill(page, '#password-login-password', account.password);
  await page.click('#password-login-submit');
  await page.waitFor(`${STANDING} === 'active'`, 'email sign-in after registration');
  check((await call(page, '/api/v1/auth/session')).body.principal_id === principal,
    '#1476 AC-01: email sign-in recovers the registered principal');
  return handle;
}

async function deleteProductAccount(page, base, principal, handle, password, check) {
  await page.send('Page.bringToFront');
  await openAccount(page, base, 'active');
  check((await call(page, '/api/v1/auth/session')).body.principal_id === principal,
    '#1476 AC-03: switching Staff accounts has not switched the Product session');
  await openSettings(page);
  await page.click('#account-management-link');
  await page.waitFor(q('#account-deletion-link'), 'account management');
  await page.click('#account-deletion-link');
  await page.waitFor(q('#open-account-deletion'), 'account deletion');
  await page.click('#open-account-deletion');
  await page.waitFor(q('#account-delete-password'), 'signed-in password proof');
  check(await page.eval("!document.querySelector('#account-delete-password-email')"),
    '#1476 AC-03: deletion asks for the password only');
  await fill(page, '#account-delete-password', password);
  await page.click('#confirm-account-deletion-password');
  await page.waitFor(`${STANDING} === 'anonymous' &&
    document.querySelector('#account-deletion-result')?.textContent.includes('Tài khoản đã được xóa vĩnh viễn')`,
    'deletion completed, not merely accepted');
  const oldProfile = await fetch(base + '/@' + handle, { redirect: 'manual' });
  check(oldProfile.status === 410 && (await call(page, '/api/v1/auth/session')).body.state === 'anonymous',
    '#1476 AC-03 / #1355 AC-08: registered member is gone and Product is signed out');
}

export async function adminSystemPhase(page, { args, check, openPage }) {
  if (!args.outbox) throw new Error('phase admin-system needs --outbox');
  if (!process.env.VINK_E2E_APP_BIN) throw new Error('phase admin-system needs VINK_E2E_APP_BIN');
  const origin = process.env.VINK_STAFF_ORIGIN;
  const app = process.env.VINK_E2E_APP_BIN;
  const cli = (...argv) => execFileSync(app, argv, { env: process.env, stdio: 'pipe' });
  const ctx = { args, base: args.base, seen: new Set() };
  const stamp = Date.now().toString(36);
  console.log('Vink Admin tự động duyệt, Hệ thống và Nhật ký (#882, real API + PostgreSQL):');

  const context = async () => (await page.cdp.send('Target.createBrowserContext', { disposeOnDetach: false })).browserContextId;
  const [admin1Ctx, admin2Ctx] = [await context(), await context()];
  const product1 = await openPage(admin1Ctx);
  const staff = await openPage(admin1Ctx);
  const product2 = await openPage(admin2Ctx);
  const staff2 = await openPage(admin2Ctx);
  const { principal: admin1, staff: account1 } = await enterAdmin(product1, ctx, `quan-tri-mot-882-${stamp}@vi-du.vn`, 'Quản trị Một 882 [Mẫu]');
  const handle = await signBackIn(product1, ctx, account1, admin1, check);
  const { principal: admin2, staff: account2 } = await enterAdmin(product2, ctx, `quan-tri-hai-882-${stamp}@vi-du.vn`, 'Quản trị Hai 882 [Mẫu]');
  assert.notEqual(admin1, admin2, 'two isolated principals');
  // The operator CLI seats both; its audit rows have no acting Staff principal (legacy shape).
  cli('admin', 'add', admin1, `${REASON} admin 1`);
  cli('admin', 'add', admin2, `${REASON} admin 2`);

  await staff.viewport(1440, 900);
  await staff2.viewport(1440, 900);
  await staff2.goto(origin + '/system');
  await staffSignInFull(staff2, account2, ctx, 'staff2');
  await emptyLists(await openPage(admin2Ctx), origin, check);

  // Admin Hai writes enough audit rows for two Nhật ký pages while its sign-in is recent, and
  // leaves automation enabled with the Hybrid policy.
  let state = (await call(staff2, AUTOMATION)).body;
  for (let i = 0; i < 14; i++) {
    for (const mode of state.mode === 'enabled' ? ['paused', 'enabled'] : ['enabled', 'paused']) {
      const res = await post(staff2, MODE, { expected_version: state.version, mode, reason: `${REASON} seed ${i}` });
      assert.equal(res.status, 200, `seed ${mode} ${JSON.stringify(res.body)}`);
      state = res.body;
    }
  }
  if (state.mode !== 'enabled') state = (await post(staff2, MODE, { expected_version: state.version, mode: 'enabled', reason: `${REASON} enable` })).body;
  if (state.work_review_policy !== 'hybrid') {
    state = (await post(staff2, MODE, { expected_version: state.version, work_review_policy: 'hybrid', reason: `${REASON} hybrid` })).body;
  }
  assert.equal(`${state.mode}/${state.work_review_policy}`, 'enabled/hybrid', 'seeded automation state');

  const principal = await enter(page, ctx, `thanh-vien-883-${stamp}@vi-du.vn`, 'Thành viên 883 [Mẫu]');
  await crossGroupQualification(staff, staff2, page, { origin, account: account1, admin: admin1, principal, ctx, check });
  state = (await call(staff2, AUTOMATION)).body;

  // ---- AC-01: policy, server readiness and MOD-14 shown apart, as the App reports them ---------
  const first = new Wire(staff);
  try {
    await first.enable(['*' + AUTOMATION + '*']);
    await staff.goto(origin + '/moderation');
    await staff.waitFor(settled + ` && document.getElementById('automation-mode')?.dataset.version === '${state.version}'`, 'automation panel read');
    const ui = await panel(staff);
    check(ui.mode === state.mode && ui.version === state.version && ui.policy === state.work_review_policy &&
      ui.readiness === state.evaluator_readiness && ui.routing === state.work_routing,
      '#882 AC-01: the panel shows the App’s mode, Works policy, readiness and routing separately');
    check(state.evaluator_readiness !== 'mock_#536' || state.work_routing === 'human_queue' || ui.note.includes('không phải AI thật'),
      '#882 AC-01: Mock #536 is never labelled as real AI');
    check((state.work_routing === 'human_queue') === ui.note.includes('AI chưa sẵn sàng, bài mới chờ người duyệt'),
      '#882 AC-01: an unready evaluator sends new Works to people and says why');
    check(ui.text.includes('Kết hợp') && !/mock|evaluator|#\d|\bv\d/i.test(ui.text),
      'the mode card names the policy in plain words, without build or version codes');
    check(binaryAnswer(first, AUTOMATION, 200), '#882 AC-01: automation reads negotiate Protobuf with no-store');
  } finally { await first.close(); }
  await checkNoOverflow(staff, '/moderation automation', check);

  // ---- AC-02: emergency stop with an old session, Thủ công without step-up, Kết hợp with it ---
  check(ageStaffSessions(10) >= 2, 'both Staff sessions are outside the reauthentication window');
  const writes = new Wire(staff);
  try {
    await writes.enable(['*' + AUTOMATION + '*']);
    await confirmIntent(staff, '#automation-policy-change', 'human', false, check, 'human');
    await staff.waitFor(settled + " && document.getElementById('automation-mode')?.dataset.policy === 'human'", 'human policy applied');
    check(writes.count('POST', MODE) === 1 && writes.count('GET', AUTOMATION) === 1 &&
      (await call(staff2, AUTOMATION)).body.work_review_policy === 'human',
      '#882 AC-02: Thủ công uses the current session and is read back');

    await confirmIntent(staff, '#automation-policy-change', 'cancelled hybrid', true, check, 'hybrid');
    await staff.waitFor("Boolean(document.querySelector('#reauth-dialog')?.open)", 'step-up for Kết hợp');
    await exhaustCode(staff, account1, ctx, check, 'Đổi chế độ duyệt tác phẩm: Kết hợp');
    await staff.key('Escape');
    await staff.waitFor("!document.querySelector('#reauth-dialog')?.open", 'step-up closes on Escape');
    let api = (await call(staff2, AUTOMATION)).body;
    check(writes.count('POST', MODE) === 2 && api.work_review_policy === 'human',
      '#882 AC-02: a cancelled step-up leaves the Works policy unchanged');

    await confirmIntent(staff, '#automation-pause', 'pause', false, check);
    await staff.waitFor(settled + " && document.getElementById('automation-mode')?.dataset.mode === 'paused'", 'paused by an old session');
    const stopped = (await call(staff2, AUTOMATION)).body;
    check(!(await staff.eval("Boolean(document.querySelector('#reauth-dialog')?.open)")) &&
      writes.count('POST', MODE) === 3 && writes.count('GET', AUTOMATION) === 2 &&
      stopped.mode === 'paused' && stopped.work_routing === 'human_queue' && stopped.version === api.version + 1,
      '#882 AC-02: an old Staff session pauses at once, then the panel reads the record back');
    check(await staff.eval(`(() => {
      const card = document.querySelector('#automation-mode');
      return card.textContent.includes('Đang dừng tự động duyệt') && card.textContent.includes('Mọi bài mới chờ người duyệt') &&
        card.textContent.includes('Thủ công') && [...card.querySelectorAll('button')].map(b => b.id).join() === 'automation-resume';
    })()`), '#882 AC-02: the stopped card says so once, keeps the policy apart and offers only the way back');

    await confirmIntent(staff, '#automation-resume', 'resume', true, check);
    await reauthenticate(staff, account1, ctx, check, { task: 'Chạy lại tự động duyệt', act: 'Chạy lại' });
    await staff.waitFor(settled + " && document.getElementById('automation-mode')?.dataset.mode === 'enabled'", 'resumed after step-up');
    api = (await call(staff2, AUTOMATION)).body;
    check(writes.count('POST', MODE) === 5 && writes.count('GET', AUTOMATION) === 4 && api.version === stopped.version + 1,
      '#882 AC-02: after step-up the confirmed change is sent once, after a version check, then read back');
    check(binaryAnswer(writes, MODE, 403) && binaryAnswer(writes, MODE, 200),
      '#882 AC-02: the browser reads the typed refusal and the binary success');

    check((await call(staff, '/api/v1/staff/auth/session')).body.staff.principal_id === admin1 &&
      (await call(product1, '/api/v1/auth/session')).body.principal_id === admin1,
      '#1476 AC-02: the confirmed Staff change and Product session belong to the registered member');
    await confirmIntent(staff, '#automation-policy-change', 'hybrid', true, check, 'hybrid');
    await staff.waitFor(settled + " && document.getElementById('automation-mode')?.dataset.policy === 'hybrid'", 'hybrid inside the new window');
    check(!(await staff.eval("Boolean(document.querySelector('#reauth-dialog')?.open)")),
      '#882 AC-02: a fresh sign-in changes the policy without another step-up');

    // ---- AC-04: a failed read-back keeps the written state and says so ----------------------
    writes.failBefore = { method: 'GET', suffix: AUTOMATION };
    await confirmIntent(staff, '#automation-pause', 'pause, read-back fails', false, check);
    await staff.waitFor("document.getElementById('mod-automation-notice')?.textContent.includes('chưa đọc lại được')", 'read-back failure notice');
    check((await panel(staff)).mode === 'paused' && (await call(staff2, AUTOMATION)).body.mode === 'paused',
      '#882 AC-04: a failed read-back shows the saved stop and asks for a fresh read');
    await staff.click('#mod-reload');
    await staff.waitFor(settled + " && document.getElementById('mod-automation-notice')?.textContent.trim() === ''", 'fresh read after failure');
    check((await panel(staff)).version === (await call(staff2, AUTOMATION)).body.version, '#882 AC-04: Đọc lại reconciles with the App');
  } finally { await writes.close(); }

  // ---- AC-03: system status and Nhật ký ----------------------------------------------------
  const reads = new Wire(staff);
  try {
    await reads.enable(['*' + STATUS + '*', '*' + AUDIT + '*', '*/api/v1/staff/members*']);
    await staff.eval("document.querySelector('#admin-rail [data-destination=system]').focus()");
    await staff.key('Enter');
    await staff.waitFor("location.pathname === '/system' && Boolean(document.getElementById('system-status-facts'))", 'keyboard opens Hệ thống');
    check(true, '#882 AC-04: the rail moves between groups with the keyboard');
    await staff.waitFor("document.getElementById('system-status-facts')?.dataset.read === 'ready'", 'the facts have been read');
    const status = (await call(staff, STATUS)).body;
    const facts = await staff.eval(`(() => { const d = document.getElementById('system-status-facts').dataset; return {
      mode: d.mode, version: Number(d.version), dead: Number(d.outboxDead),
      signIn: document.getElementById('system-staff-sign-in').dataset.enabled,
      deadText: document.getElementById('system-outbox-dead').textContent.trim() }; })()`);
    check(facts.mode === status.automation.mode && facts.version === status.automation.version &&
      facts.dead === status.outbox_dead_count && facts.signIn === String(status.staff.sign_in_enabled) &&
      facts.deadText === String(status.outbox_dead_count),
      '#882 AC-03: Hệ thống shows the operational facts the App reports');
    const page = await staff.eval(`(() => {
      const box = (el) => el.getBoundingClientRect(), near = (a, b) => Math.abs(a - b) < 1;
      const cards = [...document.querySelectorAll('.vk-admin-system-grid > *')], mode = document.getElementById('system-automation-mode');
      const actions = cards.map((card) => box(card.querySelector('.vk-admin-actions button')).bottom);
      return { beside: near(box(cards[0]).top, box(cards[1]).top), level: near(box(cards[0]).bottom, box(cards[1]).bottom) && near(...actions),
        mode: [mode?.dataset.kind, mode?.textContent.trim(), Boolean(mode?.querySelector('svg'))].join(),
        links: [...document.querySelectorAll('.vk-admin-system-link')].map((link) => [link.textContent.trim(), ...[...link.querySelectorAll('svg')].map((svg) => svg.dataset.icon)].join()) };
    })()`);
    check(page.beside && page.level, 'Hệ thống: the two cards share one height and one line of buttons ' + JSON.stringify(page));
    check(page.mode === (status.automation.mode === 'paused' ? 'danger,Đang dừng,true' : 'ok,Đang chạy,true'),
      'Hệ thống: a label with an icon says whether automation runs ' + page.mode);
    check(page.links.join(' | ') === 'Nhật ký quản trị,history,chevron-right | Thống kê,trending-up,chevron-right',
      'Hệ thống: each way out has its icon and one arrow ' + page.links.join(' | '));
    check(binaryAnswer(reads, STATUS, 200), '#882 AC-03: system status negotiates Protobuf with no-store');

    // Complete sign-in timestamps the response locally. Reload so both sides use
    // Identity's persisted authentication time from the same Staff session.
    await staff.goto(origin + '/system');
    await staff.waitFor(q('#system-status-facts'), 'Hệ thống with the persisted session');
    const { session } = (await call(staff, '/api/v1/staff/auth/session')).body;
    const times = await staff.eval(`['staff-authenticated-at', 'staff-expires-at'].map(id =>
      document.getElementById(id)?.querySelector('time')?.dateTime)`);
    check(Date.parse(times[0]) === Date.parse(session.authenticated_at) &&
      Date.parse(times[1]) === Date.parse(session.expires_at) && Date.parse(times[0]) < Date.parse(times[1]),
      '#929 the last sign-in and the session expiry show their own server timestamps ' +
      JSON.stringify({ times, authenticated: session.authenticated_at, expiry: session.expires_at }));

    // #1353 AC-03: a failed read is neither “Không có” nor 0.
    reads.failBefore = { method: 'GET', suffix: STATUS };
    await staff.goto(origin + '/system');
    await staff.waitFor("document.getElementById('system-status-facts')?.dataset.read === 'failed' && Boolean(document.querySelector('#system-status-read'))", 'failed status read');
    const unread = await staff.eval(`['system-automation-policy', 'system-automation-readiness', 'system-outbox-dead', 'system-staff-sign-in']
      .map(id => document.getElementById(id).textContent.trim())`);
    check(unread.every((text) => text === 'Chưa đọc được'), '#1353 AC-03: a failed read says “Chưa đọc được” for every fact ' + JSON.stringify(unread));
    await staff.click('#system-status-read');
    await staff.waitFor("document.getElementById('system-status-facts')?.dataset.read === 'ready'", 'status read again');
    check(await staff.eval("document.getElementById('system-outbox-dead').textContent.trim()") === String(status.outbox_dead_count),
      '#1353 AC-03: the number the App reports is shown, 0 included');

    // #1353 AC-03: the mode can be changed here; the dialog starts at the current one and waits.
    const chosen = "document.querySelector('#automation-policy-option input:checked')?.value";
    const waits = "document.querySelector('#automation-confirm-action')?.getAttribute('aria-disabled') === 'true'";
    await staff.click('#system-policy');
    await staff.waitFor("Boolean(document.querySelector('#automation-confirm')?.open) && " + chosen + " === " + JSON.stringify(status.automation.work_review_policy), 'mode dialog on Hệ thống');
    check(await staff.eval(waits), '#1353 AC-03: the current mode is chosen and cannot be sent again');
    await staff.click('label[for=automation-policy-option-human]');
    check(await staff.eval(`${chosen} === 'human' && !(${waits})`), '#1353 AC-03: another mode can be confirmed');
    await staff.key('Escape');
    await staff.waitFor("document.activeElement?.id === 'system-policy'", 'the mode dialog returns focus');

    reads.holdResponse = { method: 'GET', suffix: AUDIT };
    await staff.click('#system-audit-link');
    await reads.heldAnswer();
    await staff.waitFor(`Boolean(document.querySelector('#audit-summary')) && ${AUDIT_WAITING}.rows`, 'Nhật ký waiting rows');
    const waiting = await staff.eval(AUDIT_WAITING);
    check(waiting.rows && !waiting.seen && waiting.role === 'status' && waiting.said === 'Đang tải nhật ký…',
      'Nhật ký shows waiting rows and leaves the loading sentence to assistive technology ' + JSON.stringify(waiting));
    await reads.releaseAnswer();
    await staff.waitFor("location.pathname === '/system/audit-log' && " + auditLoaded, 'Nhật ký first page');
    const back = await staff.eval(backLink('audit-back'));
    check(back.shared && back.tag === 'A' && back.href === '/system' && back.name === 'Về Hệ thống' && back.arrows === 1,
      'Nhật ký uses the shared back link ' + JSON.stringify(back));
    const filters = await staff.eval(AUDIT_FIELDS);
    check(filters.shared && filters.level, 'Nhật ký filters are filled controls on one line ' + JSON.stringify(filters));
    await staff.waitFor("document.activeElement?.id === 'audit-heading'", 'focus enters Nhật ký');
    await staff.viewport(320, 900);
    await staff.eval("document.documentElement.style.fontSize = '200%'");
    for (const id of ['reload', 'actor', 'action-trigger', 'target-trigger', 'days', 'days-any', 'days-today', 'days-week', 'days-month',
      'days-from', 'days-until']) {
      await staff.key('Tab');
      await frame(staff);
      check(await staff.eval(`(() => {
        const el = document.activeElement;
        const box = el.getBoundingClientRect();
        return el.id === 'audit-${id}' && box.left >= 0 && box.right <= innerWidth && box.height >= 44 &&
          document.documentElement.scrollWidth <= innerWidth;
      })()`), '#929 reachable filter at 320px/200%: ' + id);
      if (id === 'action-trigger') {
        // A letter goes to the next choice that starts with it; Escape keeps the filter as it was.
        await staff.key('Enter');
        await staff.waitFor("document.activeElement?.dataset.key === ''", 'the keyboard opens the actions on the one in force');
        await staff.eval("document.activeElement.dispatchEvent(new KeyboardEvent('keydown', { key: 'b', bubbles: true, cancelable: true }))");
        const landed = await staff.eval(`(() => {
          const el = document.activeElement, box = el.getBoundingClientRect();
          return { text: el.innerText.trim(), inside: box.top >= 0 && box.bottom <= innerHeight && box.left >= 0 && box.right <= innerWidth };
        })()`);
        check(landed.text === 'Bật lại tự động duyệt' && landed.inside, 'a letter reaches an action at 320px/200% ' + JSON.stringify(landed));
        await staff.key('Escape');
        await staff.waitFor("document.activeElement?.id === 'audit-action-trigger' && !document.querySelector('#audit-reset')",
          'Escape closes the actions and filters nothing');
      }
      if (id === 'days') {
        await staff.key('Enter');
        await staff.waitFor(q('#audit-days-panel'), 'the keyboard opens the days');
      }
    }
    await staff.key('Escape');
    await staff.waitFor("document.activeElement?.id === 'audit-days' && !document.querySelector('#audit-days-panel')",
      'Escape closes the days and returns focus');
    await staff.eval("document.documentElement.style.removeProperty('font-size')");
    await staff.viewport(1440, 900);
    await auditCalendar(staff, reads, check);
    await pickActorByKeyboard(staff, reads, admin2, check);
    await staff.waitFor(`${auditLoaded} && document.querySelector('#audit-summary').textContent.includes('khớp bộ lọc')`, 'actor filter applied');
    const expected = await allAudit(staff, `actor=${admin2}`);
    let rows = await auditRows(staff);
    check(expected.length >= 28 && rows.length === 25 && Boolean(await staff.eval(q('#audit-more-btn'))),
      '#882 AC-03: Nhật ký pages the filtered events 25 at a time');
    const retry = "[...document.querySelectorAll('#audit-results button')].find(b => b.textContent.includes('Thử lại'))";
    reads.failBefore = { method: 'GET', suffix: AUDIT };
    await staff.click('#audit-more-btn');
    await staff.waitFor("document.querySelector('#audit-more .vk-ui-notice')?.innerText.includes('Chưa tải thêm được')", 'failed append says so');
    await frame(staff);
    assert.deepEqual(await auditRows(staff), rows, 'append failure retains the first page');
    const failed = await staff.eval(`(() => {
      const seen = ['#audit-more .vk-ui-notice', '#audit-more-btn'].map((id) => document.querySelector(id).getBoundingClientRect());
      return { top: seen[0].top, bottom: seen[1].bottom, height: innerHeight, focus: document.activeElement?.id,
        notices: document.querySelectorAll('#audit-results .vk-ui-notice').length,
        said: document.querySelector('#audit-more > [role=status]').textContent.includes('Chưa tải thêm được') };
    })()`);
    // The page scrolls by whole pixels while the rows have fractions of one.
    check(failed.top >= 0 && failed.bottom < failed.height + 1 && failed.focus === 'audit-more-btn' && failed.notices === 1 && failed.said,
      'the failed next page is said where the person pressed, and nowhere else ' + JSON.stringify(failed));
    await staff.click('#audit-more-btn');
    await staff.waitFor(`document.querySelectorAll('#audit-list [data-audit-row]').length > 25 && ${auditLoaded}`, 'retry appends');
    rows = await auditRows(staff);
    while (await staff.eval(q('#audit-more-btn'))) {
      const before = rows.length;
      await staff.click('#audit-more-btn');
      await staff.waitFor(`document.querySelectorAll('#audit-list [data-audit-row]').length > ${before} && ${auditLoaded}`, 'next audit page');
      rows = await auditRows(staff);
    }
    check(rows.length === expected.length && rows.every((row, i) => row.action === expected[i].action_kind &&
      row.actorId === expected[i].actor_id && row.targetId === expected[i].target_id &&
      Date.parse(row.at) === Date.parse(expected[i].occurred_at)),
      '#882 AC-03: every page follows the App’s newest-first order without gaps or repeats');
    check(await staff.eval(`(() => {
      const groups = [...document.querySelectorAll('#audit-list .vk-admin-audit-day')];
      const days = groups.map(group => new Set([...group.querySelectorAll('time')]
        .map(time => new Date(time.dateTime).toDateString())));
      return days.length > 0 && days.every(day => day.size === 1) &&
        new Set(days.flatMap(day => [...day])).size === days.length;
    })()`), 'pages sharing a local day append under a single heading');
    check(binaryAnswer(reads, AUDIT, 200), '#882 AC-03: audit pages negotiate Protobuf with no-store');
    const text = await staff.eval("document.querySelector('#audit-page').innerText");
    check(!text.includes(REASON), '#882 AC-03: no reason text reaches Nhật ký');

    // Keep a real, older filtered response in flight while the dates change.
    reads.holdResponse = { method: 'GET', suffix: AUDIT };
    await chooseFilter(staff, 'audit-target', 'automation');
    await reads.heldAnswer();
    await staff.click('#audit-days');
    await staff.waitFor(q('#audit-days-until'), 'the day fields');
    await setInput(staff, '#audit-days-from', '01/01/2000');
    await setInput(staff, '#audit-days-until', '01/01/2000');
    await staff.key('Escape');
    await staff.waitFor("document.querySelector('#audit-results')?.innerText.includes('Không có sự kiện khớp')",
      'no matches for a day before the scratch events');
    await reads.releaseAnswer();
    await captureState(staff, 'nhat-ky-trong');
    check(await staff.eval("document.querySelector('#audit-results')?.innerText.includes('Không có sự kiện khớp')"),
      'a late target response leaves the newer date filter empty');
    check(!(await staff.eval(q('#audit-more-btn'))), '#929 changing the filter drops the old pages and cursor');

    reads.failBefore = { method: 'GET', suffix: AUDIT };
    await staff.click('#audit-reset');
    await staff.waitFor('Boolean(' + retry + ')', 'retry on first-page error');
    await captureState(staff, 'nhat-ky-loi');
    await staff.eval('(' + retry + ').click()');
    await staff.waitFor(auditLoaded, 'filter cleared');
    check(await staff.eval("!document.querySelector('#audit-reset') && document.activeElement !== document.body"),
      'clearing the filter removes its button and keeps focus on the page');
    await chooseFilter(staff, 'audit-action', 'seat_added');
    await staff.waitFor(`${auditLoaded} && document.querySelector('#audit-summary').textContent.includes('khớp bộ lọc')`, 'seat filter applied');
    const seats = await allAudit(staff, 'action_kind=seat_added');
    rows = await auditRows(staff);
    const legacy = rows.filter((row) => row.legacy === 'true');
    check(seats.some((e) => e.actor_id === null && e.result === null) && legacy.length > 0 &&
      legacy.every((row) => row.text.includes('Không ghi nhận (bản ghi cũ)')) && rows.every((row) => row.action === 'seat_added'),
      '#882 AC-03: an older event without an actor stays readable');

    const auditGets = reads.count('GET', AUDIT);
    await staff.click('#audit-days');
    await staff.waitFor(q('#audit-days-from'), 'the day fields again');
    await setInput(staff, '#audit-days-from', '30/02/2026');
    await staff.key('Enter');
    await staff.waitFor("document.activeElement?.id === 'audit-days-from'", 'invalid date keeps focus on its field');
    check(reads.count('GET', AUDIT) === auditGets && (await staff.eval("document.querySelector('#audit-filters').innerText")).includes('Viết theo dạng 26/12/2026.'),
      '#882 AC-03: an invalid date is refused in place and sends nothing');
    await staff.key('Escape');
    check(await staff.eval("document.querySelector('#audit-days:not([data-selected])').innerText.trim() === 'Ngày'"),
      'closing the days drops a date that was never applied');
    await checkNoOverflow(staff, '/system/audit-log', check);

    await staff.click('#audit-days');
    await setInput(staff, '#audit-days-until', '30/02/2026');
    await staff.click('#audit-back');
    await staff.waitFor("location.pathname === '/system' && document.activeElement?.id === 'system-audit-link'",
      'back to Hệ thống restores the Nhật ký entry focus');
    await staff.eval('history.back()');
    await staff.waitFor("location.pathname === '/system/audit-log' && document.querySelectorAll('#audit-list [data-audit-row]').length > 0", 'Nhật ký restored');
    check(reads.count('GET', AUDIT) === auditGets, '#882 AC-03: returning to Nhật ký keeps the loaded rows without a new read');
    await staff.viewport(390, 844);
    await frame(staff);
    check(await staff.eval(`document.querySelector('#audit-action-trigger[data-selected="true"]')?.checkVisibility() &&
      document.querySelector('#audit-action-trigger').innerText.trim() === 'Cấp ghế Admin' && document.querySelector('#audit-reset').checkVisibility()`),
      'a phone still shows the filter in force after leaving and returning');
    await staff.viewport(1440, 900);
  } finally { await reads.close(); }

  // ---- #1353 AC-01: Tổng quan shows the App's own total, or says that it could not read it ----
  const COMMENTS = '/api/v1/staff/moderation/comments';
  const overview = new Wire(staff);
  try {
    const total = (await call(staff, COMMENTS + '?limit=1')).body.pending_total;
    await staff.goto(origin + '/');
    await staff.waitFor(q('#overview-page'), 'Tổng quan');
    await staff.waitFor(`document.querySelector('#overview-comments-waiting')?.textContent.trim() === ${JSON.stringify(total > 0 ? `${total} nhận xét đang chờ` : '')}`,
      'the waiting comments the App counts');
    check(await staff.eval(`JSON.stringify([...document.querySelectorAll('.vk-admin-group-card')].map(a => a.dataset.group)) === '["moderation","members","feedback","system"]'`),
      '#1353 AC-01: four groups in the agreed order');
    await overview.enable(['*' + COMMENTS + '*']);
    overview.failBefore = { method: 'GET', suffix: COMMENTS };
    await staff.click('#admin-rail [data-destination=system]');
    await staff.waitFor("location.pathname === '/system'", 'leave Tổng quan');
    await staff.eval('history.back()');
    await staff.waitFor("document.querySelector('#overview-comments-waiting')?.textContent.trim() === 'Chưa tải được số đang chờ'", 'a failed count');
    check(true, '#1353 AC-01: a failed count says so and shows no number');
  } finally { await overview.close(); }
  await captureAdmin(staff, 'tong-quan', check);
  await staff.goto(origin + '/khong-co');
  await staff.waitFor(q('#not-found-home'), '404');
  await captureState(staff, '404');

  // ---- #1353 AC-07: a seat lost on a member's page takes the member off the screen ----------
  await staff.goto(origin + '/members/' + principal);
  await staff.waitFor(`document.querySelector('#admin-page-title')?.textContent.includes('Thành viên 883')`, 'member page before seat loss');
  cli('admin', 'remove', admin1, `${REASON} seat loss on a profile`);
  try {
    await staff.click('#admin-rail [data-destination=members]');
    await staff.waitFor("document.querySelector('#admin-session')?.dataset.state === 'ineligible'", 'the refused read ends the Staff view');
    check(await staff.eval("!document.body.textContent.includes('Thành viên 883') && document.querySelector('h1')?.textContent.trim() === 'Ghế Admin của bạn đã bị thu hồi' && document.querySelector('#staff-to-product')?.getAttribute('href') === 'https://vink.forum'"),
      '#1353 AC-07: after the seat is lost the member data is gone and the page says why');
    await captureState(staff, 'mat-ghe');
  } finally { cli('admin', 'add', admin1, `${REASON} restore after the profile`); }

  // ---- AC-04: a seat lost while a read is in flight drops the late answer -------------------
  await staff.goto(origin + '/moderation');
  await staff.waitFor(settled, 'panel before seat loss');
  const late = new Wire(staff);
  const tab = await openPage(admin1Ctx);
  try {
    late.holdResponse = { method: 'GET', suffix: AUTOMATION };
    await late.enable(['*' + AUTOMATION + '*']);
    await staff.click('#mod-reload');
    await late.heldAnswer();
    cli('admin', 'remove', admin1, `${REASON} seat loss`);
    await tab.goto(origin + '/system');
    await tab.waitFor("document.querySelector('#admin-session')?.dataset.state === 'ineligible'", 'second tab sees the lost seat');
    await tab.eval("(() => { const c = new BroadcastChannel('vink-admin-session'); c.postMessage('changed'); c.close(); })()");
    await staff.waitFor("document.querySelector('#admin-session')?.dataset.state === 'ineligible'", 'first tab drops the Staff shell');
    await late.releaseAnswer();
    await frame(staff);
    check(await staff.eval("!document.getElementById('automation-status') && !document.querySelector('#admin-rail')"),
      '#882 AC-04: after the seat is lost a late automation answer restores nothing');
  } finally {
    await late.close();
    cli('admin', 'add', admin1, `${REASON} restore`);
  }

  // ---- #1492 AC-03: a page of the queue still on its way when the Admin signs in again --------
  check(ageStaffSessions(10) >= 1, 'age the session before the slow queue');
  await staff.goto(origin + '/moderation');
  await staff.waitFor(settled, 'automation before the slow queue');
  if ((await panel(staff)).mode === 'enabled') {
    await confirmIntent(staff, '#automation-pause', 'prepare slow queue', false, check);
    await staff.waitFor(settled + " && document.querySelector('#automation-mode')?.dataset.mode === 'paused'", 'paused before the slow queue');
  }
  const slow = new Wire(staff);
  try {
    slow.holdResponse = { method: 'GET', suffix: '/api/v1/staff/moderation/comments' };
    await slow.enable(['*/api/v1/staff/moderation/comments*']);
    await staff.click('#mod-tab-comments');
    await slow.heldAnswer();
    await confirmIntent(staff, '#automation-resume', 'resume over a slow queue', true, check);
    await signInAgain(staff, account1, ctx);
    await staff.waitFor(settled + " && document.querySelector('#automation-mode')?.dataset.mode === 'enabled'", 'resumed over the slow queue');
    await slow.releaseAnswer();
    await frame(staff);
    const queue = await staff.eval(`({ reload: document.getElementById('mod-reload').getAttribute('aria-disabled') ?? 'false',
      retry: [...document.querySelectorAll('#mod-results button')].some((b) => b.textContent.includes('Thử lại')) })`);
    check(queue.reload === 'false' && queue.retry, `#1492 AC-03: an answer of the old session leaves the queue ready to read again ${JSON.stringify(queue)}`);
    await staff.eval("[...document.querySelectorAll('#mod-results button')].find((b) => b.textContent.includes('Thử lại')).click()");
    await staff.waitFor("document.querySelector('#mod-tab-comments')?.getAttribute('aria-selected') === 'true' && !document.querySelector('#mod-results [aria-busy=true]') && ![...document.querySelectorAll('#mod-results button')].some((b) => b.textContent.includes('Thử lại'))", 'the queue reads in the new session');
  } finally { await slow.close(); }

  // Recovery on the same browser with a different Admin must discard the confirmed command.
  check(ageStaffSessions(10) >= 1, 'age the session before switching Admin');
  await staff.goto(origin + '/moderation');
  await staff.waitFor(settled, 'automation before switching Admin');
  if ((await panel(staff)).mode === 'enabled') {
    await confirmIntent(staff, '#automation-pause', 'prepare switch', false, check);
    await staff.waitFor(settled + " && document.querySelector('#automation-mode')?.dataset.mode === 'paused'", 'paused before switch');
  }
  const switched = new Wire(staff);
  try {
    await confirmIntent(staff, '#automation-resume', 'discard on switch', true, check);
    await staff.waitFor(q('#reauth-password'), 'step-up for the first Admin');
    check(expireStaffSessions(account1.email) > 0, 'expire the first Admin only');
    await fill(staff, '#reauth-password', account1.password);
    await staff.click('#reauth-submit');
    await staffSignInFull(staff, account2, ctx, 'switch Admin');
    await staff.waitFor(settled, 'second Admin reads automation');
    check(switched.count('POST', MODE) === 1 && (await call(staff2, AUTOMATION)).body.mode === 'paused' &&
      (await call(staff, '/api/v1/staff/auth/session')).body.staff.principal_id === admin2 &&
      await staff.eval("!document.body.textContent.includes('discard on switch')"),
      '#1359 AC-06: switching Admin discards the command and the previous reason');
  } finally { await switched.close(); }

  // The other Admin keeps the last seat. Only the first member is deleted.
  cli('admin', 'remove', admin1, `${REASON} release first seat before deletion`);
  await deleteProductAccount(product1, ctx.base, admin1, handle, account1.password, check);
  check((await call(staff, '/api/v1/staff/auth/session')).body.staff.principal_id === admin2,
    '#1476 AC-03: the second Admin still owns the current Staff session');
}
