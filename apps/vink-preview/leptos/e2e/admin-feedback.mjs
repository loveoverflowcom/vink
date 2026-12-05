// E2E verification for the Vink Admin "Phản hồi" UX draft (#835, PR 3/4 of #832).
// Lifecycle: remove this file and its hook in preview-smoke.mjs when the real Feedback UI in
// apps/vink-admin replaces the Preview draft.

const ESCALATED_WORK = 'a0000000-0000-7000-8000-000000000001';
const FEEDBACK_PRIVACY = 'a0000000-0000-7000-8000-000000000002';
const ESCALATED_NO_REASON = 'a0000000-0000-7000-8000-000000000006';
const ESCALATED_COMMENT = 'a0000000-0000-7000-8000-000000000007';

export async function adminFeedback(page, { check, capture = true }) {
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

  const openAdmin = async (scenario = 'feedback') => {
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

  const setSelect = async (selector, value) => {
    await page.eval(`(() => {
      const el = document.querySelector(${JSON.stringify(selector)});
      if (!el) throw new Error('missing ' + ${JSON.stringify(selector)});
      el.value = ${JSON.stringify(value)};
      el.dispatchEvent(new Event('change', { bubbles: true }));
    })()`);
    await page.settle();
  };

  const setCheckbox = async (selector, wanted) => {
    const now = await page.eval(`Boolean(document.querySelector(${JSON.stringify(selector)})?.checked)`);
    if (now !== wanted) {
      await page.click(selector);
      await page.settle();
    }
  };

  const pressEscape = async () => {
    await page.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
    await page.send('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
    await page.settle();
  };

  const rows = () => page.eval(`[...document.querySelectorAll('#fb-list > li')].map(li => ({ id: li.dataset.fbItem, kind: li.dataset.fbKind, status: li.dataset.fbStatus }))`);
  const dialogOpen = `document.getElementById('fb-resolve-dialog')?.open`;

  try {
    await page.viewport(1440, 900);
    await page.choose('theme', 'Sáng');
    await page.choose('scale', '100%');
    await page.choose('motion', 'Hệ thống');

    // 1. Structure sweep across every Feedback scenario.
    for (const sc of ['feedback', 'feedback-detail', 'feedback-empty', 'feedback-error', 'feedback-session-expired', 'feedback-permission-lost']) {
      await openAdmin(sc);
      const dup = await page.eval(`(() => {
        const seen = new Set(), d = [];
        for (const el of document.querySelectorAll('[id]')) { if (seen.has(el.id)) d.push(el.id); seen.add(el.id); }
        return d;
      })()`);
      check(dup.length === 0, `admin/${sc}: no duplicate ids${dup.length ? ` (${dup.join(', ')})` : ''}`);
      const missingDesc = await page.eval(`[...document.querySelectorAll('[aria-describedby]')].flatMap(el => el.getAttribute('aria-describedby').split(' ').filter(Boolean)).filter(id => !document.getElementById(id))`);
      check(missingDesc.length === 0, `admin/${sc}: all aria-describedby resolve`);
      if (!sc.endsWith('expired') && !sc.endsWith('lost')) {
        const h1 = await page.eval(`document.querySelectorAll('#adm-main h1').length`);
        check(h1 === 1, `admin/${sc}: exactly one H1 in main (${h1})`);
      }
    }

    // 2. AC-01: both lanes in one inbox, kind/status filters, open each kind, escalation reason.
    await openAdmin('feedback');
    await page.waitFor(`document.querySelectorAll('#fb-list > li').length === 5`, 'AC-01: inbox loads first page of 5');
    let r = await rows();
    check(
      r.some((x) => x.kind === 'account_privacy_tech') && r.some((x) => x.kind === 'content_work') && r.some((x) => x.kind === 'content_comment'),
      `AC-01: first page mixes account_privacy_tech, content_work and content_comment (${r.map((x) => x.kind).join(', ')})`,
    );
    for (const [chip, kind, count] of [['work', 'content_work', 2], ['comment', 'content_comment', 2], ['feedback', 'account_privacy_tech', 5]]) {
      await page.click(`#fb-kind-${chip}`);
      await page.waitFor(`document.querySelectorAll('#fb-list > li').length === ${count} && [...document.querySelectorAll('#fb-list > li')].every(li => li.dataset.fbKind === ${JSON.stringify(kind)})`, `AC-01: kind filter ${chip} shows only ${kind} (${count})`);
    }
    await page.click('#fb-kind-all');
    await page.click('#fb-status-pending');
    await page.waitFor(`document.querySelectorAll('#fb-list > li').length === 5 && [...document.querySelectorAll('#fb-list > li')].every(li => ['open', 'escalated'].includes(li.dataset.fbStatus))`, 'AC-01: pending filter shows only open/escalated');

    // Filtered empty → "Xóa bộ lọc" returns to the full inbox.
    await page.click('#fb-kind-comment');
    await page.click('#fb-status-actioned');
    await page.waitFor(`document.getElementById('fb-results')?.textContent.includes('Không có phản hồi khớp bộ lọc')`, 'AC-03: filtered empty result explains the filter');
    await page.eval(`[...document.querySelectorAll('#fb-results button')].find(b => b.textContent.includes('Xóa bộ lọc')).click()`);
    await page.waitFor(`document.querySelectorAll('#fb-list > li').length === 5 && document.getElementById('fb-kind-all')?.getAttribute('aria-pressed') === 'true'`, 'AC-03: Xóa bộ lọc restores the full inbox');

    // Open an escalated work: escalation reason is shown; the reporter's words only on detail.
    check(!(await page.eval(`document.getElementById('fb-list').textContent.includes('Thông tin bổ sung')`)), 'AC-01: list rows carry no reporter words');
    await page.click(`#fb-item-${ESCALATED_WORK}`);
    await page.waitFor(`document.getElementById('fb-escalation-reason')?.textContent.includes('Cần Staff xem thêm')`, 'AC-01: escalated work shows the escalation reason');
    check(await page.eval(`document.activeElement?.id === 'feedback-detail-heading'`), 'AC-01: opening a report focuses its H1');
    await page.click('#fb-back');
    await page.waitFor(`document.getElementById('feedback-page') && document.querySelectorAll('#fb-list > li').length === 5`, 'AC-01: back to inbox');
    await page.settle();
    check(await page.eval(`document.activeElement?.id`) === `fb-item-${ESCALATED_WORK}`, 'AC-02: back focuses the row that was opened');

    await page.click(`#fb-item-${FEEDBACK_PRIVACY}`);
    await page.waitFor(`document.getElementById('fb-details-text')?.textContent.includes('quyền riêng tư')`, 'AC-01: feedback detail shows the reporter words');
    check(!(await page.eval(`document.getElementById('fb-escalation') !== null`)), 'AC-01: account feedback has no escalation section');
    await page.eval('history.back()');
    await page.waitFor(`document.getElementById('feedback-page') !== null`, 'browser Back to inbox');

    // 3. AC-02: pending filter, two pages, open a page-2 row, record the outcome, Back keeps context.
    await page.click('#fb-status-pending');
    await page.waitFor(`document.querySelectorAll('#fb-list > li').length === 5 && document.getElementById('fb-more-btn')`, 'AC-02: pending first page with next page');
    await page.click('#fb-more-btn');
    await page.waitFor(`document.querySelectorAll('#fb-list > li').length === 6`, 'AC-02: load more appends page 2');
    const savedScroll = await page.eval(`(() => {
      const m = document.getElementById('adm-main');
      document.getElementById('fb-item-' + ${JSON.stringify(ESCALATED_NO_REASON)}).scrollIntoView({ block: 'center' });
      return m.scrollTop;
    })()`);
    check(savedScroll > 0, `AC-02: #adm-main scrolled to ${savedScroll}px`);
    await page.click(`#fb-item-${ESCALATED_NO_REASON}`);
    await page.waitFor(`document.getElementById('fb-escalation-reason')?.textContent.includes('không ghi lý do')`, 'AC-01: escalation without a reason says so');

    // Escape closes the dialog and returns focus to its trigger.
    await page.click('#fb-action-actioned');
    await page.waitFor(dialogOpen, 'AC-04: resolve dialog opens');
    await pressEscape();
    await page.waitFor(`!${dialogOpen}`, 'AC-04: Escape closes resolve dialog');
    check(await page.eval(`document.activeElement?.id`) === 'fb-action-actioned', 'AC-04: Escape returns focus to the trigger');

    // Validation stays in the dialog; a wrong decision version is a 409 shown inline.
    await page.click('#fb-action-actioned');
    await page.waitFor(dialogOpen, 'resolve dialog reopens');
    await page.click('#fb-resolve-confirm');
    await page.waitFor(`document.getElementById('fb-resolve-dialog')?.textContent.includes('Nhập lý do') && document.getElementById('fb-resolve-dialog')?.textContent.includes('Nhập phiên bản quyết định')`, 'AC-02: empty reason and decision version are refused in the dialog');
    await setInput('#fb-resolve-reason', 'Đã gỡ bản đăng lại ở Kiểm duyệt & AI.');
    await setInput('#fb-resolve-related', '9');
    await page.click('#fb-resolve-confirm');
    await page.waitFor(`document.getElementById('fb-resolve-error')?.textContent.includes('report_decision_mismatch')`, 'AC-02: unrecorded decision version → 409 inline, dialog stays open');
    check(await page.eval(dialogOpen), 'AC-02: dialog still open after a fixable refusal');

    // Double press while sending records one outcome.
    await setInput('#fb-resolve-related', '4');
    // The modal dialog makes the fixture bar inert to pointer input; toggle the Preview control directly.
    await page.eval(`(() => { const el = document.getElementById('adm-hold'); if (!el.checked) el.click(); })()`);
    await page.settle();
    await page.click('#fb-resolve-confirm');
    await page.click('#fb-resolve-confirm');
    await page.settle();
    check(
      await page.eval(`document.getElementById('adm-release-oldest') !== null && document.getElementById('adm-release-newest') === null`),
      'AC-02: two presses while sending queue exactly one write',
    );
    check(await page.eval(`document.getElementById('fb-resolve-confirm')?.getAttribute('aria-busy') === 'true' || document.getElementById('fb-resolve-confirm')?.getAttribute('aria-disabled') === 'true'`), 'AC-02: confirm shows pending while sending');
    await page.click('#fb-dialog-release-held');
    await page.settle();
    await setCheckbox('#adm-hold', false);
    await page.waitFor(`!${dialogOpen} && document.getElementById('fb-resolution')?.textContent.includes('Đã xử lý')`, 'AC-02: outcome recorded and shown on detail');
    const detail = await page.eval(`({ res: document.getElementById('fb-resolution').textContent, hist: document.querySelectorAll('#fb-history-list > li').length, notice: document.getElementById('fb-notice')?.textContent || '' })`);
    check(detail.res.includes('v4') && detail.hist === 2, `AC-02: one resolution with decision v4 appended to history (${detail.hist} entries)`);
    check(detail.notice.includes('Đã ghi nhận'), 'AC-02: success notice next to the action');

    await page.eval('history.back()');
    await page.waitFor(`document.getElementById('feedback-page') && document.querySelectorAll('#fb-list > li').length === 6`, 'AC-02: Back keeps both loaded pages');
    await page.settle();
    const restored = await page.eval(`({
      scrollTop: document.getElementById('adm-main').scrollTop,
      activeId: document.activeElement?.id || null,
      pending: document.getElementById('fb-status-pending')?.getAttribute('aria-pressed'),
      status: document.querySelector('[data-fb-item=${JSON.stringify(ESCALATED_NO_REASON)}]')?.dataset.fbStatus,
    })`);
    check(restored.pending === 'true', 'AC-02: Back keeps the status filter');
    check(restored.status === 'actioned', `AC-02: list row shows the same outcome as detail (${restored.status})`);
    check(
      Math.abs(restored.scrollTop - savedScroll) <= 2 && restored.activeId === `fb-item-${ESCALATED_NO_REASON}`,
      `AC-02: Back restores scrollTop (${restored.scrollTop} vs ${savedScroll}) and focus (${restored.activeId})`,
    );

    // 4. AC-03: another Admin resolved it first → 409 locks decisions → Đọc lại shows the new state.
    await openAdmin('feedback-detail');
    await page.waitFor(`document.getElementById('fb-action-dismissed') !== null`, 'feedback-detail opens a pending escalated work');
    await page.click('#fb-sim-other');
    await page.waitFor(`document.getElementById('fb-notice')?.textContent.includes('[Mẫu]')`, 'AC-03: background resolution recorded');
    await page.click('#fb-action-dismissed');
    await page.waitFor(dialogOpen, 'dismiss dialog opens');
    await setInput('#fb-resolve-reason', 'Không đủ căn cứ.');
    await page.click('#fb-resolve-confirm');
    await page.waitFor(`!${dialogOpen} && document.getElementById('fb-stale-notice')?.textContent.includes('409')`, 'AC-03: stale write → dialog closes, 409 lock notice');
    check(
      await page.eval(`document.getElementById('fb-action-actioned')?.getAttribute('aria-disabled') === 'true' && document.getElementById('fb-action-dismissed')?.getAttribute('aria-disabled') === 'true'`),
      'AC-03: decision buttons locked until Đọc lại',
    );
    await page.click('#fb-stale-notice button');
    await page.waitFor(`!document.getElementById('fb-stale-notice')?.textContent.trim() && document.getElementById('fb-resolution')?.textContent.includes('Admin khác (mẫu)')`, 'AC-03: Đọc lại shows who resolved it and the new state');

    // Lost reply while writing → uncertain, reconcile by reading, never replayed.
    await openAdmin('feedback');
    await page.waitFor(`document.getElementById('fb-item-${ESCALATED_COMMENT}') !== null`, 'wait comment report');
    await page.click(`#fb-item-${ESCALATED_COMMENT}`);
    await page.waitFor(`document.getElementById('fb-action-dismissed') !== null`, 'comment report opened');
    await setSelect('#adm-plan', 'disconnect');
    await page.click('#fb-action-dismissed');
    await page.waitFor(dialogOpen, 'dismiss dialog opens');
    await setInput('#fb-resolve-reason', 'Nhận xét không vi phạm.');
    await page.click('#fb-resolve-confirm');
    await page.waitFor(`!${dialogOpen} && document.getElementById('fb-notice')?.textContent.includes('chưa rõ')`, 'AC-03: lost write reply is uncertain');
    check(!(await page.eval(`[...document.querySelectorAll('#fb-notice button')].some(b => /Gửi lại/.test(b.textContent))`)), 'AC-03: no blind resend offered');
    await page.eval(`document.querySelector('#fb-notice button').click()`);
    await page.waitFor(`document.getElementById('fb-resolution')?.textContent.includes('Đã bỏ qua') && !document.getElementById('fb-notice')?.textContent.includes('chưa rõ')`, 'AC-03: reconcile read shows the write that did land, once');
    check(await page.eval(`document.querySelectorAll('#fb-history-list > li').length === 2`), 'AC-03: the uncertain write is recorded exactly once');

    // Empty, retryable error, expired session, lost permission.
    await openAdmin('feedback-empty');
    await page.waitFor(`document.getElementById('fb-results')?.textContent.includes('Hộp phản hồi đang trống')`, 'AC-03: empty inbox');
    await openAdmin('feedback-error');
    await page.waitFor(`[...document.querySelectorAll('#fb-results button')].some(b => b.textContent.includes('Thử lại'))`, 'AC-03: first read error offers Thử lại');
    await page.eval(`[...document.querySelectorAll('#fb-results button')].find(b => b.textContent.includes('Thử lại')).click()`);
    await page.waitFor(`document.querySelectorAll('#fb-list > li').length === 5`, 'AC-03: Thử lại loads the inbox');
    await openAdmin('feedback-session-expired');
    await page.waitFor(`document.getElementById('adm-gate-expired') !== null`, 'AC-03: expired session gate');
    check(await page.eval(`document.querySelectorAll('#fb-list > li').length === 0`), 'AC-03: expired session shows no reports');
    await openAdmin('feedback-permission-lost');
    await page.waitFor(`document.getElementById('adm-gate-lost') !== null`, 'AC-03: permission lost gate');
    check(await page.eval(`document.querySelectorAll('#fb-list > li').length === 0`), 'AC-03: lost permission shows no reports');

    // 5. AC-04: wide/narrow, light/dark, 100%/200%, reduced motion, no horizontal overflow.
    await page.choose('motion', 'Giảm');
    for (const [width, theme, scale, sc] of [
      [1440, 'Sáng', '100%', 'feedback'],
      [1440, 'Tối', '100%', 'feedback-detail'],
      [390, 'Sáng', '100%', 'feedback'],
      [390, 'Tối', '200%', 'feedback-detail'],
      [320, 'Sáng', '200%', 'feedback'],
      [320, 'Tối', '200%', 'feedback-detail'],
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
          .map(el => el.tagName + '#' + (el.id || '') + '.' + [...el.classList].join('.') + '(+' + Math.round(el.getBoundingClientRect().right - mr.right) + 'px)');
        return { doc: document.documentElement.scrollWidth - window.innerWidth, main: m.scrollWidth - m.clientWidth, bad };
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
    await setCheckbox('#adm-hold', false).catch(() => {});
    await page.choose('theme', 'Sáng');
    await page.choose('scale', '100%');
    await page.choose('motion', 'Hệ thống');
    await page.viewport(1440, 900);
  }
}
