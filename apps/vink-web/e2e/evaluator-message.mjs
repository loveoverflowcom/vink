import { replaceHeading, withHeading } from './document.mjs';
// Real author session, provider-only mock. The browser, App, Identity, worker, relay
// and receiver use the same scratch deployment throughout this journey.
import { chooseAudience } from './editor-panel.mjs';
import { reviewContrast } from './overlay-contrast.mjs';
import { openStaffSession } from './staff-session.mjs';
import assert from 'node:assert/strict';
import { spawn, execFileSync } from 'node:child_process';
import { once } from 'node:events';
import { openSync, closeSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { enter, enterAdmin, newDraft, pickFormTag, returnedToDesk } from './publication-author-smoke.mjs';
import { captureRequest, holdAnswer } from './auth-browser-network.mjs';
import { fill, openAccount, signIn, signOut, STANDING } from './auth-smoke.mjs';
import { attachViewLedger } from './work-views-smoke.mjs';
import { SCHEMAS, requestBody } from './protobuf-request.mjs';

async function get(page, path) {
  if (page.fetch) {
    const response = await page.fetch(path);
    return { status: response.status, cache: response.headers.get('cache-control'), body: await response.json() };
  }
  return page.eval(`fetch(${JSON.stringify(path)}).then(async r => ({status:r.status, cache:r.headers.get('cache-control'), body:await r.json()}))`);
}

async function eventually(read, label) {
  const deadline = Date.now() + 45000;
  do {
    const value = await read();
    if (value) return value;
    await delay(250);
  } while (Date.now() < deadline);
  throw new Error(`timed out waiting for ${label}`);
}

function sql(connection, query) {
  const url = new URL(connection);
  const env = { PATH: process.env.PATH, PGHOST:url.hostname, PGPORT:url.port,
    PGDATABASE:url.pathname.slice(1), PGUSER:decodeURIComponent(url.username), PGPASSWORD:decodeURIComponent(url.password) };
  return execFileSync('psql', ['-XAt', '-v', 'ON_ERROR_STOP=1', '-c', query], { env, encoding:'utf8' }).trim();
}

function uuid(value) {
  assert.match(value, /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/);
  return value;
}

async function stop(child) {
  if (!child || child.exitCode !== null || child.signalCode !== null) return;
  const end = once(child, 'exit');
  child.kill('SIGTERM');
  const timer = setTimeout(() => child.kill('SIGKILL'), 8000);
  try { await end; } finally { clearTimeout(timer); }
}

async function reviewHeadings(page, exact) {
  // The dialog and the exact page share one order (#1372): result and public state -> work title -> who answered, when and why -> actions.
  const order = ['#review-verdict', '#review-publication', '#review-work', '#review-work-title', '#review-message', '#review-responder', '#review-decided-at', '.vk-review-message__text', '#review-actions'];
  const outline = await page.eval(`(() => ({title:document.querySelector('#desk-review-content #review-work-title')?.tagName,
    messageHeading:Boolean(document.querySelector('.vk-review-message :is(.vk-ui-heading, h1, h2, h3, h4)')),
    responder:document.querySelector('#review-responder')?.innerText.trim(), source:document.querySelector('.vk-review-responder')?.dataset.source,
    // The bot is a name and a decorative picture: no profile link, no Moderator badge (AC-02).
    plainName:!document.querySelector('.vk-review-responder :is(a, button)') && !document.querySelector('.vk-review-responder img[alt]:not([alt=""])'),
    titleLarger: parseFloat(getComputedStyle(document.querySelector('#review-work-title')).fontSize) >
      parseFloat(getComputedStyle(document.querySelector('.vk-review-message__text')).fontSize) &&
      parseFloat(getComputedStyle(document.querySelector('.vk-review-message__text')).fontSize) >
      parseFloat(getComputedStyle(document.querySelector('.vk-review-status')).fontSize),
    hierarchy: ${JSON.stringify(order)}.every((selector, index, order) => {
      const node = document.querySelector(selector);
      return node && (index === 0 || Boolean(document.querySelector(order[index - 1]).compareDocumentPosition(node) & Node.DOCUMENT_POSITION_FOLLOWING));
    })}))()`);
  const {nodes} = await page.send('Accessibility.getFullAXTree');
  const region = nodes.find(node => !node.ignored && node.name?.value === 'Kết quả kiểm duyệt' && ['region', 'section'].includes(node.role?.value));
  console.log(`  verdict outline ${exact ? 'exact' : 'Desk'}: ${JSON.stringify({...outline, region:region?.role?.value})}`);
  assert.deepEqual(outline, {title:exact ? 'H2' : 'H3', messageHeading:false, responder:'Vink Bot', source:'bot', plainName:true, titleLarger:true, hierarchy:true});
  assert.ok(region, 'verdict region reaches Chrome accessibility tree');
  assert.ok(nodes.some(node => !node.ignored && node.name?.value === 'Phản hồi kiểm duyệt'), 'response region reaches Chrome accessibility tree');
}

// #1003 AC-06: measure while the response is still held, before retry or navigation.
async function reviewStateReflow(page, name, expected) {
  const original = await page.eval('({theme:document.documentElement.dataset.theme, size:document.documentElement.style.fontSize})');
  try {
    for (const theme of ['light', 'dark']) {
      await page.send('Emulation.setEmulatedMedia', {features:[{name:'prefers-color-scheme', value:theme}]});
      for (const width of [320, 390, 1024, 1440]) {
        await page.viewport(width, 900);
        for (const scale of [100, 150, 200]) {
          const cell = `${name}-${width}-${theme}-${scale}`;
          const result = await page.eval(`(async () => {
            const root = document.documentElement;
            root.dataset.theme = '${theme}';
            root.style.fontSize = '${scale}%';
            await document.fonts.ready;
            await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
            const sheet = document.querySelector('#desk-review-content');
            const retry = sheet.querySelector('#desk-review-retry');
            const rect = retry?.getBoundingClientRect();
            return {
              width: innerWidth, size: parseFloat(getComputedStyle(root).fontSize),
              theme: matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light',
              statePresent: sheet.clientWidth > 0 && sheet.innerText.includes(${JSON.stringify(expected)}),
              overflow: root.scrollWidth > innerWidth + 1 || sheet.scrollWidth > sheet.clientWidth + 1,
              retryFits: !retry ? null : rect.left >= -1 && rect.right <= innerWidth + 1 && rect.height >= 44 && rect.width >= 44,
            };
          })()`);
          assert.deepEqual(result, {
            width, size: 16 * scale / 100, theme, statePresent: true, overflow: false, retryFits: expected === 'Thử lại' ? true : null,
          }, cell);
          if (width === 320 && scale === 200) {
            await page.capture(cell, {requiredTargets:[expected === 'Thử lại' ? '#desk-review-retry' : '#desk-review-content']});
          }
        }
      }
    }
  } finally {
    await page.send('Emulation.setEmulatedMedia', {features:[]});
    await page.send('Emulation.clearDeviceMetricsOverride');
    await page.eval(`(() => {
      const root = document.documentElement;
      const original = ${JSON.stringify(original)};
      if (original.theme === undefined) delete root.dataset.theme;
      else root.dataset.theme = original.theme;
      root.style.fontSize = original.size;
    })()`);
  }
}

async function reviewRecovery(page, base, path, reviewPath, message, label) {
  const surface = label === 'Desk' ? 'desk' : 'exact';

  const held = await holdAnswer(page, 'GET', reviewPath);
  await page.goto(`${base}${path}`);
  assert.equal(await held.held(), 200, `${label}: authoritative review response was held`);
  await page.waitFor(`document.querySelector('#desk-review-content')?.innerText.includes('Đang tải chi tiết kiểm duyệt')`, `${label}: loading`);
  assert.equal(await page.eval(`Boolean(document.querySelector('#desk-review-content .vk-review-history'))`), false);
  assert.ok(!(await page.eval(`document.querySelector('#desk-review-content').innerText`)).includes('chưa có bản gửi'));
  await page.waitFor("document.querySelector('#desk-review-content .vk-pending-read .vk-ui-arc')?.getBoundingClientRect().width > 0", `${label}: visible loading indicator`);
  await page.capture(`review-${surface}-loading`, {requiredTargets:['#desk-review-content']});
  await reviewStateReflow(page, `review-${surface}-loading`, 'Đang tải chi tiết kiểm duyệt');
  await held.finish(true, true);
  await page.waitFor(`document.querySelector('#desk-review-content [role=alert]') && document.querySelector('#desk-review-retry')`, `${label}: recoverable error`);
  assert.equal(await page.eval(`Boolean(document.querySelector('#desk-review-content .vk-review-history'))`), false);
  assert.ok(!(await page.eval(`document.querySelector('#desk-review-content').innerText`)).includes('chưa có bản gửi'));
  await page.capture(`review-${surface}-error`, {requiredTargets:['#desk-review-retry']});
  await reviewStateReflow(page, `review-${surface}-error`, 'Thử lại');
  await page.click('#desk-review-retry');
  await page.waitFor(`document.querySelector('#desk-review-content')?.innerText.includes(${JSON.stringify(message)})`, `${label}: retry restores the decision`);
  console.log(`  #706 ${label}: loading and error are not empty history; retry restores the decision`);
}

// #1372 AC-06/07: Xem thêm opens inside the response, keeps focus and never repeats the action row.
async function reviewMore(page, rejected) {
  const toggle = '#review-more-toggle';
  if (!rejected) {
    assert.ok(await page.eval(`!document.querySelector('${toggle}').checkVisibility()
      && document.querySelector('#review-actions #review-public-page')?.classList.contains('vk-ui-button--filled')
      && document.querySelector('#review-actions #review-submitted')?.classList.contains('vk-ui-button--tonal')`),
      '#1372 AC-06 the public revision has both links in its actions and nothing left to open');
    return;
  }
  const state = () => page.eval(`(() => {
    const button = document.querySelector('${toggle}'), panel = document.querySelector('#review-more');
    return {label:button.innerText.trim(), expanded:button.getAttribute('aria-expanded'), controls:button.getAttribute('aria-controls'),
      focused:document.activeElement === button, open:panel.checkVisibility(), inside:document.querySelector('#review-message').contains(panel),
      link:Boolean(panel.querySelector('#review-submitted')?.checkVisibility()), repeated:document.querySelectorAll('#review-actions #review-submitted').length,
      height:button.getBoundingClientRect().height >= 44};
  })()`);
  const top = () => page.eval("document.querySelector('.vk-review-message__text').offsetTop");
  const closed = {label:'Xem thêm', expanded:'false', controls:'review-more', open:false, inside:true, link:false, repeated:0, height:true};
  const open = {...closed, label:'Thu gọn', expanded:'true', open:true, link:true};
  const before = await top();
  assert.deepEqual(await state(), {...closed, focused:false}, '#1372 AC-06 Xem thêm starts closed');
  await page.click(toggle);
  assert.deepEqual(await state(), {...open, focused:true}, '#1372 AC-06 a press opens it and keeps focus');
  assert.equal(await top(), before, '#1372 AC-06 the reason stays where it was');
  await page.key('Enter');
  assert.deepEqual(await state(), {...closed, focused:true}, '#1372 AC-06 Enter closes it and keeps focus');
  await page.key('Space');
  assert.deepEqual(await state(), {...open, focused:true}, '#1372 AC-06 Space opens it and keeps focus');
  await page.key('Enter');
  console.log('  #1372 Xem thêm/Thu gọn: inside the response, aria-expanded, focus kept, links not repeated');
}

// #1154 AC-05 runs on every lane, unlike the capture matrix below.
async function deskContrast(page, outcome) {
  // Only a rejection has something to open here. It stays open: the next Escape closes the dialog.
  const more = outcome === 'rejected';
  if (more) await page.click('#review-more-toggle');
  for (const theme of ['light', 'dark']) for (const width of [390, 1280]) {
    await page.viewport(width, 900);
    await page.eval(`document.documentElement.dataset.theme='${theme}'`);
    await reviewContrast(page, { label: `Kiểm duyệt ${outcome} ${width}/${theme}`,
      check: (pass, what) => { assert.ok(pass, what); console.log('  ok  ' + what); },
      text: ['.vk-review-message__text', '#review-responder', '#review-decided-at', '#review-actions', ...(more ? ['#review-more-toggle', '#review-submitted'] : [])],
      icons: more ? ['.vk-review__chevron', '#review-submitted .vk-ui-icon'] : [] });
  }
  await page.send('Emulation.clearDeviceMetricsOverride');
  await page.eval('delete document.documentElement.dataset.theme');
}

async function reflow(page, message, title, surface, outcome, textContrast) {
  // The last press leaves the pointer over a control; its translucent hover is not the resting surface.
  await page.send('Input.dispatchMouseEvent', {type:'mouseMoved', x:1, y:1});
  for (const theme of ['light','dark']) for (const width of [320,390,834,1024,1280,1440]) for (const scale of [100,150,200]) {
    await page.viewport(width, 900);
    await page.send('Emulation.setEmulatedMedia', {features:[{name:'prefers-color-scheme', value:theme}]});
    await page.eval(`document.documentElement.dataset.theme='${theme}'; document.documentElement.style.fontSize='${scale}%'`);
    const geometry = await page.eval(`new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(() => {
      const box = document.querySelector('.vk-review-message');
      const text = box?.querySelector('.vk-review-message__text');
      const sheet = document.querySelector('#desk-review-content');
      const heading = sheet?.querySelector('#review-work-title');
      const time = sheet.querySelector('#review-decided-at');
      const timeLines = time.getBoundingClientRect().height / parseFloat(getComputedStyle(time).lineHeight);
      const row = sheet.querySelector('#review-actions');
      const links = [...row.querySelectorAll(':scope > a')];
      const stacked = links.length === 2 && links[1].getBoundingClientRect().top > links[0].getBoundingClientRect().top
        && links.every(link => Math.abs(link.getBoundingClientRect().width - row.getBoundingClientRect().width) <= 1);
      const range = document.createRange(); range.selectNodeContents(heading);
      const lines = new Set([...range.getClientRects()].map(rect => Math.round(rect.top))).size;
      const painted = innerWidth === ${width} && matchMedia('(prefers-color-scheme: ${theme})').matches
        && Math.round(parseFloat(getComputedStyle(document.documentElement).fontSize) / 16 * 100) === ${scale};
      resolve({ painted, compactTime: ${scale !== 100 || width < 390} || Math.abs(timeLines - 1) < 0.1,
        linkLayout: ${outcome !== 'approved' || width > 390} || stacked,
        message:text?.innerText, clipped:box?.scrollWidth > box?.clientWidth+1,
        overflow:sheet?.scrollWidth > sheet?.clientWidth+1 || document.documentElement.scrollWidth > innerWidth+1, title:heading?.textContent,
        titleClipped:heading?.scrollHeight > heading?.clientHeight+1, lines });
    })))`);
    if (geometry.overflow) {
      console.error(await page.eval(`[...document.querySelectorAll('#desk-review-content *')].filter(el =>
        el.getBoundingClientRect().right > document.querySelector('#desk-review-content').getBoundingClientRect().right + 1)
        .map(el => [el.tagName, el.className, Math.round(el.getBoundingClientRect().width)])`));
    }
    assert.deepEqual({...geometry, lines:undefined}, {painted:true, compactTime:true, linkLayout:true, message, clipped:false, overflow:false, title, titleClipped:false, lines:undefined}, `${surface} ${width}/${theme}/${scale}`);
    // The work name is the only large text (#1372): inside the 480px Desk dialog this long sample
    // name takes three lines; the wider exact page keeps two.
    const maxLines = surface === 'desk' ? 3 : 2;
    if (width === 1440 && scale === 100) assert.ok(geometry.lines <= maxLines, `${surface} standard title wraps to at most ${maxLines} lines (${geometry.lines})`);
    if (width === 1280 && scale === 100) {
      await textContrast(page, theme, `r7-review-${outcome}-${surface}`, [
        '#review-work-title', '.vk-review-status__label', '#review-publication',
        '.vk-review-message__text', '#review-responder', '#review-decided-at',
      ]);
    }
    if (scale !== 150 || width === 1024) {
      await page.capture(`evaluator-${outcome}-${surface}-${width}-${theme}-${scale}`, {
        boundary: 'real-app-identity-postgresql-with-provider-fixture',
        scenario: 'publication-r7-review-reflow',
        requiredTargets: ['#review-work-title', '.vk-review-status', '.vk-review-message'],
      });
    }
  }
  await page.send('Emulation.setEmulatedMedia', {features:[]});
  await page.send('Emulation.clearDeviceMetricsOverride');
  await page.eval("delete document.documentElement.dataset.theme; document.documentElement.style.fontSize=''");
}


async function post(page, path, payload) {
  if (page.fetch) {
    const response = await page.fetch(path, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(payload) });
    return { status: response.status, body: await response.json() };
  }
  return page.eval(`fetch(${JSON.stringify(path)}, {method:'POST', headers:{'Content-Type':'application/json'},
    body:JSON.stringify(${JSON.stringify(payload)})}).then(async r => ({status:r.status, body:await r.json()}))`);
}

const inboxPath = '/api/v1/me/notifications?limit=20';
const appealLink = (work, revision, version) =>
  `main .vk-notif-row__link[href*="review=${work}"][href*="revision=${revision}"][href*="decision=${version}"]`;

function eventRows(db, revision) {
  return JSON.parse(sql(db, `SELECT coalesce(json_agg(json_build_object(
      'id', e.id, 'version', (e.envelope::jsonb->'target'->>'decision_version')::int,
      'action', e.envelope::jsonb->'action_required', 'delivery', d.state, 'envelope', e.envelope::jsonb
    ) ORDER BY e.envelope::jsonb->'target'->>'decision_version'), '[]')
    FROM notification_events e JOIN notification_deliveries d ON d.event_id=e.id
    WHERE e.event_type='work.moderation.decided' AND e.envelope::jsonb->'target'->>'revision_id'='${revision}'`));
}

async function awaitDelivery(db, revision, version) {
  return eventually(() => eventRows(db, revision).find(row => row.version === version && row.delivery === 'succeeded'),
    `relay ACK for decision ${version}`);
}

async function responsive(page, selector, verify) {
  try {
    for (const theme of ['light', 'dark']) for (const width of [320, 390, 834, 1440]) for (const scale of [100, 200]) {
      await page.viewport(width, 900);
      await page.send('Emulation.setEmulatedMedia', {features:[
        {name:'prefers-color-scheme', value:theme}, {name:'prefers-reduced-motion', value:'reduce'},
      ]});
      await page.eval(`document.documentElement.dataset.theme='${theme}'; document.documentElement.style.fontSize='${scale}%'`);
      const snapshot = `(() => {
        const panel=document.querySelector(${JSON.stringify(selector)});
        const reduced=matchMedia('(prefers-reduced-motion: reduce)').matches;
        const color=matchMedia('(prefers-color-scheme: ${theme})').matches;
        const textScale=Math.round(parseFloat(getComputedStyle(document.documentElement).fontSize) / 16 * 100);
        const content=Boolean(panel?.clientWidth && (${verify}));
        const fits=panel?.scrollWidth<=panel?.clientWidth+1;
        return {width:innerWidth, reduced, color, textScale, content, fits, panel:panel &&
          {client:panel.clientWidth, scroll:panel.scrollWidth}};
      })()`;
      const label = `${selector} fits ${width}/${theme}/${scale} with reduced motion`;
      try {
        await page.waitFor(`(() => { const s=${snapshot}; return s.width===${width} && s.reduced && s.color &&
          s.textScale===${scale} && s.content && s.fits; })()`, label, 2500);
      } catch (error) {
        console.error(label, await page.eval(snapshot));
        throw error;
      }
    }
  } finally {
    await page.send('Emulation.setEmulatedMedia', {features:[]});
    await page.send('Emulation.clearDeviceMetricsOverride');
    await page.eval("delete document.documentElement.dataset.theme; document.documentElement.style.fontSize=''");
  }
}

async function touchClick(page, selector) {
  await page.send('Emulation.setTouchEmulationEnabled', {enabled:true, maxTouchPoints:1});
  try {
    const point = await page.eval(`(() => {
      const button = document.querySelector(${JSON.stringify(selector)});
      button.scrollIntoView({block:'center'});
      const r=button.getBoundingClientRect();
      return {x:r.x+r.width/2, y:r.y+r.height/2};
    })()`);
    await page.send('Input.dispatchTouchEvent', {type:'touchStart', touchPoints:[point]});
    await page.send('Input.dispatchTouchEvent', {type:'touchEnd', touchPoints:[]});
  } finally {
    await page.send('Emulation.setTouchEmulationEnabled', {enabled:false});
  }
}

// Published legacy URLs redirect to the public slug. Keep testing the browser
// redirect and require the destination to belong to this exact work.
async function openPublishedReader(page, base, work) {
  const legacy = base + '/tac-pham/' + work;
  const response = await fetch(legacy, { redirect: 'manual' });
  assert.equal(response.status, 301);
  const location = response.headers.get('location');
  assert.match(location, new RegExp('^/w/' + uuid(work) + '/[^/?#]+$'));
  await page.goto(legacy, base + location);
}

async function unavailableReader(base, work, values, {status, state, etag, readers = []}) {
  const path = `/tac-pham/${work}`;
  const response = await fetch(base + path, etag ? {headers:{'If-None-Match':etag}} : {});
  assert.equal(response.status, status);
  assert.ok(response.headers.get('cache-control')?.includes('no-store'));
  const html = await response.text();
  for (const value of values) assert.ok(!html.includes(value), `${state} SSR conceals ${value}`);
  assert.doesNotMatch(html, /<meta[^>]+(?:property|name)="(?:og:title|og:description|twitter:title|twitter:description)"|<link[^>]+rel="canonical"/);
  if (status === 200) assert.match(html, /<meta[^>]+name="robots"[^>]+content="noindex"/);
  for (const browser of readers) {
    await browser.goto(base + path);
    await browser.waitFor(`document.documentElement.dataset.hydrated === 'true' &&
      (${status} === 404 || document.querySelector('[data-testid=reader-${state}]'))`, `${state} hydrated Reader`);
    assert.equal(await browser.eval(`(() => {
      const values=${JSON.stringify(values)};
      return values.some(value => document.querySelector('main')?.innerText.includes(value) || document.head.innerHTML.includes(value)) ||
        Boolean(document.querySelector('meta[property="og:title"],meta[property="og:description"],link[rel="canonical"]'));
    })()`), false, `${state} browser metadata and visible text`);
  }
}

async function fileFromReview(page, appDb, {work, revision, version, reason, exerciseReason = false, matrix}) {
  const path = `/api/v1/works/${work}/revisions/${revision}/appeals`;
  const eventsBefore = eventRows(appDb, revision).length;
  const submit = `#file-appeal-${revision}-${version}`;
  const field = `#appeal-reason-${revision}-${version}`;
  const start = `#start-appeal-${revision}-${version}`;
  await page.waitFor(`document.querySelector(${JSON.stringify(start)}) && !document.querySelector(${JSON.stringify(field)})`, 'Xem xét lại on the shared review form, reason field closed');
  await page.click(start);
  await page.waitFor(`document.querySelector(${JSON.stringify(field)}) && document.activeElement === document.querySelector(${JSON.stringify(field)})`, 'optional reason opens focused after Xem xét lại');
  if (exerciseReason) {
    if (matrix) await responsive(page, '#desk-review-content',
      `Boolean(panel.querySelector('${field}') && panel.querySelector('${submit}'))`);
    await page.viewport(390, 900);
    await page.eval("document.documentElement.dataset.theme='dark'; document.documentElement.style.fontSize='200%'");
    await page.capture('appeal-heading-390-dark-200');
    await page.eval(`document.querySelector('${field}').scrollIntoView({block:'center'})`);
    await page.capture('appeal-reason-390-dark-200', {requiredTargets:[field, submit]});
    await fill(page, field, 'ế'.repeat(2001));
    await page.waitFor("document.querySelector('#review-reason-count')?.textContent.includes('2.001 / 2.000')", 'reason counter shows the overrun without truncating input');
    await touchClick(page, submit);
    await page.waitFor("document.querySelector('#desk-review-feedback')?.textContent.includes('Lý do chưa hợp lệ')", 'validation feedback from App after Chrome emulated touch');
    await page.send('Emulation.clearDeviceMetricsOverride');
    await page.eval("delete document.documentElement.dataset.theme; document.documentElement.style.fontSize=''");
    assert.equal(await page.eval(`document.querySelector('${field}').value.length`), 2001, 'validation retains the entered reason');
    assert.equal(eventRows(appDb, revision).length, eventsBefore, 'invalid reason has no event');
    await fill(page, field, '');
  }
  if (reason) {
    await page.send('Input.imeSetComposition', {text:'hồ',selectionStart:2,selectionEnd:2});
    await page.waitFor(`document.querySelector('${submit}')?.getAttribute('aria-disabled') === 'true'`,
      'Chrome emulated composition disables submit');
    await page.send('Input.insertText', {text:reason});
    await page.waitFor(`document.querySelector('${field}')?.value === ${JSON.stringify(reason)}`,
      'committing the emulated composition keeps the exact Unicode reason');
  } else {
    assert.equal(await page.eval(`document.querySelector('${field}').value`), '');
  }
  const requests = captureRequest(page, 'POST', path);
  const network = await holdAnswer(page, 'POST', path);
  await page.click(submit);
  assert.equal(await network.held(), 200, 'App commits a receipt before Chrome receives it');
  await page.waitFor(`document.querySelector('${submit}')?.getAttribute('aria-busy') === 'true'`, 'pending appeal');
  await page.click(submit);
  assert.equal(requests.count(), 1, 'pending appeal does not submit twice');
  await network.finish(Boolean(reason), true);
  requests.close();
  await page.waitFor("document.querySelector('#desk-review-content')?.innerText.includes('Đang xem xét lại')",
    'receipt is read back from App even when its response was dropped');
  await page.waitFor(`document.activeElement?.id === 'desk-review-feedback'
    && !document.querySelector('#review-edit, ${start}, ${submit}, ${field}')
    && document.querySelector('#review-actions .vk-ui-button--filled')?.id === 'review-submitted'`,
    'receipt takes focus and leaves the submitted revision as the main action');
  assert.equal(eventRows(appDb, revision).length, eventsBefore, 'filing has no inbox event');
  const appeal = (await get(page, `/api/v1/works/${work}/appeals`)).body.find(a => a.revision_id === revision);
  assert.equal(appeal.decision_version, version);
  assert.equal(appeal.author_reason ?? null, reason ?? null);
  assert.equal(appeal.state, 'open');
  const replay = await post(page, path, {expected_decision_version: version, author_reason: 'Nội dung thay thế khi gửi lại'});
  assert.equal(replay.status, 200);
  assert.equal(replay.body.replayed, true);
  assert.equal(replay.body.appeal.id, appeal.id);
  assert.equal(replay.body.appeal.author_reason ?? null, reason ?? null);
  assert.equal(eventRows(appDb, revision).length, eventsBefore, 'replay also has no event');
  return uuid(appeal.id);
}

async function concludeAppeal(page, admin, other, settings) {
  const {base, appDb, receiverDb, work, revision, version, appeal, verdict, reason, unread,
    stopDelivery, restartDelivery, expectedPointer = verdict === 'reverse' ? revision : null,
    capture = `appeal-${verdict}-exact`,
  } = settings;
  const basePath = `/api/v1/staff/moderation/appeals/${appeal}`;
  const adminDetail = await get(admin, basePath);
  assert.equal(adminDetail.status, 200);
  assert.equal(adminDetail.cache, 'no-store');
  assert.equal(adminDetail.body.appeal.author_reason ?? null, reason ?? null);
  const resolution = verdict === 'uphold' ? 'Giữ nguyên sau khi đối chiếu yêu cầu.' : 'Bản này đáp ứng chính sách xuất bản.';
  const payload = {expected_decision_version: version, verdict, reason: resolution};
  assert.equal((await post(other, basePath + '/conclude', payload)).status, 403);
  await stopDelivery();
  assert.equal((await post(admin, basePath + '/conclude', {...payload, expected_decision_version:version-1})).status, 409);
  assert.deepEqual(eventRows(appDb, revision).map(row => row.version), [version], 'stale conclusion cannot enqueue');
  const concluded = await post(admin, basePath + '/conclude', payload);
  assert.equal(concluded.status, 200);
  const finalVersion = concluded.body.resulting_decision_version;
  assert.ok(finalVersion > version);
  assert.equal(concluded.body.resolution_reason, resolution);
  assert.equal((await post(admin, basePath + '/conclude', payload)).status, 409);
  const queued = eventRows(appDb, revision).find(row => row.version === finalVersion);
  assert.equal(queued?.delivery, 'ready', 'admin commits while the worker and receiver are stopped');
  assert.equal(sql(receiverDb, `SELECT count(*) FROM ingestion_receipts WHERE event_id='${uuid(queued.id)}'`), '0');
  await restartDelivery();
  const event = await awaitDelivery(appDb, revision, finalVersion);
  assert.equal(event.id, queued.id, 'new relay process delivers the previously committed event');
  console.log(`  #732 ${verdict}: committed version ${finalVersion} while stopped, restarted both processes and received relay ACK`);
  assert.equal(event.action, false);
  const eventJson = JSON.stringify(event.envelope);
  assert.ok(!eventJson.includes(resolution) && (!reason || !eventJson.includes(reason)));
  assert.deepEqual(eventRows(appDb, revision).map(row => row.version), [version, finalVersion]);
  assert.equal(sql(receiverDb, `SELECT count(*) FROM ingestion_receipts WHERE event_id='${uuid(event.id)}' AND effect='signal'`), '1');
  const group = await eventually(async () => (await get(page, inboxPath)).body.items?.find(item =>
    item.target.revision_id === revision && item.target.decision_version === finalVersion), 'Gateway conclusion');
  assert.equal(group.summary.kind, verdict === 'uphold' ? 'work_appeal_upheld' : 'work_appeal_reversed');
  assert.equal(group.summary.action_required, false);
  assert.equal(sql(receiverDb, `SELECT item_count, target->>'decision_version', action_required
    FROM notification_groups WHERE group_id='${uuid(group.group_id)}'`), `${unread ? 2 : 1}|${finalVersion}|f`);
  if (unread) {
    assert.equal(group.group_id, unread.group_id);
    assert.equal(group.item_count, 2);
    assert.equal(sql(receiverDb, `SELECT count(*) FROM notification_groups WHERE work_id='${work}'`), '1');
  } else {
    assert.equal(group.item_count, 1);
  }
  const detailPath = `/api/v1/me/notifications/decisions/works/${work}/revisions/${revision}/${finalVersion}`;
  const exact = await get(page, detailPath);
  assert.equal(exact.status, 200);
  assert.equal(exact.cache, 'no-store');
  assert.equal(exact.body.reason.message, resolution);
  assert.deepEqual(exact.body.appeal, {id: appeal, original_decision_version: version});
  const hidden = await get(other, detailPath);
  assert.equal(hidden.status, 404);
  assert.equal(hidden.cache, 'no-store');
  const history = (await get(page, `/api/v1/works/${work}/publication/review`)).body;
  const original = history.decisions.find(d => d.revision_id === revision && d.decision_version === version);
  assert.equal(original.is_current, false);
  assert.equal(original.reason_code, 'safety_policy');
  assert.equal(history.state.pointer?.revision_id ?? null, expectedPointer);
  const published = await fetch(`${base}/api/v1/works/${work}/publication`);
  assert.equal(published.status, expectedPointer ? 200 : 404);
  if (expectedPointer) assert.equal((await published.json()).revision_id, expectedPointer);
  await page.goto(base + '/notifications');
  const link = appealLink(work, revision, finalVersion);
  await page.waitFor(`document.querySelector(${JSON.stringify(link)})`, 'one conclusion points to its exact decision');
  await page.click(link);
  await page.waitFor(`document.querySelector('#desk-review-content article')?.innerText.includes(${JSON.stringify(resolution)})`, 'exact conclusion in Chrome');
  const appealControls = await page.eval(`[...document.querySelectorAll(
    '#desk-review-content article :is([id^=file-appeal],[id^=start-appeal])'
  )].map(control => ({id:control.id, history:Boolean(control.closest('#desk-review-history'))}))`);
  // A different revision can become eligible while the exact conclusion stays final.
  const resolvedRevisionControls = appealControls.filter(({id, history}) => !history ||
    ['file', 'start'].some(action => id.startsWith(`${action}-appeal-${revision}-`)));
  assert.deepEqual(resolvedRevisionControls, [], 'no appeal control for the concluded revision or in the main decision');
  assert.deepEqual(await page.eval(`(() => { const box = document.querySelector('.vk-review-responder'); return {source:box?.dataset.source, text:box?.querySelector('#review-responder')?.innerText.trim(), shield:Boolean(box?.querySelector('[data-icon="local-police"]'))}; })()`),
    {source:'admin', text:'Admin', shield:true}, '#1372 AC-02 an Admin conclusion shows the role only');
  if (appealControls.length) console.log('  #732 other revisions retain their own appeal actions in history');
  await page.capture(capture);
  return finalVersion;
}

async function submittedWork(page, base, title, moderation = 'rejected') {
  const work = uuid(await newDraft(page, base, title, 'Nội dung riêng dùng để kiểm vòng đời hồ sơ.'));
  await pickFormTag(page);
  await page.waitFor("document.querySelector('#publication')?.dataset.phase === 'ready'", 'draft ready');
  await chooseAudience(page, 'public');
  await page.waitFor("document.querySelector('#publication-primary') && !document.querySelector('#publication-primary').disabled", 'submit available');
  await page.click('#publication-primary');
  return eventually(async () => {
    const state = (await get(page, `/api/v1/works/${work}/publication/state`)).body;
    const row = state.revisions?.find(r => r.moderation === moderation);
    return row && {work, revision: uuid(row.revision_id), version: row.decision_version};
  }, `real submission reaches ${moderation}`);
}

async function deleteAndCheck(page, other, base, work, {
  tab, cancelWithEscape = false, wasPublic = false, tombstone = wasPublic, matrix = false, readerTabs = [], label,
}) {
  const path = `/api/v1/works/${work}/delete`;
  const publicUrl = `${base}/api/v1/works/${work}/publication`;
  const readerUrl = `${base}/tac-pham/${work}`;
  const before = await fetch(publicUrl);
  const etag = before.headers.get('etag');
  const readerEtag = (await fetch(readerUrl)).headers.get('etag');
  assert.equal(before.status, wasPublic ? 200 : 404);
  const published = wasPublic ? await before.json() : null;
  if (wasPublic) assert.ok(etag, 'published API returns an ETag before deletion');
  const profileUrl = published?.author.handle ? `${base}/api/v1/authors/${encodeURIComponent(published.author.handle)}` : null;
  if (profileUrl) {
    const profile = await (await fetch(profileUrl)).json();
    assert.ok(profile.publications.works.some(item => item.work_id === work), 'public profile lists the work');
  }
  const state = (await get(page, `/api/v1/works/${work}/publication/state`)).body;
  assert.equal((await post(other, path, {expected_generation:state.generation, command_key:'other-cannot-delete'})).status, 404);
  const stale = (await get(page, `/api/v1/drafts/${work}`)).body;
  if (matrix) {
    const nonOwnerDraft = await get(other, `/api/v1/drafts/${work}`);
    assert.equal(nonOwnerDraft.status, 404, 'a non-owner cannot read the draft');
    await other.goto(`${base}/desk/${work}`);
    await other.waitFor(`document.querySelector('main [data-panel="error:not-found"]') && document.title === 'Không tìm thấy — Vink'`, 'non-owner receives the shared NotFound');
    assert.equal(await other.eval("Boolean(document.querySelector('.cm-editor, #editor-work-actions-toggle, #editor-delete-work'))"), false,
      'the non-owner Editor route exposes neither the editor nor work management');
  }
  if (wasPublic) {
    await openPublishedReader(other, base, work);
    await other.waitFor("document.querySelector('#save-work')?.getAttribute('aria-pressed') === 'false'", 'other reader can save the public work');
    await other.click('#save-work');
    await other.waitFor("document.querySelector('#save-work')?.getAttribute('aria-pressed') === 'true'", 'real Saved Works membership');
    await other.goto(base + '/');
  }
  await page.send('Page.bringToFront');
  const entry = '#editor-delete-work';
  const management = '#editor-work-actions-toggle';
  await page.goto(`${base}/desk?tab=${tab}`);
  // #1153: the card reads first; Sửa is the editor's entry.
  const editorLink = `#draft-row-${work} [data-testid=author-work-edit]`;
  await page.waitFor(`document.querySelector('${editorLink}')`, 'author work in Desk');
  assert.equal(await page.eval("Boolean(document.querySelector('#draft-results details, #delete-work-dialog'))"), false);
  await page.click(editorLink);
  await page.waitFor(`location.pathname === '/desk/${work}' && document.querySelector('${management}')`, 'Desk link opens work detail');
  const openManagement = async () => {
    assert.equal(await page.eval(`document.querySelector('${entry}').checkVisibility()`), false);
    await page.click(management);
    await page.waitFor("document.querySelector('#editor-work-actions:popover-open #editor-save-details')?.checkVisibility()", 'menu shows save details first');
    for (let step = 0; step < 4 && !await page.eval(`document.activeElement?.matches('${entry}')`); step++) {
      await page.key('Tab');
    }
    await page.waitFor(`document.querySelector('${entry}')?.checkVisibility() && document.activeElement?.matches('${entry}')`,
      'work management reveals and focuses the only delete action');
  };
  await openManagement();
  if (matrix) await page.capture('869-editor-work-management');
  await page.key('Escape');
  await page.waitFor(`!document.querySelector('${entry}').checkVisibility() && document.activeElement?.matches('${management}')`,
    'Escape closes work management only');
  const pendingText = 'Chữ đang viết, giữ nguyên khi hủy.';
  const cancelledDelete = captureRequest(page, 'POST', path);
  await replaceHeading(page, pendingText);
  await openManagement();
  await page.click(entry);
  await page.waitFor("document.querySelector('#delete-work-dialog')?.open", 'destructive confirmation');
  assert.notEqual((await get(page, `/api/v1/drafts/${work}`)).body.title, pendingText,
    'the pending title is still unsaved when confirmation opens');
  if (matrix) {
    await responsive(page, '#delete-work-dialog .vk-ui-dialog__panel', `Boolean(
      panel.querySelector('#cancel-work-deletion') && panel.querySelector('#confirm-work-deletion'))`);
    await page.viewport(320, 900);
    await page.eval("document.documentElement.dataset.theme='dark'; document.documentElement.style.fontSize='200%'");
    await page.capture('author-delete-confirm-dark-320-text200', {
      requiredTargets:['#delete-work-dialog-title', '#cancel-work-deletion', '#confirm-work-deletion'],
    });
    assert.ok(await page.eval(`(() => {
      const panel = document.querySelector('#delete-work-dialog .vk-ui-dialog__panel');
      const context = document.querySelector('#delete-work-dialog-context');
      return panel.scrollWidth <= panel.clientWidth + 1 && context.scrollWidth <= context.clientWidth + 1;
    })()`), 'destructive confirmation reflows at 320px with 200% text');
    await page.eval("document.querySelector('#confirm-work-deletion').scrollIntoView({block:'end'})");
    await page.capture('author-delete-actions-dark-320-text200', {
      requiredTargets:['#cancel-work-deletion', '#confirm-work-deletion'],
    });
  }
  if (matrix) {
    await touchClick(page, '#cancel-work-deletion');
  } else if (cancelWithEscape) {
    await page.key('Escape');
  } else {
    await page.click('#cancel-work-deletion');
  }
  await page.waitFor(`!document.querySelector('#delete-work-dialog')?.open
    && document.activeElement?.matches('${management}') && !document.querySelector('${entry}').checkVisibility()`,
    'cancel returns focus to the visible work management trigger');
  assert.equal((await page.body()).split('\n')[0].slice(2), pendingText);
  assert.equal(cancelledDelete.count(), 0, 'cancelling sends no delete request');
  cancelledDelete.close();
  if (matrix) {
    await page.send('Emulation.clearDeviceMetricsOverride');
    await page.eval("delete document.documentElement.dataset.theme; document.documentElement.style.fontSize=''");
  }
  assert.equal((await get(page, `/api/v1/drafts/${work}`)).status, 200);
  await openManagement();
  await page.click(entry);
  await page.waitFor("document.querySelector('#delete-work-dialog')?.open && document.querySelector('#confirm-work-deletion')?.getAttribute('aria-disabled') !== 'true'", 'confirm after reading generation');
  const wire = captureRequest(page, 'POST', path);
  const network = await holdAnswer(page, 'POST', path);
  await page.click('#confirm-work-deletion');
  assert.equal(await network.held(), 200);
  await page.waitFor("document.querySelector('#confirm-work-deletion')?.getAttribute('aria-busy') === 'true'", 'destructive action pending');
  await page.click('#confirm-work-deletion');
  assert.equal(wire.count(), 1);
  await network.finish(true, true);
  await page.waitFor("document.querySelector('#confirm-work-deletion')?.innerText === 'Kiểm tra lại'", 'lost delete acknowledgement');
  await page.click('#confirm-work-deletion');
  const refreshedDesk = `location.pathname === '/desk' &&
    document.querySelector('[data-testid=draft-content]')?.getAttribute('aria-busy') === 'false' &&
    !document.querySelector('#delete-work-dialog, #draft-row-${work}')`;
  await page.waitFor(refreshedDesk, 'receipt returns to Desk and the author list reloads without the work');
  await page.reload();
  await page.waitFor(refreshedDesk, 'deleted work stays absent after a full refresh');
  assert.equal(wire.count(), 2);
  wire.close();
  await page.capture(`author-deleted-${label ?? (wasPublic ? 'public' : 'private')}-desk`);
  const staleWrite = await page.eval(`fetch(${JSON.stringify(`/api/v1/drafts/${work}`)}, {method:'PUT',
    headers:{'Content-Type':'application/json'}, body:JSON.stringify(${JSON.stringify({
      expected_version: stale.version, document: stale.document
    })})}).then(r=>r.status)`);
  assert.equal(staleWrite, 404, 'another editor holding the old draft cannot resurrect it');
  const old = await fetch(publicUrl, etag ? {headers:{'If-None-Match':etag}} : {});
  assert.equal(old.status, 404);
  const html = await fetch(readerUrl);
  assert.equal(html.status, tombstone ? 200 : 404);
  assert.equal(html.headers.get('cache-control'), 'no-store');
  const rendered = await html.text();
  assert.ok(!rendered.includes(stale.title) && !rendered.includes(stale.document.source));
  if (wasPublic) {
    const typed = await fetch(`${base}/api/v1/works/${work}/reader`);
    assert.deepEqual(await typed.json(), {status:'author_deleted', work_id:work});
    const saved = await get(other, '/api/v1/me/saved-works');
    assert.ok(saved.cache?.split(',').some(directive => directive.trim() === 'no-store'));
    const row = saved.body.items.find(item => item.work_id === work);
    assert.equal(row.kind, 'author_deleted');
    // The saved-works contract sends the byline and first public time, never the title or a link (#1270).
    const allowed = ['kind', 'work_id', 'generation', 'author', 'first_published_at'];
    assert.deepEqual(Object.keys(row).filter(key => !allowed.includes(key)), []);
    assert.ok(row.author);
    if (profileUrl) {
      const profile = await (await fetch(profileUrl)).json();
      assert.ok(!(profile.publications?.works ?? []).some(item => item.work_id === work));
    }
    assert.ok(!rendered.includes(published.title) && !rendered.includes(published.document.source));
    const discovery = await fetch(`${base}/api/v1/works?q=${encodeURIComponent('Quyết định rejected')}`);
    assert.ok(!(await discovery.json()).works.some(item => item.work_id === work));
    await other.eval('history.back()');
    await other.waitFor("document.querySelector('[data-testid=reader-author-deleted]')", 'Reader history traversal revalidates the lawful tombstone');
    await other.capture('author-deleted-public-reader');
    await other.eval('history.forward()');
    await other.waitFor("location.pathname === '/'", 'Forward visits Explore');
    await other.eval('history.back()');
    await other.waitFor("document.querySelector('[data-testid=reader-author-deleted]')", 'Back still has the tombstone');
  }
  await unavailableReader(base, work, [stale.title, stale.document.source, ...(published ?
    [published.title, published.document.source, published.author.display_name].filter(Boolean) : [])], {
    status:tombstone ? 200 : 404, state:tombstone ? 'author-deleted' : 'not-found', etag:readerEtag,
    readers:readerTabs,
  });
}

async function inspectScore(reader, base, db, author, handle, expectedImpact) {
  const scorePath = `/api/v1/reputation/authors/${encodeURIComponent(handle)}`;
  const score = await eventually(async () => {
    const profile = sql(db, `SELECT impact,(score_micros+500000)/1000000
      FROM reputation_profiles WHERE principal_id='${author}'`);
    if (!profile) return false;
    const [impact, expected] = profile.split('|').map(Number);
    if (impact !== expectedImpact) return false;
    const result = await get(reader, scorePath);
    return result.status === 200 && result.body.score === expected && expected;
  }, `profile score for impact ${expectedImpact} converges in App, PostgreSQL and worker`);
  await reader.goto(`${base}/@${handle}`);
  const shown = score.toLocaleString('vi-VN');
  await reader.waitFor(`document.querySelector('#profile-an .vk-profile-score__number')?.textContent === ${JSON.stringify(shown)}`,
    `public Ấn DOM matches App and PostgreSQL (${shown})`);
  return score;
}

const viewRows = (db, work) => sql(db, `SELECT
    (SELECT count(*) FROM work_view_totals WHERE work_id='${work}'),
    (SELECT count(*) FROM work_view_days WHERE work_id='${work}'),
    (SELECT count(*) FROM work_view_windows WHERE work_id='${work}'),
    (SELECT count(*) FROM work_view_receipts WHERE work_id='${work}')`);

async function retireAndCheckMetrics(page, reader, base, db, people, work, {kind, admin, revision, readerTabs, matrix}) {
  const {author, endorser, handle} = people;
  const statePath = `/api/v1/works/${work}/publication/state`;
  const viewPath = `/api/v1/works/${work}/views`;
  const authorWorks = '/api/v1/author/works';
  if (kind === 'withdrawn') {
    // The earlier scenarios started counting, and this new public work has had no reader yet.
    const zero = (await get(page, authorWorks)).body.works.find(row => row.work_id === work)?.views;
    assert.equal(zero?.state, 'counted');
    assert.equal(zero.count, 0);
    await page.goto(base + '/desk');
    await page.waitFor(`document.querySelector('#draft-row-${work} [data-views-state=counted]')?.title === '0 lượt xem'`,
      '#810 a measured zero reaches the actual Desk');
  }
  const ledger = attachViewLedger(reader, base);
  let event;
  try {
    await reader.send('Page.bringToFront');
    await openPublishedReader(reader, base, work);
    await reader.waitFor("document.querySelector('#endorse-work')?.dataset.pressed === 'false'", 'published Reader shows an eligible Thấm');
    const counted = await eventually(() => ledger.rows.find(row =>
      new URL(row.url).pathname === viewPath && row.status === 204 && row.extraInfoReceived),
    'real Reader reaches the five-second view threshold and App acknowledges it');
    assert.equal(counted.cacheControl, 'no-store');
    event = uuid(requestBody(counted.request, SCHEMAS.recordWorkView).event_id);
    assert.equal(sql(db, `SELECT views FROM work_view_totals WHERE work_id='${work}'`), '1');
  } finally {
    ledger.stop();
  }

  await reader.click('#endorse-work');
  await reader.waitFor("document.querySelector('#endorse-work')?.dataset.pressed === 'true'", 'App accepts a real Thấm');
  const impact = () => sql(db, `SELECT effective,terminal FROM reputation_entitlements WHERE work_id='${work}'
    AND actor_id='${endorser}' AND component='impact'`);
  await eventually(() => impact() === 't|f', 'worker applies live Thấm');
  const before = await inspectScore(reader, base, db, author, handle, 1);
  const card = (await get(page, authorWorks)).body.works.find(row => row.work_id === work);
  assert.equal(card?.views?.count, 1, 'author API reads the real view count');
  await page.send('Page.bringToFront');
  await page.goto(base + '/desk');
  await page.waitFor(`document.querySelector('#draft-row-${work} [data-testid=author-work-views]')?.title.startsWith('1 lượt xem')`,
    'author Desk shows the same real view count');
  await page.capture(`retirement-${kind}-views-before`);

  if (kind === 'private') {
    const state = (await get(page, statePath)).body;
    assert.equal((await post(page, `/api/v1/works/${work}/publication/set-private`, {
      expected_generation:state.generation, command_key:crypto.randomUUID(),
    })).status, 200);
  } else if (kind === 'withdrawn') {
    const opened = await post(admin, `/api/v1/staff/moderation/works/${work}/revisions/${revision}/cases`, {});
    assert.equal(opened.status, 201);
    const path = `/api/v1/staff/moderation/works/cases/${uuid(opened.body.case_id)}`;
    const claimed = await post(admin, path + '/claim', {expected_version:1});
    assert.equal(claimed.status, 200);
    assert.equal((await post(admin, path + '/conclude', {
      expected_version:claimed.body.version, verdict:'rejected', reason:'Thu hồi bản công khai trong kiểm thử',
    })).status, 200);
  }
  if (kind !== 'public') {
    const typed = await get(reader, `/api/v1/works/${work}/reader`);
    assert.equal(typed.body.status, kind === 'private' ? 'hidden' : 'review_withdrawn');
    assert.equal(sql(db, `SELECT views FROM work_view_totals WHERE work_id='${work}'`), '1',
      'historical view survives the visibility change until explicit deletion');
    const historicalCard = (await get(page, authorWorks)).body.works.find(row => row.work_id === work);
    assert.equal(historicalCard?.views?.count, 1);
  }

  await deleteAndCheck(page, reader, base, work, {
    tab:'published', cancelWithEscape:kind !== 'public', wasPublic:kind === 'public', tombstone:kind !== 'withdrawn',
    label:kind, readerTabs, matrix,
  });
  await eventually(() => impact() === 'f|t' && sql(db, `SELECT work_public,work_retired,work_thread_readable
    FROM reputation_work_facts WHERE work_id='${work}'`) === `f|t|${kind === 'withdrawn' ? 'f' : 't'}`,
  'worker records retirement and retires the impact entitlement');
  assert.equal(viewRows(db, work), '0|0|0|0', 'delete clears totals, per-day rows, dedupe windows and receipts');
  const replay = await reader.eval(`fetch(${JSON.stringify(viewPath)}, {method:'POST',
    headers:{'Content-Type':'application/json'}, body:JSON.stringify({event_id:${JSON.stringify(event)}})})
    .then(response => ({status:response.status, cache:response.headers.get('cache-control')}))`);
  assert.deepEqual(replay, {status:204, cache:'no-store'});
  assert.equal(viewRows(db, work), '0|0|0|0', 'replaying the real view never restores retired rows');
  assert.ok(!(await get(page, authorWorks)).body.works.some(row => row.work_id === work));
  const after = await inspectScore(reader, base, db, author, handle, 0);
  assert.ok(after < before, 'public score falls after the impact is removed');
  await reader.capture(`retirement-${kind}-score-after`);
  console.log(`  #692 ${kind}: View 1 → four empty tables; Ấn ${before} → ${after}; author list and public DTO agree`);
}

export async function evaluatorMessage(page, args, openPage, textContrast) {
  const {base, state} = args;
  const matrix = args.capture === 'full';
  const ctx = {args, base, seen:new Set()};
  const appDb = process.env.DATABASE_URL;
  const receiverDb = process.env.VINK_E2E_RECEIVER_DB;
  const sockets = process.env.VINK_E2E_SOCKET_DIR;
  const uid = String(process.getuid());
  const ingest = join(sockets, 'ingest.sock');
  const common = { PATH:process.env.PATH, VINK_LOG_FORMAT:'text', VINK_PROFILE:'local' };
  const start = (bin, argv, env, label) => {
    const fd = openSync(join(dirname(state), label+'.log'), 'a', 0o600);
    try {
      const child = spawn(bin, argv, {env:{...common,...env}, stdio:['ignore',fd,fd]});
      console.log(`  ${label} pid=${child.pid}`);
      return child;
    } finally { closeSync(fd); }
  };
  const startReceiver = () => start(process.env.VINK_E2E_RECEIVER_BIN, ['serve'], {
    VINK_NOTIFICATIONS_DATABASE_URL:receiverDb, VINK_NOTIFICATIONS_INGEST_SOCKET:ingest,
    VINK_NOTIFICATIONS_INBOX_SOCKET:join(sockets,'inbox.sock'), VINK_NOTIFICATIONS_RELAY_UID:uid,
    VINK_NOTIFICATIONS_GATEWAY_UID:uid }, 'receiver');
  const startWorker = scenario => start(process.env.VINK_E2E_WORKER_BIN, [], {
    DATABASE_URL:appDb, VINK_NOTIFICATIONS_INGEST_SOCKET:ingest, VINK_NOTIFICATIONS_SERVER_UID:uid,
    ...(scenario ? {VINK_EVALUATOR:'mock', VINK_MOCK_EVALUATION_SCENARIO:scenario} : {}) }, 'worker');
  let receiver = startReceiver();
  let worker;
  const delivery = {
    stopDelivery: async () => {
      await stop(worker); worker = undefined;
      await stop(receiver); receiver = undefined;
    },
    restartDelivery: async () => {
      receiver = startReceiver();
      worker = startWorker('reject');
    },
  };
  try {
    const author = uuid(await enter(page, ctx, `evaluator-${Date.now()}@vi-du.vn`, 'Tác giả thử nghiệm'));
    const handle = sql(appDb, `SELECT current_handle FROM author_profiles WHERE principal_id='${author}'`);
    assert.match(handle, /^[a-z0-9-]+$/, 'scratch handle is issued to the real author');
    const context = await page.cdp.send('Target.createBrowserContext', {disposeOnDetach:true});
    const other = await openPage(context.browserContextId);
    const otherAddress = `autre-${Date.now()}@vi-du.vn`;
    const endorser = uuid(await enter(other, ctx, otherAddress, 'Bạn đọc thử nghiệm'));
    // Q42 fixture only. Keep real Identity, Thấm writes and the production worker.
    sql(appDb, `UPDATE principals SET created_at=now()-interval '8 days' WHERE id='${endorser}'`);
    const people = {author, endorser, handle};
    const guestContext = await page.cdp.send('Target.createBrowserContext', {disposeOnDetach:true});
    const guest = await openPage(guestContext.browserContextId);
    const authorReader = await openPage();
    const adminContext = await page.cdp.send('Target.createBrowserContext', {disposeOnDetach:true});
    const adminProduct = await openPage(adminContext.browserContextId);
    const { principal: adminId, staff: adminAccount } =
      await enterAdmin(adminProduct, ctx, `admin-${Date.now()}@vi-du.vn`, 'Quản trị thử nghiệm');
    execFileSync(process.env.VINK_E2E_APP_BIN, ['admin', 'add', adminId, 'verify web appeal conclusion'], {
      env: {...common, DATABASE_URL:appDb, VINK_PUBLIC_ORIGIN:base},
      stdio:'pipe',
    });
    const admin = await openStaffSession(adminAccount, ctx);
    await page.send('Page.bringToFront');
    // A new author's Desk has no notification target until a decision actually exists.
    const emptyTitle = '[Mẫu] Chưa từng gửi kiểm duyệt';
    const emptyBody = 'Nội dung riêng của bản chưa gửi.';
    const emptyWork = uuid(await newDraft(page, base, emptyTitle, emptyBody));
    await pickFormTag(page);
    await page.click('#save');
    await page.waitStatus('saved');
    await unavailableReader(base, emptyWork, [emptyTitle, emptyBody], {
      status:404, state:'never-public', readers:[guest, authorReader, other, adminProduct],
    });
    const emptyDraftPath = `/api/v1/drafts/${emptyWork}`;
    const emptyDraft = await eventually(async () => {
      const result = await get(page, emptyDraftPath);
      return result.status === 200 && result.body.title === emptyTitle && result.body.document?.source?.includes(emptyBody) && result.body;
    }, 'new draft saved');
    const emptyTags = await get(page, `${emptyDraftPath}/tags`);
    assert.equal(emptyTags.status, 200);
    const emptyReview = await get(page, `/api/v1/works/${emptyWork}/publication/review`);
    assert.equal(emptyReview.status, 200);
    assert.equal(emptyReview.body.state.revisions.length, 0);
    assert.equal(emptyReview.body.decisions.length, 0);
    const assertEmptyHistory = async label => {
      assert.equal(await page.eval(`Boolean(document.querySelector('#desk-review-content .vk-review-history'))`), false, `${label}: no history DOM`);
      const {nodes} = await page.send('Accessibility.getFullAXTree');
      assert.ok(!nodes.some(n => !n.ignored && n.name?.value?.includes('Các lần trước')), `${label}: no history AX node`);
      console.log(`  #706 ${label}: no history DOM or AX node`);
    };
    await page.goto(`${base}/desk?review=${emptyWork}`);
    await page.waitFor(`document.querySelector('#desk-review-content')?.innerText.includes('Tác phẩm này chưa có bản gửi để xem.')`, '#706 Desk with no revision');
    await assertEmptyHistory('no revision');
    await page.capture('review-desk-no-revision', {requiredTargets:['#desk-review-content']});
    await reviewStateReflow(page, 'review-desk-no-revision', 'Tác phẩm này chưa có bản gửi để xem.');
    const unsubmittedSnapshot = await page.eval(`fetch(${JSON.stringify(`/api/v1/works/${emptyWork}/snapshots`)}, {method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({command_key:crypto.randomUUID(),expected_draft_version:${emptyDraft.version},expected_metadata_version:${emptyTags.body.version}})}).then(async r => ({status:r.status, body:await r.json()}))`);
    assert.equal(unsubmittedSnapshot.status, 201);
    const onlyUnsubmitted = uuid(unsubmittedSnapshot.body.revision_id);
    const unsentReview = await get(page, `/api/v1/works/${emptyWork}/publication/review`);
    assert.equal(unsentReview.body.state.revisions.length, 1);
    assert.equal(unsentReview.body.state.revisions[0].revision_id, onlyUnsubmitted);
    assert.equal(unsentReview.body.state.revisions[0].moderation, 'unsubmitted');
    assert.equal(unsentReview.body.decisions.length, 0);
    await page.goto(`${base}/desk?review=${emptyWork}`);
    await page.waitFor(`document.querySelector('#desk-review-content article')`, '#706 Desk with only an unsubmitted snapshot');
    await assertEmptyHistory('unsubmitted only');
    const captured = unsentReview.body.state.revisions[0];
    assert.ok(await page.eval(`(() => {
      const card = document.querySelector('#review-work');
      return card?.dataset.reviewRevision === ${JSON.stringify(captured.revision_id)}
        && !document.querySelector('#desk-review-content time') && !document.querySelector('#review-message').checkVisibility()
        && !document.querySelector('#review-actions').checkVisibility()
        && !document.querySelector('#review-submitted') && !document.querySelector('#review-decided-at')
        && !document.querySelector('#desk-review-content').innerText.includes(${JSON.stringify(captured.revision_id)});
    })()`), '#1372/#1003 an unsent snapshot keeps its ID as a key and shows no time, response or link');
    // A real uncertain worker result hands this revision to a human; it is not a verdict.
    const humanWork = uuid(await newDraft(page, base, '[Mẫu] Chờ người duyệt', 'Nội dung riêng chờ người duyệt.'));
    await pickFormTag(page);
    await page.waitFor("document.querySelector('#publication')?.dataset.phase === 'ready'", 'human review draft ready');
    await chooseAudience(page, 'public');
    await page.waitFor("document.querySelector('#publication-primary') && !document.querySelector('#publication-primary').disabled", 'human review submission available');
    await page.click('#publication-primary');
    await returnedToDesk(page, humanWork, 'human review submission');
    worker = startWorker('needs_admin');
    const humanState = await eventually(async () => {
      const res = await get(page, `/api/v1/works/${humanWork}/publication/state`);
      return res.body.revisions?.[0]?.moderation === 'needs_admin' && res.body;
    }, 'worker routes uncertain result to human review');
    assert.ok(!humanState.pointer, 'needs_admin is not a public pointer');
    await stop(worker); worker = undefined;
    await page.goto(`${base}/desk?review=${humanWork}`);
    await page.waitFor("document.querySelector('#desk-review-content')?.innerText.includes('Đã chuyển cho người duyệt')", '#706 needs_admin rendered in Desk');
    assert.equal(await page.eval("document.querySelector('#desk-review-content .vk-review-status')?.dataset.tone"), 'attention', 'needs_admin uses attention tone');
    assert.equal(await page.eval("Boolean(document.querySelector('#desk-review-content :is([id^=file-appeal],[id^=start-appeal])'))"), false, 'no appeal action for needs_admin');
    assert.ok(!(await page.eval("document.querySelector('#desk-review-content').innerText")).includes('uncertain'), 'no internal reason code shown');
    assert.ok(await page.eval(`
      document.querySelector('#review-verdict .vk-review-status__label')?.innerText === 'Đã chuyển cho người duyệt' &&
      document.querySelector('#review-verdict #review-publication')?.innerText.trim() === 'Chưa có bản công khai' &&
      !document.querySelector('#desk-review-content time') && !document.querySelector('#review-responder') &&
      !document.querySelector('#review-message').checkVisibility() &&
      document.querySelector('#review-actions #review-submitted')?.classList.contains('vk-ui-button--filled')
    `), '#1372 needs_admin shows the handoff and the submitted revision, with no time, responder or publication');
    await page.capture('evaluator-needs-admin-desk');
    await page.eval("document.documentElement.dataset.theme='dark'");
    await page.capture('review-needs-admin-dark', {requiredTargets:['#review-work']});
    await page.eval("delete document.documentElement.dataset.theme");
    console.log('  #706 real uncertain worker: needs_admin, no public pointer or appeal action');
    // Deliberately inconsistent scratch facts exercise the real App's unavailable projection.
    sql(appDb, `INSERT INTO work_view_totals (work_id, views, updated_at) VALUES ('${humanWork}', 1, now())`);
    try {
      const unavailable = (await get(page, '/api/v1/author/works')).body.works.find(row => row.work_id === humanWork)?.views;
      assert.equal(unavailable?.state, 'unavailable');
      assert.equal(unavailable.count, null);
      // VDR-DESK-TABS@r1: a work never public lists under “Bản nháp”.
      await page.goto(base + '/desk?tab=drafts');
      await page.waitFor(`document.querySelector('#draft-row-${humanWork}')`, 'pending work appears under drafts');
      assert.equal(await page.eval(`document.querySelector('#draft-row-${humanWork} [data-testid=author-work-metrics]') === null`),
        true, 'draft cards omit metrics even when the total is unavailable');
    } finally {
      sql(appDb, `DELETE FROM work_view_totals WHERE work_id='${humanWork}'`);
    }
    worker = startWorker('needs_admin');
    await deleteAndCheck(page, other, base, humanWork, {tab:'drafts', cancelWithEscape:true, label:'awaiting-human', readerTabs:[guest]});
    await eventually(() => sql(appDb, `SELECT work_retired FROM reputation_work_facts WHERE work_id='${humanWork}'`) === 't',
      'worker retires a submission awaiting human review');
    assert.equal(viewRows(appDb, humanWork), '0|0|0|0');
    assert.equal(sql(appDb, `SELECT count(*) FROM reputation_entitlements WHERE work_id='${humanWork}'`), '0');
    await stop(worker);
    worker = undefined;
    console.log('  #692 waiting for human review without public history: no views or Ấn entitlement after delete');
    for (const rejected of [false, true]) {
      const outcome = rejected ? 'rejected' : 'approved';
      const title = `[Mẫu] Quyết định ${outcome} – Hành trình trở về qua những miền ký ức của một người viết`;
      const body = `Nội dung riêng của bản gửi ${outcome}.`;
      const work = uuid(await newDraft(page, base, title, body));
      await pickFormTag(page);
      await page.waitFor("document.querySelector('#publication')?.dataset.phase === 'ready'", 'private draft state');
      await chooseAudience(page, 'public');
      await page.waitFor("document.querySelector('#publication-primary') && !document.querySelector('#publication-primary').disabled", 'submit available');
      await page.click('#publication-primary');
      await returnedToDesk(page, work, 'submitted in Chrome');
      const statePath = `/api/v1/works/${work}/publication/state`;
      const pending = (await get(page, statePath)).body;
      const revision = uuid(pending.intent.revision_id);
      assert.equal(pending.revisions[0].moderation,'pending');
      assert.ok(!pending.pointer);
      await page.capture(`evaluator-${outcome}-before`);
      await page.goto(`${base}/desk?review=${work}`);
      await page.waitFor("document.querySelector('#desk-review-content')?.innerText.includes('Chờ duyệt')", 'pending review in Desk');
      assert.equal(await page.eval("document.querySelector('#desk-review-content .vk-review-status')?.dataset.tone"), 'attention', 'pending uses attention tone');
      assert.equal(await page.eval("Boolean(document.querySelector('#desk-review-content :is([id^=file-appeal],[id^=start-appeal])'))"), false, 'pending has no appeal action');
      worker = startWorker(rejected ? 'reject' : null);
      const current = await eventually(async () => {
        const res = await get(page, statePath);
        return res.body.revisions?.[0]?.moderation === outcome && res.body;
      }, outcome);
      const row = current.revisions[0];
      const version = row.decision_version;
      assert.ok(Number.isSafeInteger(version) && version > 0);
      const message = sql(appDb, `SELECT h.evaluator_message FROM work_revision_decision_history h
        JOIN work_evaluation_jobs j ON j.id=h.evaluation_id AND j.revision_id=h.revision_id AND j.work_id=h.work_id
        WHERE h.work_id='${work}' AND h.revision_id='${revision}' AND h.decision_version=${version} AND j.state='applied'`);
      assert.equal(message, rejected
        ? 'Yêu cầu công khai đã bị từ chối theo kịch bản thử nghiệm. Kết quả này không đánh giá nội dung tác phẩm.'
        : 'Tác phẩm được duyệt tự động trong chế độ thử nghiệm.');
      assert.equal(row.reason_message, message);
      assert.equal(row.decision_reason, message);
      assert.equal(row.reason_code ?? null, rejected ? 'safety_policy' : null);
      assert.equal(current.pointer?.revision_id ?? null, rejected ? null : revision);
      const event = uuid(await eventually(() => sql(appDb, `SELECT e.id FROM notification_events e
        JOIN notification_deliveries d ON d.event_id=e.id WHERE e.event_type='work.moderation.decided'
        AND e.envelope::jsonb->'target'->>'revision_id'='${revision}' AND d.state='succeeded'`), 'relay acknowledgement'));
      const envelope = sql(appDb, `SELECT envelope FROM notification_events WHERE id='${event}'`);
      assert.ok(!envelope.includes(message) && !envelope.includes(body));
      const receipt = () => sql(receiverDb, `SELECT count(*) FROM ingestion_receipts WHERE event_id='${event}' AND effect='signal'`);
      assert.equal(receipt(),'1');
      const detailPath = `/api/v1/me/notifications/decisions/works/${work}/revisions/${revision}/${version}`;
      for (const path of [statePath, detailPath, `/api/v1/works/${work}/publication/review`]) {
        const hidden = await get(other,path);
        assert.equal(hidden.status,404);
        assert.equal(hidden.cache,'no-store');
        assert.ok(!JSON.stringify(hidden.body).includes(message));
      }
      const exact = await get(page, detailPath);
      assert.equal(exact.cache,'no-store');
      assert.equal(exact.body.reason.message,message);
      assert.equal(exact.body.reason.code,row.reason_code ?? null);
      const desk = (await get(page, `/api/v1/works/${work}/publication/review`)).body;
      assert.equal(desk.decisions.find(d => d.revision_id===revision && d.decision_version===version)?.reason_message,message);
      // Capture a newer immutable snapshot without submitting it for moderation.
      const draftPath = `/api/v1/drafts/${work}`;
      const draft = await get(page, draftPath);
      const tags = await get(page, `${draftPath}/tags`);
      assert.equal(draft.status, 200);
      assert.equal(tags.status, 200);
      const saved = await page.eval(`fetch(${JSON.stringify(draftPath)}, {method:'PUT',headers:{'Content-Type':'application/json'},body:JSON.stringify(${JSON.stringify({expected_version: draft.body.version, document: withHeading(draft.body.document, title + ' — bản chưa gửi')})})}).then(async r => ({status:r.status, body:await r.json()}))`);
      assert.equal(saved.status, 200, 'the author saves a distinct later draft');
      const snapshot = await page.eval(`fetch(${JSON.stringify(`/api/v1/works/${work}/snapshots`)}, {method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({command_key:crypto.randomUUID(),expected_draft_version:${saved.body.version},expected_metadata_version:${tags.body.version}})}).then(async r => ({status:r.status, body:await r.json()}))`);
      assert.equal(snapshot.status, 201, 'the author captures a later snapshot without submitting it');
      const unsent = uuid(snapshot.body.revision_id);
      const reviewAfterCapture = await get(page, `/api/v1/works/${work}/publication/review`);
      assert.equal(reviewAfterCapture.status, 200);
      assert.equal(reviewAfterCapture.body.state.revisions.find(item => item.revision_id === unsent)?.moderation, 'unsubmitted');
      assert.equal(reviewAfterCapture.body.decisions.some(item => item.revision_id === unsent), false);
      assert.ok(reviewAfterCapture.body.decisions.some(item => item.revision_id === revision && item.decision_version === version && item.reason_message === message));
      console.log('  #706 real newer unsubmitted snapshot has no decision and preserves the exact recorded decision');
      // VDR-DESK-TABS@r1: an approved work lists under “Đã đăng”, a refused first one under “Bản nháp”.
      const deskSearch = rejected ? '?tab=drafts' : '';
      if (!rejected) {
        // VDR-DESK-TABS@r1 shows metrics only on published cards. A total before
        // counting starts is inconsistent, then removing it restores not_started.
        sql(appDb, `INSERT INTO work_view_totals (work_id, views, updated_at) VALUES ('${work}', 1, now())`);
        try {
          const unavailable = (await get(page, '/api/v1/author/works')).body.works.find(row => row.work_id === work)?.views;
          assert.equal(unavailable?.state, 'unavailable');
          assert.equal(unavailable.count, null);
          await page.goto(base + '/desk');
          await page.waitFor(`document.querySelector('#draft-row-${work} [data-views-state=unavailable] span[aria-hidden=true]')?.textContent === '—'`,
            '#810 an unavailable total reaches the actual Desk as a dash');
        } finally {
          sql(appDb, `DELETE FROM work_view_totals WHERE work_id='${work}'`);
        }
      }
      await page.goto(`${base}/desk${deskSearch}`);
      const trigger = rejected ? `#desk-review-note-${work}` : `#desk-review-trigger-${work}`;
      await page.waitFor(`document.querySelector('${trigger}')`, 'work card in Desk');
      if (!rejected) {
        const list = (await get(page, '/api/v1/author/works?limit=24')).body;
        const views = list.works.find(item => item.work_id === work)?.views;
        assert.equal(views?.state, 'not_started', 'the first approved work precedes any eligible Reader view');
        assert.equal(views.count, null);
        await page.waitFor(`document.querySelector('#draft-row-${work} [data-views-state=not_started] span[aria-hidden=true]')?.textContent === '0'`,
          '#894 actual App not_started renders zero before the counting epoch');
      }
      assert.ok(!(await page.eval('document.querySelector("main").innerText')).includes(message));
      await page.eval(`document.querySelector('${trigger}').focus()`);
      await page.key('Enter');
      await page.waitFor(`document.querySelector('#desk-review-content')?.innerText.includes(${JSON.stringify(message)})`, 'private Desk message');
      const keyboardFocus = await page.eval(`(() => { const dlg=document.querySelector('#desk-review'), title=document.querySelector('#desk-review-title'), style=getComputedStyle(title); return {modality:dlg.dataset.openModality, focused:document.activeElement===title, outline:style.outlineStyle, width:parseFloat(style.outlineWidth)}; })()`);
      assert.equal(keyboardFocus.modality, 'keyboard');
      assert.equal(keyboardFocus.focused, true);
      assert.equal(keyboardFocus.outline, 'solid');
      assert.ok(keyboardFocus.width >= 2, 'keyboard-opened title keeps a visible focus ring');
      await reviewHeadings(page, false);
      assert.equal(await page.eval("document.querySelector('#desk-review-content .vk-review-status')?.dataset.tone"), rejected ? 'error' : 'success');
      assert.ok(!(await page.eval("document.querySelector('#desk-review-content').innerText")).includes('safety_policy'), 'Desk hides internal reason code');
      assert.equal(await page.eval(`Boolean(document.querySelector('#desk-review-content .vk-review-history'))`), false, 'one decision has no empty history disclosure');
      let historyAX = await page.send('Accessibility.getFullAXTree');
      assert.ok(!historyAX.nodes.some(n => !n.ignored && n.name?.value?.includes('Các lần trước')), 'Desk exposes no empty history node to AX');
      const recorded = reviewAfterCapture.body.decisions.find(item => item.revision_id === revision && item.decision_version === version);
      // AC-01/02: the mock evaluator decided, so the App names the bot and no person.
      assert.equal(recorded.decided_by, 'bot');
      assert.equal('reviewer' in recorded, false);
      assert.ok(await page.eval(`(() => {
        const content = document.querySelector('#desk-review-content'), times = [...content.querySelectorAll('time')];
        return document.querySelector('#review-work')?.dataset.reviewRevision === ${JSON.stringify(revision)}
          && times.length === 1 && times[0].closest('#review-decided-at') !== null
          && times[0].dateTime === ${JSON.stringify(recorded.decided_at)}
          && document.querySelector('#review-decided-at').innerText.startsWith('Phản hồi lúc')
          && document.querySelector('#review-submitted')?.getAttribute('href') === ${JSON.stringify(`/desk/${work}/revisions/${revision}`)}
          && content.querySelectorAll('#review-submitted, #review-public-page').length === ${rejected ? 1 : 2}
          && !content.innerText.includes(${JSON.stringify(revision)});
      })()`), '#1372 Desk shows one time, the answer’s own, and each link once');
      await reviewMore(page, rejected);
      await page.capture(`evaluator-${outcome}-desk`);
      if (matrix) await reflow(page,message,title,'desk',outcome,textContrast);
      await deskContrast(page, outcome);
      await page.key('Escape');
      await page.waitFor(`location.search === ${JSON.stringify(deskSearch)} && document.activeElement?.matches('${trigger}')`, 'Escape restores work card focus');
      await page.click(trigger);
      await page.waitFor(`document.querySelector('#desk-review[open] #desk-review-content')?.innerText.includes(${JSON.stringify(message)})`, 'pointer opens the same revision');
      const pointerFocus = await page.eval(`(() => { const dlg=document.querySelector('#desk-review'); const title=document.querySelector('#desk-review-title'); return {modality:dlg.dataset.openModality, outline:getComputedStyle(title).outlineStyle}; })()`);
      assert.deepEqual(pointerFocus, {modality:'pointer', outline:'none'}, 'pointer-opened title has no input-like ring');
      await page.capture(`evaluator-${outcome}-desk-pointer`);
      await page.viewport(1280, 900);
      await page.send('Input.dispatchMouseEvent', {type:'mousePressed',button:'left',clickCount:1,x:1,y:1});
      await page.send('Input.dispatchMouseEvent', {type:'mouseReleased',button:'left',clickCount:1,x:1,y:1});
      assert.ok(await page.eval(`document.querySelector('#desk-review')?.open && document.querySelector('#desk-review').dataset.dismiss === 'escape'`), 'outside click respects the dialog Escape-only dismissal policy');
      await page.eval(`(() => { const host=document.createElement('div'); host.id='test-hidden-focusables'; host.innerHTML='<button hidden tabindex="0">hidden fixture</button><button style="visibility:hidden" tabindex="0">invisible fixture</button><span inert><button tabindex="0">inert fixture</button></span><button disabled tabindex="0">disabled fixture</button>'; document.querySelector('#desk-review .vk-ui-dialog__content').append(host); })()`);
      await page.eval(`document.querySelector('#desk-review-title').focus()`);
      await page.key('Tab', 8);
      assert.ok(await page.eval(`document.querySelector('#desk-review').contains(document.activeElement) && !document.querySelector('#test-hidden-focusables').contains(document.activeElement)`), 'reverse Tab wraps to a visible, enabled, non-inert action');
      await page.key('Tab');
      assert.equal(await page.eval(`document.activeElement?.id`), 'desk-review-close', 'Tab wraps from the last available action to the close button');
      await page.eval(`document.querySelector('#test-hidden-focusables').remove()`);
      if (!rejected) {
        await page.eval(`document.querySelectorAll('#desk-review .vk-ui-dialog__header-action, #desk-review .vk-ui-dialog__content, #desk-review .vk-ui-dialog__actions').forEach(element => element.setAttribute('inert', '')); document.querySelector('#desk-review-title').focus()`);
        await page.key('Tab');
        assert.equal(await page.eval(`document.activeElement?.id`), 'desk-review-title', 'a modal with no available actions keeps focus at its title');
        await page.eval(`document.querySelectorAll('#desk-review .vk-ui-dialog__header-action, #desk-review .vk-ui-dialog__content, #desk-review .vk-ui-dialog__actions').forEach(element => element.removeAttribute('inert'))`);
      }
      await page.key('Escape');
      await page.waitFor(`location.search === ${JSON.stringify(deskSearch)} && document.activeElement?.matches('${trigger}')`, 'pointer-opened dialog restores work card focus');
      await page.click(trigger);
      await page.waitFor(`document.querySelector('#desk-review[open] #desk-review-content')?.innerText.includes(${JSON.stringify(message)})`, 'Desk review reopens for history Back');
      await page.eval('history.back()');
      await page.waitFor(`location.search === ${JSON.stringify(deskSearch)} && document.activeElement?.matches('${trigger}')`, 'browser Back closes review and restores row focus');
      if (rejected) {
        const focusedTitle = () => page.eval(`(() => {
          const dialog = document.querySelector('#desk-review');
          const title = document.querySelector('#desk-review-title');
          return {modality:dialog.dataset.openModality, focused:document.activeElement === title,
            outline:getComputedStyle(title).outlineStyle};
        })()`);
        await page.eval('history.forward()');
        await page.waitFor("document.querySelector('#desk-review')?.open", 'Forward reopens the review route without a pointer activation');
        assert.deepEqual(await focusedTitle(), {modality:'keyboard', focused:true, outline:'solid'}, 'Forward does not inherit the earlier pointer activation');
        await page.eval('history.back()');
        await page.waitFor(`location.search === ${JSON.stringify(deskSearch)} && document.activeElement?.matches('${trigger}')`, 'Back restores the row again');
        await page.eval(`(() => {
          const button = document.querySelector('${trigger}');
          for (const type of ['pointerdown', 'pointercancel']) {
            button.dispatchEvent(new PointerEvent(type, {pointerType:'touch', bubbles:true}));
          }
          button.click();
        })()`);
        await page.waitFor("document.querySelector('#desk-review')?.open", 'DOM activation opens the review after an abandoned pointer gesture');
        assert.deepEqual(await focusedTitle(), {modality:'keyboard', focused:true, outline:'solid'}, 'DOM activation does not inherit an abandoned pointer gesture');
        await page.key('Escape');
        await page.waitFor(`location.search === ${JSON.stringify(deskSearch)} && document.activeElement?.matches('${trigger}')`, 'Escape returns focus after DOM activation');
        await page.key('Enter');
        await page.waitFor("document.querySelector('#desk-review')?.open", 'keyboard reopens the review after Back and Escape');
        assert.deepEqual(await focusedTitle(), {modality:'keyboard', focused:true, outline:'solid'}, 'Enter keeps title focus and its visible cue');
      }
      await page.goto(`${base}/notifications`);
      const link = `main .vk-notif-row__link[href*="review=${work}"][href*="revision=${revision}"][href*="decision=${version}"]`;
      await page.waitFor(`document.querySelector(${JSON.stringify(link)})`, 'real receiver row in inbox');
      assert.ok(!(await page.eval('document.querySelector("main").innerText')).includes(message));
      await page.eval(`document.querySelector(${JSON.stringify(link)}).focus()`);
      await page.key('Enter');
      await page.waitFor(`document.querySelector('.vk-review-message__text')?.innerText === ${JSON.stringify(message)}`, 'exact decision message');
      await reviewHeadings(page, true);
      assert.equal(await page.eval("document.querySelector('#desk-review-content .vk-review-status')?.dataset.tone"), rejected ? 'error' : 'success');
      assert.ok(!(await page.eval("document.querySelector('#desk-review-content').innerText")).includes('safety_policy'), 'exact hides internal reason code');
      assert.equal(await page.eval(`Boolean(document.querySelector('#desk-review-content .vk-review-history'))`), false, 'exact decision has no history for an unsubmitted snapshot');
      historyAX = await page.send('Accessibility.getFullAXTree');
      assert.ok(!historyAX.nodes.some(n => !n.ignored && n.name?.value?.includes('Các lần trước')), 'exact decision exposes no empty history node to AX');
      await page.capture(`evaluator-${outcome}-detail`);
      const {nodes} = await page.send('Accessibility.getFullAXTree');
      assert.ok(nodes.some(n => !n.ignored && n.name?.value === message), 'message in Chrome accessibility tree');
      if (matrix) await reflow(page,message,title,'exact',outcome,textContrast);
      if (rejected) {
        const reviewPath = `/api/v1/works/${work}/publication/review`;
        await reviewRecovery(page, base, `/desk?review=${work}`, reviewPath, message, 'Desk');
        await reviewRecovery(page, base, `/desk?review=${work}&revision=${revision}&decision=${version}`, reviewPath, message, 'exact decision');
      }
      const pub = await fetch(`${base}/api/v1/works/${work}/publication`);
      assert.equal(pub.status,rejected ? 404 : 200);
      if (!rejected) {
        assert.equal((await pub.json()).revision_id,revision);
        await openPublishedReader(page, base, work);
        await page.waitFor(`document.querySelector('main')?.innerText.includes(${JSON.stringify(body)})`, 'public Reader reads approved text');
        assert.ok(!(await page.eval('document.body.innerText')).includes(message));
      }
      await stop(worker); worker = undefined;
      await stop(receiver); receiver = startReceiver();
      await eventually(async () => (await get(page, '/api/v1/me/notifications?limit=20')).body.items?.some(i => i.target?.revision_id === revision), 'inbox after receiver restart');
      assert.equal((await get(page, detailPath)).body.reason.message,message);
      assert.equal(receipt(),'1');
      assert.equal(sql(receiverDb,`SELECT count(*) FROM notification_groups WHERE work_id='${work}'`),'1');
      console.log(JSON.stringify({work, revision, version, outcome, event, message, receiptCount:1, groups:1, reflowMatrix:matrix}));
      if (rejected) {
        worker = startWorker('reject');
        const reason = 'Tôi đề nghị xem lại căn cứ. <b>Chữ thuần</b>';
        const appeal = await fileFromReview(page, appDb, {work, revision, version, reason, exerciseReason:true, matrix});
        console.log('  #732 Thông báo / có lý do: lưu riêng và giữ payload đầu tiên');
        const finalVersion = await concludeAppeal(page, admin, other, {
          base, appDb, receiverDb, work, revision, version, appeal, reason, verdict:'reverse', ...delivery
        });
        await retireAndCheckMetrics(page, other, base, appDb, people, work, {
          kind:'public', revision, readerTabs:[guest, authorReader, adminProduct], matrix,
        });
        assert.equal((await get(page, `/api/v1/me/notifications/decisions/works/${work}/revisions/${revision}/${finalVersion}`)).status, 404);
        assert.ok(!(await get(page, inboxPath)).body.items.some(item => item.target.work_id === work));
        await stop(worker); worker = undefined;
      } else {
        // Submit the previously captured snapshot normally; a rejected newer revision must
        // not displace the already-public approved revision or inherit its decision.
        const beforeResubmit = (await get(page, statePath)).body;
        const submitNew = await page.eval(`fetch(${JSON.stringify(`/api/v1/works/${work}/publication/request-public`)}, {method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({command_key:crypto.randomUUID(),revision_id:${JSON.stringify(unsent)},expected_generation:${beforeResubmit.generation}})}).then(async r => ({status:r.status, body:await r.json()}))`);
        assert.equal(submitNew.status, 200);
        worker = startWorker('reject');
        const newer = await eventually(async () => {
          const res = await get(page, statePath);
          return res.body.revisions?.find(item => item.revision_id === unsent)?.moderation === 'rejected' && res.body;
        }, 'newer revision rejected');
        const newerRow = newer.revisions.find(item => item.revision_id === unsent);
        assert.equal(newer.pointer?.revision_id, revision, 'R1 remains public when R2 is rejected');
        assert.equal(newerRow.reason_message, 'Yêu cầu công khai đã bị từ chối theo kịch bản thử nghiệm. Kết quả này không đánh giá nội dung tác phẩm.');
        await page.goto(`${base}/desk?review=${work}`);
        await page.waitFor(`document.querySelector('#review-more-toggle')?.checkVisibility()`, 'R2 review keeps R1 under Xem thêm');
        const deskText = await page.eval("document.querySelector('#desk-review-content').innerText");
        assert.ok(deskText.includes(newerRow.reason_message), 'Desk shows the persisted R2 rejection message');
        assert.ok(deskText.includes('Bản khác đang công khai'), 'Desk distinguishes R1 public from R2 rejected');
        assert.equal(await page.eval("document.querySelector('#desk-review-content .vk-review-status')?.dataset.tone"), 'error');
        assert.ok(await page.eval("Boolean(document.querySelector('#desk-review-content [id^=start-appeal]'))"));
        await page.click('#review-more-toggle');
        assert.ok(await page.eval(`(() => {
          const links = [...document.querySelectorAll('#review-more .vk-review-more__links a')].map(a => [a.id, a.getAttribute('href'), a.innerText.trim()]);
          return JSON.stringify(links) === ${JSON.stringify(JSON.stringify([
            ['review-submitted', `/desk/${work}/revisions/${unsent}`, 'Xem bản đã gửi'], ['review-public-page', `/w/${work}`, 'Xem bản khác đang công khai']]))}
            && !document.querySelector('#review-actions :is(#review-submitted, #review-public-page)');
        })()`), '#1372 AC-07 Xem thêm opens R2 as submitted and R1 as the public page, neither repeated in the actions');
        await page.capture('review-rejected-previous-public', {requiredTargets:['#review-public-page', '#review-submitted']});
        assert.ok(await page.eval(`(() => {
          const entry = [...document.querySelectorAll('#desk-review-history .vk-review-history__entry')].find(
            item => item.dataset.reviewRevision === ${JSON.stringify(revision)});
          // R8 (#1003 QĐ-02/03): the RevisionId is a key, never text; the row links its own revision.
          return entry?.querySelector('.vk-review-history__label')?.textContent === 'Đã duyệt'
            && entry.querySelector('time')?.dateTime === ${JSON.stringify(recorded.decided_at)}
            && entry.querySelector('a.vk-review-history__row')?.getAttribute('href') === ${JSON.stringify(`/desk/${work}/revisions/${revision}`)}
            && !entry.innerText.includes(${JSON.stringify(revision)});
        })()`), '#1372/#1003 the earlier row is one link to the exact revision behind the public pointer, with its own time');
        const newerDetail = `/api/v1/me/notifications/decisions/works/${work}/revisions/${unsent}/${newerRow.decision_version}`;
        await eventually(async () => (await get(page, newerDetail)).status === 200, 'exact rejected decision is available');
        await eventually(async () => (await get(page, '/api/v1/me/notifications?limit=20')).body.items?.some(i => i.target?.revision_id === unsent), 'newer rejected notification delivered');
        await page.goto(`${base}/notifications`);
        const newerLink = `main .vk-notif-row__link[href*="review=${work}"][href*="revision=${unsent}"][href*="decision=${newerRow.decision_version}"]`;
        await page.waitFor(`document.querySelector(${JSON.stringify(newerLink)})`, 'newer rejected notification row');
        await page.click(newerLink);
        await page.waitFor(`document.querySelector('#desk-review-content')?.innerText.includes(${JSON.stringify(newerRow.reason_message)})`, 'exact newer rejected revision');
        assert.ok((await page.eval("document.querySelector('#desk-review-content').innerText")).includes('Bản khác đang công khai'));
        assert.equal(await page.eval("document.querySelector('#desk-review-content .vk-review-status')?.dataset.tone"), 'error');
        assert.ok(await page.eval("Boolean(document.querySelector('#desk-review-content [id^=start-appeal]'))"));
        await page.capture('evaluator-r1-public-r2-rejected-exact');
        await page.click('#review-more-toggle');
        await page.waitFor("document.querySelector('#desk-review-history')?.checkVisibility()", 'exact review history opens');
        await page.capture('review-exact-history-open', {requiredTargets:['#desk-review-history']});
        await page.click('#review-more-toggle');
        console.log('  #706 R1 remains public after real R2 rejection; Desk and exact preserve R2 decision');

        const appeal = await fileFromReview(page, appDb, {work, revision:unsent, version:newerRow.decision_version});
        await stop(worker); worker = undefined;
        const r3Draft = await page.eval(`fetch(${JSON.stringify(draftPath)}, {method:'PUT',
          headers:{'Content-Type':'application/json'}, body:JSON.stringify(${JSON.stringify({
            expected_version: saved.body.version, document: withHeading(draft.body.document, title + ' — bản gửi sau'),
          })})}).then(async r => ({status:r.status, body:await r.json()}))`);
        assert.equal(r3Draft.status, 200);
        const r3Snapshot = await post(page, `/api/v1/works/${work}/snapshots`, {
          expected_draft_version:r3Draft.body.version, expected_metadata_version:tags.body.version,
          command_key:crypto.randomUUID(),
        });
        assert.equal(r3Snapshot.status, 201);
        const r3 = uuid(r3Snapshot.body.revision_id);
        const newest = (await get(page, statePath)).body;
        assert.equal((await post(page, `/api/v1/works/${work}/publication/request-public`, {
          expected_generation:newest.generation, command_key:crypto.randomUUID(), revision_id:r3,
        })).status, 200);
        await concludeAppeal(page, admin, other, {
          base, appDb, receiverDb, work, revision:unsent, version:newerRow.decision_version,
          appeal, verdict:'reverse', expectedPointer:revision, capture:'appeal-reverse-older-intent', ...delivery,
        });
        const after = (await get(page, statePath)).body;
        assert.equal(after.intent?.revision_id, r3, 'older reversal keeps the newer publication intent');
        assert.equal(after.pointer?.revision_id, revision, 'R1 stays public after reversing the older appeal');
        assert.equal(after.revisions.find(item => item.revision_id === unsent).moderation, 'approved');
        console.log('  #732 older R2 appeal concludes once and keeps R3 intent and R1 public pointer');
        await retireAndCheckMetrics(page, other, base, appDb, people, work, {
          kind:'private', revision, readerTabs:[guest],
        });
        await stop(worker); worker = undefined;
      }
    }
    worker = startWorker('reject');
    const upheld = await submittedWork(page, base, '[Mẫu] Yêu cầu được giữ nguyên');
    await awaitDelivery(appDb, upheld.revision, upheld.version);
    const unread = await eventually(async () => (await get(page, inboxPath)).body.items?.find(item =>
      item.target.revision_id === upheld.revision && !item.is_read), 'initial rejection stays unread');
    assert.equal(unread.summary.action_required, true);
    await page.goto(`${base}/desk?review=${upheld.work}`);
    const upheldAppeal = await fileFromReview(page, appDb, upheld);
    console.log('  #732 Bàn viết / không lý do: giữ NULL trên replay');
    await concludeAppeal(page, admin, other, {
      base, appDb, receiverDb, ...upheld, appeal:upheldAppeal, verdict:'uphold', unread, ...delivery
    });
    const removed = await submittedWork(page, base, '[Mẫu] Xóa khi hồ sơ đang mở');
    await awaitDelivery(appDb, removed.revision, removed.version);
    await page.goto(`${base}/desk?review=${removed.work}`);
    const removedReason = 'Xin kiểm tra lại quyết định trước khi tôi xóa bài.';
    const removedAppeal = await fileFromReview(page, appDb, {...removed, reason:removedReason});
    assert.equal((await get(admin, `/api/v1/staff/moderation/appeals/${removedAppeal}`)).body.appeal.author_reason, removedReason);
    await page.capture('appeal-desk-with-reason-receipt');
    await page.viewport(390, 844);
    await page.capture('review-appeal-receipt-mobile', {requiredTargets:['.vk-review__appeal']});
    await page.send('Emulation.clearDeviceMetricsOverride');
    console.log('  #732 Bàn viết / có lý do: giữ lý do riêng đúng hồ sơ và payload đầu tiên');
    await deleteAndCheck(page, other, base, removed.work, {tab:'drafts', cancelWithEscape:true, wasPublic:false});
    assert.equal(sql(appDb, `SELECT state FROM work_appeals WHERE id='${removedAppeal}'`), 'closed');
    assert.equal((await get(admin, `/api/v1/staff/moderation/appeals/${removedAppeal}`)).status, 404);
    const closedConclusion = await post(admin, `/api/v1/staff/moderation/appeals/${removedAppeal}/conclude`, {
      expected_decision_version:removed.version, verdict:'reverse', reason:'Hồ sơ đã đóng'
    });
    assert.ok([404,409].includes(closedConclusion.status));
    assert.equal(eventRows(appDb, removed.revision).length, 1, 'author delete sends no moderation conclusion');

    const privateWork = await submittedWork(page, base, '[Mẫu] Chuyển riêng tư khi có hồ sơ');
    await awaitDelivery(appDb, privateWork.revision, privateWork.version);
    await page.goto(base + '/notifications');
    const privateLink = appealLink(privateWork.work, privateWork.revision, privateWork.version);
    await page.waitFor(`document.querySelector(${JSON.stringify(privateLink)})`, 'real initial rejection in Thông báo');
    await page.click(privateLink);
    const privateAppeal = await fileFromReview(page, appDb, privateWork);
    assert.ok(!('author_reason' in (await get(admin, `/api/v1/staff/moderation/appeals/${privateAppeal}`)).body.appeal));
    await page.capture('appeal-notification-without-reason-receipt');
    console.log('  #732 Thông báo / không lý do: giữ NULL trên replay');
    const privatePath = `/api/v1/works/${privateWork.work}/publication`;
    const beforePrivate = await get(page, privatePath + '/state');
    assert.equal((await post(page, privatePath + '/set-private', {
      expected_generation:beforePrivate.body.generation, command_key:crypto.randomUUID(),
    })).status, 200);
    assert.equal(sql(appDb, `SELECT state FROM work_appeals WHERE id='${privateAppeal}'`), 'closed');
    assert.equal((await get(admin, `/api/v1/staff/moderation/appeals/${privateAppeal}`)).status, 404);
    const late = await post(admin, `/api/v1/staff/moderation/appeals/${privateAppeal}/conclude`, {
      expected_decision_version:privateWork.version, verdict:'reverse', reason:'Hồ sơ đã đóng',
    });
    assert.ok([404,409].includes(late.status));
    assert.equal(eventRows(appDb, privateWork.revision).length, 1, 'private closure has no conclusion event');
    await unavailableReader(base, privateWork.work, ['[Mẫu] Chuyển riêng tư khi có hồ sơ'], {
      status:404, state:'private never-public', readers:[guest],
    });

    await stop(worker);
    worker = startWorker(null);
    const withdrawal = await submittedWork(page, base, '[Mẫu] Xóa sau thu hồi xuất bản', 'approved');
    await retireAndCheckMetrics(page, other, base, appDb, people, withdrawal.work, {
      kind:'withdrawn', admin, revision:withdrawal.revision, readerTabs:[guest, adminProduct],
    });
    await stop(worker);
    worker = startWorker('reject');

    const sessionWork = await submittedWork(page, base, '[Mẫu] Đổi phiên khi đang viết lý do');
    await awaitDelivery(appDb, sessionWork.revision, sessionWork.version);
    await page.goto(`${base}/desk?review=${sessionWork.work}`);
    const privateText = 'Lý do chưa gửi chỉ của tác giả thử nghiệm.';
    const startAppeal = `#start-appeal-${sessionWork.revision}-${sessionWork.version}`;
    await page.waitFor(`document.querySelector('${startAppeal}')`, 'author can start composing the private reason');
    await page.click(startAppeal);
    const reasonField = `#appeal-reason-${sessionWork.revision}-${sessionWork.version}`;
    await page.waitFor(`document.querySelector('${reasonField}')`, 'author reason field before session change');
    await fill(page, reasonField, privateText);
    const sessionTab = await openPage();
    await openAccount(sessionTab, base, 'active');
    assert.ok((await signOut(sessionTab, base)).includes(204), 'Identity ends the author session');
    await page.waitFor("!document.querySelector('#desk-review-content')", 'session change disposes the private reason input');
    await signIn(sessionTab, ctx, otherAddress);
    await sessionTab.waitFor(`${STANDING} === 'active'`, 'other reader signs in to the same browser');
    await page.waitFor("document.querySelector('#desk-review-content')?.innerText.includes('Không mở được tác phẩm')", 'new session receives a private 404');
    assert.equal(await page.eval(`Boolean(document.querySelector('${reasonField}')) ||
      document.body.innerText.includes(${JSON.stringify(privateText)})`), false);
    assert.equal(sql(appDb, `SELECT count(*) FROM work_appeals WHERE work_id='${sessionWork.work}'`), '0');
  } finally {
    await stop(worker);
    await stop(receiver);
  }
}
