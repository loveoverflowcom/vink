// E2E verification for Vink Admin Moderation & AI UX draft (#834, PR 2/4 of #832).
// Lifecycle: remove this file and its hook in preview-smoke.mjs when real Moderation & AI UI
// replaces the Preview draft.

const WORK_002 = '0192f400-0000-7000-8000-000000000020';
const WORK_004_RECUSED = '0192f400-0000-7000-8000-000000000040';
const WORK_005_PRIVATE = '0192f400-0000-7000-8000-000000000050';
const WORK_007_AI_REAL = '0192f400-0000-7000-8000-000000000070';
const COMMENT_REMOVED = '0192f3a1-0000-7000-8000-000000000013';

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

    // 1. Structural & a11y sweep across all Moderation & AI scenarios.
    for (const sc of [
      'moderation',
      'moderation-paused',
      'moderation-work',
      'moderation-appeal',
      'moderation-comment',
    ]) {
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
    }

    // 2. AC-01 / AC-04: Filter, search, pagination and Back restoration (scrollTop + focus).
    await openAdmin('moderation');
    await page.waitFor(`document.querySelectorAll('#mod-list > li').length === 5`, 'AC-01: moderation queue loads first page of 5');
    await page.click('#mod-filter-comments');
    await page.waitFor(`document.querySelectorAll('#mod-list > li').length >= 1 && [...document.querySelectorAll('.vkp-adm-mod-kind')].every(e => e.textContent.trim() === 'Nhận xét')`, 'AC-01: comment filter shows only comments');
    await page.click('#mod-filter-appeals');
    await page.waitFor(`document.querySelectorAll('#mod-list > li').length === 2`, 'AC-01: appeal filter shows 2 appeals');
    await page.click('#mod-filter-all');
    await page.waitFor(`document.querySelectorAll('#mod-list > li').length === 5`, 'AC-01: all filter restores first page');
    await page.click('#mod-more-btn');
    await page.waitFor(`document.querySelectorAll('#mod-list > li').length === 10`, 'AC-01: load more appends second page');

    // Scroll #adm-main so a page-2 row is centered, record the real scrollTop, then open it.
    const row2Key = 'work-' + WORK_007_AI_REAL;
    const savedScroll = await page.eval(`(() => {
      const m = document.getElementById('adm-main');
      const link = document.getElementById('mod-item-' + ${JSON.stringify(row2Key)});
      link.scrollIntoView({ block: 'center' });
      return m.scrollTop;
    })()`);
    check(savedScroll > 0, `AC-01: #adm-main scrolled to ${savedScroll}px`);
    await page.click(`#mod-item-${row2Key}`);
    await page.waitFor(`document.getElementById('work-history-list') !== null`, 'AC-01: opened item from page 2');
    // Check ai_real provenance on work-007.
    const w7Hist = await page.eval(`document.getElementById('work-history-list').textContent`);
    check(w7Hist.includes('AI đánh giá') && w7Hist.includes('evaluation-model-v1'), 'AC-01: ai_real event shows AI đánh giá + evaluator_model');

    await page.eval('history.back()');
    await page.waitFor(`document.getElementById('moderation-page') && document.querySelectorAll('#mod-list > li').length === 10`, 'AC-01: browser Back restores 2 loaded pages');
    await page.settle();
    const restored = await page.eval(`({
      scrollTop: document.getElementById('adm-main').scrollTop,
      activeId: document.activeElement?.id || null,
    })`);
    check(
      Math.abs(restored.scrollTop - savedScroll) <= 2 && restored.activeId === `mod-item-${row2Key}`,
      `AC-01: Back restores scrollTop (${restored.scrollTop} vs ${savedScroll}) and focus (${restored.activeId})`,
    );

    // Search test inside queue.
    await setInput('#mod-q', 'Sóng vỗ bờ');
    await page.click('#mod-search-submit');
    await page.waitFor(`document.querySelectorAll('#mod-list > li').length >= 1 && document.getElementById('mod-list')?.textContent.includes('Sóng vỗ bờ')`, 'AC-01: queue search matches title');

    // 3. AC-01: Work detail multi-revision history (ai_mock vs legacy), MOD-15 masking, notes, stale 409 lock + Escape focus return.
    await openAdmin('moderation-work');
    await page.waitFor(`document.getElementById('work-snapshot-body')?.textContent.includes('Thiên Mụ')`, 'AC-01: open case r3 body visible');
    await page.click('#work-rev-tab-r2');
    await page.waitFor(`!document.getElementById('work-snapshot-body') && document.getElementById('work-snapshot')?.textContent.includes('MOD-15')`, 'AC-01: settled rejected r2 body masked per MOD-15');
    await page.click('#work-rev-tab-r1');
    await page.waitFor(`document.getElementById('work-snapshot-body')?.textContent.includes('cầu Tràng Tiền')`, 'AC-01: active public r1 body visible');

    const r1Hist = await page.eval(`document.querySelector('#work-history-list [data-revision="r1"]').textContent`);
    const r2Hist = await page.eval(`document.querySelector('#work-history-list [data-revision="r2"]').textContent`);
    check(r1Hist.includes('Mock bootstrap #536 (không phải AI thật)') && !r1Hist.includes('AI đánh giá'), 'AC-01: mock_#536 event labeled non-real mock, not real AI');
    check(r2Hist.includes('AI đánh giá') && r2Hist.includes('Thiếu bằng chứng cũ'), 'AC-01: r2 preserves both ai_real and missing_legacy_evidence');

    // Escape closes #mod-action-dialog and restores focus to trigger button.
    await page.click('#work-case-reject');
    await page.waitFor(`document.getElementById('mod-action-dialog')?.open`, 'AC-04: dialog opens on reject');
    await page.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
    await page.send('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
    await page.waitFor(`!document.getElementById('mod-action-dialog')?.open`, 'AC-04: Escape closes action dialog');
    await page.settle();
    check(await page.eval(`document.activeElement?.id`) === 'work-case-reject', 'AC-04: Escape returns focus to trigger button');

    // Stale version conflict (`409`) -> lock decisions -> Đọc lại unlocks.
    await page.click('#work-sim-bump');
    await page.waitFor(`document.getElementById('work-action-notice')?.textContent.includes('[Mẫu]')`, 'AC-01: background bump recorded');
    await page.click('#work-case-claim');
    await page.waitFor(`document.getElementById('work-stale-notice')?.textContent.includes('409')`, 'AC-01: stale version triggers 409 lock banner');
    check(
      await page.eval(`document.getElementById('work-case-claim')?.getAttribute('aria-disabled') === 'true' && document.getElementById('work-case-approve')?.getAttribute('aria-disabled') === 'true'`),
      'AC-01: decision buttons locked until Đọc lại',
    );
    await page.click('#work-stale-notice button');
    await page.waitFor(`!document.getElementById('work-stale-notice')?.textContent.trim() && document.getElementById('work-case-claim')?.getAttribute('aria-disabled') !== 'true'`, 'AC-01: Đọc lại unlocks work actions with fresh version');

    // Also test internal note + claim + conclude flow on work-001.
    await setInput('#work-note-input', 'Đã rà soát lại đoạn kết r3 với bản r1.');
    await page.click('#work-note-submit');
    await page.waitFor(`document.getElementById('work-case-notes')?.textContent.includes('r1')`, 'AC-01: internal note saved');

    // Check private MOD-15 work (work-005) and self-recused MOD-12 work (work-004).
    await openAdmin('moderation');
    await page.waitFor(`document.getElementById('mod-item-work-${WORK_005_PRIVATE}') !== null`, 'wait work-005 item');
    await page.click(`#mod-item-work-${WORK_005_PRIVATE}`);
    await page.waitFor(`document.getElementById('work-history-list') !== null && !document.getElementById('work-snapshot-body') && document.getElementById('work-snapshot').textContent.includes('MOD-15')`, 'AC-01: private work masks body per MOD-15');
    await page.click('#work-back');
    await page.waitFor(`document.getElementById('mod-item-work-${WORK_004_RECUSED}') !== null`, 'wait work-004 item');
    await page.click(`#mod-item-work-${WORK_004_RECUSED}`);
    await page.waitFor(`document.getElementById('work-history-list') !== null && document.getElementById('work-case-claim')?.getAttribute('aria-disabled') === 'true'`, 'AC-01: self-recused MOD-12 work disables actions');

    // 4. AC-01: Admin concludes Appeal with 5-min reauth & updates pointer.
    await openAdmin('moderation-appeal');
    await page.click('#adm-expire-recent');
    await page.settle();
    await page.click('#appeal-reverse');
    await setInput('#mod-action-reason', 'Xác minh trích dẫn Truyện Kiều hợp lệ, đảo quyết định.');
    await page.click('#mod-action-confirm');
    await completeReauth();
    await page.waitFor(`document.getElementById('appeal-status')?.textContent.includes('Đã đảo quyết định')`, 'AC-01: appeal reverse concluded after reauth');
    check(
      await page.eval(`document.getElementById('appeal-status')?.textContent.includes('v3')`),
      'AC-01: appeal reverse increments resulting_decision_version',
    );
    await page.click('#appeal-goto-work');
    await page.waitFor(`document.getElementById('work-facts')?.textContent.includes('r1 (qđ v3)')`, 'AC-01: work public_revision_id updated after appeal reverse');

    // 5. AC-02: Post-review Work unpublish & Comment hide -> OP-03 A restore & removed_by_author refusal.
    await openAdmin('moderation');
    await page.waitFor(`document.getElementById('mod-item-work-${WORK_002}') !== null`, 'wait work-002 item');
    await page.click(`#mod-item-work-${WORK_002}`);
    await page.waitFor(`document.getElementById('work-unpublish-btn') !== null`, 'AC-02: opened public work-002');
    await page.click('#work-unpublish-btn');
    await setInput('#mod-action-reason', 'Hậu kiểm rút hiển thị công khai để rà bản quyền.');
    await page.click('#mod-action-confirm');
    await page.waitFor(`!document.getElementById('mod-action-dialog')?.open && document.getElementById('work-facts')?.textContent.includes('Không có bản đang công khai')`, 'AC-02: post-review unpublish clears public pointer');
    check(
      await page.eval(`document.getElementById('work-history-list')?.textContent.includes('Đã rút khỏi hiển thị công khai')`),
      'AC-02: work history records unpublish + publicly_withdrawn',
    );

    // Comment post-review hide -> restore (OP-03 A / VDR-MODERATION-COMMENT-RESTORE@r1).
    await openAdmin('moderation-comment');
    await page.click('#comment-hide');
    await setInput('#mod-action-reason', 'Hậu kiểm ẩn tạm thời do có từ ngữ công kích.');
    await page.click('#mod-action-confirm');
    await page.waitFor(`document.getElementById('comment-status')?.textContent.includes('Đã ẩn') && document.getElementById('comment-restore') !== null`, 'AC-02: approved comment hidden post-review; Admin restore button available (OP-03 A)');
    await page.click('#comment-restore');
    await setInput('#mod-action-reason', 'Xem xét lại ngữ cảnh văn học, khôi phục nhận xét theo OP-03 A.');
    await page.click('#mod-action-confirm');
    await page.waitFor(`document.getElementById('comment-status')?.textContent.includes('Đã duyệt')`, 'AC-02: OP-03 A restore brings comment back to Approved');
    const cHist = await page.eval(`document.getElementById('comment-history-list')?.textContent || ''`);
    check(cHist.includes('hide') && cHist.includes('restore'), 'AC-02: append-only comment history retains both hide and restore events');

    // Author-removed comment refuses restore cleanly.
    await openAdmin('moderation');
    await page.click('#mod-filter-comments');
    await page.waitFor(`document.getElementById('mod-item-comment-${COMMENT_REMOVED}') !== null`, 'wait removed comment item');
    await page.click(`#mod-item-comment-${COMMENT_REMOVED}`);
    await page.waitFor(`document.getElementById('comment-op03-removed-notice') !== null && !document.getElementById('comment-restore')`, 'AC-02: author-removed comment refuses restore under OP-03 A');

    // 6. AC-03: Works AI/Human/Hybrid policy, MOD-14 immediate emergency stop vs 5-min reauth resume, unqualified & error fallback.
    await page.click('#comment-back');
    await page.waitFor(`document.getElementById('moderation-page') !== null`, 'return to moderation hub');
    await page.click('#adm-reset');
    await page.waitFor(`document.getElementById('mod-automation') !== null && document.getElementById('mod-emergency-stop') !== null`, 'reset moderation hub');
    await page.click('#adm-expire-recent');
    await page.settle();
    // MOD-14 Emergency Stop MUST succeed immediately without reauth even when > 5 min expired!
    await page.click('#mod-emergency-stop');
    await setInput('#mod-action-reason', 'Phát hiện lỗi mô hình đánh giá, dừng khẩn cấp MOD-14.');
    await page.click('#mod-action-confirm');
    await page.waitFor(`!document.getElementById('reauth-dialog')?.open && document.getElementById('mod-automation')?.textContent.includes('Đang dừng khẩn cấp (MOD-14)')`, 'AC-03: MOD-14 emergency stop runs immediately without 5-min reauth');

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
    await page.waitFor(`document.getElementById('mod-sim-feedback')?.textContent.includes('Không tự duyệt') && document.getElementById('mod-sim-feedback')?.textContent.includes('hết lượt thử lại')`, 'AC-03: AI failure routes work to human queue, never auto-approves');

    // 7. AC-04: Responsive matrix (1440 / 390 / 320), Light/Dark, 100%/200%, Reduced Motion, 0 overflow + captures.
    await page.choose('motion', 'Giảm');
    for (const [width, theme, scale, sc] of [
      [1440, 'Sáng', '100%', 'moderation-appeal'],
      [1440, 'Sáng', '100%', 'moderation'],
      [1440, 'Tối', '100%', 'moderation-paused'],
      [390, 'Sáng', '100%', 'moderation'],
      [390, 'Tối', '200%', 'moderation-work'],
      [320, 'Sáng', '200%', 'moderation'],
      [320, 'Tối', '200%', 'moderation-work'],
      [320, 'Sáng', '200%', 'moderation-comment'],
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
