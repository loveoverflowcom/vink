// #1521 uses the real App and per-scenario scratch databases. Google runs
// against the repository's loopback issuer only. No credential enters a report.
import { createHmac } from 'node:crypto';
import { EDITOR_READY, HYDRATED, q, fill, signOut } from './auth-smoke.mjs';
import { holdAnswer, captureRequest } from './auth-browser-network.mjs';
import { authorFixtureSql } from './author-fixtures.mjs';
import { holdEditorDebounce } from './editor-autosave.mjs';
import { saveDraft, chooseAudience, sendToReview } from './editor-panel.mjs';

const id = '00000000-1519-4000-8000-000000000001';
const source = '/sketches/' + id + '/net-thu';
const detail = '/api/v1/sketches/' + id;
const target = '/desk/new?sketch=' + id;
const panel = '.vk-writing-prompt';

async function start(page, base, viaIndex = false) {
  if (viaIndex) {
    await page.goto(base + '/sketches');
    await page.waitFor(`${HYDRATED} && ${q('#sketch-filter')}`, 'Nét index before sign-in');
    await page.click('#sketch-filter');
    const choice = '.vk-sketch-choice[href="/sketches?tag=' + encodeURIComponent('thẻ-thử') + '"]';
    await page.waitFor(q(choice), 'public tag in the filter sheet');
    await page.click(choice);
    const row = '.vk-sketch-entry a[href="' + source + '"]';
    await page.waitFor(`new URLSearchParams(location.search).get('tag') === 'thẻ-thử' &&
      document.activeElement.id === 'sketch-results' && ${q(row)}`, 'filtered results ready for writing');
    await page.click(row);
  } else {
    await page.goto(base + source);
  }
  await page.waitFor(`${HYDRATED} && location.pathname === ${JSON.stringify(source)} &&
    ${q('.vk-sketch-ending a')}`, 'Nét before writing');
  await page.click('.vk-sketch-ending a');
}

// Isolated tab and cookie. No storage is required for a direct link.
export async function writingTab(page, base, check, cookieName) {
  const {identifier} = await page.send('Page.addScriptToEvaluateOnNewDocument', {
    source: `for (const key of ['localStorage', 'sessionStorage'])
      Object.defineProperty(window, key, {get() {throw new DOMException('blocked', 'SecurityError')}})`
  });
  try {
    await page.goto(base + target);
    await writingReady(page, check, 'new tab with blocked storage');
    await writingBack(page, check);
    await page.send('Network.deleteCookies', {name:cookieName, url:base});
    await page.click('.vk-sketch-ending a');
    await page.waitFor(q('#desk-sign-in'), 'expired cookie requires sign in');
    check(await page.eval(`!${EDITOR_READY} && !${q(panel)}`), '#1521 stale reader session cannot enter editor');
  } finally {
    await page.send('Page.removeScriptToEvaluateOnNewDocument', {identifier});
  }
}

export async function guestWriting(page, base, check, { viaIndex = false } = {}) {
  await start(page, base, viaIndex);
  await page.waitFor(q('#desk-sign-in'), 'guest sign-in before editing');
  check(await page.eval(`!${EDITOR_READY} && !${q(panel)} && location.pathname + location.search === ${JSON.stringify(target)}`),
    '#1521 guest cannot type before login');
  await page.click('#desk-sign-in');
  await page.waitFor(`location.pathname === '/me' &&
    new URLSearchParams(location.search).get('next') === ${JSON.stringify(target)} && ${q('#password-login')}`,
    '#1521 guest arrives with the exact writing target');
}

export async function writingReady(page, check, via) {
  await page.waitFor(`${EDITOR_READY} && ${q(panel + ' a')}`, 'writing prompt via ' + via);
  check(await page.body() === '' && await page.eval(`
    location.pathname + location.search === ${JSON.stringify(target)} &&
    ${q(panel + ' p')}.textContent === 'Viết một dòng mới.' &&
    ${q(panel + ' a')}.pathname === ${JSON.stringify(source)} &&
    ${q('#back-to-desk')}.pathname === ${JSON.stringify(source)}`),
    '#1521 empty document, public prompt and source via ' + via);
}

export async function writingBack(page, check, history = false) {
  if (history) await page.eval('history.back()');
  else await page.click('#back-to-desk');
  await page.waitFor(`location.pathname === ${JSON.stringify(source)} && ${q('#sketch-title')}`, 'back to originating Nét');
  check(true, '#1521 back to the same public sketch via ' + (history ? 'browser history' : 'toolbar'));
}

export async function writingSession(page, base, check, oldId) {
  const count = () => authorFixtureSql('SELECT count(*) FROM working_drafts');
  const before = count(), old = await page.draft(oldId);
  const created = captureRequest(page, 'POST', '/api/v1/drafts');
  await start(page, base);
  await writingReady(page, check, 'signed-in reader');
  await page.eval(`${q(panel + ' summary')}.focus()`);
  await page.key('Enter');
  check(await page.eval(`!${q(panel)}.open && !!${EDITOR_READY}`), '#1521 keyboard collapse');
  await page.key('Enter');
  await page.waitFor(q(panel + '[open]'), 'keyboard reopen');
  const {nodes} = await page.send('Accessibility.getFullAXTree');
  check(nodes.some(n=>n.name?.value === 'Đề bài' && n.properties?.some(p=>p.name==='expanded' && p.value.value)) &&
    nodes.some(n=>n.role?.value==='link' && n.name?.value.startsWith('Từ Nét')),
    '#1521 accessible, expanded disclosure and named source link');
  await page.viewport(320);
  for (const theme of ['light', 'dark']) {
    await page.eval(`document.documentElement.dataset.theme = '${theme}';
      document.documentElement.dataset.text = '200';
      document.fonts.ready.then(() => Promise.allSettled(document.getAnimations()
        .filter(a=>a.effect?.getTiming().iterations !== Infinity).map(a=>a.finished)))`);
    await page.capture('sketch-writing-' + theme, {target:panel, textScale:200, textScaleLane:'dom-override-geometry-only'});
    const geometry = await page.eval(`({
      width: document.documentElement.scrollWidth, viewport: innerWidth,
      size: getComputedStyle(document.documentElement).fontSize,
      targets: [...document.querySelectorAll('.vk-writing-prompt :is(summary,a)')].map(e => {
        const {left,right,width,height}=e.getBoundingClientRect();
        return {left,right,width,height};
      })
    })`);
    check(geometry.size === '32px' && geometry.width <= geometry.viewport && geometry.targets.length === 2 &&
      geometry.targets.every(r=>r.left>=0 && r.right<=geometry.viewport+0.5 && r.height>=48 && r.width>=48),
      '#1521 320px/200% prompt targets ' + theme + ' ' + JSON.stringify(geometry));
  }
  await page.viewport(1280);
  await page.eval("delete document.documentElement.dataset.text");
  await writingBack(page, check);
  check(count() === before && !created.count(), '#1521 no new draft on open or exit');
  created.close();

  for (const query of ['?sketch=bad', '?text=UNTRUSTED', '?sketch=' + id + '&text=UNTRUSTED']) {
    const hits = captureRequest(page, 'GET', detail);
    await page.goto(base + '/desk/new' + query);
    await page.waitFor(EDITOR_READY, 'invalid source still opens editor');
    check(!hits.count() && await page.eval(`!${q(panel)} && !document.body.textContent.includes('UNTRUSTED')`),
      '#1521 bad id or text ignored');
    hits.close();
  }

  const withdrawn = id.slice(0, -1) + '2';
  authorFixtureSql(`UPDATE sketch_publications SET withdrawn_at=now() WHERE sketch_id='${withdrawn}'`);
  for (const drop of [false, true]) {
    const key = drop ? id : withdrawn;
    const answer = await holdAnswer(page, 'GET', '/api/v1/sketches/' + key);
    await page.goto(base + '/desk/new?sketch=' + key);
    await page.waitFor(EDITOR_READY, 'editor need not wait on public read');
    check(await answer.held() === (drop ? 200 : 404), '#1521 real response before network failure or withdrawn');
    await answer.finish(drop, true);
    check(await page.eval(`!${q(panel)} && !!${EDITOR_READY} && ${q('#back-to-desk')}.pathname === '/desk'`),
      '#1521 no panel after ' + (drop ? 'network loss' : 'withdrawal'));
  }

  const late = await holdAnswer(page, 'GET', detail);
  await page.goto(base + target);
  await page.waitFor(EDITOR_READY, 'editor ready before valid public reply');
  check(await late.held() === 200 && count() === before, '#1521 real draft count unchanged before typing');
  const text = '# Dòng thử mới\n\nTôi gõ chữ Việt.';
  await holdEditorDebounce(page);
  await page.typeInBody(text);
  await page.eval(`void (window.__writingBody = ${EDITOR_READY})`);
  await late.finish(false, true);
  await page.waitFor(q(panel + ' a'), 'late prompt rendered');
  check(await page.eval(`window.__writingBody === ${EDITOR_READY}`) && await page.body() === text,
    '#1521 late prompt preserves the editor node and typed text');
  await page.click(panel + ' a');
  await page.waitFor("document.querySelector('[data-testid=leave-editor]')?.open", 'unsaved source link guard');
  await page.click('#leave-close');
  await saveDraft(page);
  await page.waitStatus('saved');
  await page.eval('window.__restoreEditorClock?.()');
  const work = await page.eval("location.pathname.split('/').pop()");
  check(work !== oldId && (await page.draft(work)).document.source === text &&
    JSON.stringify(old) === JSON.stringify(await page.draft(oldId)) && await page.eval(`!!${q(panel)}`),
    '#1521 exact new draft with no prompt; previous draft unchanged after first ACK');
  await chooseAudience(page, 'public');
  await sendToReview(page);
  await page.waitFor("location.pathname === '/desk'", 'synthetic submission acknowledged');
  check(authorFixtureSql(`SELECT document->>'source' FROM revisions WHERE work_id='${work}'`) === text,
    '#1521 submitted snapshot contains the exact authored text');
  await page.goto(base + '/desk/' + work);
  await page.waitFor(EDITOR_READY, 'reopen the saved draft');
  check(await page.eval(`!${q(panel)}`) && await page.body() === text, '#1521 no durable sketch association');
}

// #1452/#1453 have no Web challenge form yet. Exercise the pending cookie,
// real TOTP exchange and tab's session readback. This is API evidence only.
export async function writingFactor(page, base, check, email, password) {
  const post = async (path, body, status) => {
    const result = await page.eval(`fetch('/api/v1/auth/two-factor/${path}', {
      method:'POST', headers:{'Content-Type':'application/json'},
      body: JSON.stringify(${JSON.stringify(body)})
    }).then(async r => r.status === ${status} ? (await r.json()).key ?? true : false)`);
    if (!result) throw new Error('unexpected second-factor response at ' + path);
    return result;
  };
  const key = await post('setup', {password}, 200);
  const code = offset => {
    // Base32 secret only lives in this disposable scenario.
    const bits = [...key].map(c => 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567'.indexOf(c)
      .toString(2).padStart(5,'0')).join('');
    const secret = Buffer.from(bits.match(/.{8}/g).map(b => parseInt(b, 2)));
    const step = Buffer.alloc(8);
    step.writeBigUInt64BE(BigInt(Math.floor(Date.now() / 30_000) + offset));
    const mac = createHmac('sha1', secret).update(step).digest();
    return String((mac.readUInt32BE(mac.at(-1) & 15) & 0x7fffffff) % 1_000_000).padStart(6, '0');
  };
  while (Date.now() % 30_000 > 27_000) await new Promise(resolve => setTimeout(resolve, 100));
  await post('setup/confirm', {code:code(-1)}, 200);
  await signOut(page, base);
  await guestWriting(page, base, check);
  await fill(page, '#password-login-email', email);
  await fill(page, '#password-login-password', password);
  const pending = await holdAnswer(page, 'POST', '/api/v1/auth/login');
  await page.click('#password-login-submit');
  check(await pending.held() === 202, '#1521 first factor grants no session');
  await pending.finish(false, true);
  check(await page.eval(`(async () => !${EDITOR_READY} && location.pathname === '/me' &&
    new URLSearchParams(location.search).get('next') === ${JSON.stringify(target)} &&
    (await fetch('/api/v1/auth/session').then(r=>r.json())).state === 'anonymous')()`),
    '#1521 target retained until second factor');
  await post('sign-in/complete', {method:'totp',code:code(0)}, 200);
  await page.eval("window.dispatchEvent(new Event('focus'))");
  await writingReady(page, check, 'real TOTP via API and session refresh (no Web form)');
}
