// LVE #73 browser checks: the reader's “Thấm” and each comment's “Ưng” (was “Hữu ích”, #359) against the
// real App and scratch PostgreSQL, acting through the loopback LocalFixture. This is NOT
// production auth (production writes answer 401 until D-05). Interception only holds or drops
// real responses (a lost ACK after the commit), except for a labelled grouped-count layout
// fixture and one own-state read with 401 to show the signed-out reason.
//
// Phase `main` (fixture = the work's author): SSR + hydration and the own-content reason.
// Phase `endorsement`: two servers share the scratch database — `--author-base` acts as the
// author (writes a root, then a flat reply once the root is public) and `--base` as a second
// principal holding a moderator grant, who approves both and then endorses in the browser.

import { checkHover } from '../../../packages/ui-system/leptos/e2e/pointer-feedback.mjs';
import { holdAnswer } from './auth-browser-network.mjs';
import { SCHEMAS, requestBody, requestBytes, responseBody } from './protobuf-request.mjs';
import { layoutDrift, layoutShifts, measureLayout, observeLayoutShifts, readerActionAnchors, traceDiscussionRefresh } from './reader-layout.mjs';
import { collectElementAccessibility, matchesAXButton } from './visual-evidence.mjs';

const SAMPLE_WORK = '33333333-3333-4333-8333-333333333333';
const SAMPLE_REVISION = '44444444-4444-4444-8444-444444444444';
const LAST_LINE = 'đã theo mưa về rất lâu.';
const ROOT_BODY = 'LVE [Mẫu] Khổ cuối đọc chậm mới thấy mưa — nhận xét gốc để đánh dấu hữu ích.';
const REPLY_BODY = 'LVE [Mẫu] Phản hồi phẳng: mình cũng dừng lại ở câu thụt vào.';
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function api(args, path, init = {}) {
  const response = await fetch(`${args.base}${path}`, {
    ...init,
    headers: { 'Content-Type': 'application/json', Origin: args.base, ...(init.headers ?? {}) },
  });
  const text = await response.text();
  return { status: response.status, cache: response.headers.get('cache-control'), body: text ? JSON.parse(text) : null };
}

/** The visible count text of a server-rendered action, tags and hydration markers removed. */
function ssrCount(html, id) {
  const at = html.indexOf(`id="${id}-count"`);
  if (at < 0) return null;
  const tag = html.slice(html.lastIndexOf('<', at), html.indexOf('>', at) + 1);
  const inner = html.slice(html.indexOf('>', at) + 1, html.indexOf('lượt', at));
  return { known: tag.includes('data-count="known"'), text: inner.replace(/<[^>]*>/g, '').trim() };
}

const button = (id) => `document.querySelector(${JSON.stringify(`#${id}`)})`;
const note = (id) => `(${button(id)}?.getAttribute('aria-describedby') ?? '').split(' ').map(id=>document.getElementById(id)?.textContent ?? '').join(' ')`;
const exactCount = (id, expected) => `(document.querySelector(${JSON.stringify(`#${id}-count`)})?.firstElementChild?.textContent === ${JSON.stringify(String(expected))})`;
const count = (id) => `(document.querySelector(${JSON.stringify(`#${id}-count`)})?.textContent ?? '')`;

/** Main phase, fixture = the author of the sample work. */
export async function endorsementAsAuthor(page, { args, check }) {
  console.log('LVE #73 (author fixture): SSR + hydration of the work action, own-content reason:');
  const reader = `${args.base}/w/${SAMPLE_WORK}/mau-mua-tren-pho-cu`;
  const html = await (await fetch(reader)).text();
  const at = html.indexOf('id="endorse-work"');
  check(at > html.indexOf(LAST_LINE) && at < html.indexOf('id="feedback-region"'), 'SSR renders “Thấm” after the published text and before the discussion');
  check(html.includes('data-icon="pen-flight"'), 'SSR contains the selected Pen Flight registry glyph');
  const workCount = ssrCount(html, 'endorse-work');
  const action = html.slice(html.lastIndexOf('<', at), html.indexOf('>', at) + 1);
  check(workCount?.known && workCount.text === '0' && !action.includes('aria-pressed'), `SSR carries the public count of the current revision (${workCount?.text}), no aria-pressed`);
  check(action.includes('data-pressed="unknown"') && !html.includes('Cần đăng nhập để Thấm'), 'SSR never claims an own state before the browser reads it, and a fixture session is not a guest');
  await page.goto(reader);
  await page.waitFor(`document.documentElement.dataset.hydrated==='true' && ${note('endorse-work')}.includes('tự Thấm')`, 'own-state read after hydration');
  check(await page.eval(`(() => { const b = ${button('endorse-work')}; return b.getAttribute('aria-disabled')==='true' && b.dataset.state==='disabled' && b.getAttribute('aria-label')==='Thấm' && b.getAttribute('aria-describedby').includes('endorse-work-blocked') && document.getElementById('endorse-work-blocked').hidden; })()`), 'the author has an accessible reason (CHOICE-08 A) without an idle warning; the action stays inert');
  await page.click('#endorse-work');
  await sleep(300);
  check(await page.eval(`performance.getEntriesByType('resource').every(e => !e.name.includes('/endorsement/me'))`), 'pressing the blocked action sends no command');
  const self = await api(args, `/api/v1/works/${SAMPLE_WORK}/endorsement/me`, { method: 'PUT', body: JSON.stringify({ command_key: crypto.randomUUID(), expected_order: 1, endorsed: true, revision_id: SAMPLE_REVISION }) });
  check(self.status === 403 && self.body.error.code === 'self_endorsement' && self.cache === 'no-store', 'the server refuses self endorsement itself (403 self_endorsement, no-store)');
}

/** Holds or drops real PUT …/endorsement/me responses (Response stage) for this page. */
function writeGate(page, args) {
  const held = [];
  const listener = (message) => {
    if (message.sessionId !== page.sessionId || message.method !== 'Fetch.requestPaused') return;
    if (message.params.request.method === 'PUT') held.push(message.params);
    else page.send('Fetch.continueRequest', { requestId: message.params.requestId }).catch(() => {});
  };
  return {
    held,
    async enable() {
      page.cdp.listeners.push(listener);
      await page.send('Fetch.enable', { patterns: [{ urlPattern: `${args.base}/api/v1/works/*/endorsement/me`, requestStage: 'Response' }] });
    },
    async next(count) {
      const deadline = Date.now() + 10_000;
      while (held.length < count) {
        if (Date.now() > deadline) throw new Error(`timed out waiting for endorsement PUT ${count}`);
        await sleep(50);
      }
      return held[count - 1];
    },
    async body(params) {
      const { body, base64Encoded } = await page.send('Fetch.getResponseBody', { requestId: params.requestId });
      return responseBody(params.responseHeaders, body, base64Encoded, SCHEMAS.endorsementWrite);
    },
    release(params) { return page.send('Fetch.continueRequest', { requestId: params.requestId }); },
    drop(params) { return page.send('Fetch.failRequest', { requestId: params.requestId, errorReason: 'ConnectionClosed' }); },
    async disable() {
      await page.send('Fetch.disable');
      page.cdp.listeners = page.cdp.listeners.filter((item) => item !== listener);
    },
  };
}

// Runs in Chrome. Composite the digits over the opaque surface behind the resting control. A
// translucent state layer leaves `contrast` null and is named by `surface`.
function measureCounts(controls) {
  const rgb = color => color.match(/[\d.]+/g).map(Number);
  const luminance = channels => channels.reduce((sum, value, i) => {
    const c = value / 255;
    return sum + [0.2126, 0.7152, 0.0722][i] * (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
  }, 0);
  return controls.map(({ id, region }) => {
    const button = document.getElementById(id);
    const count = document.getElementById(id + '-count');
    if (!count) return { region, ordered: false };
    const glyph = button.querySelector('.vk-ui-toggle__glyph').getBoundingClientRect();
    const label = button.querySelector('.vk-ui-toggle__label').getBoundingClientRect();
    const rule = getComputedStyle(count, '::before');
    const box = count.getBoundingClientRect();
    const digit = count.firstElementChild;
    const style = getComputedStyle(digit);
    const alpha = Number(style.opacity);
    let surface = count;
    while (getComputedStyle(surface).backgroundColor === 'rgba(0, 0, 0, 0)') surface = surface.parentElement;
    const bg = rgb(getComputedStyle(surface).backgroundColor);
    const fg = rgb(style.color).map((c, i) => c * alpha + bg[i] * (1 - alpha));
    const [low, high] = [luminance(bg), luminance(fg)].sort((a, b) => a - b);
    const gap = region === 'work' ? 10 : 8;
    return {
      region, digits: digit.textContent, contrast: (high + 0.05) / (low + 0.05),
      surface: getComputedStyle(surface).backgroundColor,
      ordered: Math.abs(label.left - glyph.right - (gap - 2)) < 0.5 &&
        (region === 'work' ? count.closest('.vk-reader-count').getBoundingClientRect().left >= label.right &&
          box.left >= button.getBoundingClientRect().right : Math.abs(box.left - label.right - gap) < 0.5 &&
        Math.abs(digit.getBoundingClientRect().left - box.left - gap - 1) < 0.5) &&
        rule.width === '1px' && rule.height === (gap + 6) + 'px' && rule.opacity === '0.28' &&
        alpha === 0.78 && style.fontWeight === '400' && style.fontVariantNumeric === 'tabular-nums',
      fits: button.scrollWidth <= button.clientWidth && document.documentElement.scrollWidth <= innerWidth,
    };
  });
}

async function countLink(page, check, digits) {
  const label = digits === '0' ? 'Xem danh sách người đã Thấm, chưa có lượt nào' : 'Xem danh sách ' + digits + ' người đã Thấm';
  const selector = '#work-endorsers-link';
  await page.waitFor(exactCount('endorse-work', digits), 'visible count ' + digits);
  const { ax } = await collectElementAccessibility(page, selector);
  check(!ax.ignored && ax.role === 'link' && ax.name === label, '#1251 accessible count link ' + digits);
  await checkHover(page, check, [selector], { press: true });
  await page.eval("document.getElementById('endorse-work').focus()");
  await page.key('Tab');
  check(await page.eval(`(() => {
    const a = document.activeElement, r = a.getBoundingClientRect();
    return a.matches('a#work-endorsers-link[href]:focus-visible') && !a.hasAttribute('title')
      && a.getAttribute('aria-label') === ${JSON.stringify(label)} && getComputedStyle(a).outlineStyle === 'solid'
      && r.width >= 48 && r.height >= 48 && a.contains(document.getElementById('endorse-work-count'));
  })()`), '#1251 focused count link ≥48px ' + digits);
  await page.waitFor(`document.querySelector('#work-endorsers-tooltip:not([hidden])')?.checkVisibility({visibilityProperty:true})`,
    'keyboard tooltip on ' + digits);
  check(await page.eval("document.getElementById('work-endorsers-tooltip').textContent") ===
    (digits === '0' ? 'Chưa có ai Thấm' : 'Xem ai đã Thấm'), '#1251 count hint matches ' + digits);
  await page.key('Escape');
  check(await page.eval("document.getElementById('work-endorsers-tooltip').hidden && document.activeElement.id==='work-endorsers-link'"),
    '#1251 Escape dismisses the tooltip and retains focus');
  await page.key('Tab');
  check(await page.eval("document.activeElement.id==='save-work'"), '#1251 Thấm → count → Lưu');
}

// Only this layout case replaces a public GET. The empty list and both writes use real responses.
async function groupedCount(page, check, args) {
  await page.goto(args.base + '/?q=' + encodeURIComponent('Mưa trên phố cũ'));
  const link = '.vk-public-row__link[href^="/w/' + SAMPLE_WORK + '/mau-mua-tren-pho-cu?"]';
  await page.waitFor('document.documentElement.dataset.hydrated === "true" && document.querySelector(' + JSON.stringify(link) + ')', 'explore before grouped count');
  const path = args.base + '/api/v1/works/' + SAMPLE_WORK + '/endorsements';
  const listener = ({sessionId, method, params}) => {
    if (sessionId !== page.sessionId || method !== 'Fetch.requestPaused') return;
    const body = {work_id:SAMPLE_WORK, work:{revision_id:SAMPLE_REVISION, status:'available', count:1000}, comments:[]};
    page.send('Fetch.fulfillRequest', {requestId:params.requestId, responseCode:200,
      responseHeaders:[{name:'Content-Type',value:'application/json'},{name:'Cache-Control',value:'no-store'}],
      body:Buffer.from(JSON.stringify(body)).toString('base64')}).catch(() => {});
  };
  page.cdp.listeners.push(listener);
  await page.send('Fetch.enable', {patterns:[{urlPattern:path, requestStage:'Request'}]});
  try {
    await page.click(link);
    await countLink(page, check, '1.000');
  } finally {
    await page.send('Fetch.disable');
    page.cdp.listeners = page.cdp.listeners.filter(item => item !== listener);
  }
}

/** Endorsement phase, fixture = a second principal with a moderator grant. */
export async function endorsementAsReader(page, { args, check, captureMatrix }) {
  console.log('LVE #73 (reader fixture): the author comments, the moderator fixture approves:');
  const author = { base: args['author-base'] };
  if (!author.base) throw new Error('missing --author-base');
  const approve = async (id, what) => {
    const queue = await api(args, '/api/v1/moderation/comments');
    const item = queue.body.items.find((entry) => entry.comment_id === id);
    const decided = await api(args, `/api/v1/moderation/comments/${id}/decisions`, { method: 'POST', body: JSON.stringify({ expected_version: item.version, action: 'approve' }) });
    check(decided.status === 200 && decided.body.review === 'approved', `moderator fixture approves ${what}`);
  };
  const submit = async (target, body, what) => {
    const sent = await api(author, `/api/v1/works/${SAMPLE_WORK}/discussion/comments`, { method: 'POST', body: JSON.stringify({ target_id: target, body, command_key: crypto.randomUUID() }) });
    check(sent.status === 201 && sent.body.status === 'pending', `the author submits ${what} for review`);
    return sent.body.comment_id;
  };
  const root = await submit(null, ROOT_BODY, 'a root comment');
  await approve(root, 'the root');
  const reply = await submit(root, REPLY_BODY, 'a flat reply to it');
  await approve(reply, 'the reply');
  const reader = `${args.base}/w/${SAMPLE_WORK}/mau-mua-tren-pho-cu`;
  const html = await (await fetch(reader)).text();
  check([root, reply].every((id) => ssrCount(html, `endorse-comment-${id}`)?.text === '0'), 'SSR renders “Ưng” with a public count on the root and on the flat reply');
  await groupedCount(page, check, args);
  // #558: before any Thấm the public list is one settled Empty State centred in the page slot,
  // without a “0 người” count line above it.
  for (const width of [390, 1440]) {
    await page.viewport(width);
    if (width === 390) {
      await page.goto(reader);
      await page.waitFor("document.documentElement.dataset.hydrated === 'true' && document.querySelector('#work-endorsers-link')", 'mobile zero link');
      await countLink(page, check, '0');
      for (const trigger of ['click', 'Enter']) {
        if (trigger === 'click') await page.click('#work-endorsers-link');
        else {
          await page.goto(reader);
          await page.waitFor("document.documentElement.dataset.hydrated === 'true' && document.querySelector('#work-endorsers-link')", 'return to mobile Reader');
          await page.eval("document.getElementById('endorse-work').focus()");
          await page.key('Tab');
          await page.key('Enter');
        }
        await page.waitFor(`location.pathname.endsWith('/endorsers/${SAMPLE_REVISION}') && document.querySelector('main .vk-notif-endorsers-empty')`,
          '#1251 mobile zero opens the dedicated page via ' + trigger);
      }
    } else {
      await page.goto(`${args.base}/notifications/works/${SAMPLE_WORK}/endorsers/${SAMPLE_REVISION}`);
    }
    await page.waitFor(`document.querySelector('main .vk-notif-endorsers-empty')`, `settled empty Thấm list at ${width}px`);
    check(await page.eval(`(() => {
      const main = document.querySelector('.vk-main'), group = document.querySelector('main .vk-notif-endorsers-empty');
      const head = document.querySelector('#work-endorsers-page-title').getBoundingClientRect(), g = group.getBoundingClientRect();
      const page = group.parentElement.getBoundingClientRect(), style = getComputedStyle(main);
      const bottom = Math.min(innerHeight, main.getBoundingClientRect().bottom - parseFloat(style.paddingBottom));
      return !document.querySelector('.vk-notif-endorser-total') && !document.querySelector('.vk-notif-endorsers')
        && group.querySelector('svg[data-illustration=endorsers][aria-hidden=true]')
        && group.textContent.includes('Chưa có lượt Thấm nào.') && !group.classList.contains('vk-empty-state--compact')
        && Math.abs((g.left + g.right) / 2 - (page.left + page.right) / 2) <= 1
        && Math.abs((g.top + g.bottom) / 2 - (head.bottom + bottom) / 2) <= 8
        && document.documentElement.scrollWidth <= innerWidth + 1;
    })()`), `#558 empty Thấm list is one centred state without a zero count at ${width}px`);
  }
  // Direct Reader is a control independent of the Explore → Reader journey below.
  await page.goto(reader);
  await page.waitFor(`document.documentElement.dataset.hydrated === 'true' &&
    document.querySelector('#reply-to-${reply}') &&
    document.querySelector('#comments-mode')?.getAttribute('aria-busy') === 'false'`, 'real populated Discussion ready');
  const traceEditor = '#reply-composer-' + root;
  await page.click('#reply-to-' + reply);
  await page.typeAtEnd(traceEditor, 'Bản nháp đang viết 👩‍💻');
  await page.eval(`document.querySelector(${JSON.stringify(traceEditor)}).setSelectionRange(2,8,'backward')`);
  const traceAnchors = { branch: '#thread-' + root, reply: '#comment-' + reply, editor: traceEditor };
  await traceDiscussionRefresh(page, args.base, SAMPLE_WORK, 'wake', traceAnchors);
  await traceDiscussionRefresh(page, args.base, SAMPLE_WORK, 'profile', traceAnchors);
  for (const [width, theme, scale] of [[320, 'light', 100], [390, 'dark', 200], [834, 'light', 150], [1440, 'light', 100]]) {
    // Hold only the work summary; discussion can independently load its own public facts.
    await page.viewport(width);
    // Full Web runs Discovery first, so its newer publications fill the first feed page.
    // Use an actual search result for the seeded Reader rather than assuming feed order.
    await page.goto(args.base + '/?q=' + encodeURIComponent('Mưa trên phố cũ'));
    await page.waitFor('document.documentElement.dataset.hydrated === "true"', 'explore is hydrated before client navigation');
    await page.eval('document.documentElement.dataset.theme = ' + JSON.stringify(theme) +
      '; document.documentElement.style.fontSize = ' + JSON.stringify(scale === 100 ? '' : scale + '%'));
    await observeLayoutShifts(page);
    const heldSummary = await holdAnswer(page, 'GET', '/api/v1/works/' + SAMPLE_WORK + '/endorsements', url => !url.search);
    const readerLink = '.vk-public-row__link[href^="/w/' + SAMPLE_WORK + '/mau-mua-tren-pho-cu?"]';
    const shellAnchors = { pair: '#work-endorsement .vk-action-pair', group: '#work-endorsement', heading: '#feedback-heading', composer: '#root-composer' };
    await page.waitFor('!!document.querySelector(' + JSON.stringify(readerLink) + ')', 'sample Reader link');
    await page.click(readerLink);
    check(await heldSummary.held() === 200, '#860 held the successful work summary before client delivery');
    await page.waitFor('document.querySelector("#work-endorsement [data-placeholder]")?.checkVisibility() && !!document.querySelector("#root-composer")',
      'Reader shows an action placeholder while discussion loads independently');
    await page.eval('document.querySelector("#work-endorsement [data-placeholder]").scrollIntoView({block:"center", behavior:"instant"})');
    await page.eval('document.fonts.ready.then(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))))');
    const placeholder = await measureLayout(page, shellAnchors);
    check(await page.eval('!document.querySelector("#endorse-work, #save-work") && !!document.querySelector("#work-endorsement [aria-hidden=true] [data-placeholder]")'),
      '#860 placeholder has no interactive controls');
    await page.capture('reader-860-summary-pending-' + width + '-' + theme + '-' + scale, {
      target: '#work-endorsement [data-placeholder]', boundary: 'held-real-public-summary',
    });
    await heldSummary.finish(false, true);
    await page.waitFor('!!document.querySelector("#endorse-work")', 'real pair replaces the placeholder');
    const mounted = await measureLayout(page, shellAnchors);
    check(layoutDrift(placeholder, mounted) <= 1,
      '#860 ' + width + '/' + theme + '/' + scale + '% placeholder → controls: pair, footer, heading and composer stay within 1 CSS px ' + JSON.stringify({ placeholder, mounted, shifts: await layoutShifts(page) }));
    await page.capture('reader-860-summary-settled-' + width + '-' + theme + '-' + scale, {
      target: '#sv-pair', boundary: 'real-public-summary-after-delivery',
    });
  }
  const controls = [
    { id: 'endorse-work', region: 'work', action: 'Thấm' },
    { id: `endorse-comment-${root}`, region: 'root', action: 'Ưng' },
    { id: `endorse-comment-${reply}`, region: 'flat reply', action: 'Ưng' },
  ];
  const ready = [
    "document.documentElement.dataset.hydrated==='true'",
    ...controls.map(({ id }) => `${button(id)}?.dataset.state==='enabled'`),
  ].join(' && ');
  await page.waitFor(ready, 'work, root and reply own states read after hydration');
  check(await page.eval(`${button('endorse-work')}.dataset.pressed==='false' && ${count('endorse-work')}.startsWith('0')`), 'a reader who has not endorsed sees Off and the public count');

  async function checkControls(phase, compact = false) {
    for (const { id, region, action } of controls) {
      const measured = await page.eval(`(() => {
        const controls = document.querySelectorAll(${JSON.stringify('#' + id)});
        const target = controls[0];
        const glyph = target?.querySelector('.vk-ui-toggle__glyph svg');
        const dimensions = node => {
          const rect = node?.getBoundingClientRect();
          return rect ? [rect.width, rect.height] : [];
        };
        return {
          count: controls.length, nativeButton: target?.tagName === 'BUTTON',
          pressed: target?.dataset.pressed, ariaPressed: target?.getAttribute('aria-pressed'),
          icon: glyph?.dataset.icon, decorative: glyph?.getAttribute('aria-hidden') === 'true',
          glyphSize: dimensions(glyph), targetSize: dimensions(target),
        };
      })()`);
      const context = `${region} ${phase}`;
      check(measured.count === 1 && measured.nativeButton, `${context}: exactly one native control (found ${measured.count})`);
      check(['true', 'false'].includes(measured.pressed) && measured.ariaPressed === measured.pressed &&
        await matchesAXButton(page, '#' + id, { name: action }), `${context}: AX button “${action}” exposes the confirmed pressed state`);

      // The Reader Thấm · Lưu pair (#388) uses 24px at the wide measure and
      // 20px when compact. Comment hearts (#359) use 20px in both compositions.
      const icon = region === 'work' ? 'pen-flight' : 'heart-outline';
      const size = region === 'work' && !compact ? 24 : 20;
      const [glyphWidth, glyphHeight] = measured.glyphSize;
      check(measured.icon === icon && measured.decorative && glyphWidth === size && glyphHeight === size,
        `${context}: decorative ${icon} ${size}×${size}px (got ${measured.icon} ${glyphWidth}×${glyphHeight}px)`);

      // The compact flat reply alone may use the 44px floor in the Discussion LayoutSpec.
      const min = compact && region === 'flat reply' ? 44 : 48;
      const [width, height] = measured.targetSize;
      check(width >= min && height >= min, `${context}: target ≥${min}×${min}px (got ${width}×${height}px)`);
    }
  }
  await checkControls('ready at 1440px');
  async function countMatrix(selected) {
    // Measure resting colours. The pointer stays where the last click left it, and can end up over the count link.
    await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 1, y: 1 });
    for (const width of [320, 390, 1280]) for (const theme of ['light', 'dark']) for (const scale of [100, 200]) {
      await page.viewport(width);
      await page.eval(`document.documentElement.dataset.theme = '${theme}';
        document.documentElement.style.fontSize = '${scale}%'`);
      await page.eval('document.fonts.ready.then(() => Promise.all(document.getAnimations().filter(a => a instanceof CSSTransition).map(a => a.finished.catch(() => {}))))');
      const rows = await page.eval(`(${measureCounts})(${JSON.stringify(controls)})`);
      const key = '992-' + (selected ? 'on' : 'off') + '-' + width + '-' + theme + '-' + scale;
      check(rows.every(r => r.ordered && r.fits && r.contrast >= 4.5 &&
        r.digits === (selected && r.region !== 'root' ? '1' : '0')), key + ' ' + JSON.stringify(rows));
      if (scale === 100 && width === 1280) {
        await page.eval("document.getElementById('endorse-work').scrollIntoView({block:'start', behavior:'instant'})");
        await page.capture(key, { requiredTargets: controls.map(({ id }) => '#' + id), boundary: 'real-reader-endorsement' });
      }
    }
    await page.viewport(1440);
    await page.eval("document.documentElement.style.fontSize = ''; document.documentElement.dataset.theme = 'light'");
  }
  await countMatrix(false);
  await page.viewport(390);
  await checkControls('ready at 390px', true);
  await page.viewport(1440);
  const order = `[...document.querySelectorAll('.vk-discussion-comment')].map(c => c.id).join()`;
  const before = await page.eval(order);

  // #226: presentation changes must keep the actual DOM target, rather than replacing it
  // with a new button that happens to have the same id and label after every phase.
  const rememberTarget = async (id) => page.eval(`(() => {
    const target = ${button(id)};
    (window.vinkReaderActionTargets ??= new Map()).set(${JSON.stringify(id)}, target);
    target.focus();
  })()`);
  const sameTarget = async (id, phase, focused = true) => check(await page.eval(`(() => {
    const target = ${button(id)};
    const count = document.getElementById(${JSON.stringify(`${id}-count`)});
    return target === window.vinkReaderActionTargets.get(${JSON.stringify(id)})
      && ${focused ? 'document.activeElement === target' : 'true'}
      && document.querySelectorAll(${JSON.stringify(`#${id}`)}).length === 1
      && !target.querySelector('button, a, input, [tabindex]')
      && count?.tagName === 'SPAN' && (target.id === 'endorse-work'
        ? target.closest('.vk-ui-toggle__split')?.contains(count) && !count.closest('button') &&
          count.closest('a')?.id === 'work-endorsers-link'
        : count.closest('button') === target);
  })()`), `#226 ${phase}: same ${id} node${focused ? ' and focus' : ''}, one toggle and the expected count target`);

  const gate = writeGate(page, args);
  await gate.enable();
  try {
    await countLink(page, check, '0');
    await page.eval("document.getElementById('endorse-work').focus()");
    await page.waitFor("document.querySelector('#endorse-work-tooltip:not([hidden])')?.textContent === 'Tên bạn sẽ hiện trong danh sách người đã Thấm'",
      'enabled Thấm explains public visibility');
    check(await page.eval("document.getElementById('endorse-work').getAttribute('aria-describedby').split(' ').includes('endorse-work-tooltip')"),
      '#1251 only enabled Off describes the public name');
    for (const trigger of ['click', 'Enter']) {
      if (trigger === 'click') await page.click('#work-endorsers-link');
      else await page.key('Enter');
      await page.waitFor("document.querySelector('#work-endorsers[open] .vk-notif-endorsers-empty')", 'empty desktop Thấm list');
      check(await page.eval(`document.querySelector('#work-endorsers h2').textContent === 'Người đã Thấm'
        && document.querySelector('#work-endorsers .vk-notif-endorsers-empty').textContent.includes('Chưa có lượt Thấm nào.')`),
        '#1251 empty dialog without a second zero');
      if (trigger === 'click') await page.capture('reader-1251-empty', {target:'#work-endorsers', boundary:'real-reader-endorsement'});
      await page.key('Escape');
      await page.waitFor("!document.querySelector('#work-endorsers').open && document.activeElement.id === 'work-endorsers-link'", 'restore focus to zero');
    }
    check(gate.held.length === 0, '#1251 opening zero sends no endorsement');
    console.log('  double tap, pending, confirmation only after the ACK:');
    await rememberTarget('endorse-work');
    await observeLayoutShifts(page);
    const workAnchors = { ...readerActionAnchors, composer: '#root-composer', count: '#work-endorsers-link' };
    const idleWork = await measureLayout(page, workAnchors);
    await page.click('#endorse-work');
    await page.waitFor(`${button('endorse-work')}.dataset.state==='pending' && ${button('endorse-work')}.getAttribute('aria-busy')==='true'`, 'pending state');
    await page.click('#endorse-work');
    const first = await gate.next(1);
    await sleep(200);
    check(gate.held.length === 1, 'a double tap sends one command');
    check(await page.eval(`${button('endorse-work')}.dataset.pressed==='false' && ${note('endorse-work')}.includes('Đang gửi')`), 'CHOICE-10 A: no optimistic selection while the command is pending');
    check(await page.eval(`${exactCount('endorse-work', 0)}`), '#226 pending On keeps the last confirmed count at 0');
    await sameTarget('endorse-work', 'pending On');
    const pendingWork = await measureLayout(page, workAnchors);
    await checkControls('pending');
    const firstBody = requestBody(first.request, SCHEMAS.workEndorsement);
    check(first.responseStatusCode === 200 && firstBody.expected_order === 1 && firstBody.endorsed === true && firstBody.revision_id === SAMPLE_REVISION && /^[0-9a-f]{8}-[0-9a-f]{4}-4/.test(firstBody.command_key), 'the command names the shown revision, the shown order and a UUID key');
    await gate.release(first);
    await page.waitFor(`${button('endorse-work')}.dataset.pressed==='true' && ${count('endorse-work')}.startsWith('1')`, 'confirmed selection');
    await sameTarget('endorse-work', 'confirmed On');
    await countLink(page, check, '1');
    check(await page.eval("!document.getElementById('endorse-work').getAttribute('aria-describedby').split(' ').includes('endorse-work-tooltip')"),
      '#1251 confirmed On no longer describes turning on');
    check(await page.eval(`(() => {
      const link = document.getElementById('work-endorsers-link');
      const toggle = document.getElementById('endorse-work').getBoundingClientRect();
      const rect = link.getBoundingClientRect();
      return link.getAttribute('aria-label') === 'Xem danh sách 1 người đã Thấm'
        && link.contains(document.getElementById('endorse-work-count')) && rect.width >= 48 && rect.height >= 48
        && Math.abs(rect.left - toggle.right) < 1 && Math.abs(rect.top - toggle.top) < 1;
    })()`), 'the public count has its own 48px link next to Thấm');
    const confirmedWork = await measureLayout(page, workAnchors);
    check(layoutDrift(idleWork, pendingWork) <= 1 && layoutDrift(idleWork, confirmedWork) <= 1,
      '#860 Thấm 0 → 1: pending and ACK (including the count link) keep layout within 1 CSS px ' +
      JSON.stringify({ idleWork, pendingWork, confirmedWork, shifts: await layoutShifts(page) }));
    await page.viewport(1440);
    await page.eval("document.getElementById('endorse-work').focus()");
    await page.key('Tab');
    check(await page.eval("document.activeElement.id === 'work-endorsers-link'"), 'Tab reaches the public count before Lưu');
    await page.key('Enter');
    await page.waitFor(`document.querySelector('#work-endorsers')?.open
      && document.querySelector('#work-endorsers .vk-notif-endorsers li')`, 'real public Thấm membership in desktop dialog');
    check(await page.eval(`(() => {
      const modal = document.querySelector('#work-endorsers');
      const title = modal.querySelector('h2'), close = modal.querySelector('button').getBoundingClientRect();
      const row = modal.querySelector('.vk-notif-endorsers li > :is(a, div)'), r = row.getBoundingClientRect(), box = modal.getBoundingClientRect();
      return title.textContent === '1 người đã Thấm' && close.left >= title.getBoundingClientRect().right
        && close.top <= title.getBoundingClientRect().bottom && Math.abs(r.left - box.left - (box.right - r.right)) < 2
        && row.matches('a') === !!row.querySelector('.vk-ui-identity-handle')
        && getComputedStyle(row).textDecorationLine === 'none' && document.getElementById('endorse-work').ariaPressed === 'true';
    })()`), 'dialog shows a counted heading and aligned close button with centred profile rows');
    await page.capture('reader-tham-list', {target:'#work-endorsers', boundary:'real-reader-endorsement'});
    await page.key('Escape');
    await page.waitFor(`!document.querySelector('#work-endorsers').open
      && document.activeElement?.matches('#work-endorsement a[href*="/endorsers/"]')`, 'Thấm dialog restores focus');
    await page.viewport(390);
    await page.click('#work-endorsement a[href*="/endorsers/"]');
    await page.waitFor(`location.pathname.endsWith('/endorsers/${SAMPLE_REVISION}')
      && document.querySelector('main .vk-notif-endorsers li')
      && !document.querySelector('#bottom-navigation [data-destination=notifications]')`,
    'real public Thấm membership on mobile keeps public navigation for the development session');
    check(await page.eval(`(() => {
      const row = document.querySelector('main .vk-notif-endorsers li');
      const name = row.querySelector('.vk-ui-identity-name');
      const handle = row.querySelector('.vk-ui-identity-handle');
      return name && getComputedStyle(name).webkitLineClamp === '2' &&
        (!handle || getComputedStyle(handle).textOverflow === 'ellipsis') &&
        document.documentElement.scrollWidth <= innerWidth + 1;
    })()`), '#605 public Thấm identity uses the shared summary recipe and fits on mobile');
    await page.viewport(1440);
    await page.eval('history.back()');
    await page.waitFor(`location.pathname === '/w/${SAMPLE_WORK}/mau-mua-tren-pho-cu' && (${ready})`, 'return to the Reader');
    await rememberTarget('endorse-work');

    check(await page.eval(`${button('endorse-work')}.getAttribute('aria-label')==='Thấm' && ${button('endorse-work')}.getAttribute('aria-pressed')==='true'`), 'after the ACK: the “Thấm” toggle is pressed');

    await checkControls('confirmed');
    check(await page.eval(`!!document.querySelector('#endorse-work [data-icon=check]')`), 'confirmed Thấm shows the check beside the outlined nib');
    console.log('  lost ACK after the commit, exact keyed replay:');
    await observeLayoutShifts(page);
    const beforeLostWork = await measureLayout(page, workAnchors);
    await page.click('#endorse-work');
    const lost = await gate.next(2);
    check(await page.eval(`${button('endorse-work')}.dataset.pressed==='true' && ${exactCount('endorse-work', 1)}`), '#226 pending Off keeps confirmed On and count 1');
    await sameTarget('endorse-work', 'pending Off');
    check(lost.responseStatusCode === 200, 'the server committed the removal before its answer is lost');
    const pendingLostWork = await measureLayout(page, workAnchors);
    await gate.drop(lost);
    await page.waitFor(`${note('endorse-work')}.includes('Chưa xác nhận') && [...document.querySelectorAll('#work-endorsement button')].some(b => b.textContent==='Kiểm tra lại')`, 'uncertain state');
    check(await page.eval(`${button('endorse-work')}.dataset.pressed==='true' && ${button('endorse-work')}.getAttribute('aria-disabled')==='true'`), 'a lost answer proves nothing: the confirmed On stays and new presses wait');
    check(await page.eval(`${exactCount('endorse-work', 1)}`), '#226 uncertain Off keeps the confirmed count at 1');
    await sameTarget('endorse-work', 'uncertain Off');
    const uncertainWork = await measureLayout(page, workAnchors);
    await page.click('#endorse-work');
    await sleep(200);
    check(gate.held.length === 2, 'no blind command while uncertain');
    await page.eval(`[...document.querySelectorAll('#work-endorsement button')].find(b => b.textContent==='Kiểm tra lại').click()`);
    const replay = await gate.next(3);
    check(Buffer.compare(requestBytes(replay.request), requestBytes(lost.request)) === 0, 'reconcile resends exactly the same key, order, desired state and revision');
    const replayed = await gate.body(replay);
    check(replayed.outcome === 'replayed' && replayed.endorsement.selected === false, 'the server answers `replayed` with the current state');
    await rememberTarget('work-endorsers-link');
    await gate.release(replay);
    await page.waitFor(`${button('endorse-work')}.dataset.pressed==='false' && ${count('endorse-work')}.startsWith('0') && ${button('endorse-work')}.dataset.state==='enabled'`, 'reconciled removal');
    check(await page.eval("document.activeElement === window.vinkReaderActionTargets.get('work-endorsers-link')"),
      '#1251 the focused count node survives 1 → 0');
    await sameTarget('endorse-work', 'reconciled Off', false);
    const recoveredWork = await measureLayout(page, workAnchors);
    check(layoutDrift(beforeLostWork, pendingLostWork) <= 1 &&
      layoutDrift(beforeLostWork, uncertainWork, ['save', 'endorse']) <= 1 &&
      layoutDrift(beforeLostWork, recoveredWork) <= 1,
      '#860 lost Thấm ACK: controls stay put while recovery reflows, then normal geometry returns ' +
      JSON.stringify({ beforeLostWork, pendingLostWork, uncertainWork, recoveredWork, shifts: await layoutShifts(page) }));

    console.log('  another tab moves the order: 409 shows the observed state, never resends:');
    const own = await api(args, `/api/v1/works/${SAMPLE_WORK}/endorsements/me`);
    check(own.cache === 'no-store' && own.body.work.state === 'not_selected', 'own state read is no-store');
    let order3 = own.body.work.order;
    for (const endorsed of [true, false]) {
      const other = await api(args, `/api/v1/works/${SAMPLE_WORK}/endorsement/me`, { method: 'PUT', body: JSON.stringify({ command_key: crypto.randomUUID(), expected_order: order3, endorsed, revision_id: SAMPLE_REVISION }) });
      check(other.status === 200 && other.body.outcome === 'accepted', `another tab: ${endorsed ? 'select' : 'remove'} accepted`);
      order3 = other.body.endorsement.order;
    }
    await observeLayoutShifts(page);
    const beforeStaleWork = await measureLayout(page, workAnchors);
    await page.click('#endorse-work');
    const stale = await gate.next(4);
    const pendingStaleWork = await measureLayout(page, workAnchors);
    check(stale.responseStatusCode === 409 && requestBody(stale.request, SCHEMAS.workEndorsement).expected_order === order3 - 2, 'the page sends the order it showed and the server answers 409');
    await gate.release(stale);
    await page.waitFor(`${button('endorse-work')}.dataset.pressed==='false' && ${note('endorse-work')}.includes('Không thể Thấm') && ${button('endorse-work')}.dataset.state==='enabled'`, 'conflict reconciled to the observed state');
    await sameTarget('endorse-work', 'failed intent with observed Off', false);
    const failedWork = await measureLayout(page, workAnchors);
    check(layoutDrift(beforeStaleWork, pendingStaleWork) <= 1 && layoutDrift(beforeStaleWork, failedWork) <= 1,
      '#860 failed Thấm fits beside the actions without moving the discussion ' +
      JSON.stringify({ beforeStaleWork, pendingStaleWork, failedWork, shifts: await layoutShifts(page) }));
    await sleep(300);
    check(gate.held.length === 4, 'the old intent is not resent with the new order');
    await page.click('#endorse-work');
    const fresh = await gate.next(5);
    check(requestBody(fresh.request, SCHEMAS.workEndorsement).expected_order === order3 && fresh.responseStatusCode === 200, 'a new press is a new intent at the observed order');
    await rememberTarget('work-endorsers-link');
    await gate.release(fresh);
    await page.waitFor(`${button('endorse-work')}.dataset.pressed==='true'`, 'new intent confirmed');
    check(await page.eval(`${exactCount('endorse-work', 1)} && document.activeElement === window.vinkReaderActionTargets.get('work-endorsers-link')`),
      '#1251 the focused count node survives 0 → 1');

    console.log('  “Ưng” on a flat reply by keyboard; the root and the work are untouched:');
    await rememberTarget(`endorse-comment-${reply}`);
    await page.key('Enter');
    const useful = await gate.next(6);
    check(new URL(useful.request.url).pathname.endsWith(`/discussion/comments/${reply}/endorsement/me`) && requestBody(useful.request, SCHEMAS.commentEndorsement).endorsed === true, 'Enter on the focused reply action sends its own command');
    check(await page.eval(`${button(`endorse-comment-${reply}`)}.dataset.pressed==='false' && ${exactCount(`endorse-comment-${reply}`, 0)}`), '#226 pending Ưng keeps its own confirmed Off and count 0');
    await sameTarget(`endorse-comment-${reply}`, 'pending Ưng');
    check(await page.eval(`${button(`endorse-comment-${reply}`)}.querySelector('[data-icon]')?.dataset.icon==='heart-outline'`), '#359 pending Ưng keeps the outline heart (no optimistic glyph)');
    await gate.release(useful);
    await page.waitFor(`${button(`endorse-comment-${reply}`)}.dataset.pressed==='true' && ${count(`endorse-comment-${reply}`)}.startsWith('1')`, 'reply endorsement confirmed');
    await countMatrix(true);
    await sameTarget(`endorse-comment-${reply}`, 'confirmed Ưng');
    check(await page.eval(`${button(`endorse-comment-${reply}`)}.querySelector('[data-icon]')?.dataset.icon==='heart-outline' && ${button(`endorse-comment-${reply}`)}.getAttribute('aria-pressed')==='true'`), '#359 confirmed Ưng keeps the outlined heart and announces the pressed state');
    check(await page.eval(`document.activeElement?.id===${JSON.stringify(`endorse-comment-${reply}`)}`), 'focus stays on the same action after confirmation');
    check(await page.eval(`${count(`endorse-comment-${root}`)}.startsWith('0') && ${count('endorse-work')}.startsWith('1')`), 'the root and the work keep their own counts (no cascade)');
    await page.key('Space');
    const off = await gate.next(7);
    check(requestBody(off.request, SCHEMAS.commentEndorsement).endorsed === false, 'Space toggles the desired state off');
    await gate.release(off);
    await page.waitFor(`${button(`endorse-comment-${reply}`)}.dataset.pressed==='false'`, 'reply endorsement removed');
    await sameTarget(`endorse-comment-${reply}`, 'removed Ưng');
    check(await page.eval(`${button(`endorse-comment-${reply}`)}.querySelector('[data-icon]')?.dataset.icon==='heart-outline'
      && ${button(`endorse-comment-${reply}`)}.getAttribute('aria-pressed')==='false'`), '#359 removed Ưng retains the outlined heart and unpressed state');
    check((await page.eval(order)) === before, 'endorsements never reorder roots or replies');
  } finally {
    await gate.disable();
  }
  const summary = await api(args, `/api/v1/works/${SAMPLE_WORK}/endorsements?comment_ids=${root},${reply}`);
  check(summary.cache === 'no-store' && summary.body.work.count === 1 && summary.body.comments.every((c) => c.count === 0), 'PostgreSQL holds exactly the confirmed states (work 1, comments 0)');
  check(await page.eval(`(() => {
    const seg = document.querySelector('.vk-discussion-action-segment[data-root="true"]');
    const endorse = seg?.querySelector('.vk-endorsement .vk-ui-toggle__control');
    const rep = seg?.querySelector('[id^="reply-to-"]');
    if (!endorse || !rep) return false;
    const lum = c => { const m=c.match(/[0-9.]+/g).slice(0,3).map(Number).map(v=>v/255).map(v=>v<=0.04045?v/12.92:((v+0.055)/1.055)**2.4); return m[0]*0.2126+m[1]*0.7152+m[2]*0.0722; };
    const cr = (a,b) => { const x=lum(a), y=lum(b); return (Math.max(x,y)+0.05)/(Math.min(x,y)+0.05); };
    // #976: text actions have no fill; resolve the first painted ancestor behind them.
    const bg = el => { for (let n=el; n; n=n.parentElement) { const c=getComputedStyle(n).backgroundColor; if (c !== 'rgba(0, 0, 0, 0)' && c !== 'transparent') return c; } return 'rgb(255, 255, 255)'; };
    return cr(getComputedStyle(endorse).color, bg(endorse)) >= 4.5 &&
      cr(getComputedStyle(rep).color, bg(rep)) >= 4.5;
  })()`), '#976 root enabled Ưng and Trả lời text actions keep >=4.5:1 resolved contrast');
  const ssr = await (await fetch(reader)).text();
  check(ssrCount(ssr, 'endorse-work')?.text === '1', 'a fresh SSR shows the committed count');

  await page.goto(reader);
  await page.waitFor(ready, 'hydrated before the responsive matrix');
  await captureMatrix(page, 'lve-local-postgres', '#work-endorsement', 'real-local-postgresql-with-fixture-identity');
  const selectedComments = [root, reply].map(id => 'endorse-comment-' + id);
  for (const id of selectedComments) {
    await page.click('#' + id);
    await page.waitFor(`${button(id)}.getAttribute('aria-pressed') === 'true' && ${exactCount(id, 1)}`,
      'confirmed primary Ưng has its own public count');
  }
  for (const theme of ['light', 'dark']) {
    await page.eval(`document.documentElement.dataset.theme=${JSON.stringify(theme)}`);
    check(await page.eval(`(() => {
      const primary = document.createElement('span');
      primary.style.color = 'var(--vk-primary)';
      document.querySelector('#feedback-region').append(primary);
      const expected = getComputedStyle(primary).color;
      primary.remove();
      return getComputedStyle(${button('endorse-work')}).backgroundColor === expected
        && ${JSON.stringify(selectedComments)}.every(id => {
          const control = document.getElementById(id);
          return getComputedStyle(control).color === expected
            && control.querySelector('[data-icon]')?.dataset.icon === 'heart-outline';
        });
    })()`), `#807 confirmed Thấm, root Ưng and reply Ưng use primary in ${theme}`);
  }
  await captureMatrix(page, 'lve-selected-comments', '#comment-' + root, 'real-local-postgresql-with-fixture-identity');
  for (const id of selectedComments) {
    await page.click('#' + id);
    await page.waitFor(`${button(id)}.getAttribute('aria-pressed') === 'false' && ${exactCount(id, 0)}`,
      'deselection readies the comment for the next scenario');
  }

  // Real two-principal scratch: the work author changes policy while the reader has a reply draft.
  let policyPosts=0;
  const policyListener=event => {
    if (event.sessionId===page.sessionId && event.method==='Network.requestWillBeSent' &&
        event.params.request.method==='POST' && new URL(event.params.request.url).pathname===`/api/v1/works/${SAMPLE_WORK}/discussion/comments`) policyPosts++;
  };
  page.cdp.listeners.push(policyListener);
  await page.click('#reply-to-'+reply);
  const replyEditor='#reply-composer-'+root;
  await page.waitFor(`document.querySelector(${JSON.stringify(replyEditor)}) === document.activeElement`, 'reader reply before policy close');
  await page.typeAtEnd(replyEditor, 'Nháp đang trả lời 👩‍💻');
  await page.eval(`(() => {const e=document.querySelector(${JSON.stringify(replyEditor)}); e.setSelectionRange(2,8,'backward'); window.vkStaleReply=document.querySelector(${JSON.stringify('#reply-to-'+reply)});})()`);
  const policyBefore=await api(author, `/api/v1/works/${SAMPLE_WORK}/discussion/public`);
  const closePolicy=await api(author, `/api/v1/works/${SAMPLE_WORK}/discussion/settings`, {method:'PUT',body:JSON.stringify({expected_generation:policyBefore.body.settings.generation,comments_open:false})});
  check(closePolicy.status===200 && closePolicy.body.comments_open===false, 'real author closes policy while reader reply draft is active');
  await page.eval("(() => {const now=performance.now.bind(performance); performance.now=()=>now()+121000; window.dispatchEvent(new Event('focus'));})()");
  await page.waitFor("document.querySelector('#comments-mode')?.dataset.modeKind === 'author-closed'", 'reader observes closed policy');
  await page.eval('window.vkStaleReply?.click()');
  check(await page.eval(`!document.querySelector(${JSON.stringify(replyEditor)}) && !document.querySelector('[id^=reply-to-]') && !!document.querySelector('.vk-discussion-closed-actions button')`),
    'closed policy hides reply and stale activation while retaining a draft recovery action');
  const reopenPolicy=await api(author, `/api/v1/works/${SAMPLE_WORK}/discussion/settings`, {method:'PUT',body:JSON.stringify({expected_generation:closePolicy.body.generation,comments_open:true})});
  check(reopenPolicy.status===200 && reopenPolicy.body.comments_open===true, 'real author reopens policy');
  await page.eval("(() => {const now=performance.now.bind(performance); performance.now=()=>now()+121000; window.dispatchEvent(new Event('focus'));})()");
  await page.waitFor(`document.querySelector(${JSON.stringify(replyEditor)})?.value === 'Nháp đang trả lời 👩‍💻'`, 'reader reply draft after policy reopen');
  await page.eval('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))');
  check(await page.eval(`(() => {const e=document.querySelector(${JSON.stringify(replyEditor)}); return e.value==='Nháp đang trả lời 👩‍💻' && e.selectionStart===2 && e.selectionEnd===8 && e.selectionDirection==='backward';})()`),
    'policy reopen restores the reply draft and backward selection to the same thread');
  check(policyPosts===0, 'closing and reopening policy never submits the reply draft');
  page.cdp.listeners=page.cdp.listeners.filter(fn=>fn!==policyListener);

  console.log('  401 on the own-state read: every action shows the signed-out reason:');
  const unauthorized = (message) => {
    if (message.sessionId !== page.sessionId || message.method !== 'Fetch.requestPaused') return;
    const url = new URL(message.params.request.url);
    if (url.pathname.endsWith('/endorsements/me')) {
      page.send('Fetch.fulfillRequest', { requestId: message.params.requestId, responseCode: 401,
        responseHeaders: [{ name: 'Content-Type', value: 'application/json' }, { name: 'Cache-Control', value: 'no-store' }],
        body: Buffer.from(JSON.stringify({ error: { code: 'unauthenticated', message: 'fixture: session not recognized' } })).toString('base64'),
      }).catch(() => {});
    } else page.send('Fetch.continueRequest', { requestId: message.params.requestId }).catch(() => {});
  };
  page.cdp.listeners.push(unauthorized);
  await page.send('Fetch.enable', { patterns: [{ urlPattern: `${args.base}/api/v1/works/*/endorsements/me*`, requestStage: 'Request' }] });
  try {
    await page.reload();
    await page.waitFor(`${note('endorse-work')}.includes('Chưa xác nhận được phiên.') && ${note(`endorse-comment-${reply}`)}.includes('Chưa xác nhận được phiên.')`, 'signed-out reasons');
    check(await page.eval(`${count('endorse-work')}.startsWith('1')
      && ${button('endorse-work')}.dataset.pressed === 'unknown'
      && !!document.querySelector('#work-endorsement a[href="/notifications/works/${SAMPLE_WORK}/endorsers/${SAMPLE_REVISION}"]')
      && !document.querySelector('#work-endorsement a[href="/me"], #work-endorsement a[href*="dang-nhap"], #feedback-region a[href*="dang-nhap"]')`),
    'public count and Thấm list stay visible, without own state or a fake login');
    await page.capture('lve-signed-out-reason', { scenario: 'LVE-UC-01', boundary: 'real-local-postgresql-own-read-answered-401-by-interception' });
  } finally {
    await page.send('Fetch.disable');
    page.cdp.listeners = page.cdp.listeners.filter((item) => item !== unauthorized);
  }
}
