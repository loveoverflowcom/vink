// Real-stack Chromium verification for Issue #881 (Vink Admin Phản hồi: Staff feedback lane and
// Moderator-escalated content reports) against live `vink-app`, `vink-identity`, the loopback
// `admin-host` and a dedicated scratch PostgreSQL (`vink_admin_feedback_scratch_web`).
import { randomUUID } from 'node:crypto';
import { q } from './auth-smoke.mjs';
import { createBot } from './admin-members-smoke.mjs';
import { requestBody } from './protobuf-request.mjs';
import { copyIdentity, longEmail } from './admin-identity.mjs';
import { checkTabs, collectElementAccessibility } from './visual-evidence.mjs';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { Wire, call, post, enter, enterAdmin } from './publication-author-smoke.mjs';
import { ageStaffSessions } from './staff-session.mjs';
import { adminReauthDialog, setInput, staffSignInFull, submitPublicWork } from './admin-moderation-smoke.mjs';

const frame = (page) => page.eval('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');

const feedbackPath = '/api/v1/staff/feedback';
const escalatedPath = '/api/v1/staff/moderation/reports';
const listIds = (page) => page.eval("[...document.querySelectorAll('#fb-list [data-fb-item]')].map(row => row.dataset.fbItem)");
const findRetry = "[...document.querySelectorAll('#fb-results button')].find(button => button.textContent.includes('Thử lại'))";

async function captureFeedback(page, scene, check, target = '#admin-page-title') {
  try {
    for (const width of [320, 390, 834, 1440]) {
      await page.viewport(width, 900);
      for (const scale of [100, 200]) {
        await page.eval("document.documentElement.style.fontSize = '" + scale + "%'");
        await frame(page);
        const geometry = await page.eval(`(() => {
          const root = document.documentElement;
          const main = document.getElementById('main');
          return innerWidth === ${width} && parseFloat(getComputedStyle(root).fontSize) === ${16 * scale / 100}
            && root.scrollWidth <= root.clientWidth + 1 && main.scrollWidth <= main.clientWidth + 1;
        })()`);
        check(geometry, '#928 ' + scene + ': no horizontal overflow at ' + width + 'px/' + scale + '% root text');
      }
      await page.eval("document.documentElement.style.removeProperty('font-size')");
      if (![390, 1440].includes(width)) continue;
      for (const theme of ['light', 'dark']) {
        await page.send('Emulation.setEmulatedMedia', {
          features: [{ name: 'prefers-color-scheme', value: theme }, { name: 'prefers-reduced-motion', value: 'reduce' }],
        });
        if (target === '#admin-page-title') {
          await page.eval('window.scrollTo(0, 0)');
        } else {
          await page.eval('document.querySelector(' + JSON.stringify(target) + ")?.scrollIntoView({block:'center'})");
        }
        await frame(page);
        check(await page.eval("matchMedia('(prefers-reduced-motion: reduce)').matches && getComputedStyle(document.documentElement).getPropertyValue('--vk-duration-short').trim() === '0ms'"),
          '#928 ' + scene + ': browser applies the reduced-motion duration at ' + width + 'px');
        const context = await page.capture('admin-feedback-' + scene + '-' + width + 'x900-' + theme, {
          scenario: '#928-admin-feedback',
          state: scene,
          requestedScene: { width, height: 900, scale: 100, theme: 'system' },
          emulatedColorScheme: theme,
          target,
          boundary: 'Admin CSR · App + Identity + PostgreSQL scratch',
        });
        check(context.effectiveTheme === theme, '#928 ' + scene + ': ' + theme + ' at ' + width + 'px');
      }
    }
  } finally {
    await page.eval("document.documentElement.style.removeProperty('font-size')");
    await page.send('Emulation.setEmulatedMedia', { features: [] });
    await page.viewport(1440, 900);
    await page.eval('window.scrollTo(0, 0)');
    await frame(page);
  }
}

// Seed pagination volume and a report referring to an older revision of the same work. The report opened and resolved by this flow came through
// real Product intake and Moderator escalation; both Staff pages are fetched from the App.
function seedPagination(workReport, closed = false) {
  const db = new URL(process.env.DATABASE_URL);
  assert.equal(db.pathname, '/vink_admin_feedback_scratch_web');
  assert.ok(['127.0.0.1', 'localhost', '[::1]'].includes(db.hostname));
  const sql = closed ? `
INSERT INTO user_reports (id, reporter_id, kind, work_id, revision_id, observed_version, reason, status, version, escalated_at)
SELECT ('eeeeeeee-0000-4000-8000-' || lpad(n::text, 12, '0'))::uuid,
       reporter_id, kind, work_id, revision_id, observed_version, reason, 'dismissed', 3, escalated_at
FROM user_reports CROSS JOIN generate_series(1, 50) n WHERE id = :'report_id'::uuid;
` : `
BEGIN;
INSERT INTO principals (id, display_name)
SELECT ('aaaaaaaa-0000-4000-8000-' || lpad(n::text, 12, '0'))::uuid, 'Người gửi mẫu ' || n
FROM generate_series(1, 25) AS n;

INSERT INTO user_reports (id, reporter_id, kind, reason, details)
SELECT ('bbbbbbbb-0000-4000-8000-' || lpad(n::text, 12, '0'))::uuid,
       ('aaaaaaaa-0000-4000-8000-' || lpad(n::text, 12, '0'))::uuid,
       'account_privacy_tech', 'technical', 'Chi tiết riêng của phản hồi mẫu ' || n
FROM generate_series(1, 25) AS n;

INSERT INTO revisions(id,work_id,title,document,content_hash,created_by,created_at)
SELECT 'dddddddd-0000-4000-8000-000000000025', rev.work_id, rev.title, rev.document,
       rev.content_hash, rev.created_by, rev.created_at - interval '1 day'
FROM user_reports r JOIN revisions rev ON rev.id = r.revision_id WHERE r.id = :'report_id'::uuid;

WITH seed AS (
  INSERT INTO user_reports (
    id, reporter_id, kind, work_id, revision_id, observed_version,
    reason, details, status, version, escalated_at
  )
  SELECT ('cccccccc-0000-4000-8000-' || lpad(n::text, 12, '0'))::uuid,
         ('aaaaaaaa-0000-4000-8000-' || lpad(n::text, 12, '0'))::uuid,
         r.kind, r.work_id, CASE WHEN n = 25 THEN 'dddddddd-0000-4000-8000-000000000025'::uuid ELSE r.revision_id END, r.observed_version,
         CASE WHEN n = 25 THEN 'harassment' ELSE r.reason END, 'Chi tiết riêng của báo cáo mẫu ' || n, r.status, r.version, r.escalated_at
  FROM user_reports AS r CROSS JOIN generate_series(1, 25) AS n
  WHERE r.id = :'report_id'::uuid
  RETURNING id
)
INSERT INTO user_report_events (report_id, version, disposition, actor_id, moderator_grant_id, reason)
SELECT seed.id, e.version, e.disposition, e.actor_id, e.moderator_grant_id, e.reason
FROM seed CROSS JOIN user_report_events AS e
WHERE e.report_id = :'report_id'::uuid AND e.disposition = 'escalated';
COMMIT;
`;
  execFileSync('psql', ['-XAtq', '-v', 'ON_ERROR_STOP=1', '-v', 'report_id=' + workReport], {
    env: {
      ...process.env,
      PGDATABASE: db.pathname.slice(1),
      PGHOST: db.hostname.replace(/^\[(.*)\]$/, '$1'),
      PGPORT: db.port,
      PGUSER: decodeURIComponent(db.username),
      PGPASSWORD: decodeURIComponent(db.password),
    },
    input: sql,
    stdio: ['pipe', 'pipe', 'pipe'],
  });
}

async function filterBehindClosed(page, origin, workReport, check) {
  seedPagination(workReport, true);
  await page.goto(origin + '/feedback');
  await page.waitFor(summaryReady('feedback'), 'new inbox');
  await page.click('#fb-tab-escalated');
  await page.waitFor(summaryReady('escalated'), 'closed first page');
  const closed = await call(page, escalatedPath + '?limit=50');
  assert.equal(closed.body.items.length, 50);
  assert.ok(closed.body.items.every(row => row.status === 'dismissed'));
  assert.equal(closed.body.supports_status_filter, true);
  const wire = new Wire(page);
  await wire.enable(['*' + escalatedPath + '?*']);
  try {
    wire.holdResponse = { method: 'GET', suffix: escalatedPath };
    await page.click('#fb-status-dismissed');
    await wire.heldAnswer();
    await page.click('#fb-status-open');
    const onlyOpen = "document.querySelector('[data-fb-status=escalated]') && !document.querySelector('[data-fb-status=dismissed], #fb-filter-scope')";
    await page.waitFor(onlyOpen, 'older open reports are on the very first filtered page');
    await wire.releaseAnswer();
    await frame(page);
    check(await page.eval(onlyOpen), '#1463 AC-01/02: 50 closed reports and a stale answer do not hide open work');
    // Replay the old App JSON shape on a fresh inbox. Only the capability field differs.
    await page.goto(origin + '/feedback');
    await page.waitFor(summaryReady('feedback'), 'legacy inbox');
    wire.hold = { method: 'GET', suffix: escalatedPath };
    await page.click('#fb-tab-escalated');
    const requestId = await wire.heldRequest();
    wire.hold = wire.held = null;
    const legacy = { items: closed.body.items, next_cursor: closed.body.next_cursor };
    await page.send('Fetch.fulfillRequest', {
      requestId, responseCode: 200,
      responseHeaders: [{ name: 'content-type', value: 'application/json' }, { name: 'cache-control', value: 'no-store' }],
      body: Buffer.from(JSON.stringify(legacy)).toString('base64'),
    });
    await page.waitFor(summaryReady('escalated'), 'old App page without the capability');
    const before = wire.count('GET', escalatedPath);
    await page.click('#fb-status-open');
    await page.waitFor("document.querySelector('#fb-filter-scope')?.innerText.includes('chỉ áp dụng cho các mục đã tải') && document.querySelector('#fb-more-btn') && !document.querySelector('#fb-list')", 'explicit fallback on legacy App');
    check(before === wire.count('GET', escalatedPath), '#1463 AC-08: no unsupported status parameter sent to the legacy App fixture');
  } finally {
    await wire.close();
  }
}

async function paginateAcrossTabs(page, check) {
  const wire = new Wire(page);
  const requests = [];
  const observe = (message) => {
    if (message.sessionId !== page.sessionId || message.method !== 'Network.requestWillBeSent') return;
    const url = new URL(message.params.request.url);
    if (message.params.request.method === 'GET' && [feedbackPath, escalatedPath].includes(url.pathname)) {
      requests.push(url);
    }
  };
  page.cdp.listeners.push(observe);
  await wire.enable(['*' + feedbackPath + '?*', '*' + escalatedPath + '?*']);
  try {
    const firstFeedback = await listIds(page);
    assert.equal(firstFeedback.length, 25, 'first feedback page');
    wire.hold = { method: 'GET', suffix: feedbackPath };
    await page.click('#fb-more-btn');
    const held = await wire.heldRequest();
    await page.click('#fb-tab-escalated');
    await page.waitFor(summaryReady('escalated'), 'escalated lane loaded while feedback next page is pending');
    const firstEscalated = await listIds(page);
    assert.equal(firstEscalated.length, 25, 'first escalated page');
    wire.hold = null;
    wire.held = null;
    await page.send('Fetch.failRequest', { requestId: held, errorReason: 'ConnectionRefused' });

    await page.click('#fb-status-actioned');
    await page.waitFor("document.querySelector('#fb-results .vk-ui-panel button') && !document.querySelector('#fb-more-btn')", 'no matching reports in the entire lane');
    const noMatches = `(() => {
      const panel = document.querySelector('#fb-results .vk-ui-panel');
      return panel?.innerText.includes('Không có mục nào khớp trạng thái “Đã xử lý”')
        && panel.querySelector('button')?.innerText.includes('Xóa bộ lọc')
        && !panel.innerText.includes('Hãy tải thêm trang');
    })()`;
    check(await page.eval(noMatches + " && !document.querySelector('#fb-filter-scope')"),
      '#1463: a server-filtered empty page offers Clear without a local-filter disclaimer');
    await captureFeedback(page, '07-filtered', check, '#fb-results .vk-ui-panel');
    await page.click('#fb-results .vk-ui-panel button');
    await page.waitFor("document.querySelectorAll('#fb-list [data-fb-item]').length === 25 && document.querySelector('#fb-more-btn')", 'clear restarts from page one');
    await page.click('#fb-more-btn');
    await page.waitFor("document.querySelectorAll('#fb-list [data-fb-item]').length === 26", 'escalated appends its own second page');
    assert.deepEqual((await listIds(page)).slice(0, 25), firstEscalated, 'escalated retains its first page');
    await page.click('#fb-tab-feedback');
    await page.waitFor("document.querySelector('#fb-more .vk-ui-notice')?.innerText.includes('Chưa tải thêm được')",
      'feedback says beside Tải thêm that its next page failed');
    check(await page.eval(`document.querySelectorAll('#fb-results .vk-ui-notice').length === 1 && !(${findRetry})
      && document.querySelector('#fb-more > [role=status]').textContent.includes('Chưa tải thêm được')`),
      'the failed page is said once, where the next try is');
    assert.deepEqual(await listIds(page), firstFeedback, 'feedback retains its first page on append failure');
    await page.click('#fb-more-btn');
    await page.waitFor("document.querySelectorAll('#fb-list [data-fb-item]').length > 25 && !document.querySelector('#fb-more .vk-ui-notice')", 'feedback retry appends its second page');
    assert.deepEqual((await listIds(page)).slice(0, 25), firstFeedback, 'feedback retains its first page after retry');
    const cursorsFor = (path) => requests.filter(url => url.pathname === path && url.searchParams.has('cursor'));
    const feedback = cursorsFor(feedbackPath);
    const escalated = cursorsFor(escalatedPath);
    check(feedback.length === 2 && feedback[0].search === feedback[1].search
      && escalated.length === 1 && escalated[0].searchParams.get('cursor') !== feedback[0].searchParams.get('cursor'),
    '#928 AC-01: failed append retries the identical feedback cursor across a tab switch; escalated uses its own cursor');
  } finally {
    page.cdp.listeners = page.cdp.listeners.filter(listener => listener !== observe);
    await wire.close();
  }
}

const summaryReady = (tab) =>
  `document.querySelector('#fb-tab-${tab}')?.getAttribute('aria-selected') === 'true' && ` +
  "/^(Không có|Đã tải)/.test(document.querySelector('#fb-summary')?.textContent.trim() ?? '')";

async function report(page, body) {
  const res = await post(page, '/api/v1/reports', body);
  assert.equal(res.status, 200, `report submission ${JSON.stringify(res.body)}`);
  return res.body.report_id;
}

function observeVersions(page, path) {
  const versions = [];
  const listener = ({ sessionId, method, params }) => {
    if (sessionId !== page.sessionId || method !== 'Network.requestWillBeSent') return;
    const { request } = params;
    if (request.method === 'POST' && new URL(request.url).pathname === path) {
      // ResolveReportRequest, field 4. Retain only the selected version, never the reason.
      versions.push(requestBody(request, { 4: ['related_decision_version', 'int'] })?.related_decision_version);
    }
  };
  page.cdp.listeners.push(listener);
  return () => {
    page.cdp.listeners = page.cdp.listeners.filter(l => l !== listener);
    return versions;
  };
}

async function confirmReason(page, button, reason) {
  await page.waitFor(q(button), button);
  await page.click(button);
  await page.waitFor(q('#mod-action-reason'), 'moderation reason dialog');
  await setInput(page, '#mod-action-reason', reason);
  await page.click('#mod-action-confirm');
}

async function tabTo(page, selector) {
  for (let i = 0; i < 40; i++) {
    if (await page.eval(`document.activeElement.matches(${JSON.stringify(selector)})`)) return;
    await page.key('Tab');
  }
  assert.fail('Tab did not reach ' + selector);
}


// Open the same reported work from the keyboard on both sides of the responsive breakpoints.
// Fixture #25 concerns an older revision. The title and author match #24, the reasons differ.
async function inboxRoundTrips(page, title, check) {
  const rows = await listIds(page);
  const primary = '#fb-item-' + rows[0];
  for (const [id, reason] of [[rows[0], 'Quấy rối'], [rows[1], 'Spam']]) {
    const { ax } = await collectElementAccessibility(page, '#fb-item-' + id);
    check(!ax.ignored && ax.role === 'link' && ax.name.includes(title)
      && ax.name.includes(reason) && /\d\d:\d\d/.test(ax.name),
    '#1460 AC-08: computed link name includes title, ' + reason + ' and time');
  }
  await tabTo(page, primary);
  try {
    for (const width of [320, 390, 834, 1280]) {
      await page.viewport(width, 900);
      for (const scale of [100, 200]) {
        await page.eval(`document.documentElement.style.fontSize = '${scale}%'`);
        for (const theme of ['light', 'dark']) {
          await page.send('Emulation.setEmulatedMedia', {
            features: [{ name: 'prefers-color-scheme', value: theme }, { name: 'prefers-reduced-motion', value: 'reduce' }],
          });
          const variant = `${width}x900-${scale}-${theme}`;
          const measure = async (state, target) => {
            await page.eval('document.fonts.ready');
            await page.eval(`document.querySelector('${target}').scrollIntoView({block:'start', behavior:'instant'})`);
            await frame(page);
            const fits = await page.eval(`(() => {
              const root = document.documentElement;
              const el = document.querySelector('${target}');
              const heading = el.querySelector('span, h1');
              return innerWidth === ${width} && parseFloat(getComputedStyle(root).fontSize) === ${16 * scale / 100}
                && [root, document.querySelector('#main'), el].every(e => e.scrollWidth <= e.clientWidth + 1)
                && heading.textContent === ${JSON.stringify(title)} && getComputedStyle(heading).fontFamily.includes('Literata')
                && !/actor=|grant=|hồ sơ v|quyết định đã thấy v|phiên bản đã thấy v|[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}/i.test(document.querySelector('#main').innerText);
            })()`);
            assert.ok(fits, state + ' title, privacy and overflow at ' + variant);
            const shot = await page.capture('admin-feedback-1443-' + state + '-' + variant, {
              scenario: '#1443-admin-feedback', state, target, requestedScene: { width, height: 900, scale, theme: 'system' },
              emulatedColorScheme: theme, boundary: 'Admin CSR · App + Identity + PostgreSQL scratch',
            });
            assert.equal(shot.effectiveTheme, theme);
          };
          await measure('inbox', primary);
          assert.ok(await page.eval(`(() => {
            const link = document.querySelector('${primary}');
            const row = link.closest('.vk-admin-row');
            const hit = el => {
              el.scrollIntoView({block:'center', behavior:'instant'});
              const box = el.getBoundingClientRect();
              return document.elementFromPoint(box.x + box.width/2, box.y + box.height/2)?.closest('a');
            };
            const author = row.querySelector('a.vk-admin-row__author');
            return link === document.activeElement && hit(row.querySelector('.vk-admin-row__chevron')) === link
              && hit(row.querySelector('.vk-admin-row__handle')) === link && hit(author) === author
              && getComputedStyle(row).backgroundColor === 'rgba(0, 0, 0, 0)';
          })()`), 'flat row and independent pointer targets at ' + variant);
          await page.key('Tab');
          assert.ok(await page.eval(`document.activeElement === document.querySelector('[data-fb-item="${rows[0]}"] a.vk-admin-row__author')`), 'Tab to author');
          await page.key('Tab');
          assert.ok(await page.eval(`document.activeElement.id === 'fb-item-${rows[1]}'`), 'Tab to next row');
          await page.key('Tab', 8);
          await page.key('Tab', 8);
          await page.key('Enter');
          await page.waitFor(`location.pathname === '/feedback/escalated/${rows[0]}' && document.querySelector('#fb-current-title-note')?.innerText === 'Tiêu đề hiện tại'`, 'current title for a different revision');
          assert.ok(await page.eval("document.querySelector('#fb-status').innerText.includes('Đã có bản công khai mới') && !document.querySelector('#fb-reference').open"));
          assert.ok(await page.eval("document.querySelector('#fb-new-revision-time time') && document.querySelector('#fb-work-author-email')?.dataset.emailState === 'verified'"));
          await measure('detail', '#feedback-detail-heading');
          if (await page.eval("document.activeElement.id === 'feedback-detail-heading'")) {
            await page.key('Tab', 8);
            await page.key('Tab', 8);
          }
          await tabTo(page, '#fb-back');
          await page.key('Enter');
          await page.waitFor(`location.pathname === '/feedback' && document.activeElement.matches('${primary}')`, 'keyboard Back to the same row ' + variant);
        }
      }
    }
    check(true, '#1443 AC-06 / #1460 AC-07/12/13: keyboard list → detail → same row at 4 widths × 2 scales × 2 themes');
  } finally {
    await page.eval("document.documentElement.style.removeProperty('font-size')");
    await page.send('Emulation.setEmulatedMedia', { features: [] });
    await page.viewport(1440, 900);
  }
}

async function checkDraft(page, reason, check) {
  check(await page.eval(`(() => {
    const reason = ${JSON.stringify(reason)};
    return [location.href, JSON.stringify(localStorage), JSON.stringify(sessionStorage)]
      .every(value => !value.includes(reason) && !value.includes(encodeURIComponent(reason)));
  })()`), '#1459 AC-07: neither storage nor URL contains the unsent reason');
}

async function reportLayout(page, state, target, check) {
  const scenario = '#1459-admin-feedback';
  const focus = { unavailable: '#fb-actions-heading', multiple: '#fb-candidates input:checked', closed: '#fb-resolution' }[state];
  try {
    for (const width of [320, 390, 834, 1280]) {
      await page.viewport(width, 900);
      for (const scale of [100, 200]) {
        await page.eval(`document.documentElement.style.fontSize = '${scale}%'`);
        for (const theme of ['light', 'dark']) {
          await page.send('Emulation.setEmulatedMedia', {
            features: [{ name: 'prefers-color-scheme', value: theme }, { name: 'prefers-reduced-motion', value: 'reduce' }],
          });
          await page.eval('document.fonts.ready');
          await frame(page);
          await page.eval(`document.querySelector('${target}').scrollIntoView({block:'center', behavior:'instant'})`);
          await frame(page);
          const fits = await page.eval(`(() => {
            const root = document.documentElement;
            const panel = document.getElementById('fb-actions');
            return innerWidth === ${width} && parseFloat(getComputedStyle(root).fontSize) === ${16 * scale / 100}
              && [root, document.querySelector('#main'), panel, document.querySelector('${target}')]
                .every(el => el.scrollWidth <= el.clientWidth + 1)
              && document.querySelector('.vk-admin-detail-area--evidence').clientWidth >= 7 * parseFloat(getComputedStyle(root).fontSize)
              && [...panel.querySelectorAll('.vk-admin-decision-person__text')].every(el => el.clientWidth >= 4 * parseFloat(getComputedStyle(root).fontSize))
              && !panel.querySelector('[role=tooltip], #fb-resolve-related')
              && panel.innerText.split('Chọn quyết định làm căn cứ').length <= 2;
          })()`);
          const name = `admin-feedback-1459-${state}-${width}x900-${scale}-${theme}`;
          if (focus) assert.ok(await page.eval(`document.activeElement.matches('${focus}')`), name + ': focus on ' + focus);
          if (state === 'single' || state === 'multiple') {
            const matches = await page.eval(`(() => {
              const panel = document.getElementById('fb-candidates');
              const probe = document.createElement('span');
              probe.hidden = true;
              panel.append(probe);
              try {
                const uses = (el, bg, fg) => {
                  probe.style.backgroundColor = 'var(--vk-' + bg + ')';
                  probe.style.color = 'var(--vk-' + fg + ')';
                  const token = getComputedStyle(probe), actual = getComputedStyle(el);
                  return token.backgroundColor === actual.backgroundColor && token.color === actual.color;
                };
                if (panel.dataset.count === '1') return uses(panel, 'success-container', 'on-success-container');
                const options = [...panel.querySelectorAll('.vk-ui-choice__target')];
                return options.length === 2 && options.every(el => el.querySelector(':checked')
                  ? uses(el, 'primary-container', 'on-primary-container')
                  : uses(el, 'surface-container-high', 'on-surface'));
              } finally { probe.remove(); }
            })()`);
            assert.ok(matches, name + ': decision card and picker use the theme colors');
          }
          assert.ok(fits, name + ': fits without overflow, compressed actor, manual version field or duplicate prompt');
          const context = await page.capture(name, {
            scenario, state, target, requestedScene: { width, height: 900, scale, theme: 'system' },
            emulatedColorScheme: theme, boundary: 'Admin CSR · App + Identity + PostgreSQL scratch',
          });
          assert.equal(context.effectiveTheme, theme, name);
        }
      }
    }
    check(true, `#1459 AC-10/12: ${state} fits 4 widths × 2 text sizes × 2 themes`);
  } finally {
    await page.eval("document.documentElement.style.removeProperty('font-size')");
    await page.send('Emulation.setEmulatedMedia', { features: [] });
    await page.viewport(1440, 900);
    await frame(page);
  }
}

async function escalateContent(mod, reporter, kind, target) {
  const id = await report(reporter, { kind, target_id: target, reason: 'spam', details: 'Mẫu #1459', command_key: randomUUID() });
  const path = '/api/v1/moderation/reports/' + id;
  const detail = await call(mod, path);
  assert.equal(detail.status, 200);
  const result = await post(mod, path + '/resolve', {
    expected_version: detail.body.version, disposition: 'escalated', reason: 'Đối chiếu nội dung.', related_decision_version: null,
  });
  assert.equal(result.status, 200);
  return id;
}

async function openModeration(staff, origin, id, target, bot = false) {
  await staff.goto(origin + '/feedback/escalated/' + id);
  await staff.waitFor(q('#fb-open-moderation a'), 'empty conclusion');
  if (bot) assert.ok(await staff.eval("document.querySelector('#fb-work-author-email')?.dataset.emailState === 'bot' && document.querySelector('#fb-work-author-email').textContent.includes('Bot')"));
  const before = await staff.eval('performance.timeOrigin');
  await staff.click('#fb-open-moderation a');
  await staff.waitFor(`location.pathname === '${target}' && new URL(location.href).searchParams.get('from') === '/feedback/escalated/${id}'`, 'same report and correct moderation target');
  return before;
}

async function returnToReport(staff, id, button, before) {
  await staff.waitFor(`document.querySelector('${button}')?.textContent.includes('Về báo cáo')`, 'return link');
  await staff.click(button);
  await staff.waitFor(`location.pathname === '/feedback/escalated/${id}' && document.activeElement.id === 'fb-actions-heading'`, 'return to conclusion');
  assert.equal(await staff.eval('performance.timeOrigin'), before, 'round trip did not replace the document');
}

/** Back from moderation to a report that cannot be read: the keyboard lands on what happened, reading
 * again leads on to the conclusion, and leaving goes to the inbox row, not into moderation again. */
async function failedReturn(staff, id, check) {
  const path = escalatedPath + '/' + id;
  const wire = new Wire(staff);
  await wire.enable(['*' + path]);
  const comeBack = async () => {
    await staff.click('#fb-open-moderation a');
    await staff.waitFor("document.querySelector('#work-back')?.textContent.includes('Về báo cáo')", 'moderation opened from the report');
    wire.failBefore = { method: 'GET', suffix: path };
    await tabTo(staff, '#work-back');
    await staff.key('Enter');
    await staff.waitFor(q('#fb-read-retry'), 'the report could not be read on return');
    await frame(staff);
    const focused = await staff.eval("document.activeElement?.id || document.activeElement?.tagName");
    check(focused === 'feedback-detail-heading', `#1492 AC-03: a failed return says so where the keyboard is (${focused})`);
  };
  try {
    await comeBack();
    await tabTo(staff, '#fb-read-retry');
    await staff.key('Enter');
    await staff.waitFor("document.activeElement?.id === 'fb-actions-heading'", 'reading again leads on to the conclusion');
    await comeBack();
    await staff.click('#fb-back');
    await staff.waitFor(`location.pathname !== '/feedback/escalated/${id}'`, 'left the unread report');
    await frame(staff);
    const left = await staff.eval("[location.pathname, document.activeElement?.id].join()");
    check(left === `/feedback,fb-item-${id}`, `#1492 AC-03: leaving it returns to the same inbox row (${left})`);
  } finally { await wire.close(); }
  await staff.click('#fb-item-' + id);
  await staff.waitFor(q('#fb-open-moderation a'), 'the report reads again');
}

async function commentRoundTrip(staff, staff2, origin, commenter, mod, reporter, workId, commenterId, authorId, check) {
  const created = await post(commenter, `/api/v1/works/${workId}/discussion/comments`, {
    target_id: null, body_format: 'plain', body: 'Nhận xét mẫu cho hai quyết định.', command_key: randomUUID(),
  });
  assert.equal(created.status, 201);
  const comment = created.body.comment_id;
  await staff.goto(origin + '/moderation');
  await staff.waitFor(q('#automation-mode'), 'queue ready');
  await staff.click('#mod-tab-comments');
  await staff.waitFor(q('#mod-item-comment-' + comment), 'comment in queue');
  await staff.click('#mod-item-comment-' + comment);
  await staff.waitFor(q('#comment-approve'), 'review queued comment');
  check(await staff.eval("document.querySelector('#comment-back').textContent.includes('Kiểm duyệt & AI')"), '#1459 AC-06: queue keeps its own back link');
  await staff.click('#comment-approve');
  await staff.waitFor(q('#comment-hide'), 'approved comment');
  const id = await escalateContent(mod, reporter, 'content_comment', comment);
  const target = '/moderation/comments/' + comment;
  const before = await openModeration(staff, origin, id, target);
  await confirmReason(staff, '#comment-hide', 'Ẩn nhận xét mẫu đầu tiên.');
  await staff.waitFor(q('#comment-restore'), 'first hide committed');
  await returnToReport(staff, id, '#comment-back', before);
  await staff.waitFor("document.querySelector('#fb-candidates')?.innerText.includes('Đã ẩn nhận xét')", 'one decision after hide');
  const historyPath = '/api/v1/staff/moderation/history/comments/' + comment;
  const first = (await call(staff2, historyPath)).body.events.find(e => e.action === 'hide');
  assert.ok(first.moderation_version > 0);
  const wire = new Wire(staff);
  const resolvePath = escalatedPath + '/' + id + '/resolve';
  const versions = observeVersions(staff, resolvePath);
  await wire.enable(['*' + escalatedPath + '/' + id, '*' + resolvePath]);
  try {
    // Hold the old detail across a second decision, then explicitly refresh.
    wire.holdResponse = { method: 'GET', suffix: escalatedPath + '/' + id };
    await staff.click('#fb-reload-detail');
    await wire.heldAnswer();
    await staff2.goto(origin + target);
    await confirmReason(staff2, '#comment-restore', 'Xem lại nhận xét mẫu.');
    await confirmReason(staff2, '#comment-hide', 'Ẩn lần nữa sau khi xem lại.');
    await staff2.waitFor(q('#comment-restore'), 'second hide committed');
    await wire.releaseAnswer();
    await staff.waitFor("document.querySelector('#fb-reload-detail')?.getAttribute('aria-disabled') !== 'true' && document.querySelector('#fb-candidates')?.dataset.count === '1'", 'old snapshot still contains one decision');
    await staff.click('#fb-reload-detail');
    await staff.waitFor("document.querySelectorAll('#fb-candidates input').length === 2", 'two recorded decisions');
    await frame(staff);
    const { nodes } = await staff.send('Accessibility.getFullAXTree');
    const group = nodes.filter(n => n.role?.value === 'radiogroup' && n.name?.value === 'Chọn quyết định làm căn cứ');
    check(group.length === 1 && await staff.eval(`(() => {
      const picker = document.querySelector('#fb-candidates');
      return picker.querySelectorAll('input').length === 2 && Number(picker.querySelector('input:checked')?.value) === ${first.moderation_version}
        && !/\\bv\\d+\\b/.test(picker.innerText) && ['Một', 'Hai'].every(n => picker.innerText.includes('Quản trị ' + n))
        && [...picker.querySelectorAll('label')].every(l => /Đã ẩn nhận xét.*\\d\\d:\\d\\d/.test(l.innerText));
    })()`), '#1459 AC-03: refreshed picker keeps the eligible choice and both labels without version numbers');
    await tabTo(staff, '#fb-candidates input:checked');
    await staff.key('ArrowUp');
    assert.ok(await staff.eval("document.querySelector('#fb-candidates input').checked"), 'keyboard selects the latest decision');
    await staff.key('ArrowDown');
    assert.equal(await staff.eval("Number(document.querySelector('#fb-candidates input:checked').value)"), first.moderation_version);
    await reportLayout(staff, 'multiple', '#fb-candidates', check);
    await staff.key('Tab');
    assert.equal(await staff.eval('document.activeElement.id'), 'fb-resolve-reason');
    await staff.send('Input.insertText', { text: 'Chọn lần ẩn đầu tiên.' });
    await staff.key('Tab');
    assert.equal(await staff.eval('document.activeElement.id'), 'fb-action-actioned');
    wire.drop = { method: 'POST', suffix: resolvePath };
    await staff.key('Enter');
    await staff.waitFor("document.querySelector('#fb-resolution time') && document.activeElement.id === 'fb-resolution'", 'lost ACK read back and focused');
    // Admin Two filed the report in Product and must be recused from reading it in Staff.
    const reportPath = escalatedPath + '/' + id;
    const recused = await call(staff2, reportPath);
    check(recused.status === 404 && !recused.body?.staff, '#1460: reporter has no Staff access to their own escalated report');
    const saved = await call(staff, reportPath);
    assert.equal(saved.status, 200, 'independent GET after the lost acknowledgement');
    const history = saved.body.staff.history;
    assert.deepEqual(versions(), [first.moderation_version]);
    check(wire.dropped === 1 && wire.count('POST', resolvePath) === 1 && history.length === 2
      && history.at(-1).related_decision_version === first.moderation_version
      && await staff.eval("!document.querySelector('#fb-unsent-draft')"),
    '#1459 AC-03/05/08/10: keyboard selection sends older hide, lost ACK reads one committed resolution without replay');
  } finally {
    await wire.close();
  }
  // Reload the real queue after the second hide. The legacy pagination seed sorts above it.
  await staff.goto(origin + '/feedback');
  await staff.waitFor(summaryReady('feedback'), 'feedback ready after hiding comment');
  await staff.click('#fb-tab-escalated');
  await staff.waitFor(summaryReady('escalated'), 'current escalated reports');
  const row = '[data-fb-item="' + id + '"]';
  if (!await staff.eval(`document.querySelector('${row}') !== null`)) await staff.click('#fb-more-btn');
  await staff.waitFor(q(row), 'hidden comment report in queue');
  check(await staff.eval(`(() => {
    const item = document.querySelector('${row}');
    const links = item.querySelectorAll('a');
    return item.innerText.includes('Nhận xét trong “') && item.innerText.includes('Nhận xét đã bị ẩn')
      && !item.innerText.includes('Nhận xét mẫu cho hai quyết định.') && !item.innerText.includes('Quản trị Hai 881')
      && links.length === 3 && !item.querySelector('a a')
      && links[1].pathname === '/members/${commenterId}' && links[2].pathname === '/members/${authorId}';
  })()`), '#1460 AC-02/05: two distinct authors and no comment body or reporter');
  await staff.eval(`document.getElementById('fb-item-${id}').focus()`);
  for (const principal of [commenterId, authorId]) {
    await staff.key('Tab');
    assert.ok(await staff.eval(`document.activeElement.pathname === '/members/${principal}'`), 'Tab follows comment and work author order');
  }
  await staff.key('Tab', 8);
  await staff.key('Tab', 8);
  await staff.key('Enter');
  await staff.waitFor(`location.pathname === '/feedback/escalated/${id}' && document.querySelectorAll('#fb-target-people a').length === 2`, 'comment detail has two people');
  check(await staff.eval(`document.querySelector('#fb-target-people a').pathname === '/members/${commenterId}'
    && document.querySelectorAll('#fb-target-people a')[1].pathname === '/members/${authorId}'
    && document.querySelector('#fb-comment-author-email')?.textContent === ${JSON.stringify(longEmail)}
    && document.querySelector('#fb-work-author-email')?.dataset.emailState === 'verified'
    && !document.querySelector('#fb-new-revision-time')
    && !document.querySelector('#main').innerText.includes('Nhận xét mẫu cho hai quyết định.')`),
  '#1460 AC-07/13: comment detail keeps both profile links without the hidden text');
}

async function botWork(staff, source) {
  const db = new URL(process.env.DATABASE_URL);
  assert.equal(db.pathname, '/vink_admin_feedback_scratch_web');
  assert.ok(['127.0.0.1', 'localhost', '[::1]'].includes(db.hostname));
  const bot = createBot('Bản tin mẫu 1459');
  const work = randomUUID(), rev = randomUUID(), id = randomUUID();
  assert.match(source, /^[0-9a-f-]{36}$/);
  execFileSync('psql', ['-XAtq', '-v', 'ON_ERROR_STOP=1'], {
    env: { ...process.env, PGDATABASE: db.pathname.slice(1), PGHOST: db.hostname.replace(/^\[(.*)\]$/, '$1'),
      PGPORT: db.port, PGUSER: decodeURIComponent(db.username), PGPASSWORD: decodeURIComponent(db.password) },
    input: `BEGIN;
      INSERT INTO works(id,owner_id) VALUES ('${work}','${bot}');
      INSERT INTO revisions(id,work_id,title,document,content_hash,created_by)
        SELECT '${rev}','${work}',title,document,content_hash,'${bot}' FROM revisions WHERE id='${source}';
      INSERT INTO work_publications(work_id,audience,lifecycle,generation,intent_revision_id,intent_generation,
        ever_public,public_epoch,policy_version,min_review_level)
        VALUES ('${work}','public','active',2,'${rev}',2,'{}',0,1,'moderator');
      INSERT INTO work_revision_moderation(work_id,revision_id,moderation,decision_version,policy_version,review_level)
        VALUES ('${work}','${rev}','pending',1,1,'moderator');
      INSERT INTO moderation_cases(id,subject_kind,work_id,revision_id,content_digest,decision_version,
        target_content_owner,target_work_owner,origin,version,state)
        SELECT '${id}','work_revision',work_id,id,content_hash,1,'${bot}','${bot}','human_policy',1,'queued'
        FROM revisions WHERE id='${rev}';
      COMMIT;`, stdio: 'pipe',
  });
  const path = '/api/v1/staff/moderation/works/cases/' + id;
  const claim = await post(staff, path + '/claim', { expected_version: 1 });
  assert.equal(claim.status, 200);
  const approval = await post(staff, path + '/conclude', { expected_version: claim.body.version, verdict: 'approved', reason: null });
  assert.equal(approval.status, 200);
  return { workId: work, revisionId: rev };
}

async function caseRoundTrip(staff, origin, mod, reporter, work, bot, check) {
  const id = await escalateContent(mod, reporter, 'content_work', work.workId);
  const before = await openModeration(staff, origin, id, '/moderation/works/' + work.workId, bot);
  const open = '#work-open-case-' + work.revisionId;
  await staff.waitFor(q(open), 'intervention available');
  await staff.click(open);
  await staff.waitFor(q('#work-case-claim'), 'intervention opened');
  assert.ok(await staff.eval(`document.querySelector('#work-case-back').textContent.includes('Về báo cáo')
    && new URL(document.querySelector('#work-case-to-work').href).searchParams.get('from') === '/feedback/escalated/${id}'`));
  await staff.click('#work-case-claim');
  const reject = bot ? '#work-verdict-reject' : '#work-case-decision-reject';
  await staff.waitFor(q(reject), 'intervention claimed');
  await staff.click('label:has(' + reject + ')');
  const reason = bot ? '#work-author-message' : '#work-case-reason';
  await staff.waitFor(q(reason), 'reason for rejecting the public revision');
  await setInput(staff, reason, 'Vi phạm quy tắc nội dung.');
  await staff.click('#work-case-conclude');
  await staff.waitFor(bot ? q('#work-return') : "document.querySelector('#work-case-state')?.textContent.includes('Đã kết luận')", 'case closed');
  await returnToReport(staff, id, bot ? '#work-return' : '#work-case-back', before);
  await staff.waitFor("document.querySelector('#fb-candidates')?.innerText.includes('Đã thu hồi bản bị báo cáo')", 'intervention appears on report');
  check(true, '#1459 AC-05: real withdrawal through ' + (bot ? 'bot' : 'member') + ' case returns to the same report');
}

async function resolutionRoundTrips({ staff, staff2, origin, author, mod, admin1Product, admin2Product, admin1Account, ctx, base, check }) {
  const { workId, revisionId } = await submitPublicWork(author, base, '[Mẫu] Kết luận báo cáo', 'Bản đầu tiên để kiểm tra kết luận.');
  const work = '/api/v1/works/' + workId;
  const approve = async (revision) => {
    const queue = await call(mod, '/api/v1/moderation/works/queue');
    const item = queue.body.find(c => c.work_id === workId && c.revision_id === revision);
    assert.ok(item, 'case for the exact revision');
    const path = '/api/v1/moderation/works/cases/' + item.id;
    const claim = await post(mod, path + '/claim', { expected_version: item.version });
    assert.equal(claim.status, 200);
    const approved = await post(mod, path + '/conclude', {
      expected_version: claim.body.version, verdict: 'approved', reason: 'Duyệt bản công khai.',
    });
    assert.equal(approved.status, 200);
  };
  const publish = async (revision) => {
    const state = await call(author, work + '/publication/state');
    const result = await post(author, work + '/publication/' + (revision ? 'request-public' : 'set-private'), {
      command_key: randomUUID(), expected_generation: state.body.generation, revision_id: revision,
    });
    assert.equal(result.status, 200, JSON.stringify(result.body));
  };
  const changed = '#fb-action-content-changed';
  const changedLabel = 'Đóng do nội dung đã thay đổi';
  const showChanged = async (page, id) => {
    await page.goto(origin + '/feedback/escalated/' + id);
    await page.waitFor(q(changed), 'author change permits closing');
    assert.ok(await page.eval(`document.querySelector('${changed}').textContent.includes('${changedLabel}')
      && document.querySelector('#fb-action-dismissed').textContent.includes('Bỏ qua báo cáo')
      && !document.querySelector('#fb-action-actioned, #fb-open-moderation, #fb-candidates input')`));
  };
  const closeChanged = async (page, id, reason) => {
    await showChanged(page, id);
    await setInput(page, '#fb-resolve-reason', reason);
    await page.click(changed);
    await page.waitFor(`document.querySelector('#fb-status')?.dataset.fbStatus === 'content_changed'
      && document.querySelector('#fb-resolution')?.textContent.includes('${changedLabel}')
      && document.querySelector('#fb-history [data-fb-disposition=content_changed]')?.textContent.includes('${changedLabel}')`, reason);
    const saved = await call(page, escalatedPath + '/' + id);
    const event = saved.body.staff.history.at(-1);
    assert.equal(event.disposition, 'content_changed');
    assert.equal(event.reason, reason);
    assert.equal(event.related_decision_version ?? null, null);
    assert.deepEqual(saved.body.staff.resolution_options.allowed_dispositions, []);
  };
  await approve(revisionId);
  const comments = work + '/discussion/comments';
  const created = await post(author, comments, { command_key: randomUUID(), body_format: 'plain', body: 'Nhận xét sẽ tự gỡ.' });
  assert.equal(created.status, 201);
  const comment = created.body.comment_id;
  assert.equal((await post(mod, '/api/v1/moderation/comments/' + comment + '/decisions', { expected_version: 1, action: 'approve' })).status, 200);
  const removed = await escalateContent(mod, admin1Product, 'content_comment', comment);
  assert.equal((await call(author, comments + '/' + comment, { method: 'DELETE' })).status, 200);
  await closeChanged(staff2, removed, 'Người viết đã tự gỡ nhận xét.');

  const hidden = await escalateContent(mod, admin2Product, 'content_work', workId);
  await publish();
  await showChanged(staff, hidden);
  await setInput(staff, '#fb-resolve-reason', 'Bài đã chuyển riêng tư.');
  await publish(revisionId);
  await staff.click(changed);
  await staff.waitFor(`document.querySelector('#fb-resolve-error')?.textContent.includes('vừa thay đổi')
    && document.querySelector('#fb-open-dismiss') && !document.querySelector('${changed}, #fb-action-actioned')`, 'real 409 reloads options after republication');
  assert.equal((await call(staff, escalatedPath + '/' + hidden)).body.staff.history.length, 1);
  await publish();
  await closeChanged(staff, hidden, 'Bài đã chuyển riêng tư.');
  await publish(revisionId);

  const older = await escalateContent(mod, admin2Product, 'content_work', workId);
  const draftPath = '/api/v1/drafts/' + workId;
  const draft = await call(author, draftPath);
  const saved = await call(author, draftPath, {
    method: 'PUT', headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ expected_version: draft.body.version, document: { format: 'markdown', source: '# Bản thứ hai\n\nBản mới thay bản đầu.' } }),
  });
  assert.equal(saved.status, 200);
  const tags = await call(author, draftPath + '/tags');
  const snapshot = await post(author, work + '/snapshots', {
    command_key: randomUUID(), expected_draft_version: saved.body.version, expected_metadata_version: tags.body.version,
  });
  assert.equal(snapshot.status, 201);
  const next = snapshot.body.revision_id;
  assert.notEqual(next, revisionId);
  await publish(next);
  await approve(next);
  await closeChanged(staff, older, 'Tác giả đã đăng bản mới.');
  check(true, '#1461 AC-04/05/09: comment removal, private work, superseded revision and stale action on republication');

  const correction = await escalateContent(mod, admin2Product, 'content_work', workId);
  const before = await openModeration(staff, origin, correction, '/moderation/works/' + workId);
  check(ageStaffSessions(10) >= 1, 'Staff sign-in predates the five-minute correction window');
  const correctPath = `/api/v1/staff/moderation/works/${workId}/revisions/${next}/corrections`;
  const correctionWire = new Wire(staff);
  try {
    await confirmReason(staff, '#work-correct-reject-' + next, 'Sửa sai và rút đúng bản bị báo cáo.');
    await adminReauthDialog(staff, admin1Account, ctx);
    await staff.waitFor("document.querySelector('#work-action-notice')?.textContent.includes('Đã đổi quyết định thành từ chối')", 'correction committed');
    assert.deepEqual(correctionWire.responses.filter(r => r.path === correctPath).map(r => r.status), [403, 200],
      'one refusal before MFA and one accepted correction afterwards');
    assert.equal(correctionWire.count('POST', correctPath), 2);
  } finally {
    await correctionWire.close();
  }
  await returnToReport(staff, correction, '#work-back', before);
  await staff.waitFor("document.querySelector('#fb-candidates')?.textContent.includes('Đã rút bản bị báo cáo (sửa sai)')", 'correction in eligible decisions');
  assert.ok(await staff.eval(`document.querySelector('#fb-candidates').dataset.count === '1'
    && document.querySelector('#fb-action-actioned').textContent.includes('Ghi đã xử lý')
    && !!document.querySelector('#fb-action-dismissed') && !document.querySelector('${changed}')`));
  const history = await call(staff, '/api/v1/staff/moderation/history/works/' + workId);
  const decision = history.body.events.find(e => e.revision_id === next && e.publicly_withdrawn);
  assert.ok(decision?.decision_version);
  await setInput(staff, '#fb-resolve-reason', 'Đã rút bản bị báo cáo.');
  await staff.click('#fb-action-actioned');
  await staff.waitFor("document.querySelector('#fb-status')?.dataset.fbStatus === 'actioned'", 'correction accepted');
  const resolved = await call(staff, escalatedPath + '/' + correction);
  assert.equal(resolved.body.staff.history.at(-1).related_decision_version, decision.decision_version);
  check(true, '#1461 AC-02/09: Admin correction is the sole eligible decision and is committed');

  await staff.goto(origin + '/feedback');
  await staff.waitFor(summaryReady('feedback'), 'feedback loaded');
  await staff.click('#fb-tab-escalated');
  await staff.waitFor(summaryReady('escalated'), 'escalations loaded');
  await staff.click('#fb-more-btn');
  await staff.waitFor(q('#fb-item-' + older), 'latest reports loaded after pagination fixtures');
  await staff.click('#fb-status-content_changed');
  await staff.waitFor("document.querySelectorAll('#fb-list [data-fb-item]').length === 2", 'only changed items in this Staff lane');
  // Admin One filed the comment report, so recusal keeps it out of their queue.
  assert.deepEqual((await listIds(staff)).sort(), [hidden, older].sort());
  assert.ok(await staff.eval(`[...document.querySelectorAll('#fb-list [data-fb-item]')].every(row =>
    row.dataset.fbStatus === 'content_changed' && row.innerText.includes('${changedLabel}'))`));
  await staff.click('#fb-tab-feedback');
  await staff.waitFor("!document.querySelector('#fb-status-content_changed') && !!document.querySelector('#fb-list')", 'account feedback resets the content filter');

  await staff.goto(origin + '/system/audit-log');
  await staff.waitFor(q('#audit-action-trigger'), 'audit filters ready');
  await staff.click('#audit-action-trigger');
  await staff.waitFor("document.querySelector('#audit-action [data-key=report_content_changed]')?.checkVisibility()", 'audit actions');
  await staff.eval("document.querySelector('#audit-action [data-key=report_content_changed]').click()");
  await staff.waitFor(`document.querySelector('#audit-summary')?.textContent.includes('khớp bộ lọc')
    && document.querySelectorAll('#audit-list [data-audit-row]').length === 3`, 'three changed reports in audit');
  const rows = await staff.eval(`[...document.querySelectorAll('#audit-list [data-audit-row]')].map(row =>
    [row.dataset.auditAction, row.dataset.auditTargetId, row.innerText])`);
  assert.deepEqual(rows.map(row => row[1]).sort(), [removed, hidden, older].sort());
  check(rows.every(([kind, , text]) => kind === 'report_content_changed' && text.includes('Đóng báo cáo do nội dung đã thay đổi')),
    '#1461 AC-08: separate detail, inbox and audit labels and filters');
}

export async function adminFeedbackPhase(page, { args, check, openPage }) {
  if (!args.outbox) throw new Error('phase admin-feedback needs --outbox');
  if (!process.env.VINK_E2E_APP_BIN) throw new Error('phase admin-feedback needs VINK_E2E_APP_BIN');
  const base = args.base;
  const origin = process.env.VINK_STAFF_ORIGIN;
  const app = process.env.VINK_E2E_APP_BIN;
  const ctx = { args, base, seen: new Set() };
  const stamp = Date.now().toString(36);
  const author = page;
  console.log('Vink Admin Phản hồi (#881, real API + PostgreSQL):');

  const context = async () => (await page.cdp.send('Target.createBrowserContext', { disposeOnDetach: false })).browserContextId;
  const [admin1Ctx, admin2Ctx, modCtx, reporterCtx] = [await context(), await context(), await context(), await context()];
  const admin1Product = await openPage(admin1Ctx);
  const staff = await openPage(admin1Ctx);
  const admin2Product = await openPage(admin2Ctx);
  const staff2 = await openPage(admin2Ctx);
  const mod = await openPage(modCtx);
  const reporter = await openPage(reporterCtx);

  const principalAuthor = await enter(author, ctx, `tac-gia-881-${stamp}@vi-du.vn`, 'Tác giả 881 [Mẫu]');
  const { principal: principalAdmin1, staff: admin1Account } = await enterAdmin(admin1Product, ctx, `quan-tri-mot-881-${stamp}@vi-du.vn`, 'Quản trị Một 881 [Mẫu]');
  const { principal: principalAdmin2, staff: admin2Account } = await enterAdmin(admin2Product, ctx, `quan-tri-hai-881-${stamp}@vi-du.vn`, 'Quản trị Hai 881 [Mẫu]');
  const principalMod = await enter(mod, ctx, `nguoi-duyet-881-${stamp}@vi-du.vn`, 'Người duyệt 881 [Mẫu]');
  const principalReporter = await enter(reporter, ctx, longEmail, 'Người báo 881 [Mẫu]');
  assert.equal(new Set([principalAuthor, principalAdmin1, principalAdmin2, principalMod, principalReporter]).size, 5, 'five isolated principals');

  execFileSync(app, ['admin', 'add', principalAdmin1, 'verify web #881 admin 1'], { env: process.env, stdio: 'pipe' });
  execFileSync(app, ['admin', 'add', principalAdmin2, 'verify web #881 admin 2'], { env: process.env, stdio: 'pipe' });
  execFileSync(app, ['moderator', 'appoint', principalMod, 'never', 'verify web #881 moderator'], { env: process.env, stdio: 'pipe' });

  await staff.viewport(1440, 900);
  await staff.goto(origin + '/feedback');
  await staffSignInFull(staff, admin1Account, ctx, 'staff1');
  await staff2.viewport(1440, 900);
  await staff2.goto(origin + '/feedback');
  await staffSignInFull(staff2, admin2Account, ctx, 'staff2');

  // ---- AC-04 (part): empty lane, failed read with retry ------------------------------------
  await staff.goto(origin + '/feedback');
  await staff.waitFor(summaryReady('feedback'), 'feedback lane loaded');
  check(
    await staff.eval(`(() => {
      const panel = document.querySelector('#fb-results .vk-ui-panel');
      const region = document.querySelector('#fb-results').getBoundingClientRect();
      const box = panel.getBoundingClientRect();
      return panel.innerText.trim() === 'Hộp phản hồi đang trống'
        && Math.abs(box.y + box.height / 2 - region.y - region.height / 2) <= 1
        && getComputedStyle(panel).textAlign === 'center' && !document.querySelector('#fb-filter-scope, #fb-more')
        && getComputedStyle(document.querySelector('#fb-summary')).position === 'absolute';
    })()`),
    '#881 AC-04 / #1443 AC-04: an empty feedback lane shows one centered message without filter-scope note or visible summary',
  );

  await captureFeedback(staff, '07-empty', check, '#fb-results .vk-ui-panel');

  // ---- Seed: two private feedback items, one from Admin Một, one escalated work report -------
  const secret = `Email cũ của tôi bị lộ ở trang hồ sơ ${stamp}`;
  const f1 = await report(reporter, { kind: 'account_privacy_tech', target_id: null, reason: 'privacy', details: secret, command_key: `f1-${stamp}` });
  const f2 = await report(reporter, { kind: 'account_privacy_tech', target_id: null, reason: 'technical', details: 'Trang Bàn viết tải chậm.', command_key: `f2-${stamp}` });
  const f3 = await report(admin1Product, { kind: 'account_privacy_tech', target_id: null, reason: 'account', details: 'Admin Một tự gửi phản hồi.', command_key: `f3-${stamp}` });

  const auto = await call(staff, '/api/v1/staff/moderation/automation');
  if (auto.body.mode !== 'paused') {
    const paused = await post(staff, '/api/v1/staff/moderation/automation/mode', { expected_version: auto.body.version, mode: 'paused', reason: 'verify #881 pause automation' });
    assert.equal(paused.status, 200);
  }
  const title = '[Mẫu] Phản hồi #881 · Những buổi chiều mưa trên phố cũ và tiếng võng đong đưa ngoài ngõ ' + stamp;
  const { workId, revisionId } = await submitPublicWork(author, base, title, 'Khổ thơ bị báo cáo #881.\n\nCó dấu ỹ ỷ ữ.');
  const workQueue = await call(mod, '/api/v1/moderation/works/queue');
  const workCase = workQueue.body.find((c) => c.work_id === workId && c.revision_id === revisionId);
  const claimed = await post(mod, `/api/v1/moderation/works/cases/${workCase.id}/claim`, { expected_version: workCase.version });
  const approved = await post(mod, `/api/v1/moderation/works/cases/${workCase.id}/conclude`, { expected_version: claimed.body.version, verdict: 'approved', reason: 'Duyệt để kiểm thử báo cáo #881.' });
  assert.equal(approved.status, 200, 'moderator approves the reported work');
  const workReport = await report(reporter, { kind: 'content_work', target_id: workId, reason: 'spam', details: 'Bài này lặp lại quảng cáo.', command_key: `w-${stamp}` });
  const publicWork = await fetch(base + '/api/v1/works/' + workId + '/publication');
  assert.equal(publicWork.status, 200);
  assert.ok(!(await publicWork.text()).includes(longEmail));
  const productQueue = await call(mod, '/api/v1/moderation/reports');
  const productItem = productQueue.body.items.find((r) => r.report_id === workReport);
  assert.ok(productItem, 'moderator sees the content report');
  const detail = await call(mod, '/api/v1/moderation/reports/' + workReport);
  assert.equal(detail.status, 200);
  assert.equal(detail.body.staff, undefined);
  assert.ok(!JSON.stringify([productQueue.body, detail.body]).includes(longEmail));
  assert.ok(!await mod.eval("document.body.innerText.includes(" + JSON.stringify(longEmail) + ")"));
  const escalated = await post(mod, `/api/v1/moderation/reports/${workReport}/resolve`, {
    expected_version: productItem.version, disposition: 'escalated', reason: 'Cần Admin xem thêm #881', related_decision_version: null,
  });
  assert.equal(escalated.status, 200, `moderator escalates ${JSON.stringify(escalated.body)}`);

  // Retry after a failed first read keeps the lane and loads it.
  const listWire = new Wire(staff);
  await listWire.enable(['*/api/v1/staff/feedback*']);
  listWire.failBefore = { method: 'GET', suffix: '/api/v1/staff/feedback' };
  await staff.click('#fb-reload');
  await staff.waitFor("document.querySelector('#fb-summary')?.textContent.includes('Chưa tải được')", 'failed lane read');
  const retried = await staff.eval(`(() => { const b = [...document.querySelectorAll('#fb-results button')].find(b => b.textContent.includes('Thử lại')); b?.click(); return Boolean(b); })()`);
  check(retried, '#881 AC-04: a failed lane read offers Thử lại');
  await staff.waitFor(`Boolean(document.getElementById('fb-item-${f1}')) && Boolean(document.getElementById('fb-item-${f2}'))`, 'retry loads the feedback lane');
  check(
    listWire.responses.some((r) => r.path === '/api/v1/staff/feedback' && r.contentType === 'application/protobuf' && r.cache === 'no-store'),
    '#881 AC-01: the feedback lane negotiates application/protobuf with no-store',
  );
  await listWire.close();

  seedPagination(workReport);
  await staff.click('#fb-reload');
  await staff.waitFor(summaryReady('feedback'), 'feedback pagination fixtures loaded');
  await paginateAcrossTabs(staff, check);

  // ---- AC-01: two lanes, privacy in the list, Back keeps tab/page/scroll/focus ------------------------
  const listText = await staff.eval("document.querySelector('#fb-list')?.textContent ?? ''");
  check(!listText.includes(secret) && !listText.includes(principalReporter) && !listText.includes('Chi tiết riêng'), '#881 AC-01: the inbox shows neither the reporter nor their words');
  check(
    !(await staff.eval(`Boolean(document.getElementById('fb-item-${workReport}'))`)),
    '#881 AC-01: the feedback lane does not list escalated content reports',
  );
  await checkTabs(staff, check, '#fb-tabs', [
    ['fb-tab-feedback', 'fb-panel'], ['fb-tab-escalated', 'fb-panel'],
  ]);
  await staff.key('ArrowRight');
  check(await staff.eval("document.activeElement?.id === 'fb-tab-escalated' && document.activeElement?.getAttribute('aria-selected') === 'true' && document.querySelector('#fb-tab-feedback').tabIndex === -1"),
    '#928 AC-05: arrow key moves focus and selection within the tablist');
  await staff.key('Tab');
  check(await staff.eval("document.activeElement?.id === 'fb-status-all'"), '#928 AC-05: Tab leaves the tablist from its selected tab');
  const reload = await collectElementAccessibility(staff, '#fb-reload');
  check(reload.ax.role === 'button' && reload.ax.name === 'Đọc lại hộp', 'the icon-only inbox refresh keeps its name');
  await staff.waitFor(summaryReady('escalated'), 'escalated lane loaded');
  check(
    await staff.eval(`Boolean(document.getElementById('fb-item-${workReport}')) && !document.getElementById('fb-item-${f1}')`),
    '#881 AC-01: the escalated lane lists only the escalated content report',
  );
  check(!(await staff.eval("document.getElementById('fb-list')?.textContent.includes('Chi tiết riêng')")),
    '#928 AC-02: escalated inbox excludes reporter details');
  check(
    await staff.eval(`(() => {
      const row = document.querySelector('[data-fb-item="${workReport}"]');
      const primary = document.getElementById('fb-item-${workReport}');
      const authorLink = row?.querySelector('a.vk-admin-row__author');
      return Boolean(row && primary && authorLink)
        && !primary.contains(authorLink)
        && authorLink.getAttribute('href') === '/members/${principalAuthor}'
        && authorLink.textContent.includes('Tác giả 881')
        && row.textContent.includes('Phản hồi #881')
        && !/hồ sơ v|quyết định đã thấy v|phiên bản đã thấy v/.test(row.textContent)
        && !row.textContent.includes('${workId}');
    })()`),
    '#1443 AC-05 / #1460 AC-01/13: escalated row shows title and separate author link without version labels or IDs',
  );
  await captureFeedback(staff, '07-inbox', check);
  await staff.click('#fb-status-actioned');
  await staff.waitFor("document.querySelector('#fb-results .vk-ui-panel button') && !document.querySelector('#fb-more-btn')", 'no actioned items in the complete queue');
  check(await staff.eval("!document.getElementById('fb-filter-scope') && !document.querySelector('#fb-results .vk-ui-panel__message')"),
    '#928 AC-01 / #1443 AC-04: no filter scope or duplicate advice when all pages have loaded');
  await staff.click('#fb-status-all');
  await staff.waitFor("document.querySelectorAll('#fb-list [data-fb-item]').length === 25 && document.querySelector('#fb-more-btn')", 'status filter cleared');
  await staff.click('#fb-more-btn');
  await staff.waitFor(q('#fb-item-' + workReport), 'appended the original report again');

  await inboxRoundTrips(staff, title, check);
  const openedRow = '#fb-item-' + workReport;
  await staff.eval("document.querySelector(" + JSON.stringify(openedRow) + ").scrollIntoView({block:'center'})");
  await frame(staff);
  const beforeBack = await staff.eval('scrollY');
  assert.ok(beforeBack > 0, 'the second-page row requires scrolling');
  const escalatedIds = await listIds(staff);
  await staff.click(openedRow);
  await staff.waitFor(
    `location.pathname === '/feedback/escalated/${workReport}' && document.querySelector('#fb-escalation')?.textContent.includes('Cần Admin xem thêm #881')`,
    'escalated report detail shows the Moderator reason',
  );
  check(
    await staff.eval(`(() => {
      const esc = document.querySelector('#fb-escalation');
      const heading = document.querySelector('#admin-page-title');
      const targetPeople = document.querySelector('#fb-target-people');
      const publicLink = document.querySelector('#fb-view-public-work');
      const ref = document.querySelector('#fb-reference');
      return Boolean(esc && heading && targetPeople && publicLink && ref)
        && heading.textContent.includes('Phản hồi #881')
        && targetPeople.textContent.includes('Tác giả 881')
        && document.querySelector('#fb-work-author-email')?.textContent === 'tac-gia-881-${stamp}@vi-du.vn'
        && !document.querySelector('#fb-new-revision-time')
        && publicLink.getAttribute('href')?.startsWith('https://vink.forum/w/')
        && esc.textContent.includes('Người duyệt 881')
        && esc.textContent.includes('Kiểm duyệt viên')
        && Boolean(esc.querySelector('a[href="/members/${principalMod}"]'))
        && !/actor=|grant=/.test(esc.textContent)
        && !ref.hasAttribute('open')
        && document.querySelector('#fb-details-body')?.textContent.includes('lặp lại quảng cáo');
    })()`),
    '#1443 AC-01/03/08 / #1460 AC-07: detail shows work title, author, public link, and moderator identity without actor=/grant=',
  );
  await captureFeedback(staff, '08-open', check);
  await captureFeedback(staff, '08-conclusion', check, '#fb-actions-title');
  await staff.eval('history.back()');
  await staff.waitFor(
    `location.pathname === '/feedback' && document.querySelector('#fb-tab-escalated')?.getAttribute('aria-selected') === 'true' && document.activeElement?.id === 'fb-item-${workReport}'`,
    'Back restores the escalated tab and focuses the opened row',
  );
  assert.deepEqual(await listIds(staff), escalatedIds, 'Back restores the appended page');
  check(Math.abs(await staff.eval('scrollY') - beforeBack) <= 2, '#928 AC-01: Back restores lane, pages, scroll and focus');

  const coldStaff = await openPage(admin1Ctx);
  await coldStaff.goto(origin + '/feedback/escalated/' + workReport);
  await coldStaff.waitFor("Boolean(document.querySelector('#fb-escalation'))", 'cold escalated deep link reads its detail');
  await copyIdentity(coldStaff, 'report', '#fb-reporter-email', '#fb-copy-reporter-email', '#fb-reference', '#fb-copy-report-id', workReport, check);
  await coldStaff.click('#fb-back');
  await coldStaff.waitFor("location.pathname === '/feedback' && " + summaryReady('escalated'),
    'explicit Back from a cold deep link opens its source lane');

  // ---- AC-02: no manual decision-version field; open moderation -> unpublish -> return to report -----
  await staff.click(`#fb-item-${workReport}`);
  await staff.waitFor("document.querySelector('#fb-candidates')?.dataset.state === 'empty' && Boolean(document.querySelector('#fb-open-moderation a'))", 'no recorded decision yet');
  check(
    await staff.eval("!document.querySelector('#fb-action-actioned') && !document.querySelector('#fb-resolve-related') && Boolean(document.querySelector('#fb-open-dismiss'))"),
    '#1459 AC-01: escalated report without eligible decision shows Mở trang kiểm duyệt + Bỏ qua báo cáo, without Ghi đã xử lý or #fb-resolve-related',
  );
  await reportLayout(staff, 'empty', '#fb-open-moderation', check);
  await failedReturn(staff, workReport, check);
  const workResolvePath = escalatedPath + '/' + workReport + '/resolve';
  const workWire = new Wire(staff);
  const workVersions = observeVersions(staff, workResolvePath);
  await workWire.enable(['*' + workResolvePath, '*/api/v1/staff/moderation/history/works/' + workId]);
  await staff.click('#fb-open-dismiss');
  await staff.waitFor("Boolean(document.querySelector('#fb-action-dismissed')) && document.activeElement?.id === 'fb-resolve-reason'", 'inline dismiss opens and focuses reason');
  await staff.click('#fb-action-dismissed');
  await staff.waitFor("document.querySelector('#fb-resolve-reason')?.getAttribute('aria-invalid') === 'true' && document.activeElement?.id === 'fb-resolve-reason'",
    'missing reason is announced and focused for dismissed');
  check(workWire.count('POST', workResolvePath) === 0, '#928 AC-03: dismiss requires a reason before sending');
  await setInput(staff, '#fb-resolve-reason', 'Đã gỡ bản công khai vi phạm.');
  await staff.click('#fb-cancel-dismiss');
  await staff.waitFor("Boolean(document.querySelector('#fb-open-moderation a'))", 'canceling dismiss returns to Mở trang kiểm duyệt');

  // A second Admin can conclude a different report while its draft owner is away.
  const away = 'cccccccc-0000-4000-8000-000000000003';
  await staff2.goto(origin + '/feedback/escalated/' + away);
  await staff2.waitFor(q('#fb-open-dismiss'), 'another report without a decision');
  await staff2.click('#fb-open-dismiss');
  await staff2.waitFor(q('#fb-resolve-reason'), 'draft before another Admin closes it');
  const kept = '  Nháp lúc đang hậu kiểm.  ';
  await setInput(staff2, '#fb-resolve-reason', kept);
  await staff2.click('#fb-cancel-dismiss');
  const awayOrigin = await staff2.eval('performance.timeOrigin');
  await staff2.click('#fb-open-moderation a');
  await staff2.waitFor(q('#work-unpublish-btn'), 'draft owner in moderation');
  const otherPath = escalatedPath + '/' + away;
  const closedAway = await post(staff, otherPath + '/resolve', {
    expected_version: (await call(staff, otherPath)).body.version,
    disposition: 'dismissed', reason: 'Đã có báo cáo trùng.', related_decision_version: null,
  });
  assert.equal(closedAway.status, 200);
  await returnToReport(staff2, away, '#work-back', awayOrigin);
  check(await staff2.eval(`document.querySelector('#fb-draft-note')?.textContent === ${JSON.stringify(kept)}
    && !document.querySelector('#fb-resolve-reason')`), '#1459 AC-07/08: closed while away keeps the exact unsent text separately');

  const beforeModeration = await staff.eval('performance.timeOrigin');
  await tabTo(staff, '#fb-open-moderation a.vk-ui-button--filled');
  await staff.key('Enter');
  await staff.waitFor(
    `location.pathname === '/moderation/works/${workId}' && document.querySelector('#work-back')?.textContent.includes('Về báo cáo')`,
    'moderation page shows Về báo cáo when opened from an escalated report',
  );
  await staff.waitFor(q('#work-unpublish-btn'), 'post-review available');
  await checkDraft(staff, 'Đã gỡ bản công khai vi phạm.', check);
  const postReview = await call(staff, `/api/v1/staff/moderation/works/${workId}/post-review`);
  assert.equal(postReview.status, 200, 'post-review readable');
  await confirmReason(staff, '#work-unpublish-btn', 'Hậu kiểm rút bản công khai sau báo cáo #881.');
  await staff.waitFor("document.querySelector('#work-action-notice')?.textContent.includes('Đã thu hồi bản công khai')", 'withdrawal recorded by Admin');
  const historyPath = '/api/v1/staff/moderation/history/works/' + workId;
  const history = (await call(staff2, historyPath)).body.events;
  const decisionVersion = history.find(e => e.publicly_withdrawn && e.revision_id === revisionId).decision_version;
  assert.ok(decisionVersion > postReview.body.expected_decision_version);

  // CHOICE-01a (#1461): Staff report detail now carries authoritative `resolution_options`
  // in the same read snapshot, so returning from moderation immediately shows the withdrawal
  // decision without a separate history request.
  await tabTo(staff, '#work-back');
  await staff.key('Enter');
  await staff.waitFor(
    `location.pathname === '/feedback/escalated/${workReport}' && document.activeElement.id === 'fb-actions-heading'
     && document.querySelector('#fb-candidates')?.dataset.count === '1'
     && document.querySelector('#fb-candidates')?.textContent.includes('Đã thu hồi bản bị báo cáo')`,
    'Về báo cáo returns to the report and immediately shows the withdrawal decision',
  );
  assert.equal(await staff.eval('performance.timeOrigin'), beforeModeration);
  check(await staff.eval("document.getElementById('fb-resolve-reason')?.value === 'Đã gỡ bản công khai vi phạm.'"),
    '#1459 AC-07: returning from moderation preserves the unsent reason in memory');
  await checkDraft(staff, 'Đã gỡ bản công khai vi phạm.', check);
  check(await staff.eval(`(() => {
    const card = document.querySelector('#fb-candidates');
    return card.innerText.includes('Quản trị Một 881 [Mẫu]') && card.innerText.includes('Quản trị viên')
      && !!card.querySelector('time[datetime]') && !document.querySelector('#fb-resolve-related');
  })()`), '#1459 AC-02/04: single detail read loads the name, role and time without a manual version');
  check(await staff.eval("!document.querySelector('#fb-view-public-work') && document.querySelector('#fb-status').innerText.includes('Đã thu hồi bản bị báo cáo')"),
    '#1460 AC-04/07: no public link after withdrawal');
  await reportLayout(staff, 'single', '#fb-candidates', check);

  // The form prevents invalid requests locally. Deliver the checked-in provider error as a
  // synthetic transport fixture to verify the component's reaction to HTTP 422.
  workWire.hold = { method: 'POST', suffix: workResolvePath };
  await staff.click('#fb-action-actioned');
  const rejected = await workWire.heldRequest();
  const validationFixture = new URL('../../../services/vink-app/contracts/http/v1/fixtures/error.validation_failed.pb', import.meta.url);
  workWire.hold = null;
  workWire.held = null;
  await staff.send('Fetch.fulfillRequest', {
    requestId: rejected, responseCode: 422,
    responseHeaders: [{ name: 'content-type', value: 'application/protobuf' }],
    body: readFileSync(validationFixture).toString('base64'),
  });
  await staff.waitFor("Boolean(document.querySelector('#fb-resolve-error')) && document.activeElement?.id === 'fb-resolve-error' && document.querySelector('#fb-resolve-reason')?.value === 'Đã gỡ bản công khai vi phạm.'",
    'synthetic HTTP 422 leaves the reason intact and focuses the inline error');
  workWire.hold = { method: 'POST', suffix: workResolvePath };
  await staff.click('#fb-action-actioned');
  const mismatch = await workWire.heldRequest();
  const priorReads = workWire.count('GET', escalatedPath + '/' + workReport);
  workWire.hold = null;
  workWire.held = null;
  await staff.send('Fetch.fulfillRequest', {
    requestId: mismatch, responseCode: 409,
    responseHeaders: [{ name: 'content-type', value: 'application/protobuf' }],
    body: readFileSync(new URL('../../../services/vink-app/contracts/http/v1/fixtures/error.report_decision_mismatch.pb', import.meta.url)).toString('base64'),
  });
  await staff.waitFor(`document.querySelector('#fb-resolve-error')?.textContent.includes('không còn khớp')
    && document.querySelector('#fb-candidates')?.dataset.count === '1'
    && document.querySelector('#fb-resolve-reason')?.value === 'Đã gỡ bản công khai vi phạm.'
    && document.querySelector('#fb-action-actioned')?.getAttribute('aria-disabled') !== 'true'`, 'decision mismatch reconciled');
  check(workWire.count('GET', escalatedPath + '/' + workReport) === priorReads + 1 && workWire.count('POST', workResolvePath) === 2,
    '#1459 AC-08: synthetic decision mismatch triggers one report read and never resubmits');
  workWire.hold = { method: 'POST', suffix: workResolvePath };
  await staff.click('#fb-action-actioned');
  await workWire.heldRequest();
  await staff.waitFor("document.querySelector('#fb-action-actioned')?.getAttribute('aria-disabled') === 'true' && document.querySelector('#fb-action-dismissed')?.getAttribute('aria-disabled') === 'true'",
    'in-flight request locks both dispositions');
  await staff.eval("document.getElementById('fb-action-actioned').click(); document.getElementById('fb-action-dismissed').click()");
  await frame(staff);
  check(workWire.count('POST', workResolvePath) === 3, '#928 AC-03: repeat activation sends only one request after the refusal case');
  await workWire.release();
  await staff.waitFor(
    `document.querySelector('#fb-status')?.dataset.fbStatus === 'actioned' && document.querySelector('#fb-resolution')?.textContent.includes('Đã xử lý')`,
    'escalated report actioned with the related decision',
  );
  await workWire.close();
  assert.deepEqual(workVersions(), [decisionVersion, decisionVersion, decisionVersion], 'each explicit attempt sent the chosen decision');
  await staff.waitFor("document.activeElement.id === 'fb-resolution' && !!document.querySelector('#fb-resolution time')", 'committed, read back and focused');
  check(await staff.eval("!document.querySelector('#fb-resolution').innerText.includes('Kiểm duyệt viên') && document.querySelector('#fb-history [data-fb-disposition=escalated]').innerText.includes('Kiểm duyệt viên') && !document.querySelector('#fb-history [data-fb-disposition=actioned]').innerText.includes('Kiểm duyệt viên')"),
    '#1443 AC-08: only the granted step carries the moderator label');
  await reportLayout(staff, 'closed', '#fb-resolution', check);
  await staff.click('#fb-back-list');
  await staff.waitFor("location.pathname === '/feedback' && " + summaryReady('escalated'), 'return to escalation inbox, not moderation');
  await staff.waitFor("document.querySelector('[data-fb-item=\"" + workReport + "\"]')?.dataset.fbStatus === 'actioned' && document.activeElement.id === 'fb-item-" + workReport + "'", 'updated status and focus survive returning to the list');
  check(await staff.eval("document.activeElement.closest('li').innerText.includes('Đã thu hồi bản bị báo cáo')"),
    '#1460: fresh target and status after the report was closed');
  const settledWork = await call(staff2, `/api/v1/staff/moderation/reports/${workReport}`);
  const lastWork = settledWork.body.staff.history.at(-1);
  check(
    lastWork.disposition === 'actioned' && lastWork.related_decision_version === decisionVersion && lastWork.actor_id === principalAdmin1,
    '#881 AC-02: the server records the resolution bound to the exact decision',
  );

  await staff.goto(origin + '/feedback/accounts/' + f1);
  await staff.waitFor("Boolean(document.querySelector('#fb-copy-reporter-email'))", 'verified email on private feedback');
  await copyIdentity(staff, 'feedback', '#fb-reporter-email', '#fb-copy-reporter-email', '#fb-reference', '#fb-copy-report-id', f1, check);

  // ---- AC-02: self-recusal on own feedback ---------------------------------------------------
  await staff.goto(origin + `/feedback/accounts/${f3}`);
  await staff.waitFor("Boolean(document.querySelector('#fb-recused')) && !document.querySelector('#fb-action-actioned')", 'own feedback is recused');
  check(await staff.eval("!document.querySelector('#fb-open-moderation, #fb-action-dismissed, #fb-resolve-reason')"),
    '#1459 AC-09: self-recusal blocks both actions');
  await reportLayout(staff, 'recused', '#fb-recused', check);

  // ---- AC-03 & #1459 AC-08: two sessions on one report auto read-back on 409 and keep unsent draft ----
  const escalatedConflictId = 'cccccccc-0000-4000-8000-000000000002';
  const escalatedConflictUrl = origin + '/feedback/escalated/' + escalatedConflictId;
  await staff.goto(escalatedConflictUrl);
  await staff2.goto(escalatedConflictUrl);
  await staff.waitFor("document.querySelector('#fb-candidates')?.dataset.count === '1' && document.querySelector('#fb-candidates')?.textContent.includes('Đã thu hồi bản bị báo cáo')",
    'a cold read shows the eligible withdrawal decision without manual version input');
  await staff2.waitFor("Boolean(document.querySelector('#fb-action-dismissed'))", 'second Staff sees the escalated report open');
  await setInput(staff2, '#fb-resolve-reason', 'Đã chuyển nhóm kỹ thuật.');
  await staff2.click('#fb-action-dismissed');
  await staff2.waitFor("document.querySelector('#fb-status')?.dataset.fbStatus === 'dismissed'", 'staff2 dismisses f2');
  const conflictPath = escalatedPath + '/' + escalatedConflictId;
  const conflictWire = new Wire(staff);
  await conflictWire.enable(['*' + conflictPath + '*']);
  conflictWire.failBefore = { method: 'GET', suffix: conflictPath };
  await setInput(staff, '#fb-resolve-reason', 'Đã sửa lỗi tải trang.');
  await staff.click('#fb-action-dismissed');
  await staff.waitFor(
    "Boolean(document.querySelector('#fb-stale-reload')) && document.querySelectorAll('#fb-stale-notice .vk-admin-conflict-banner__desc').length === 2",
    '409 triggers auto read-back; failed read-back keeps the stale banner with Đọc lại báo cáo',
  );
  await captureFeedback(staff, '09-conflict', check, '#fb-stale-notice');
  await staff.click('#fb-stale-reload');
  await staff.waitFor(
    "document.querySelector('#fb-status')?.dataset.fbStatus === 'dismissed' && Boolean(document.querySelector('#fb-conflict-unwritten')) && document.querySelector('#fb-resolution')?.textContent.includes('Quản trị Hai 881 [Mẫu]') && document.querySelector('#fb-draft-note')?.textContent.includes('Đã sửa lỗi tải trang.')",
    'staff1 reads back Admin Hai conclusion by display name and preserves unsent draft separately',
  );
  check(conflictWire.count('GET', conflictPath) === 2 && conflictWire.count('POST', conflictPath + '/resolve') === 1,
    '#1459 AC-08: readback retries the same lane/ID without resending the conclusion');
  await conflictWire.close();
  check(await staff.eval("Boolean(document.querySelector('#fb-resolution time[datetime]'))")
    && await staff.eval("!document.querySelector('#fb-resolution')?.textContent.includes('Đã sửa lỗi tải trang.')"),
  '#928 AC-04: server conclusion shows its timestamp; the local reason lives in a separate draft');
  await captureFeedback(staff, '09-readback', check, '#fb-resolution');
  await reportLayout(staff, 'conflict', '#fb-draft-note', check);

  // Simulate a browser refusing clipboard permission while preserving the native selection API.
  await staff.eval("Object.defineProperty(navigator.clipboard, 'writeText', { configurable: true, value: () => Promise.reject(new DOMException('Denied', 'NotAllowedError')) })");
  try {
    await staff.click('#fb-copy-draft');
    await staff.waitFor("getSelection()?.toString() === 'Đã sửa lỗi tải trang.' && document.activeElement?.id === 'fb-draft-note'",
      'clipboard denial selects and focuses the unsent draft');
  } finally {
    await staff.eval("delete navigator.clipboard.writeText");
  }
  const closed = await call(staff, conflictPath);
  check(
    closed.body.staff.history.length === 2 && closed.body.staff.history.at(-1).actor_id === principalAdmin2,
    '#881 AC-03: two sessions on one report record exactly one resolution',
  );

  // ---- AC-04: lost acknowledgement after resolve is automatically read back from the record ---------------
  await staff.goto(origin + `/feedback/accounts/${f1}`);
  await staff.waitFor(`document.querySelector('#fb-details-body')?.textContent.includes(${JSON.stringify(secret)})`, 'f1 detail shows private words in the Staff session');
  check(await staff.eval("!document.querySelector('#fb-open-moderation') && !!document.querySelector('#fb-action-actioned') && !!document.querySelector('#fb-action-dismissed')"),
    '#1459 AC-09: ordinary account feedback keeps both dispositions without moderation');
  const resolveWire = new Wire(staff);
  const resolvePath = `/api/v1/staff/feedback/${f1}/resolve`;
  await resolveWire.enable(['*' + resolvePath]);
  resolveWire.failBefore = { method: 'POST', suffix: resolvePath };
  await setInput(staff, '#fb-resolve-reason', 'Đã ẩn email khỏi hồ sơ công khai.');
  await staff.click('#fb-action-actioned');
  await staff.waitFor("document.querySelector('#fb-notice')?.textContent.includes('chưa được ghi') && document.querySelector('#fb-resolve-reason')?.value === 'Đã ẩn email khỏi hồ sơ công khai.' && document.querySelector('#fb-action-actioned')?.getAttribute('aria-disabled') !== 'true' && !document.querySelector('#fb-unsent-draft')",
    'unchanged App state reopens the form with the same reason after auto read-back');
  check(resolveWire.count('POST', resolvePath) === 1, '#928 AC-04: the NotWritten readback does not resend automatically');
  resolveWire.drop = { method: 'POST', suffix: resolvePath };
  await staff.click('#fb-action-actioned');
  await staff.waitFor(
    "document.querySelector('#fb-notice')?.textContent.includes('Đã ghi kết luận') && document.querySelector('#fb-status')?.dataset.fbStatus === 'actioned' && !document.querySelector('#fb-unsent-draft')",
    'reading again automatically proves the lost resolution was recorded',
  );
  check(resolveWire.dropped === 1 && resolveWire.count('POST', resolvePath) === 2, '#881 AC-04: each explicit confirmation sends one resolve request');
  await resolveWire.close();
  const persisted = await call(staff2, feedbackPath + '/' + f1);
  check(persisted.status === 200 && persisted.body.staff.history.length === 1
    && persisted.body.staff.history[0].actor_id === principalAdmin1,
  '#928 AC-04: a second Staff session confirms the lost acknowledgement corresponds to exactly one stored conclusion');

  // Lose the response to a stale write after the second Staff session has already committed.
  const concurrentId = 'bbbbbbbb-0000-4000-8000-000000000003';
  const concurrentUrl = origin + '/feedback/accounts/' + concurrentId;
  const concurrentResolve = feedbackPath + '/' + concurrentId + '/resolve';
  await staff.goto(concurrentUrl);
  await staff2.goto(concurrentUrl);
  await staff.waitFor("Boolean(document.querySelector('#fb-resolve-reason'))", 'first Staff sees the open report');
  await staff2.waitFor("Boolean(document.querySelector('#fb-resolve-reason'))", 'second Staff sees the open report');
  await setInput(staff2, '#fb-resolve-reason', 'Đã kết thúc từ phiên thứ hai.');
  await staff2.click('#fb-action-dismissed');
  await staff2.waitFor("document.querySelector('#fb-status')?.dataset.fbStatus === 'dismissed'", 'second Staff closes the report');
  const lostConflict = new Wire(staff);
  await lostConflict.enable(['*' + concurrentResolve]);
  try {
    lostConflict.drop = { method: 'POST', suffix: concurrentResolve };
    await setInput(staff, '#fb-resolve-reason', 'Lý do chưa ghi của phiên đầu.');
    await staff.click('#fb-action-actioned');
    await staff.waitFor("Boolean(document.querySelector('#fb-conflict-unwritten')) && document.querySelector('#fb-draft-note')?.textContent.includes('Lý do chưa ghi của phiên đầu.')",
      'Other auto read-back shows unwritten warning and keeps the unsent draft separate');
    check(lostConflict.dropped === 1 && lostConflict.count('POST', concurrentResolve) === 1
      && await staff.eval("document.querySelector('#fb-resolution')?.textContent.includes('Đã kết thúc từ phiên thứ hai.')"),
    '#1459 AC-08: Other readback shows the winning conclusion without replaying the write');
  } finally {
    await lostConflict.close();
  }

  // Leave before a real resolution arrives. The existing inbox must change without
  // a list reload, and the sent reason must not come back as an unwritten draft.
  const sentId = 'bbbbbbbb-0000-4000-8000-000000000005';
  const sentRow = '#fb-item-' + sentId;
  const sentPath = feedbackPath + '/' + sentId + '/resolve';
  await staff.goto(origin + '/feedback');
  await staff.waitFor(q(sentRow), 'report for a late resolution');
  await staff.click(sentRow);
  await staff.waitFor(q('#fb-resolve-reason'), 'open report before late resolution');
  const sentWire = new Wire(staff);
  try {
    sentWire.holdResponse = { method: 'POST', suffix: sentPath };
    await sentWire.enable(['*' + sentPath]);
    await setInput(staff, '#fb-resolve-reason', 'Lý do đã ghi khi vừa rời trang.');
    await staff.click('#fb-action-actioned');
    await sentWire.heldAnswer();
    await staff.click('#fb-back');
    await staff.waitFor(q(sentRow), 'back in the loaded inbox before the answer');
    const status = `document.querySelector('[data-fb-item="${sentId}"]')?.dataset.fbStatus`;
    assert.notEqual(await staff.eval(status), 'actioned');
    await sentWire.releaseAnswer();
    await call(staff, '/api/v1/staff/auth/session');
    await frame(staff);
    const patched = await staff.eval(status);
    assert.equal(sentWire.count('GET', feedbackPath), 0);
    assert.equal(sentWire.count('POST', sentPath), 1);
    await staff.click(sentRow);
    await staff.waitFor("document.querySelector('#fb-status')?.dataset.fbStatus === 'actioned'", 'server confirmed resolution');
    const kept = await staff.eval("Boolean(document.querySelector('#fb-unsent-draft, #fb-draft-note, #fb-conflict-unwritten'))");
    assert.deepEqual({ patched, kept }, { patched: 'actioned', kept: false },
      'late resolution patches the inbox and forgets only the sent reason');
    check(true, 'late resolution updates the cached row and leaves no false draft');
  } finally {
    await sentWire.close();
  }

  // Hold the real GET of an open report, leave via the inbox, then reopen the same ID
  // after a second Staff session closes it. The first answer must stay discarded.
  const lateId = 'bbbbbbbb-0000-4000-8000-000000000004';
  const lateRow = '#fb-item-' + lateId;
  const latePath = feedbackPath + '/' + lateId;
  await staff.goto(origin + '/feedback');
  await staff.waitFor("Boolean(document.querySelector(" + JSON.stringify(lateRow) + "))", 'late-response fixture is in the live inbox');
  await staff.click(lateRow);
  await staff.waitFor("Boolean(document.querySelector('#fb-resolve-reason'))", 'report is open before the held read');
  const lateWire = new Wire(staff);
  await lateWire.enable(['*' + latePath]);
  try {
    lateWire.holdResponse = { method: 'GET', suffix: latePath };
    await staff.click('#fb-reload-detail');
    await lateWire.heldAnswer();
    await staff.click('#fb-back');
    await staff.waitFor("location.pathname === '/feedback'", 'leave the report while its old GET is outstanding');
    await staff2.goto(origin + '/feedback/accounts/' + lateId);
    await staff2.waitFor("Boolean(document.querySelector('#fb-resolve-reason'))", 'second Staff reads the same report');
    await setInput(staff2, '#fb-resolve-reason', 'Kết luận có hiệu lực sau khi mở lại.');
    await staff2.click('#fb-action-dismissed');
    await staff2.waitFor("document.querySelector('#fb-status')?.dataset.fbStatus === 'dismissed'", 'second Staff commits the current conclusion');
    await staff.click(lateRow);
    const current = "document.querySelector('#fb-status')?.dataset.fbStatus === 'dismissed' && document.querySelector('#fb-resolution')?.textContent.includes('Kết luận có hiệu lực sau khi mở lại.') && !document.querySelector('#fb-resolve-reason')";
    await staff.waitFor(current, 'reopened report reads the current conclusion');
    await lateWire.releaseAnswer();
    await frame(staff);
    check(await staff.eval(current) && lateWire.count('GET', latePath) === 2,
      '#928 AC-04: an old read completing after leave and reopen cannot replace the current report or reopen its form');
  } finally {
    await lateWire.close();
  }

  for (const from of ['', 'https://outside.invalid/', '//outside.invalid', '/feedback/escalated/a%2F..', '/feedback/escalated/a#b', 'duplicate']) {
    const query = from === 'duplicate' ? '?from=a&from=/feedback/escalated/report' : from ? '?from=' + encodeURIComponent(from) : '';
    await staff.goto(origin + '/moderation/works/' + workId + query);
    await staff.waitFor("document.querySelector('#work-back')?.textContent.includes('Kiểm duyệt & AI')", 'invalid or absent report target');
    assert.equal(await staff.eval("document.querySelector('#work-back').getAttribute('href')"), '/moderation');
    await staff.click('#work-back');
    await staff.waitFor("location.pathname === '/moderation'", 'cold back stays on the Admin host');
  }
  check(true, '#1459 AC-06: direct and malformed return destinations stay on the queue');
  const member = await submitPublicWork(author, base, '[Mẫu] Ca can thiệp ' + stamp, 'Bài có nhận xét mẫu.');
  const queue = await call(mod, '/api/v1/moderation/works/queue');
  const item = queue.body.find(c => c.work_id === member.workId);
  const casePath = '/api/v1/moderation/works/cases/' + item.id;
  const claim = await post(mod, casePath + '/claim', { expected_version: item.version });
  const approvedMember = await post(mod, casePath + '/conclude', {
    expected_version: claim.body.version, verdict: 'approved', reason: 'Duyệt để kiểm thử ca can thiệp.',
  });
  assert.equal(approvedMember.status, 200);
  // Reuse the five registered accounts. The earlier reporter writes this comment,
  // Admin Two reports it from Product, and Admin One resolves the report.
  await commentRoundTrip(staff, staff2, origin, reporter, mod, admin2Product, member.workId, principalReporter, principalAuthor, check);
  await caseRoundTrip(staff, origin, mod, reporter, member, false, check);
  const bot = await botWork(staff, revisionId);
  await caseRoundTrip(staff, origin, mod, admin2Product, bot, true, check);

  await resolutionRoundTrips({ staff, staff2, origin, author, mod, admin1Product, admin2Product, admin1Account, ctx, base, check });

  await filterBehindClosed(staff, origin, workReport, check);

  // ---- AC-03: 404 and lost seat remove data the session may no longer read -------------------
  await staff.goto(origin + `/feedback/accounts/${workReport}`);
  await staff.waitFor("Boolean(document.querySelector('#fb-read-error')) && !document.querySelector('#fb-facts')", 'wrong lane is a 404');
  check(true, '#881 AC-03: a report read through the wrong lane is 404 and shows no data');

  // Sign-out through the actual Staff endpoint in another tab leaves this document in place,
  // so the next report read exercises the real 401 response and removes its private draft.
  const anotherFeedback = '/feedback/escalated/cccccccc-0000-4000-8000-000000000001';
  await staff.goto(origin + anotherFeedback);
  await staff.waitFor("Boolean(document.querySelector('#fb-resolve-reason'))", 'open feedback before the Staff session ends');
  await setInput(staff, '#fb-resolve-reason', 'Ghi chú riêng trước khi đổi phiên');
  await checkDraft(staff, 'Ghi chú riêng trước khi đổi phiên', check);
  const logout = await call(coldStaff, '/api/v1/staff/auth/session', { method: 'DELETE' });
  assert.equal(logout.status, 204, 'Staff session actually ended');
  const expired = new Wire(staff);
  try {
    await staff.click('#fb-reload-detail');
    await staff.waitFor("document.querySelector('#admin-session')?.dataset.state === 'expired' && !document.querySelector('#fb-details') && !document.querySelector('#fb-resolve-reason') && !document.querySelector('#fb-unsent-draft')",
      'Staff 401 removes the private detail and draft');
    check(expired.responses.some(response => response.status === 401 && response.path.startsWith(escalatedPath + '/')),
      '#928 AC-02: the report read received a real 401');
  } finally {
    await expired.close();
  }

  check(await staff.eval("document.querySelector('#staff-expired-title')?.textContent.trim() === 'Phiên quản trị đã hết'"),
    '#1353 AC-07: a refused read shows the ended-session page');
  await staff.click('#staff-sign-in-again');
  await staffSignInFull(staff, admin2Account, ctx, 'different Staff principal in the same tab');
  await staff.waitFor("document.querySelector('#fb-resolve-reason')?.value === '' && !document.querySelector('#fb-unsent-draft')",
    'different Staff principal has a fresh form for the same report');
  await staff.goto(origin + '/feedback/accounts/' + f1);
  await staff.waitFor(`document.querySelector('#fb-details-body')?.textContent.includes(${JSON.stringify(secret)})`, 'staff2 reads f1');
  execFileSync(app, ['admin', 'remove', principalAdmin2, 'verify web #881 seat loss'], { env: process.env, stdio: 'pipe' });
  const refused = new Wire(staff);
  try {
    await staff.click('#fb-reload-detail');
    await staff.waitFor(`document.querySelector('#admin-session')?.dataset.state === 'ineligible' && !document.body.textContent.includes(${JSON.stringify(secret)})`,
      'seat loss ends the Staff view and drops the private words');
    check(refused.responses.some(response => response.status === 403 && response.path === feedbackPath + '/' + f1),
      '#928 AC-02: the real report 403 removes private data after seat revocation');
  } finally {
    await refused.close();
  }
  check(staff.errors.length === 0 && staff2.errors.length === 0, '#928 browser: no uncaught exceptions in either Staff page');
}
