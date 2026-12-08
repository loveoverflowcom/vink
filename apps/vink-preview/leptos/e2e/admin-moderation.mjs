// E2E verification for the remaining Vink Admin Moderation & AI configuration draft in Preview
// (PR 05 Works policy + MOD-14 emergency stop). Queues, case decisions, post-review, appeals,
// comments and history graduated to `apps/vink-admin` (#880).

export async function adminModeration(page, { check, capture = true }) {
  const baseOrigin = new URL(await page.eval('location.href')).origin;
  const externalRequests = [];
  const apiRequests = [];

  await page.send('Network.enable');
  const netListener = ({ sessionId, method, params }) => {
    if (sessionId !== page.sessionId || method !== 'Network.requestWillBeSent') return;
    const url = params.request.url;
    if (url.startsWith('data:') || url.startsWith('blob:')) return;
    const parsed = new URL(url);
    if (parsed.origin !== baseOrigin) externalRequests.push(url);
    if (parsed.pathname.startsWith('/api/')) apiRequests.push(url);
  };
  page.cdp.listeners.push(netListener);

  const openAdmin = async (scenario = 'moderation') => {
    await page.eval(`location.hash = ${JSON.stringify(`#admin/${scenario}`)}`);
    await page.waitFor(
      `document.querySelector('#specimen-scope')?.dataset.catalogId === 'admin' && document.querySelector('#specimen-scope')?.dataset.scenarioId === ${JSON.stringify(scenario)} && document.getElementById('admin')`,
      `admin/${scenario} mounted`,
    );
    await page.settle();
  };

  const setInput = async (selector, value) => {
    await page.eval(`(() => {
      const el = document.querySelector(${JSON.stringify(selector)});
      if (!el) throw new Error('missing ' + ${JSON.stringify(selector)});
      el.focus();
      const proto = el.tagName === 'TEXTAREA' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
      const setter = Object.getOwnPropertyDescriptor(proto, 'value')?.set;
      setter ? setter.call(el, ${JSON.stringify(value)}) : (el.value = ${JSON.stringify(value)});
      el.dispatchEvent(new Event('input', { bubbles: true }));
    })()`);
    await page.settle();
  };

  const completeReauth = async () => {
    await page.waitFor(`document.getElementById('reauth-dialog')?.open`, 'reauth dialog open');
    await setInput('#reauth-password', 'mat-khau-mau');
    await page.click('#reauth-password-submit');
    await page.waitFor(`document.getElementById('reauth-code') !== null`, 'reauth advances to email code');
    await setInput('#reauth-code', '042 917');
    await page.click('#reauth-code-submit');
    await page.waitFor(`!document.getElementById('reauth-dialog')?.open`, 'reauth dialog completes');
    await page.settle();
  };

  try {
    await page.viewport(1440, 900);
    await page.choose('theme', 'Sáng');
    await page.choose('scale', '100%');
    await page.choose('motion', 'Hệ thống');

    // 1. Structural & a11y sweep across remaining Moderation & AI configuration scenarios.
    for (const sc of ['moderation', 'moderation-paused']) {
      await openAdmin(sc);
      const dup = await page.eval(`(() => {
        const seen = new Set(), d = [];
        for (const el of document.querySelectorAll('[id]')) { if (seen.has(el.id)) d.push(el.id); seen.add(el.id); }
        return d;
      })()`);
      check(dup.length === 0, `admin/${sc}: no duplicate ids${dup.length ? ` (${dup.join(', ')})` : ''}`);
      const missingDesc = await page.eval(`[...document.querySelectorAll('[aria-describedby]')].flatMap(el => el.getAttribute('aria-describedby').split(' ').filter(Boolean)).filter(id => !document.getElementById(id))`);
      check(missingDesc.length === 0, `admin/${sc}: all aria-describedby resolve`);
      const singleH1 = await page.eval(`document.querySelectorAll('#adm-main h1').length`);
      check(singleH1 === 1, `admin/${sc}: exactly one H1 in main (${singleH1})`);
      check(
        await page.eval(`Boolean(document.getElementById('mod-queue-moved-notice')) && !document.getElementById('mod-list')`),
        `admin/${sc}: graduated notice shown and replaced Preview queue removed`,
      );
    }

    // 2. Works AI/Human/Hybrid policy, MOD-14 immediate emergency stop vs 5-min reauth resume, unqualified & error fallback.
    await openAdmin('moderation');
    await page.waitFor(`document.getElementById('mod-automation') !== null && document.getElementById('mod-emergency-stop') !== null`, 'moderation hub ready');
    await page.click('#adm-expire-recent');
    await page.settle();
    // MOD-14 Emergency Stop MUST succeed immediately without reauth even when > 5 min expired!
    await page.click('#mod-emergency-stop');
    await setInput('#mod-action-reason', 'Phát hiện lỗi mô hình đánh giá, dừng khẩn cấp MOD-14.');
    await page.click('#mod-action-confirm');
    await page.waitFor(`!document.getElementById('reauth-dialog')?.open && document.getElementById('mod-automation')?.textContent.includes('Đang dừng khẩn cấp (MOD-14)')`, 'AC-03: MOD-14 emergency stop runs immediately without 5-min reauth');

    // Escape closes #mod-action-dialog and restores focus to trigger button.
    await page.click('#mod-automation-resume');
    await page.waitFor(`document.getElementById('mod-action-dialog')?.open`, 'AC-04: dialog opens on resume');
    await page.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
    await page.send('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
    await page.waitFor(`!document.getElementById('mod-action-dialog')?.open`, 'AC-04: Escape closes action dialog');
    await page.settle();
    check(await page.eval(`document.activeElement?.id`) === 'mod-automation-resume', 'AC-04: Escape returns focus to trigger button');

    // Resume requires 5-min reauth when expired.
    await page.click('#mod-automation-resume');
    await setInput('#mod-action-reason', 'Đã khắc phục xong, bật lại tự động.');
    await page.click('#mod-action-confirm');
    await completeReauth();
    await page.waitFor(`document.getElementById('mod-automation')?.textContent.includes('Tự động đang bật (enabled)')`, 'AC-03: resuming MOD-14 succeeds after 5-min reauth');

    // Switching Works policy to Human works without reauth even when expired; switching to AI requires reauth.
    await page.click('#adm-expire-recent');
    await page.settle();
    await page.click('#mod-policy-group-human');
    await page.click('#mod-policy-apply');
    await setInput('#mod-action-reason', 'Tạm chuyển thủ công hoàn toàn.');
    await page.click('#mod-action-confirm');
    await page.waitFor(`!document.getElementById('reauth-dialog')?.open && document.getElementById('mod-automation')?.textContent.includes('Thủ công')`, 'AC-03: Works policy -> Human requires no 5-min reauth');

    await page.click('#mod-policy-group-ai');
    await page.click('#mod-policy-apply');
    await setInput('#mod-action-reason', 'Thử bật lại AI toàn bộ cho Works.');
    await page.click('#mod-action-confirm');
    await completeReauth();
    await page.waitFor(`document.getElementById('mod-automation')?.textContent.includes('scripted_mock') || document.getElementById('mod-automation')?.textContent.includes('Hàng chờ người duyệt')`, 'AC-03: Works policy -> AI completed after reauth');

    // Toggle evaluator_readiness -> NotConfigured (#182 / MOD-06) and simulate submit -> routes to human queue, never auto-approves.
    await page.click('#mod-sim-readiness-toggle');
    await page.waitFor(`document.getElementById('mod-automation')?.textContent.includes('Chưa đạt điều kiện')`, 'AC-03: toggled readiness to NotConfigured');
    await page.click('#mod-sim-submit');
    await page.waitFor(`document.getElementById('mod-sim-feedback')?.textContent.includes('Không tự duyệt')`, 'AC-03: unqualified AI routes work to human queue, never auto-approves');

    // Toggle back to Mock536 and simulate AI failure -> routes to human queue (`retries_exhausted`), never auto-approves.
    await page.click('#mod-sim-readiness-toggle');
    await page.waitFor(`document.getElementById('mod-automation')?.textContent.includes('scripted_mock') || document.getElementById('mod-automation')?.textContent.includes('Hàng chờ người duyệt')`, 'AC-03: toggled readiness back to Mock536');
    await page.click('#mod-sim-ai-error');
    await page.waitFor(`document.getElementById('mod-sim-feedback')?.textContent.includes('Không tự duyệt') && document.getElementById('mod-sim-feedback')?.textContent.includes('retries_exhausted')`, 'AC-03: AI failure routes work to human queue, never auto-approves');

    // 3. Responsive matrix (1440 / 390 / 320), Light/Dark, 100%/200%, Reduced Motion, 0 overflow + captures.
    await page.choose('motion', 'Giảm');
    for (const [width, theme, scale, sc] of [
      [1440, 'Sáng', '100%', 'moderation'],
      [1440, 'Tối', '100%', 'moderation-paused'],
      [390, 'Sáng', '100%', 'moderation'],
      [390, 'Tối', '200%', 'moderation-paused'],
      [320, 'Sáng', '200%', 'moderation'],
    ]) {
      await page.viewport(width, 900);
      await page.choose('theme', theme);
      await page.choose('scale', scale);
      await openAdmin(sc);
      const layout = await page.eval(`document.getElementById('adm-frame').dataset.layout`);
      if (width < 760) {
        check(layout === 'bar', `AC-04: ${width}px uses bottom bar on admin/${sc} (layout=${layout})`);
      } else {
        check(layout.startsWith('rail:'), `AC-04: ${width}px uses navigation rail on admin/${sc} (layout=${layout})`);
      }
      const overflow = await page.eval(`(() => {
        const m = document.getElementById('adm-main');
        const mr = m.getBoundingClientRect();
        const bad = [...m.querySelectorAll('*')]
          .filter(el => { const r = el.getBoundingClientRect(); return r.width > 0 && r.right > mr.right + 1; })
          .slice(0, 6)
          .map(el => el.tagName + '#' + (el.id || '') + '.' + [...el.classList].join('.') + '(+' + Math.round(el.getBoundingClientRect().right - mr.right) + 'px:' + (el.textContent || '').trim().slice(0, 28) + ')');
        return {
          doc: document.documentElement.scrollWidth - window.innerWidth,
          main: m.scrollWidth - m.clientWidth,
          bad,
        };
      })()`);
      check(
        overflow.doc <= 0 && overflow.main <= 1,
        `AC-04: no horizontal overflow at ${width}px/${theme}/${scale} on admin/${sc} (doc=${overflow.doc}, main=${overflow.main}${overflow.bad.length ? `, bad=${overflow.bad.join('; ')}` : ''})`,
      );
      if (capture) {
        await page.eval(`document.getElementById('adm-frame').scrollIntoView({block:'start'})`);
        const t = theme === 'Sáng' ? 'light' : 'dark';
        await page.capture(`admin--${sc}--${t}--${width}--text${scale.replace('%', '')}`, { fullPage: false });
      }
    }

    check(externalRequests.length === 0, `AC-04: zero external network requests (${externalRequests.join(', ')})`);
    check(apiRequests.length === 0, `AC-04: zero /api/ requests (${apiRequests.join(', ')})`);
  } finally {
    page.cdp.listeners = page.cdp.listeners.filter((l) => l !== netListener);
    await page.send('Network.disable');
    await page.choose('theme', 'Sáng');
    await page.choose('scale', '100%');
    await page.choose('motion', 'Hệ thống');
    await page.viewport(1440, 900);
  }
}
