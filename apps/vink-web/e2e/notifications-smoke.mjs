// Runs the real routes and hydrated state owner. Only the API responses under test are
// controlled by CDP so an old count/receipt can be delivered in a reproducible order.
import { checkHover } from '../../../packages/ui-system/leptos/e2e/pointer-feedback.mjs';
import assert from 'node:assert/strict';
import { collectElementAccessibility } from './visual-evidence.mjs';
import { readFileSync, mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { isProtobuf, requestBody as wireBody, SCHEMAS } from './protobuf-request.mjs';
import { pushFixture, webPush } from './web-push-smoke.mjs';

const json = path => JSON.parse(readFileSync(new URL(path, import.meta.url), 'utf8'));
const examples = json('../../../services/vink-app/contracts/http/v1/fixtures/notifications-examples.json');
const gateway = json('../../../services/vink-app/contracts/http/v1/fixtures/notifications-gateway.json');
const bell = '#notification-bell';
const mobile = '#bottom-navigation [data-destination=notifications]';
const publicTabs = `[...document.querySelectorAll('#bottom-navigation a')].map(a => a.getAttribute('href')).join('|') === '/|/sketches|/desk|/me'
  && !document.querySelector(${JSON.stringify(mobile + ', ' + bell)})`;
const popup = '#notification-popover';
const inbox = '/api/v1/me/notifications';
const read = `${inbox}/read`;
const markAll = `${inbox}/mark-all-read`;
const markButton = '#notification-read-all';
const markLabel = 'Đánh dấu tất cả là đã đọc';
const work = '33333333-3333-4333-8333-333333333333';
const privateTitle = 'Mùa gió chướng';
const denied = { error: { code: 'not_found', message: 'not found' } };
const review = json('../../../services/vink-app/contracts/http/v1/fixtures/publication.review.json');
const adverse = examples.decisions.find(decision => decision.kind === 'comment_moderation_decision');
const apiReview = `/api/v1/works/${work}/publication/review`;
const appealPath = `/api/v1/works/${work}/revisions/${review.state.revisions[0].revision_id}/appeals`;
const unavailable = { error: { code: 'dependency_unavailable', message: 'unavailable' } };
const sessionId = { A: '11111111-1111-4111-8111-111111111111', B: '22222222-2222-4222-8222-222222222222' };
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));

async function fixture(page) {
  const calls = [];
  const trace = [];
  const started = performance.now();
  const state = { session: 'A', countMode: 'fresh', staleCount: 8, firstFailure: false, count: 3, snapshot: 45, seen: 0,
    pageSize: null, marked: false, moreFailure: true, holdCount: false, holdMark: false,
    markFailure: false, holdFirst: false, checkFailure: false, holdSession: false, scopeAllowed: true, standing: 'anonymous' };
  const held = new Map();
  const push = pushFixture();
  const root = gateway.response.items[0];
  const [tham, rejected] = examples.inbox.items;
  const revision = review.state.revisions[0];
  const allRows = [
    { ...rejected, target: { ...rejected.target, work_id: work, revision_id: revision.revision_id,
      revision_created_at: revision.created_at } },
    tham, root,
    { ...root, group_id: '019a9b20-1111-7000-8000-000000000004',
      target: { ...root.target, kind: 'work_comment_reply', root_id: root.target.comment_id },
      summary: { kind: 'comment_reply_rollup', action_required: false, reply_to_viewer: true } },
    { ...root, group_id: '019a9b20-1111-7000-8000-000000000005',
      target: { ...root.target, kind: 'work_comment_endorsement' },
      summary: { kind: 'comment_ung_rollup', action_required: false }, excerpt: null },
    { ...root, group_id: '019a9b20-1111-7000-8000-000000000006', target: adverse,
      summary: { action_required: false, kind: 'comment_moderation_removed' }, excerpt: null },
  ];
  const unique = [...new Map(allRows.map(row => [row.group_id, row])).values()];
  const source = unique.map((row, index) => ({ ...row,
    updated_at: new Date(Date.now() - (index < 3 ? index * 300_000 : 86_400_000 * 2)).toISOString(),
  }));
  const snapshot = (scope, value = state.snapshot) => `s1.${value}.${scope}`;
  const commandSchemas = new Map([
    [read, SCHEMAS.readCommand], [markAll, SCHEMAS.snapshotCommand],
    [`${inbox}/seen`, SCHEMAS.snapshotCommand], [appealPath, SCHEMAS.fileAppeal],
  ]);
  const headers = (request, target) => Object.entries(request.headers).find(([name]) => name.toLowerCase() === target)?.[1];
  const reply = (requestId, status, body) => page.send('Fetch.fulfillRequest', {
    requestId, responseCode: status,
    responseHeaders: [{ name: 'Content-Type', value: 'application/json' }, { name: 'Cache-Control', value: 'no-store' }],
    body: Buffer.from(JSON.stringify(body)).toString('base64'),
  });
  const listener = (event) => {
    if (event.sessionId !== page.sessionId || event.method !== 'Fetch.requestPaused') return;
    const { request, requestId } = event.params;
    const { pathname: path, searchParams } = new URL(request.url);
    const scope = state.session;
    const expectScope = headers(request, 'x-vink-notification-scope');
    const schema = commandSchemas.get(path);
    const body = schema ? wireBody(request, schema) : null;
    calls.push({ path, body, query: searchParams.toString(), scope: expectScope, method: request.method,
      protobuf: isProtobuf(request) });
    let response;
    if (path === '/api/v1/auth/session') {
      response = state.checkFailure ? [503, unavailable]
        : [200, scope ? { state: 'active', principal_id: sessionId[scope] } : { state: state.standing }];
      if (state.holdSession) {
        state.holdSession = false;
        held.set('session', () => reply(requestId, ...response));
        return;
      }
    } else if (path === '/api/v1/auth/session/account') {
      response = scope ? [200, { principal_id: sessionId[scope], display_name: `Bút danh ${scope}`, notification_scope: state.scopeAllowed ? scope : null,
        web_push_available: true }]
        : [401, { error: { code: 'unauthenticated' } }];
    } else if (path.startsWith(`${push.path}/`)) {
      const answer = push.answer(path, request, expectScope === scope ? scope : null, headers(request, 'origin'));
      if (!answer) {
        page.send('Fetch.failRequest', { requestId, errorReason: 'Failed' }).catch(() => {});
        return;
      }
      page.send('Fetch.fulfillRequest', { requestId, responseCode: answer[0], responseHeaders: [
        { name: 'Content-Type', value: 'application/protobuf' }, { name: 'Cache-Control', value: 'no-store' }],
      body: answer[1].toString('base64') }).catch(() => {});
      return;
    } else if (path.startsWith(inbox) && (!scope || expectScope !== scope)) {
      response = [401, { error: { code: 'unauthenticated' } }];
    } else if (path === appealPath && request.method === 'POST') {
      held.set('appeal', () => reply(requestId, 503, unavailable));
      return;
    } else if (path === apiReview) {
      const fixture = structuredClone(review);
      // The source fixture is a reversal. Model a fresh rejection without its old public pointer or appeal.
      fixture.state.pointer = null;
      fixture.appeals = [];
      Object.assign(fixture.state.revisions[0], { title: privateTitle, moderation: 'rejected',
        reason_message: 'Lý do riêng của tác phẩm', decision_reason: 'Lý do riêng của tác phẩm', can_appeal: true });
      Object.assign(fixture.decisions[0], { outcome: 'rejected', action_required: true, can_appeal: true, reason_message: 'Lý do riêng của tác phẩm', reason: 'Lý do riêng của tác phẩm' });
      const oldReason = 'Lời nhắn của quyết định trước ghi rõ nội dung cần sửa và đề nghị tác giả đọc lại bản đã gửi. '.repeat(5).trim();
      Object.assign(fixture.decisions[1], {reason_message:oldReason, reason:oldReason});
      // Both rejections come from the same Moderator, whose public name and picture the API sends.
      Object.assign(fixture.decisions[0], {decided_by:'moderator', reviewer:fixture.decisions[1].reviewer});
      response = scope === 'A' ? [200, fixture] : [404, denied];
    } else if (path === `${inbox}/count`) {
      const [fresh, stale] = examples.counts;
      const freshness = state.countMode === 'stale'
        ? { ...stale.freshness, last_known_count: state.staleCount, as_of_snapshot: snapshot(scope) }
        : { ...fresh.freshness, unseen_group_count: state.seen >= state.snapshot ? 0 : state.count,
          as_of_snapshot: snapshot(scope) };
      if (state.countMode === 'legacy') {
        // Replay the c277/c281 capture handler: HTTP 200, one required field missing, count fixed across Seen.
        delete freshness.count_is_lower_bound;
        freshness.unseen_group_count = state.count;
      }
      response = state.countMode === 'unavailable' ? [503, unavailable] : [200, { freshness }];
      if (state.holdCount) { state.holdCount = false; held.set('count', () => reply(requestId, ...response)); return; }
    } else if (path === inbox) {
      const more = searchParams.has('cursor');
      response = (more ? state.moreFailure : state.firstFailure) ? [503, unavailable] : [200, {
        inbox_snapshot: snapshot(scope), next_cursor: more || state.pageSize !== null ? null : 'next-fixture',
        items: (more ? source.slice(3) : source.slice(0, state.pageSize ?? 3)).map((row, index) => ({
          ...row, is_read: state.marked ? true : row.is_read,
          ...(state.pageSize !== null && { is_unseen: state.seen < state.snapshot && index < state.count }),
          target: scope === 'B' ? { ...row.target, work_title: 'Thông báo của tài khoản B' }
            : state.snapshot >= 46 && row.group_id === source[0].group_id
              ? { ...row.target, work_title: 'Tác phẩm có cập nhật' } : row.target,
        })),
      }];
      if (!more && state.holdFirst) {
        state.holdFirst = false;
        held.set('first', () => reply(requestId, ...response));
        return;
      }
    } else if (path === `${inbox}/seen`) {
      if (body.up_to_snapshot === snapshot(scope)) {
        state.seen = state.snapshot;
        response = [200, { seen_snapshot: snapshot(scope, state.seen) }];
      } else {
        response = [400, { error: { code: 'invalid_snapshot' } }];
      }
    } else if (path === read) {
      response = [200, { group_id: body.group_id, group_version: body.observed_group_version, is_read: true }];
      held.set('read', () => reply(requestId, ...response));
      return;
    } else if (path === markAll) {
      const answer = () => {
        if (state.markFailure) return reply(requestId, 503, unavailable);
        state.marked = true;
        return reply(requestId, 200, { up_to_snapshot: body.up_to_snapshot, groups_marked: 3 });
      };
      if (state.holdMark) { state.holdMark = false; held.set('mark', answer); return; }
      answer().catch(() => {});
      return;
    } else if (path.startsWith(`${inbox}/decisions/comments/`)) {
      response = [200, { ...examples.decisions.find(decision => decision.kind === 'comment_moderation_decision'),
        reason: { message: 'Lý do riêng của nhận xét' }, comment_body: 'Không được xuất hiện' }];
    } else {
      page.send('Fetch.continueRequest', { requestId }).catch(() => {});
      return;
    }
    if (state.pageSize !== null && [inbox, `${inbox}/count`, `${inbox}/seen`].includes(path)) {
      const [status, payload] = response;
      const freshness = payload.freshness;
      trace.push({ ms: Math.round(performance.now() - started), method: request.method, path, status,
        scopeMatches: expectScope === scope, fields: Object.keys(payload),
        ...(freshness && { freshness: freshness.status, count: freshness.unseen_group_count,
          countFields: Object.keys(freshness) }),
        ...(payload.items && { rows: payload.items.length, unseen: payload.items.filter(item => item.is_unseen).length }),
        ...(path.endsWith('/seen') && { snapshotMatches: body.up_to_snapshot === payload.seen_snapshot }),
      });
    }
    reply(requestId, ...response).catch(() => {});
  };
  page.cdp.listeners.push(listener);
  await page.send('Fetch.enable', { patterns: [
    { urlPattern: '*/api/v1/auth/session*' }, { urlPattern: `*${inbox}*` }, { urlPattern: `*${apiReview}` }, { urlPattern: `*${appealPath}` },
  ] });
  return { state, calls, trace, rows: source, held, push, async change(next) {
    state.session = next;
    await page.eval(`(() => { const channel = new BroadcastChannel('vink-session');
      channel.postMessage('changed'); setTimeout(() => channel.close(), 10); })()`);
  } };
}

async function eventually(predicate, detail) {
  const end = Date.now() + 10_000;
  while (Date.now() < end) {
    const value = predicate();
    if (value) return value;
    await sleep(25);
  }
  throw new Error(`timed out waiting for ${detail}`);
}

async function geometry(page, scope) {
  return page.eval(`(() => {
    const container = document.querySelector(${JSON.stringify(scope)});
    const targets = [...container.querySelectorAll('button,a[href]')]
      .filter(el => el.getClientRects().length && getComputedStyle(el).display !== 'none')
      .map(el => { const r = el.getBoundingClientRect(); return [r.width, r.height, el.textContent.trim()]; });
    return { overflow: document.documentElement.scrollWidth - innerWidth,
      innerOverflow: Math.max(0, ...[...container.querySelectorAll('.vk-notif-row, .vk-notif-popover__head, .vk-notif-popover__scroll')]
        .map(el => el.scrollWidth - el.clientWidth)), targets };
  })()`);
}

const viewport = [320, 360, 390, 759, 760, 834, 1100, 1440];
async function preferences(page, width, theme, scale, height = 900) {
  await page.viewport(width, height);
  await page.send('Emulation.setEmulatedMedia', { features: [
    { name: 'prefers-color-scheme', value: theme }, { name: 'prefers-reduced-motion', value: 'reduce' },
  ] });
  await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 1, y: 1 });
  await page.eval(`(async () => {
    document.documentElement.dataset.theme = '${theme}';
    document.documentElement.style.fontSize = '${scale}%';
    scrollTo(0, 0);
    await document.fonts.ready;
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  })()`);
  await page.waitFor(`innerWidth === ${width}
    && Math.round(parseFloat(getComputedStyle(document.documentElement).fontSize) / 16 * 100) === ${scale}
    && matchMedia('(prefers-color-scheme: ${theme})').matches`, 'painted capture preferences');
}

const mounted = `(document.documentElement.dataset.renderMode === 'csr'
  ? !!document.querySelector('#noi-dung') : document.documentElement.dataset.hydrated === 'true')`;
const row = '.vk-notif-row';
const visible = selector => `document.querySelector(${JSON.stringify(selector)})?.getBoundingClientRect().width > 0`;
const focused = selector => `document.activeElement?.matches(${JSON.stringify(selector)})`;

// A title or an empty/filled list can coexist with a failed count. Check both owners on /thong-bao.
function inboxObservation() {
  const body = document.querySelector('main .vk-notif-body');
  const rows = body?.querySelectorAll('.vk-notif-row');
  return {
    rows: rows?.length ?? null,
    unread: body?.querySelectorAll('.vk-notif-row--unread').length ?? null,
    empty: !!body?.querySelector('.vk-notif-empty'),
    listError: !!body?.querySelector('.vk-read-failure button'),
    countWarning: body?.querySelector('.vk-notif-note [role=status]')?.textContent ?? null,
    countRetry: !!body?.querySelector('#notification-count-retry'),
  };
}

// Advance past each retry floor while paused. Real timers resume with jitter.
const advanceRetry = page => page.eval(`(() => {
  Object.defineProperty(document, 'hidden', { configurable: true, value: true });
  dispatchEvent(new Event('visibilitychange'));
  const previous = performance.now.bind(performance);
  performance.now = () => previous() + 260000;
  delete document.hidden;
  dispatchEvent(new Event('visibilitychange'));
})()`);

async function captureInboxCases(page, args, { state, trace }) {
  const countPath = `${inbox}/count`, seenPath = `${inbox}/seen`;
  const unknown = 'Chưa tải được số thông báo mới.';
  await page.viewport(390, 844);
  await page.goto(`${args.base}/`);
  await page.waitFor(visible(mobile), 'signed-in home for notification cases');
  for (const [width, height, theme] of [[390, 844, 'light'], [1440, 900, 'dark']]) {
    const cases = ['empty', 'populated', 'count-error', 'list-error'];
    if (width === 390) cases.unshift('legacy-empty', 'legacy-populated');
    for (const name of cases) {
      const empty = name.endsWith('empty'), legacy = name.startsWith('legacy-');
      const countFailed = legacy || name === 'count-error', listFailed = name === 'list-error';
      const count = empty ? 0 : legacy ? 3 : 2;
      Object.assign(state, { pageSize: empty ? 0 : 3, count, seen: 0, marked: false,
        countMode: legacy ? 'legacy' : countFailed ? 'unavailable' : 'fresh', firstFailure: listFailed });
      trace.length = 0;
      await page.send('Emulation.setEmulatedMedia', { features: [
        { name: 'prefers-color-scheme', value: theme }, { name: 'prefers-reduced-motion', value: 'reduce' },
      ] });
      // Legacy payloads and failed counts also establish a retry deadline.
      await advanceRetry(page);
      const badge = `document.querySelector('${mobile} .vk-ui-badge')`;
      const beforeBadge = countFailed ? 'unknown' : count ? 'count' : 'hidden';
      await eventually(() => trace.some(event => event.path === countPath), 'shell count response');
      await page.waitFor(`${badge}?.dataset.state === '${beforeBadge}' && ${badge}.textContent === '${countFailed || !count ? '' : count}'`, 'pre-inbox badge');
      await page.click(mobile);
      await page.waitFor("location.pathname === '/notifications'", 'bell opens inbox');
      await page.viewport(width, height);
      await eventually(() => trace.some(event => event.path === inbox), 'inbox response');
      if (!listFailed) {
        await eventually(() => {
          const seen = trace.findIndex(event => event.method === 'POST' && event.path === seenPath && event.snapshotMatches);
          return seen >= 0 && trace.slice(seen + 1).some(event => event.path === countPath);
        }, 'count refresh after scoped Seen receipt');
      }
      const rows = listFailed || empty ? 0 : 3;
      const expected = { rows, unread: rows, empty, listError: listFailed,
        countWarning: countFailed ? unknown : null, countRetry: countFailed };
      const readDom = `(${inboxObservation.toString()})()`;
      await page.waitFor(`JSON.stringify(${readDom}) === ${JSON.stringify(JSON.stringify(expected))}`, `${name} inbox and count`);
      const observed = await page.eval(readDom);
      assert.equal(await page.eval("!!document.querySelector('main .vk-notif-empty > svg[data-illustration=inbox][aria-hidden=true]')"), empty);
      assert.ok(await page.eval("!document.querySelector('.vk-notif-device, #device-push-switch')"));
      const list = trace.find(event => event.path === inbox);
      const counts = trace.filter(event => event.path === countPath);
      assert.ok(trace.every(event => event.scopeMatches));
      assert.equal(list.status, listFailed ? 503 : 200);
      assert.equal(counts[0].status, name === 'count-error' ? 503 : 200);
      if (!listFailed) assert.equal(list.rows, rows);
      if (!countFailed) {
        assert.equal(counts[0].count, count);
        assert.equal(counts.at(-1).count, listFailed ? count : 0);
        assert.ok(counts.every(event => event.freshness === 'fresh' && event.countFields.includes('count_is_lower_bound')));
        if (!listFailed) assert.equal(list.unseen, count);
      }
      if (listFailed) assert.ok(trace.every(event => event.path !== seenPath));
      const normal = { ...expected, countWarning: null, countRetry: false };
      if (legacy) {
        assert.ok(counts.every(event => !event.countFields.includes('count_is_lower_bound')));
        assert.throws(() => assert.deepEqual(observed, normal), assert.AssertionError);
      } else if (!countFailed) {
        assert.deepEqual(observed, normal);
      }
      const observedTheme = await page.eval("document.documentElement.dataset.theme || (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light')");
      assert.equal(observedTheme, theme);
      await page.capture(`notifications-${name}-${width}x${height}-${theme}`, {
        scenario: `notifications-inbox-${name}`, boundary: 'Product Web / CDP simulated Gateway', dataMode: 'simulated',
        requestedScene: { width, height }, expectedTheme: theme, observedTheme,
        expected, observed, trace: [...trace],
      });
      if (name === 'count-error') {
        state.countMode = 'fresh';
        await page.click('#notification-count-retry');
        await page.waitFor(`JSON.stringify(${readDom}) === ${JSON.stringify(JSON.stringify(normal))}`, 'count retry keeps the unread rows');
        assert.equal(trace.filter(event => event.path === countPath).at(-1).count, 0);
      }
      await page.viewport(390, 844);
      await page.click('main .vk-notif-page button[aria-label="Quay lại"]');
      await page.waitFor(`location.pathname === '/' && ${visible(mobile)}`, 'inbox Back returns to the bell');
      if (!legacy && !listFailed) {
        await page.waitFor(`${badge}?.dataset.state === 'hidden' && ${badge}.hidden`, 'no badge after verified zero');
      }
    }
  }
}

async function inboxSessionStates(page, { args, check }, controlled) {
  const { state, calls, held } = controlled;
  const inboxPath = '/notifications';
  const auth = '/api/v1/auth/session';
  const notFound = 'main [data-panel="error:not-found"]';
  const explore = notFound + ' a[href="/"]';
  const loading = '!!document.querySelector("main .vk-notif-loading")';
  const privateControls = 'main .vk-notif-row, main .vk-notif-unread, #notification-read-all, #notification-load-more';
  const noPrivate = `!document.querySelector('${privateControls}')`;
  const isMissing = `!!document.querySelector('${notFound}')`;
  const retry = 'main .vk-read-failure button';
  const sessionError = `document.querySelector('main [role=alert]')?.textContent.includes('Chưa kiểm tra được phiên đăng nhập.')`;
  const historyPath = path => `location.pathname === '${path}'`;

  for (const [path, session, scene] of [
    ['/kiem-duyet', 'A', 'c306'],
    ['/khong-co-duong-dan/khong-ton-tai', null, 'c320'],
  ]) {
    state.session = session;
    const response = await fetch(args.base + path);
    check(response.status === 404 && (await response.text()).includes('data-icon="explore-outline"'), 'SSR exposes the existing 404 for '+scene);
    await page.goto(args.base + path);
    await page.waitFor(`document.documentElement.dataset.hydrated === 'true' && document.querySelector('${explore}')`, 'hydrated '+scene);
    const {ax} = await collectElementAccessibility(page, explore);
    check(!ax.ignored && ax.role === 'link' && ax.name === 'Về Văn đàn', 'named recovery link in the accessibility tree: ' + scene);
    for (const [width, height, theme, scale] of [[390,844,'dark',100],[390,844,'light',100],[390,844,'light',150],[390,844,'dark',200],
      [320,540,'light',100],[320,540,'light',150],[320,540,'dark',200],[1440,900,'light',100]]) {
      await preferences(page,width,theme,scale,height);
      await page.eval(`document.documentElement.dataset.theme=${JSON.stringify(theme)}`);
      await page.waitFor(`(() => {
        const bar = document.getElementById('bottom-navigation');
        return !bar.getClientRects().length || Math.abs(bar.getBoundingClientRect().height -
          parseFloat(getComputedStyle(bar).getPropertyValue('--vk-ui-bar-height'))) < 1;
      })()`, 'bottom navigation height has settled');
      await page.eval(`document.querySelector('${notFound} h1').focus()`);
      await page.key('Tab');
      await page.eval('new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
      const recovery = await page.eval(`(() => {
        const link = document.querySelector('${explore}');
        const rect = link.getBoundingClientRect();
        const icon = link.querySelector('svg[data-icon=explore-outline][aria-hidden=true]');
        const label = link.querySelector('.vk-ui-button__label');
        const title = document.querySelector('${notFound} h1');
        const probe = document.createElement('span');
        probe.style.color = 'var(--vk-on-surface)';
        title.after(probe);
        const titleColor = getComputedStyle(title).color === getComputedStyle(probe).color;
        probe.remove();
        const bar = document.getElementById('bottom-navigation').getBoundingClientRect();
        const hit = document.elementFromPoint(rect.x + rect.width / 2, rect.y + rect.height / 2);
        return {
          focus: link.matches(':focus-visible') && document.activeElement === link,
          label: link.textContent.trim(), leading: !!icon && label?.textContent.trim() === 'Về Văn đàn' && icon.getBoundingClientRect().right <= label.getBoundingClientRect().left + 1,
          visible: link.contains(hit), hit: hit?.tagName + '.' + hit?.getAttribute('class'),
          titleColor, bottomLimit: bar.height ? bar.top : innerHeight, rect: rect.toJSON(), viewport: innerWidth, overflow: document.documentElement.scrollWidth - innerWidth,
        };
      })()`);
      check(recovery.focus && recovery.label === 'Về Văn đàn' && recovery.leading &&
        recovery.visible && recovery.titleColor && recovery.rect.bottom + 2 <= recovery.bottomLimit &&
        recovery.rect.height >= 48 && recovery.rect.left >= 0 &&
        recovery.rect.right <= recovery.viewport && recovery.overflow <= 0,
        'keyboard reaches leading compass above navigation '+[scene,width,theme,scale]+' '+JSON.stringify(recovery));
      await page.capture('603-'+[scene,width,theme,scale].join('-'), {scenario:scene,requestedScene:{width,height,theme,scale},boundary:'Product Chrome · synthetic session'});
    }
  }
  state.session = null;
  state.holdSession = true;
  await page.goto(args.base + inboxPath);
  await eventually(() => held.has('session'), 'initial session check is held');
  check(await page.eval(`${loading} && !(${isMissing}) && ${noPrivate} && (${publicTabs})`), '#575 pending session shows only public destinations');
  await held.get('session')();
  await page.waitFor(`${isMissing} || document.querySelector('main a[href="/me"]')`, 'guest presentation settled');
  for (const [width, height, theme, scale] of [
    [1440, 900, 'light', 100], [1440, 900, 'dark', 150],
    [390, 844, 'light', 150], [390, 844, 'dark', 100], [320, 540, 'dark', 200],
  ]) {
    await preferences(page, width, theme, scale, height);
    await page.capture(`inbox-guest-${width}-${theme}-${scale}`, {
      scenario: 'inbox-confirmed-anonymous', requestedScene: { width, height, scale, theme },
      boundary: 'Chrome · session response fixture', skipSceneValidation: true,
    });
  }
  check(await page.eval(`${isMissing} && ${historyPath(inboxPath)} && ${noPrivate}
    && document.querySelectorAll('main h1').length === 1
    && document.querySelector('main h1').textContent === 'Không tìm thấy trang này.'
    && document.title === 'Không tìm thấy — Vink'
    && document.querySelector('meta[name=robots][content="noindex, nofollow"]')
    && (${publicTabs}) && !document.querySelector('#notification-page-title, main a[href="/me"]')
    && !document.querySelector('main').textContent.includes('Đăng nhập để xem thông báo')`),
  '#575 confirmed Anonymous uses shared NotFound at the Inbox URL');
  check(await page.eval('document.documentElement.scrollWidth <= innerWidth + 1'), '#575 guest NotFound at 320px and 200% fits the viewport');

  await preferences(page, 390, 'light', 100, 844);
  await page.eval(`document.querySelector('${notFound} h1').focus()`);
  await page.key('Tab', 0, { settle: false });
  await page.waitFor(`document.activeElement?.matches('${explore}')`, 'Tab reaches the general recovery link');
  check(await page.eval('getComputedStyle(document.activeElement).outlineStyle !== "none"'),
    '#575 guest recovery link has a visible keyboard outline');
  await page.key('Enter', 0, { settle: false });
  await page.waitFor(historyPath('/'), 'Enter opens Khám phá');
  await page.eval('history.back()');
  await page.waitFor(`${historyPath(inboxPath)} && ${isMissing}`, 'Back restores guest Inbox at its own URL');
  await page.eval('history.forward()');
  await page.waitFor(historyPath('/'), 'Forward returns to Khám phá');

  state.session = 'A';
  state.checkFailure = true;
  await page.goto(args.base + inboxPath);
  await page.waitFor(`${sessionError} && !(${loading}) && !(${isMissing})`, 'first session 503 offers retry');
  state.checkFailure = false;
  state.pageSize = 0;
  await page.click(retry);
  await page.waitFor('document.querySelector("main").textContent.includes("Chưa có thông báo.")', 'session retry reaches signed-in empty inbox');
  check(await page.eval(noPrivate), '#602 a signed-in empty inbox has no bulk action');
  check(!calls.some(request => request.path === inbox && request.scope == null), '#575 no unauthorised inbox read during session verification');

  state.pageSize = null;
  await page.reload();
  await page.waitFor(`document.querySelector('main ${row}') && document.querySelector('#notification-read-all')`, 'Inbox loaded before the session fence');
  held.delete('session');
  state.holdSession = true;
  state.checkFailure = true;
  await controlled.change('B');
  await eventually(() => held.has('session'), 'fenced session recheck is held');
  await page.waitFor(`${loading} && ${noPrivate} && !(${isMissing}) && (${publicTabs})`, 'session fence removes private navigation, rows and actions while pending');
  await held.get('session')();
  await page.waitFor(`${sessionError} && ${noPrivate} && !(${loading}) && !(${isMissing}) && (${publicTabs})`, 'fenced 503 offers session retry without private DOM');
  const sessionChecks = calls.filter(request => request.path === auth).length;
  state.checkFailure = false;
  await page.click(retry);
  await page.waitFor(`document.querySelector('main ${row}')?.textContent.includes('Thông báo của tài khoản B')`, 'session retry loads B Inbox');
  check(calls.filter(request => request.path === auth).length > sessionChecks
    && await page.eval(`!document.querySelector('main').textContent.includes('${privateTitle}')`),
  '#575 retry checks session before restoring scoped rows');
  await controlled.change(null);
  await page.waitFor(`${isMissing} && ${noPrivate} && (${publicTabs})`, 'logout restores public navigation and the shared guest NotFound');
  state.scopeAllowed = false;
  const scopedRequests = calls.filter(request => request.path.startsWith(inbox)).length;
  await controlled.change('A');
  await page.waitFor(`document.querySelector('main a[href="/me"]') && ${noPrivate} && (${publicTabs})`,
    'an active profile without notification scope keeps only public destinations');
  check(calls.filter(request => request.path.startsWith(inbox)).length === scopedRequests,
    '#608 scope-less active account issues no private notification requests');
  state.scopeAllowed = true;

  state.standing = 'suspended';
  await controlled.change(null);
  await page.waitFor(`document.querySelector('main a[href="/me"]') && ${noPrivate} && !(${isMissing})`,
    'confirmed suspended account keeps its account recovery without NotFound');

  state.standing = 'anonymous';
  state.session = 'A';
  state.seen = 0;
  await preferences(page, 1440, 'light', 100);
  await page.goto(args.base + '/');
}

async function notificationTime(page, {args,check}, controlled) {
  const {rows, calls, state} = controlled;
  const saved = rows.map(r => r.updated_at);
  const pageSize = state.pageSize;
  state.pageSize = rows.length;
  const stamps = ['2026-11-28T07:50:00Z','2026-11-27T18:30:00Z','invalid','2026-12-02T08:00:00Z'];
  stamps.forEach((t,i)=>rows[i].updated_at=t);
  // LA 23:59 → 00:01. Drive only the real presentation timer; transport timers keep their cadence.
  const setup = await page.send('Page.addScriptToEvaluateOnNewDocument',{source:`{
    window.testNow = Date.parse('2026-11-28T07:59:00Z'); Date.now = () => testNow;
    const start = window.setInterval.bind(window);
    window.setInterval = (fn,ms,...args) => {if(ms===60000) window.minuteTick=fn;return start(fn,ms,...args);};
  }`});
  try {
    await page.send('Emulation.setTimezoneOverride',{timezoneId:'America/Los_Angeles'});
    await page.goto(args.base+'/notifications');
    const list='main .vk-notif-group__list';
    await page.waitFor(`document.querySelector('${list}')?.textContent.includes('9 phút trước') && document.querySelector('${list}').textContent.includes('Chưa rõ thời gian')`, 'valid, invalid and future inbox groups');
    check(await page.eval(`document.querySelector('${list}').textContent.includes('Sắp tới') && !document.querySelector('${list} [datetime="invalid"]')`),'unknown and future instants have distinct groups');
    const reads = calls.filter(c=>c.path===inbox || c.method==='POST').length;
    await page.eval(`window.targetNotice=document.querySelector('${list} a'); targetNotice.focus({preventScroll:true}); window.testNow+=120000; minuteTick()`);
    await page.waitFor(`targetNotice.querySelector('time:last-of-type') && targetNotice.innerText.includes('11 phút trước') && !document.querySelector('${list}').innerText.includes('Hôm nay')`, 'midnight regroups existing rows without a reload');
    check(await page.eval(`document.activeElement===targetNotice && targetNotice.isConnected`) && calls.filter(c=>c.path===inbox || c.method==='POST').length===reads,'rollover retains focus and sends no inbox read, Seen or Read');
    const ax=await page.send('Accessibility.getFullAXTree');
    check(ax.nodes.some(n=>n.role?.value==='link' && n.description?.value?.includes('GMT-08:00')),'Chrome AX describes the linked notification with the full local time and offset');
    check(await page.eval(`(() => {
      const times = [...targetNotice.querySelectorAll('time[datetime]')];
      const updated = times.at(-1);
      const descriptions = targetNotice.getAttribute('aria-describedby')?.split(/\\s+/).map(id => document.getElementById(id));
      return updated?.dateTime === ${JSON.stringify(rows[0].updated_at)} && updated.title.includes('GMT-08:00') &&
        times.every(time => descriptions?.some(description => description?.textContent.endsWith(time.title))) &&
        !targetNotice.querySelector('button, a') && !document.querySelector('main .vk-time-list-toggle');
    })()`),
    'the relative notification keeps its own exact instant and one native destination');
  } finally {
    saved.forEach((t,i)=>rows[i].updated_at=t); state.pageSize=pageSize;
    await page.send('Page.removeScriptToEvaluateOnNewDocument',{identifier:setup.identifier});
    await page.send('Emulation.setTimezoneOverride',{timezoneId:''});
  }
}

async function workDecisionGeometry(page, check, editHref) {
  const history = '#review-more-toggle';
  const start = 'main [id^="start-appeal-"]';
  const cancel = 'main [id^="cancel-appeal-"]';
  const measure = () => page.eval(`(() => {
    // The result stays mounted under [hidden] while the reason step replaces it (#1003 QĐ-08).
    const shown = el => el?.checkVisibility() ? el : null;
    const edit = shown(document.querySelector(${JSON.stringify('main #review-actions a[href="' + editHref + '"]')}));
    const actions = [...document.querySelectorAll('main .vk-review-actions :is(a,button)')].filter(el => el.checkVisibility());
    const height = el => el?.getBoundingClientRect().height ?? null;
    const box = el => { const r = shown(el)?.getBoundingClientRect(); return r ? {top:r.top, left:r.left, width:r.width} : null; };
    const intrinsicEditHeight = () => {
      if (!edit) return null;
      const css = getComputedStyle(edit);
      const text = document.createRange();
      // Count the label's line boxes; the leading icon is not a text line (#975 XB-04).
      text.selectNodeContents(edit.querySelector('.vk-ui-button__label') ?? edit);
      const lines = text.getClientRects().length;
      const verticalInsets = [css.paddingBlockStart, css.paddingBlockEnd,
        css.borderBlockStartWidth, css.borderBlockEndWidth].reduce((total, value) => total + parseFloat(value), 0);
      return Math.max(parseFloat(css.minBlockSize), lines * parseFloat(css.lineHeight) + verticalInsets);
    };
    return {
      edit: height(edit),
      intrinsicEditHeight: intrinsicEditHeight(),
      controls: actions.map(el => [el.textContent.trim(), height(el)]),
      editBox: box(edit), startBox: box(document.querySelector('main #review-actions [id^="start-appeal-"]')),
      row: box(document.querySelector('main #review-actions')),
      toggle: height(shown(document.querySelector('${history}'))),
      field: height(shown(document.querySelector('main textarea[id^="appeal-reason-"]'))),
      history: height(shown(document.querySelector('#desk-review-history'))),
      // #1372: the name, the role and the time stay inside the response too.
      overflow: Math.max(document.documentElement.scrollWidth - innerWidth,
        ...[...document.querySelectorAll('main #review-message')].map(el => el.scrollWidth - el.clientWidth)),
    };
  })()`);
  for (const [width, height, theme, scale] of [
    [1440, 900, 'light', 100], [390, 900, 'dark', 100],
    [834, 900, 'light', 150], [320, 440, 'dark', 200],
  ]) {
    await preferences(page, width, theme, scale, height);
    // Chromium keeps a stale inherited font-size on the button label spans after the inline root
    // font-size change (the parent reads 21px, the label still 14px at 150%). Rebuild the actions'
    // styles before measuring; real text size is set before load, so this is harness-only.
    await page.eval(`(() => {
      const actions = document.querySelector('main .vk-review-actions');
      const active = document.activeElement;
      actions.style.display = 'none'; void actions.offsetHeight;
      actions.style.display = ''; void actions.offsetHeight;
      if (active && actions.contains(active)) active.focus({ preventScroll: true });
    })()`);
    const closed = await measure();
    await page.click(history);
    await page.waitFor("document.querySelector('#desk-review-history')?.checkVisibility()",
      'exact-decision history opens');
    const expanded = await measure();
    if (width === 1440) {
      await page.capture('815-work-decision-history-open', {
        scenario:'exact-work-decision-history', requiredTargets:['#desk-review-history',history], geometry:expanded,
      });
    }
    await page.click(history);
    await page.click(start);
    await page.waitFor("document.activeElement?.id.startsWith('appeal-reason-')",
      'exact-decision reason opens and receives focus');
    const composing = await measure();
    if (width === 1440) {
      await page.capture('815-work-decision-reason-open', {
        scenario:'exact-work-decision-compose', requiredTargets:['main textarea[id^="appeal-reason-"]',cancel], geometry:composing,
      });
    }
    await page.click(cancel);
    await page.waitFor("document.activeElement?.id.startsWith('start-appeal-')",
      'cancel restores focus to the exact-decision appeal action');
    const restored = await measure();
    const scene = `815-work-decision-${width}-${theme}-${scale}`;
    const geometry = {closed, expanded, composing, restored};
    console.log(scene, JSON.stringify(geometry));
    check(closed.edit >= 44 && Math.abs(closed.edit - closed.intrinsicEditHeight) <= 1 &&
      closed.controls.length === 2 && closed.controls.every(([, h]) => h >= 44) && closed.toggle >= 44 &&
      expanded.history > closed.edit && Math.abs(expanded.edit - closed.edit) <= 1 &&
      composing.edit === null && composing.toggle === null && composing.field > closed.edit &&
      composing.controls.length === 2 && composing.controls.every(([, h]) => h >= 44) &&
      Math.abs(restored.edit - closed.edit) <= 1 &&
      Object.values(geometry).every(state => state.overflow <= 1),
    `${scene}: action sizing follows its own label; history and the reason step reflow independently`);
    // #1003 AC-05: one row of label-wide actions, the main one first; full width only when narrow.
    const sameRow = Math.abs(closed.editBox.top - closed.startBox.top) <= 1 && closed.editBox.left < closed.startBox.left;
    const stacked = closed.startBox.top > closed.editBox.top &&
      [closed.editBox, closed.startBox].every(item => Math.abs(item.width - closed.row.width) <= 1);
    if (width === 1440) {
      check(sameRow && closed.editBox.width + closed.startBox.width < closed.row.width * 0.75,
        `#1003 AC-05 ${scene}: Sửa bài then Xem xét lại share one row at their label width ${JSON.stringify(closed)}`);
    } else if (width === 320 && scale === 200) {
      check(stacked, `#1003 AC-05 ${scene}: narrow 200% text stacks the actions full width ${JSON.stringify(closed)}`);
    } else {
      check(sameRow || stacked, `#1003 AC-05 ${scene}: actions are either one row or a full-width stack ${JSON.stringify(closed)}`);
    }
    await preferences(page, width, theme, scale, height);
    await page.capture(scene, {scenario: 'exact-work-decision', textScale:scale,
      requestedScene:{width,height,theme,scale}, requiredTargets:['main .vk-review-actions a',start,history],
      boundary:'Product Web · CDP decision fixture', geometry});
  }
}

async function workDecisionAppealRecovery(page, check, {held, calls}) {
  const start = 'main [id^="start-appeal-"]';
  const cancel = 'main [id^="cancel-appeal-"]';
  const send = 'main [id^="file-appeal-"]';
  const field = 'main textarea[id^="appeal-reason-"]';
  const intent = 'Xin xem lại phần kết của tác phẩm.';
  const posts = () => calls.filter(call => call.path === appealPath && call.method === 'POST');
  await preferences(page, 1440, 'light', 100);
  await page.click(start);
  await page.waitFor(`document.querySelector('${field}') === document.activeElement`, 'reason field takes focus');
  await page.typeAtEnd(field, intent);
  check(await page.eval(`(() => {
    const step = document.querySelector('#review-appeal'), send = document.querySelector('${send}'), back = document.querySelector('#appeal-back');
    return Boolean(step) && step.querySelector('#review-appeal-title')?.tagName === 'H2' && send.textContent.trim() === 'Gửi yêu cầu'
      && document.querySelector('${cancel}').classList.contains('vk-ui-button--text') && back?.getAttribute('aria-label') === 'Quay lại kết quả kiểm duyệt'
      && !document.querySelector('main .vk-review__body').checkVisibility() && !document.querySelector('main #review-work').checkVisibility()
      && document.querySelector('main h1')?.checkVisibility();
  })()`), '#1003 QĐ-08 the reason step replaces the result below the page heading, with Gửi yêu cầu and a text Hủy');
  await page.key('Escape');
  await page.waitFor(`document.querySelector('${start}') === document.activeElement && !document.querySelector('#review-appeal')`, '#1003 QĐ-08 Escape returns to the result and focuses Xem xét lại');
  await page.click(start);
  await page.waitFor(`document.querySelector('${field}') === document.activeElement && document.querySelector('${field}').value === ${JSON.stringify(intent)}`, '#1003 QĐ-08 Escape keeps the typed reason');
  await page.click('#appeal-back');
  await page.waitFor(`document.querySelector('${start}') === document.activeElement`, '#1003 QĐ-08 the back arrow returns focus to Xem xét lại');
  await page.click(start);
  await page.waitFor(`document.querySelector('${field}') === document.activeElement`, 'reason step reopens');
  await page.click(cancel);
  await page.waitFor(`document.querySelector('${start}') === document.activeElement`, 'cancel returns focus');
  await page.click(start);
  await page.waitFor(`document.querySelector('${field}') === document.activeElement`, 'reason returns after cancel');
  check(posts().length === 0 && await page.eval(`document.querySelector('${field}').value === ${JSON.stringify(intent)}`),
    '#815 opening and cancelling send nothing and preserve the reason');
  await page.click(send);
  await eventually(() => held.has('appeal'), 'held exact-decision POST');
  check(posts().length === 1 && posts()[0].body.expected_decision_version === 3 &&
    posts()[0].body.author_reason === intent && await page.eval(`(() => {
      const button = document.querySelector('${send}');
      return button.getAttribute('aria-busy') === 'true' && button.getBoundingClientRect().height >= 44 &&
        document.querySelector('${field}').readOnly && !document.querySelector('#review-edit')?.checkVisibility() &&
        document.querySelector('${cancel}').getAttribute('aria-disabled') === 'true' && document.querySelector('#appeal-back').getAttribute('aria-disabled') === 'true';
    })()`), '#815 exact-decision pending state keeps its own control height and intended decision');
  await page.capture('815-work-decision-appeal-pending', {
    scenario:'exact-work-decision-appeal-pending', requiredTargets:[field,send],
  });
  await held.get('appeal')();
  held.delete('appeal');
  await page.waitFor(`document.querySelector('#desk-review-feedback')?.textContent.includes('Chưa thấy hồ sơ phản đối') &&
    document.querySelector('${start}')`, 'unconfirmed exact-decision appeal reconciles by reading current state');
  check(posts().length === 1, '#815 reconciliation makes no repeat appeal POST');
  await page.capture('815-work-decision-appeal-error', {
    scenario:'exact-work-decision-appeal-error', requiredTargets:['#desk-review-feedback',start],
  });
  await page.click(start);
  await page.waitFor(`document.querySelector('${field}') === document.activeElement`, 'reason returns after reconciliation');
  check(await page.eval(`document.querySelector('${field}').value === ${JSON.stringify(intent)}`),
    '#815 uncertain appeal recovery keeps the typed reason');
  await page.click(cancel);
}

export async function notifications(page, { args, check, checkBottomNavigation, checkSafeArea }) {
  const controlled = await fixture(page);
  const { state, calls, held } = controlled;
  const latest = path => calls.findLast(request => request.path === path);
  const report = [];
  await page.viewport(1440);
  const screenshot = (name, width, scale, theme) => page.capture(name, {
    scenario: 'notifications-r4', requestedScene: { width, height: 900, scale, theme },
    boundary: 'Chrome-CDP-dom-override-geometry', skipSceneValidation: true,
  });

  if (args.phase === 'time-surfaces') {
    controlled.rows.slice(0,3).forEach((row,index) => {
      row.updated_at = ['2026-11-28T07:57:00Z','2026-11-27T18:30:00Z','2026-10-01T13:00:00Z'][index];
    });
    await page.goto(args.base+'/notifications');
    await page.waitFor("document.querySelectorAll('main .vk-notif-row').length===3", 'same three notification groups');
    await page.capture('time-inbox',{scenario:'#619',target:'main .vk-notif-row'});
    await page.goto(`${args.base}/notifications/comments/${adverse.comment_id}/${adverse.moderation_version}`);
    await page.waitFor("document.querySelector('.vk-notif-decision__panel')?.textContent.includes('Lý do riêng của nhận xét')", 'comment moderation decision');
    await page.capture('time-decision',{scenario:'#619',target:'.vk-notif-decision__panel'});
    return;
  }

  if (args['notification-baseline'] === 'yes') {
    await page.goto(`${args.base}/`);
    await page.waitFor(mounted, 'notification shell mounted');
    for (const theme of ['light', 'dark']) {
      for (const width of viewport) {
        for (const scale of [100, 150, 200]) {
          await preferences(page, width, theme, scale);
          await screenshot(`notifications-before-${width}-${theme}-${scale}`, width, scale, theme);
        }
      }
    }
    return;
  }

  await notificationTime(page, {args,check}, controlled);
  if (args.phase === "notification-time") return;
  state.seen = 0; calls.length = 0;
  await inboxSessionStates(page, { args, check }, controlled);
  // Keep the original popover assertions scoped to the fresh shell.
  calls.length = 0;
  await page.waitFor(`${visible(bell)} && document.querySelector('${bell} .vk-ui-badge').textContent === '3'`, 'fresh rail badge');
  await screenshot('notifications-badge-fresh', 1440, 100, 'light');
  check(await page.eval(`document.querySelector('${bell}').previousElementSibling.dataset.destination === 'desk'
    && document.querySelector('#navigation-account').children.length === 1`), 'AC-01 bell directly below Desk, Me alone in account');
  check(calls.filter(x => x.path.startsWith(inbox)).every(x => x.path === `${inbox}/count`),
    'AC-02 the closed shell only reads count');
  const beforePause = calls.filter(({path}) => path === `${inbox}/count`).length;
  await page.eval(`Object.defineProperty(document, 'hidden', { configurable: true, value: true });
    window.dispatchEvent(new Event('visibilitychange'));`);
  await sleep(2100);
  check(calls.filter(({path}) => path === `${inbox}/count`).length === beforePause, 'AC-02 hidden tab pauses count');
  await page.eval(`delete document.hidden; window.dispatchEvent(new Event('visibilitychange'));`);
  await eventually(() => calls.filter(({path}) => path === `${inbox}/count`).length > beforePause, 'visible tab resumes count');
  const beforeOffline = calls.filter(({path}) => path === `${inbox}/count`).length;
  await page.eval(`Object.defineProperty(navigator, 'onLine', { configurable: true, value: false });
    window.dispatchEvent(new Event('offline'));`);
  await page.waitFor(`document.querySelector('${bell} .vk-ui-badge[data-state=stale]')?.textContent === '3'`, 'offline keeps last count as stale');
  await sleep(2100);
  check(calls.filter(({path}) => path === `${inbox}/count`).length === beforeOffline, 'AC-02 offline pauses count');
  await page.eval(`delete navigator.onLine; window.dispatchEvent(new Event('online'));`);
  await eventually(() => calls.filter(({path}) => path === `${inbox}/count`).length > beforeOffline, 'reconnected tab resumes count');


  const atResume = calls.filter(({path}) => path === `${inbox}/count`).length;
  await page.eval(`new Promise(resolve => {
    const timer = setInterval(() => dispatchEvent(new Event('online')), 125);
    setTimeout(() => { clearInterval(timer); resolve(); }, 2600);
  })`);
  const duringStorm = calls.filter(({path}) => path === `${inbox}/count`).length - atResume;
  console.log('#1120 Count during 2600 ms online storm', duringStorm);
  check(duringStorm === 1 && calls.every(call => call.path !== inbox), 'repeated wake cannot defer count indefinitely or fetch inbox');
  const ssr = await fetch(`${args.base}/notifications`);
  const html = await ssr.text();
  check(ssr.headers.get('cache-control')?.includes('no-store') && !html.includes(privateTitle)
    && !html.includes('x-vink-notification-scope'), 'AC-05 inbox HTML is no-store and private-data-free');
  await page.eval(`document.querySelector('${bell}').focus()`);
  await page.key('Enter');
  await page.waitFor(`document.querySelector('${popup}').open && document.querySelectorAll('${popup} ${row}').length >= 3`, 'popover and its rows');
  await eventually(() => latest(`${inbox}/seen`), 'Seen command');
  check(latest(`${inbox}/seen`).body.up_to_snapshot === 's1.45.A', 'AC-03 Seen uses the first-page snapshot');
  check(await page.eval(`document.querySelectorAll('${popup} .vk-notif-row--unread').length >= 1`), 'AC-03 Seen keeps rows unread');
  check(await page.eval(`Math.abs(document.querySelector('${popup}').getBoundingClientRect().top -
      document.querySelector('${bell}').getBoundingClientRect().top) <= 2`), 'AC-01 popover starts at the bell');
  check(await page.eval(focused('#notification-popover-title')), 'AC-01 opening moves focus to the title');
  check(await page.eval(`[...document.querySelectorAll('${popup} .vk-ui-avatar-group .vk-ui-avatar__initials')]
    .some(initials => initials.textContent.trim() === 'LP' && getComputedStyle(initials).visibility === 'visible')`),
    'AC-05 the shared avatar group shows fallback initials');
  await page.key('Tab');
  check(await page.eval(focused(markButton)), '#602 Tab reaches the icon from the popover title');
  await page.waitFor(`(() => {
    if (document.querySelector('${markButton}').hasAttribute('aria-describedby')) return false;
    const tip = document.querySelector('${markButton}-tooltip'), bounds = tip.getBoundingClientRect();
    return !tip.hidden && tip.textContent === '${markLabel}' &&
      document.elementFromPoint(bounds.x + bounds.width / 2, bounds.y + bounds.height / 2)?.closest('[role=tooltip]') === tip;
  })()`, '#602 the keyboard tooltip is visible over the popover');
  const { nodes } = await page.send('Accessibility.getFullAXTree');
  check(nodes.some(node => node.role?.value === 'button' && node.name?.value === markLabel),
    '#602 the icon has the action name in the Chrome accessibility tree');
  await page.key('Escape');
  check(await page.eval(`document.querySelector('${popup}').open && document.querySelector('${markButton}-tooltip').hidden && ${focused(markButton)}`),
    '#602 Escape dismisses the tooltip without closing the popover or moving focus');
  await page.key('Escape');
  check(await page.eval(focused(bell)), 'AC-01 Escape restores rail bell');
  await page.click(bell);
  await page.waitFor(`document.querySelector('${popup}').open`, 'popover reopens for outside click');
  for (const kind of ['mousePressed', 'mouseReleased']) {
    await page.send('Input.dispatchMouseEvent', { type: kind, x: 1100, y: 100, button: 'left', clickCount: 1 });
  }
  await page.waitFor(focused(bell), 'outside click restores the bell');
  await page.key('Space');
  await page.waitFor(`document.querySelector('${popup}').open`, 'popover reopens for explicit close');
  await page.click(`${popup} button[aria-label="Đóng thông báo"]`);
  await page.waitFor(focused(bell), 'close button restores the bell');
  await page.key('Space');
  await page.waitFor(`document.querySelector('${popup}').open && document.querySelector('${popup} ${markButton}')`, 'Space opens popover');
  await page.key('Tab');
  await page.key('Space');
  await page.waitFor(`!document.querySelector('${popup} ${markButton}') && ${focused('#notification-popover-title')}`,
    '#602 Space marks the popover read and returns focus to its title');
  state.marked = false;
  await page.viewport(390);
  await page.waitFor(focused('#noi-dung'), 'resize returns focus to main');
  check(await page.eval(`!document.querySelector('${popup}').open && ${visible(mobile)} && !(${visible(bell)})`),
    '#608 resize closes the popover and exposes the mobile tab');
  await page.click('#bottom-navigation a[href="/me"]');
  await page.waitFor(`location.pathname === '/me' && document.querySelector('#me-title')`, 'Cá nhân opened');
  for (const [width, scale, theme, height] of [[390, 100, 'light', 844], [390, 150, 'dark', 844], [320, 200, 'dark', 800]]) {
    await preferences(page, width, theme, scale, height);
    await checkBottomNavigation(page, '/me', `Cá nhân ${width}/${scale}/${theme}`);
    check(await page.eval(`document.querySelectorAll('main h1').length === 1 &&
      document.querySelector('#me-title').matches('h1.vk-ui-type-title') &&
      !document.querySelector('main [href="/notifications"]') &&
      document.documentElement.scrollWidth <= innerWidth`), '#608 Account keeps one readable title and has no header trigger');
    await page.capture(`608-account-${width}-${scale}-${theme}`, {
      scenario: '608-mobile-account', requestedScene: { width, height, scale, theme },
      boundary: 'Product Chrome · CDP session and Notifications fixtures',
    });
  }
  await preferences(page, 390, 'light', 100, 844);
  await checkSafeArea(page);
  await page.eval(`document.querySelector('${mobile}').focus()`);
  await page.key('Enter');
  await page.waitFor(`location.pathname === '/notifications' && document.querySelectorAll('main ${row}').length >= 3 &&
    document.querySelector('${mobile}')?.getAttribute('aria-current') === 'page' && !document.querySelector('${popup}').open`,
    '#608 Enter opens the selected Inbox tab with no popover');
  await page.eval('history.back()');
  await page.waitFor(`location.pathname === '/settings' && ${focused(mobile)}`, 'Back restores mobile navigation focus');
  await page.eval('history.forward()');
  await page.waitFor(`location.pathname === '/notifications' && document.querySelector('${mobile}')?.getAttribute('aria-current') === 'page' &&
    document.querySelectorAll('main ${row}').length >= 3`, 'Forward restores Inbox and selected tab');
  await page.eval(`[...document.querySelectorAll('main button')].find(el => el.textContent.includes('Xem thêm')).click()`);
  await page.waitFor(`document.querySelector('main .vk-notif-more [role=alert]')`, 'pagination error below list');
  check(await page.eval(`document.querySelectorAll('main ${row}').length === 3`), 'AC-03 failed continuation keeps the previous page');
  state.moreFailure = false;
  await page.eval(`document.querySelector('main .vk-notif-more .vk-read-failure-inline button').focus()`);
  await page.key('Enter');
  await page.waitFor(`document.querySelectorAll('main ${row}').length > 3`, 'same continuation succeeds');
  await page.waitFor(focused('main .vk-notif-row__link'), 'focus moves to the newly loaded page after the continuation ends');
  await page.eval("document.querySelector('main button[aria-label=\"Quay lại\"]').focus()");
  await page.key('Tab');
  check(await page.eval(focused(markButton)), '#602 Tab reaches the page icon after Back');
  state.markFailure = true;
  state.holdMark = true;
  held.delete('mark');
  const previousMarks = calls.filter(request => request.path === markAll).length;
  await page.key('Enter');
  await eventually(() => held.get('mark'), 'held MarkAllRead');
  check(await page.eval(`document.querySelector('${markButton}[aria-busy=true][aria-disabled=true]') &&
    document.querySelector('main .vk-notif-row--unread') && ${focused(markButton)}`),
  '#602 the focused icon is busy and the rows stay unread before ACK');
  await page.key('Space');
  await page.eval(`document.querySelector('${markButton}').click()`);
  await held.get('mark')();
  const markRetry = 'main .vk-read-failure button';
  await page.waitFor(`document.querySelector('${markRetry}') && document.querySelector('main [role=alert]').textContent.includes('Chưa đánh dấu')`,
    '#602 a failed mark-all exposes the retry');
  check(calls.filter(request => request.path === markAll).length === previousMarks + 1
    && await page.eval(`document.querySelector('main .vk-notif-row--unread') && !document.querySelector('${markButton}').hasAttribute('aria-busy')`),
    '#602 failure preserves unread rows and pending activation dispatches only once');

  state.markFailure = false;
  state.holdFirst = true;
  await page.eval(`document.querySelector('${markRetry}').focus()`);
  await page.key('Enter');
  await eventually(() => held.get('first'), 'held inbox reread after MarkAllRead ACK');
  check(await page.eval(`document.querySelector('main .vk-notif-row--unread') && ${focused(markButton)}`),
    '#602 the receipt alone leaves rows unread until the authoritative reread');
  await held.get('first')();
  await page.waitFor(`!document.querySelector('main .vk-notif-row--unread, main ${markButton}') && ${focused('#notification-page-title')}`,
    '#602 the reread removes the icon and returns focus to the page title');
  check(calls.filter(request => request.path === markAll).length === previousMarks + 2
    && latest(markAll).body.up_to_snapshot === 's1.45.A', '#602 retry sends the same snapshot exactly once');

  // Two day groups in the first page, so the popover renders the day labels the matrix measures.
  const { rows } = controlled;
  const recent = rows[2].updated_at;
  rows[2].updated_at = rows[3].updated_at;
  await page.goto(`${args.base}/`);
  await page.waitFor(`${mounted} && ${visible(mobile)}`, 'mobile home');
  state.marked = false;
  for (const theme of ['light', 'dark']) {
    for (const width of viewport) {
      for (const scale of [100, 150, 200]) {
        await preferences(page, width, theme, scale);
        const trigger = width < 760 ? mobile : bell;
        const modal = width >= 760 && scale === 100;
        await page.waitFor(`document.querySelector('${trigger}')?.tagName === '${modal ? 'BUTTON' : 'A'}'`, 'viewport-specific trigger');
        if (width < 760) await checkBottomNavigation(page, '/', `Khám phá ${width}/${scale}/${theme}`);
        await screenshot(`notifications-after-${width}-${theme}-${scale}`, width, scale, theme);
        await page.click(trigger);
        const surface = modal ? popup : 'main .vk-notif-page';
        await page.waitFor(`document.querySelectorAll('${surface} ${row}').length >= 3`, 'matrix rows');
        const measure = await geometry(page, surface);
        const name = `notifications-${modal ? 'popover' : 'inbox'}-${width}-${theme}-${scale}`;
        report.push({ name, ...measure });
        check(measure.overflow <= 1 && measure.innerOverflow <= 1 && measure.targets.every(([w, h]) => w >= 44 && h >= 44),
          `AC-05 ${name}: no horizontal overflow, targets ≥44px`);
        const header = await page.eval(`(() => {
          const title = document.querySelector('${surface} .vk-notif-title');
          const button = document.querySelector('${surface} ${markButton}');
          const glyph = button.querySelector('[data-icon=done-all]');
          const a = title.getBoundingClientRect(), b = button.getBoundingClientRect();
          const c = glyph?.getBoundingClientRect(), style = getComputedStyle(button);
          const close = button.closest('header')?.querySelector('[aria-label="Đóng thông báo"]');
          const text = title.firstChild;
          const wholeWords = [...text.textContent.matchAll(/\\S+/g)].every(word => {
            const range = document.createRange();
            range.setStart(text, word.index);
            range.setEnd(text, word.index + word[0].length);
            return range.getClientRects().length === 1;
          });
          return { fit: a.right <= b.left && Math.abs(a.y + a.height / 2 - b.y - b.height / 2) <= 1 &&
              (!close || b.right <= close.getBoundingClientRect().left), wholeWords, target: [b.width, b.height],
            icon: c && [c.width, c.height], standard: style.backgroundColor === 'rgba(0, 0, 0, 0)' &&
              style.borderTopColor === 'rgba(0, 0, 0, 0)' && !button.textContent.trim() };
        })()`);
        report.at(-1).header = header;
        check(header.fit && header.wholeWords && header.standard && header.icon?.every(size => size === 24) && header.target.every(size => size >= 48),
          `#602 ${name}: whole title words, aligned 24px icon and transparent 48px target`);
        if (width < 760) await checkBottomNavigation(page, '/notifications', name);
        await screenshot(name, width, scale, theme);
        if (modal) {
          const starts = await page.eval(`['.vk-notif-title', '.vk-notif-day h3', '.vk-notif-row__leading']
            .map(selector => document.querySelector('${popup} ' + selector)).map(node => {
              if (!node) return null;
              const range = document.createRange();
              range.selectNodeContents(node);
              return range.getBoundingClientRect().left;
            })`);
          check(starts.every(Number.isFinite) && Math.max(...starts) - Math.min(...starts) <= 1, `#1154 ${name}: title, day label and row marks share one edge ${JSON.stringify(starts)}`);
          check(await page.eval(`getComputedStyle(document.querySelector('${popup}')).animationName === 'none'`),
            'AC-05 reduced motion opens without animation');
          await page.key('Escape');
        } else {
          await page.eval('history.back()');
          await page.waitFor(`location.pathname === '/' && ${focused(trigger)}`, 'Back returns to the bell');
        }
      }
    }
  }
  rows[2].updated_at = recent;
  mkdirSync(dirname(args.state), { recursive: true });
  writeFileSync(join(dirname(args.state), 'notifications-geometry.json'), JSON.stringify(report, null, 2));

  await preferences(page, 1440, 'light', 100);
  await page.waitFor(`document.querySelector('${bell}')?.tagName === 'BUTTON'`, 'desktop normal text');
  await page.click(bell);
  await page.waitFor(`document.querySelectorAll('${popup} ${row}').length >= 3`, 'reopen inbox');
  const seenBefore = calls.filter(({path}) => path === `${inbox}/seen`).length;
  const fetchesBefore = calls.filter(({path}) => path === inbox).length;
  const oldRow = await page.eval(`window.__shownNotification = document.querySelector('${popup} ${row}'); !!window.__shownNotification`);
  state.snapshot++;
  state.count = 120;
  await page.eval(`window.dispatchEvent(new Event('online'))`);
  await page.waitFor(`document.querySelector('${bell} .vk-ui-badge').textContent === '99+'`, 'new count on the existing poll');
  check(oldRow && await page.eval(`!document.querySelector('#notification-updates, #notification-count-retry')
    && !document.querySelector('${popup}').textContent.includes('Tác phẩm có cập nhật')
    && document.querySelector('${popup} ${row}') === window.__shownNotification
    && document.querySelectorAll('${popup} ${row}').length === 3`), 'fresh count leaves the open rows mounted without a reload control');
  check(calls.filter(({path}) => path === inbox).length === fetchesBefore
    && calls.filter(({path}) => path === `${inbox}/seen`).length === seenBefore,
    'fresh count does not reset paging or advance Seen');
  await page.key('Escape');
  await page.click(bell);
  await eventually(() => latest(`${inbox}/seen`).body.up_to_snapshot === 's1.46.A', 'reopen sees the new snapshot');
  await page.waitFor(`document.querySelectorAll('${popup} ${row}').length === 3
    && document.querySelector('${popup}').textContent.includes('Tác phẩm có cập nhật')`, 'new snapshot and rows load on reopen');

  const clicked = controlled.rows.find(item => item.target.kind === 'work_comment_thread');
  const selector = `${popup} .vk-notif-row__link[href*="comment=${clicked.target.comment_id}"]`;
  await page.eval(`(() => {
    const fetch = window.fetch;
    window.fetch = function (resource, ...options) {
      if (new URL(resource.url ?? resource, location.href).pathname === '${read}') {
        window.fetch = fetch;
        window.readStartedAt = location.pathname;
      }
      return fetch.call(this, resource, ...options);
    };
  })()`);
  await page.click(selector);
  await eventually(() => held.get('read'), 'Read command');
  check(latest(read).body.group_id === clicked.group_id && latest(read).body.observed_group_version === clicked.group_version,
    'AC-03 Read submits the displayed group/version');
  await page.waitFor(`location.pathname === '/w/${clicked.target.work_id}' && !document.body.textContent.includes('${privateTitle}')`, 'typed Reader destination before Read receipt');
  check(await page.eval("window.readStartedAt === '/'"), 'AC-03 Read starts before navigation even when the destination is unavailable');
  await held.get('read')();

  await page.goto(`${args.base}/`);
  await page.waitFor(visible(bell), 'rail again');
  state.countMode = 'stale';
  await page.eval(`window.dispatchEvent(new Event('online'))`);
  await page.waitFor(`document.querySelector('${bell} .vk-ui-badge[data-state=stale]')?.textContent === '8'`, 'stale badge');
  await screenshot('notifications-badge-stale', 1440, 100, 'light');
  state.staleCount = 0;
  await advanceRetry(page);
  await page.waitFor(`document.querySelector('${bell} .vk-ui-badge[data-state=stale]')?.hidden`, 'stale zero has no badge');
  state.countMode = 'unavailable';
  await advanceRetry(page);
  await page.waitFor(`document.querySelector('${bell} .vk-ui-badge[data-state=unknown]')?.hidden`, '503 hides the badge');
  await screenshot('notifications-badge-unavailable', 1440, 100, 'light');
  const beforeRetry = calls.filter(call => call.path === `${inbox}/count`).length;
  await page.eval(`for (let i = 0; i < 4; i++) dispatchEvent(new Event('online'))`);
  await sleep(2250);
  const early = calls.filter(call => call.path === `${inbox}/count`).length - beforeRetry;
  console.log('#1120 Count after 503 in 2250 ms', early);
  check(early === 0, 'online never shortens the 503 retry floor');
  state.firstFailure = true;
  for (const [width, scale, theme] of [[1440, 100, 'light'], [1440, 100, 'dark'], [390, 100, 'light'], [320, 200, 'dark']]) {
    await preferences(page, width, theme, scale);
    const desktop = width >= 760;
    const surface = desktop ? popup : 'main .vk-notif-page';
    await page.click(desktop ? bell : mobile);
    const failure = `${surface} .vk-read-failure`;
    await page.waitFor(`document.querySelector('${failure}')?.textContent.includes('Chưa tải được thông báo.')`, 'first page failed');
    check(await page.eval(`!document.querySelector('${surface} .vk-notif-empty') &&
      !!document.querySelector('${failure} [role=alert]') && !!document.querySelector('${failure} [data-icon=error][aria-hidden=true]') &&
      !!document.querySelector('${failure} ${desktop ? 'h3' : 'h2'}') &&
      getComputedStyle(document.querySelector('${failure}')).backgroundColor === 'rgba(0, 0, 0, 0)'`), '#603 initial failure has a named severity heading, decorative glyph and retry on the shared surface');
    const measure = await geometry(page, surface);
    check(measure.overflow <= 1 && measure.innerOverflow <= 1 && measure.targets.every(([w, h]) => w >= 44 && h >= 44),
      `error controls fit at ${width}px/${scale}% ${theme}`);
    await screenshot(`notifications-first-error-${width}-${scale}-${theme}`, width, scale, theme);
    state.firstFailure = false;
    state.holdFirst = true;
    held.delete('first');
    const requestCount = calls.filter(request => request.path === inbox).length;
    await page.eval(`document.querySelector('${failure} button').focus()`);
    await page.key('Enter');
    await eventually(() => held.get('first'), 'first-page retry in flight');
    await page.key('Enter');
    check(await page.eval(`document.activeElement?.matches('${surface} .vk-notif-body[aria-busy=true]') &&
      !document.querySelector('${failure} button')`) &&
      calls.filter(request => request.path === inbox).length === requestCount + 1,
      'pending first-page retry keeps focus inside the inbox and issues one read');
    await held.get('first')();
    await page.waitFor(`document.querySelector('${surface} ${row}') && document.querySelector('${surface} .vk-notif-note')?.textContent.includes('Chưa tải được số')`, 'retry restores rows while the count is unavailable');
    state.firstFailure = true;
    if (desktop) await page.key('Escape');
    else {
      await page.eval('history.back()');
      await page.waitFor(`location.pathname === '/'`, 'leave inbox');
    }
  }
  state.firstFailure = false;
  await preferences(page, 1440, 'light', 100);
  state.countMode = 'fresh';
  state.holdCount = true;
  await advanceRetry(page);
  await eventually(() => held.get('count'), 'old A count in flight');
  await controlled.change('B');
  await eventually(() => latest(`${inbox}/count`)?.scope === 'B', 'B count');
  await page.click(bell);
  await page.waitFor(`document.querySelector('${popup}').textContent.includes('Thông báo của tài khoản B')`, 'B inbox');
  state.seen = state.snapshot;
  await controlled.change('A');
  await page.waitFor(`!document.querySelector('${popup}').open && !document.body.textContent.includes('Thông báo của tài khoản B')`, 'B inbox cleared synchronously');
  await eventually(() => latest(`${inbox}/count`)?.scope === 'A', 'new A count');
  await held.get('count')().catch(() => {}); // An old A result may already have been cancelled.
  await sleep(150);
  check(await page.eval(`!document.body.textContent.includes('Thông báo của tài khoản B')
    && document.querySelector('${bell} .vk-ui-badge')?.hidden`), 'AC-02 A→B→A fences old private DOM and replies');

  // A count update and viewport changes leave one stable navigation entry, without reading the inbox.
  await preferences(page, 390, 'light', 100);
  const writes = calls.filter(call => call.method === 'POST' && call.path.startsWith(inbox)).length;
  const reads = calls.filter(call => call.path === inbox).length;
  state.snapshot++;
  state.count = 120;
  await page.eval("window.dispatchEvent(new Event('online'))");
  await page.waitFor(`document.querySelector('${mobile} .vk-ui-badge')?.textContent === '99+'`, 'mobile badge caps at 99+');
  const countReads = calls.filter(call => call.path === `${inbox}/count`).length;
  await page.viewport(760);
  await page.waitFor(`${visible(bell)} && !(${visible(mobile)})`, 'desktop rail replaces mobile tab at 760');
  await page.viewport(759);
  await page.waitFor(`${visible(mobile)} && !(${visible(bell)}) && document.querySelector('${mobile} .vk-ui-badge')?.textContent === '99+'`,
    'the same count returns to the mobile tab at 759');
  const mobileName = await page.eval(`document.querySelector('${mobile}').getAttribute('aria-label')`);
  const ax = await page.send('Accessibility.getFullAXTree');
  check(mobileName.includes('99') && ax.nodes.some(node => node.role?.value === 'link' && node.name?.value === mobileName),
    '#608 Chrome AX exposes the capped count on the link');
  check(calls.filter(call => call.path === `${inbox}/count`).length === countReads &&
    calls.filter(call => call.method === 'POST' && call.path.startsWith(inbox)).length === writes &&
    calls.filter(call => call.path === inbox).length === reads, '#608 crossing 759/760 does not restart poll, open inbox or write Seen/Read');
  await preferences(page, 320, 'dark', 200, 800);
  await checkBottomNavigation(page, '/', 'Khám phá badge 99+ 320/200/Dark');
  const badgeGeometry = await page.eval(`(() => {
    const link = document.querySelector('${mobile}');
    const cell = link.getBoundingClientRect();
    const glyph = link.querySelector('svg[data-icon=notifications-none]').getBoundingClientRect();
    const badge = link.querySelector('.vk-ui-badge').getBoundingClientRect();
    const bar = link.closest('nav').getBoundingClientRect();
    return { top: badge.top - bar.top, bottom: badge.bottom - (glyph.top + glyph.height / 2),
      start: badge.left - cell.left, end: cell.right - badge.right };
  })()`);
  check(badgeGeometry.top >= 0 && badgeGeometry.bottom <= 0 && badgeGeometry.start >= 0 && badgeGeometry.end >= 0,
    `#608 the 99+ badge leaves the bell centre clear at 320px/200% (${JSON.stringify(badgeGeometry)})`);
  await page.capture('608-explore-badge-320-200-dark', {
    scenario: '608-mobile-badge', requestedScene: { width: 320, height: 800, scale: 200, theme: 'dark' },
    boundary: 'Product Chrome · CDP session and Notifications fixtures',
  });
  await page.goto(`${args.base}/notifications`);
  await page.waitFor(`document.querySelector('${mobile}')?.getAttribute('aria-current') === 'page' &&
    document.querySelector('${mobile} svg[data-icon=notifications]') &&
    document.querySelector('main ${row}')`, 'direct Inbox entry selects the eligible tab and fills the bell');
  await preferences(page, 320, 'dark', 200, 800);
  await checkBottomNavigation(page, '/notifications', 'Inbox direct 320/200/Dark');
  await page.capture('608-inbox-direct-320-200-dark', {
    scenario: '608-inbox-direct', requestedScene: { width: 320, height: 800, scale: 200, theme: 'dark' },
    boundary: 'Product Chrome · CDP session and Notifications fixtures',
  });
  await page.goto(`${args.base}/desk`);
  await page.waitFor(`${mounted} && ${visible(mobile)}`, 'Desk with eligible navigation');
  await preferences(page, 320, 'dark', 200, 800);
  await checkBottomNavigation(page, '/desk', 'Bàn viết 320/200/Dark');
  check(await page.eval(`!document.querySelector('main [href="/notifications"]')`),
    '#608 Desk has one Notifications entry in the visible shell');
  await page.goto(`${args.base}/w/${work}/mau-mua-tren-pho-cu`);
  await page.waitFor(`${mounted} && ${visible(mobile)}`, 'Reader with eligible navigation');
  await checkBottomNavigation(page, '/', 'Reader mobile belongs to Khám phá');
  await page.send('Emulation.setTouchEmulationEnabled', { enabled: true });
  try {
    const point = await page.eval(`(() => {
      const r = document.querySelector('${mobile}').getBoundingClientRect();
      return { x: r.x + r.width / 2, y: r.y + r.height / 2 };
    })()`);
    await page.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [point] });
    await page.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
    await page.waitFor(`location.pathname === '/notifications' &&
      document.querySelector('${mobile}')?.getAttribute('aria-current') === 'page'`, 'native touch opens Inbox from Reader');
  } finally {
    await page.send('Emulation.setTouchEmulationEnabled', { enabled: false });
  }
  await page.goto(`${args.base}/desk/${work}`);
  await page.waitFor(`${mounted} && document.querySelector('#shell[data-hide-bar]') &&
    !document.querySelector('#bottom-navigation').checkVisibility()`, 'editor retains the hidden-bar layout');
  await preferences(page, 1440, 'light', 100);

  const selectedWork = controlled.rows[0].target;
  await page.send('Emulation.setTimezoneOverride',{timezoneId:'America/Los_Angeles'});
  await page.goto(`${args.base}/desk?review=${selectedWork.work_id}&revision=${selectedWork.revision_id}&decision=3`);
  await page.waitFor(`document.body.textContent.includes('Lý do riêng của tác phẩm')`, 'exact work decision');
  check(await page.eval(`(() => {
      const h1 = document.querySelectorAll('main h1'), name = document.querySelector('#review-work-title');
      return h1.length === 1 && h1[0].textContent.includes('Kiểm duyệt') && h1[0].textContent.includes('Từ chối')
        && name?.tagName === 'H2' && name.textContent.includes('${privateTitle}')
        && document.querySelector('main [id^="start-appeal-"]')?.textContent.includes('Xem xét lại')
        && !document.querySelector('main textarea[id^="appeal-reason-"]')
        && document.querySelector('main a[href="/desk/${work}"]').textContent.includes('Sửa bài');
    })()`),
    '#1003 AC-05 the exact h1 names Kiểm duyệt and the result; the decision keeps its revision and eligible actions');
  check(await page.eval(`(() => { const actions=[...document.querySelectorAll('main #review-actions > *')].map(el => el.textContent.trim()); return actions[0] === 'Sửa bài' && actions[1]?.includes('Xem xét lại'); })()`),
    '#477 R1 exact decision keeps Sửa bài before Xem xét lại');
  const reviewer = review.decisions[1].reviewer;
  check(await page.eval(`(() => {
      const order = ['#review-verdict', '#review-publication', '#review-work', '#review-work-title', '#review-message', '#review-responder', '#review-decided-at',
        '.vk-review-message__text', '#review-more-toggle', '#review-submitted', '.vk-review-history', '#review-actions'].map(s => document.querySelector('main ' + s));
      const font = selector => { const s = getComputedStyle(document.querySelector('main ' + selector)); return parseFloat(s.fontSize) + '/' + s.fontWeight; };
      const fill = selector => getComputedStyle(document.querySelector('main ' + selector)).backgroundColor;
      return order.every((node, i) => node && (i === 0 || order[i - 1].compareDocumentPosition(node) & Node.DOCUMENT_POSITION_FOLLOWING))
        && Boolean(document.querySelector('main .vk-review-status > svg[data-icon]')) && fill('.vk-review') !== fill('#review-message')
        && document.querySelector('#review-message').getAttribute('aria-label') === 'Phản hồi kiểm duyệt'
        && font('#review-work-title') === '26/600' && font('.vk-review-status') === '15/600' && font('.vk-review-message__text') === '18/500'
        && font('#review-responder') === '16/600' && font('#review-decided-at') === '13/400'
        && document.querySelectorAll('main .vk-review .vk-ui-button--filled').length === 1
        && document.querySelector('#review-edit').classList.contains('vk-ui-button--filled');
    })()`), '#1372 AC-05 the exact page reads: chip and public state, 26/600 work title, who answered and when, the 18/500 reason, Xem thêm, then the actions');
  const answer = await page.eval(`(() => {
    const box = document.querySelector('main .vk-review-responder'), picture = box.querySelector('img');
    return { source: box.dataset.source, name: box.querySelector('#review-responder > span:first-child').textContent.trim(),
      role: box.querySelector('.vk-ui-moderator-badge')?.textContent.trim(),
      size: box.firstElementChild.getBoundingClientRect().width, alt: picture?.getAttribute('alt') ?? null, controls: box.querySelectorAll('a, button').length };
  })()`);
  check(answer.source === 'moderator' && answer.name === reviewer.pen_name && answer.role === 'Moderator' && answer.size === 44
    && !answer.alt && answer.controls === 0,
    `#1372 AC-02/05 the Moderator's current pen name, 44px decorative picture and role, with no link ${JSON.stringify(answer)}`);
  const actions = await page.eval(`(() => {
    const back = document.querySelector('#desk-decision-back'), time = document.querySelector('#review-decided-at time');
    return {
      pills: [...document.querySelectorAll('main #review-actions :is(a, button)')].map(el => { const s = getComputedStyle(el), height = el.getBoundingClientRect().height;
        return s.textDecorationLine === 'none' && height >= 48 && parseFloat(s.borderTopLeftRadius) >= height / 2; }),
      back: !back || (back.textContent.trim() === 'Bàn viết' && back.getAttribute('aria-label') === 'Về Bàn viết'),
      time: time.textContent, lines: time.getClientRects().length,
    };
  })()`);
  check(JSON.stringify(actions) === JSON.stringify({ pills: [true, true], back: true, time: '02:15 · 24/11/2026', lines: 1 }),
    `#1372 AC-05/07 two pill actions at least 48px high, the back link names Bàn viết, one compact local time on one line ${JSON.stringify(actions)}`);
  const workTimes = await page.eval(`(() => {
    const text = document.querySelector('main').innerText, all = [...document.querySelectorAll('main .vk-review time')].filter(el => el.checkVisibility());
    return {
      revision: document.querySelector('#review-work')?.dataset.reviewRevision,
      submitted: document.querySelector('#review-more #review-submitted')?.getAttribute('href'),
      repeated: document.querySelectorAll('main #review-submitted').length,
      shown: all.map(el => el.dateTime), label: document.querySelector('#review-decided-at').textContent.trim(),
      leaked: text.includes(${JSON.stringify(selectedWork.revision_id)}),
      publicLink: Boolean(document.querySelector('#review-public-page')),
      oldLabels: /Thời điểm|Mã bản|Tạo lúc|Quyết định lúc/.test(text),
    };
  })()`);
  check(workTimes.revision === selectedWork.revision_id && !workTimes.leaked && !workTimes.oldLabels && !workTimes.publicLink
    && workTimes.submitted === `/desk/${selectedWork.work_id}/revisions/${selectedWork.revision_id}` && workTimes.repeated === 1
    && JSON.stringify(workTimes.shown) === JSON.stringify([review.decisions[0].decided_at]) && workTimes.label.startsWith('Phản hồi lúc'),
    `#1372 AC-05/07 the only time is Phản hồi lúc, Xem thêm links this submitted revision, no raw RevisionId ${JSON.stringify(workTimes)}`);
  const moreToggle = '#review-more-toggle';
  const moreState = () => page.eval(`(() => {
    const button = document.querySelector('${moreToggle}');
    return [button.innerText.trim(), button.getAttribute('aria-expanded'), document.querySelector('#review-more').checkVisibility(), document.activeElement === button];
  })()`);
  await page.eval(`document.querySelector('${moreToggle}').focus()`);
  const beforeMore = await moreState();
  await page.key('Enter');
  const openedMore = await moreState();
  await page.key('Space');
  const closedMore = await moreState();
  check(JSON.stringify([beforeMore, openedMore, closedMore]) === JSON.stringify([
    ['Xem thêm', 'false', false, true], ['Thu gọn', 'true', true, true], ['Xem thêm', 'false', false, true]]),
    `#1372 AC-06 the keyboard opens and closes Xem thêm, with aria-expanded and focus kept ${JSON.stringify([beforeMore, openedMore, closedMore])}`);
  await screenshot('notifications-work-decision', 1440, 100, 'light');
  await workDecisionGeometry(page, check, `/desk/${work}`);
  await workDecisionAppealRecovery(page, check, controlled);
  await preferences(page, 1440, 'light', 100);
  const oldQuery = `?review=${selectedWork.work_id}&revision=${selectedWork.revision_id}&decision=2`;
  await page.goto(`${args.base}/ban-viet${oldQuery}`, `${args.base}/desk${oldQuery}`);
  await page.waitFor("document.querySelector('main #review-superseded')?.textContent === 'Quyết định trước đây'",
    'historical exact decision opens its own revision and decision');
  check(await page.eval(`!document.querySelector('main :is(#review-edit, [id^="start-appeal-"])')
      && document.querySelectorAll('main #review-actions :is(a,button)').length === 1
      && document.querySelector('main #review-actions a#review-submitted.vk-ui-button--filled')?.getAttribute('href') === '/desk/${selectedWork.work_id}/revisions/${selectedWork.revision_id}'
      && document.querySelector('main #review-verdict').textContent.includes('Quyết định trước đây')
      && document.querySelector('#review-current-state')?.textContent === 'Bản này hiện bị từ chối.'
      && document.querySelector('#review-responder')?.textContent.includes(${JSON.stringify(reviewer.pen_name)})`),
    '#1003 AC-04 the old decision carries its chip and the revision\'s current state, with no edit or appeal action');
  await screenshot('815-work-decision-historical', 1440, 100, 'light');

  const comment = examples.decisions.find(decision => decision.kind === 'comment_moderation_decision');
  const inboxCallsBeforeDecision = controlled.calls.filter(call => call.path === inbox).length;
  await page.goto(`${args.base}/notifications/comments/${comment.comment_id}/${comment.moderation_version}`);
  await page.waitFor(`document.body.textContent.includes('Lý do riêng của nhận xét')`, 'private comment decision');
  check(controlled.calls.filter(call => call.path === inbox).length === inboxCallsBeforeDecision
    && await page.eval(`document.querySelector('${mobile}')?.getAttribute('aria-current') === 'page' && !document.querySelector('${bell}')?.disabled`),
    '#1123 AC-04 comment decision subroute highlights Notifications without fetching Inbox or disabling the bell');
  check(await page.eval(`!document.body.textContent.includes('Không được xuất hiện')`), 'AC-04 removed comment body never renders');
  check(await page.eval(`parseFloat(getComputedStyle(document.querySelector('.vk-notif-decision__panel')).paddingInlineStart) >= 20`),
    'AC-05 decision panel preserves R4 inset');
  check(await page.eval(`document.querySelector('.vk-notif-decision__panel time').dateTime===${JSON.stringify(comment.decided_at)} &&
    !/GMT|UTC/.test(document.querySelector('.vk-notif-decision__panel time').textContent)`), 'comment decision uses decided_at in local absolute mode');
  const up = '.vk-notif-decision a.vk-ui-back-link';
  check(await page.eval(`(() => {
    const link = document.querySelector('${up}');
    const style = getComputedStyle(link), rect = link.getBoundingClientRect();
    return link.getAttribute('href') === '/notifications' && link.getAttribute('aria-label') === 'Về Thông báo' &&
      link.firstElementChild.matches('svg[data-icon=arrow-back][aria-hidden=true]') &&
      style.textDecorationLine === 'none' && rect.height >= 48 && rect.width >= 48;
  })()`), 'direct decision URL exposes a named native parent link with a leading ArrowBack');
  await screenshot('notifications-comment-decision', 1440, 100, 'light');
  await page.click(up);
  await page.waitFor("location.pathname === '/notifications' && document.querySelector('main .vk-notif-row')", 'decision parent opens inbox');
  await page.eval('history.back()');
  await page.waitFor("document.body.textContent.includes('Lý do riêng của nhận xét')", 'browser Back restores the decision');

  state.checkFailure = true;
  await controlled.change('A');
  await page.waitFor(`document.querySelector('main [role=alert]')?.textContent.includes('Chưa kiểm tra được phiên đăng nhập.')
    && !document.querySelector('main .vk-notif-loading') && !document.querySelector('.vk-notif-decision__panel')`,
    '#575 decision removes private details and offers session retry after fenced 503');
  state.checkFailure = false;
  await page.click('main .vk-read-failure button');
  await page.waitFor(`document.body.textContent.includes('Lý do riêng của nhận xét')`, 'session retry restores decision under the confirmed scope');
  await controlled.change(null);
  await page.waitFor(`!document.querySelector('${bell}') && !document.body.textContent.includes('Lý do riêng của nhận xét')
    && document.querySelector('main h1')?.textContent === 'Nội dung không còn khả dụng'`, 'logout keeps decision masking and discards decision and bell');
  check(await page.eval(`!document.querySelector('${mobile}')`), 'AC-01 guest has neither bell');
  const commands = calls.filter(call => call.method === 'POST' && call.path.startsWith(inbox));
  check(commands.length > 0 && commands.every(call => call.protobuf && call.body?.command_key),
    '#888 Seen/Read/MarkAllRead commands travel as Protobuf with their command key');
  await controlled.change('A');
  await webPush(page, { args, check, controlled, push: controlled.push });
  await captureInboxCases(page, args, controlled);
}
