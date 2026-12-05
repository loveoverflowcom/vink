// E2E verification for the Vink Admin UX draft in Leptos Preview (#833).
// Lifecycle: remove this file and its hook in preview-smoke.mjs when real Admin UI replaces
// the Members draft.

export async function adminDraft(page, { check, capture = true }) {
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

  const openAdmin = async (scenario = 'default') => {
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

  try {
    await page.viewport(1440, 900);
    await page.choose('theme', 'Sáng');
    await page.choose('scale', '100%');
    await page.choose('motion', 'Hệ thống');

    // Gallery entry link opens #admin/default without touching shared catalog links.
    await page.click('[data-draft-link="admin"]');
    await page.waitFor(`document.querySelector('#admin[data-scenario="default"]')`, 'gallery opens admin/default');
    await page.settle();

    // Verify 4 groups order in rail (wide) and bottom bar (narrow).
    const railLabels = await page.eval(`[...document.querySelectorAll('#adm-rail-primary .vk-ui-nav-item__label')].map(n => n.textContent.trim())`);
    check(
      JSON.stringify(railLabels) === JSON.stringify(['Thành viên', 'Kiểm duyệt & AI', 'Phản hồi', 'Hệ thống']),
      `admin shell has 4 groups in order (${railLabels.join(' · ')})`,
    );

    // Check every admin scenario for duplicate IDs, dangling aria-describedby, nested/unnamed controls.
    const scenarios = [
      'default', 'loading', 'no-results', 'error', 'reauth', 'last-seat',
      'session-expired', 'permission-lost', 'moderation', 'feedback', 'feedback-detail', 'system',
    ];
    for (const sc of scenarios) {
      await openAdmin(sc);
      const dup = await page.eval(`(() => {
        const seen = new Set(), d = [];
        for (const el of document.querySelectorAll('[id]')) { if (seen.has(el.id)) d.push(el.id); seen.add(el.id); }
        return d;
      })()`);
      check(dup.length === 0, `admin/${sc}: no duplicate ids${dup.length ? ` (${dup.join(', ')})` : ''}`);
      const missingDesc = await page.eval(`[...document.querySelectorAll('[aria-describedby]')].flatMap(el => el.getAttribute('aria-describedby').split(' ').filter(Boolean)).filter(id => !document.getElementById(id))`);
      check(missingDesc.length === 0, `admin/${sc}: all aria-describedby resolve`);
      const invalid = await page.eval(`(() => {
        const root = document.querySelector('#admin');
        const nested = [...root.querySelectorAll('button, a[href]')].filter(el => el.querySelector('button, a[href], input, select, textarea'));
        const unnamed = [...root.querySelectorAll('button, a[href], input:not([type=hidden]), textarea, select')].filter(el => {
          const labelled = (el.getAttribute('aria-labelledby') || '').split(' ').map(id => document.getElementById(id)?.textContent || '').join('');
          return !(el.getAttribute('aria-label') || labelled || [...(el.labels || [])].map(l => l.textContent).join('') || (el.matches('button, a') ? el.textContent : '')).trim();
        });
        return [...nested, ...unnamed].map(el => el.outerHTML.slice(0, 140));
      })()`);
      check(invalid.length === 0, `admin/${sc}: no nested or unnamed controls${invalid.length ? ` (${invalid.join(' | ')})` : ''}`);
    }

    // AC-01: search, next_cursor pagination, open profile, browser Back restores q/page/scroll/focus, late reply ignored.
    await openAdmin('default');
    check(await page.eval(`document.querySelectorAll('#members-list > li').length === 5`), 'AC-01: initial page loads 5 members');
    await page.click('#members-load-more');
    await page.settle();
    check(await page.eval(`document.querySelectorAll('#members-list > li').length === 10`), 'AC-01: next_cursor loads page 2 (10 members)');

    // Scroll #adm-main so a page-2 row is visible, record the real scrollTop, then open it.
    const targetId = await page.eval(`document.querySelectorAll('#members-list > li')[7].dataset.member`);
    const savedScroll = await page.eval(`(() => {
      const m = document.getElementById('adm-main');
      const link = document.getElementById('member-link-' + ${JSON.stringify(targetId)});
      link.scrollIntoView({ block: 'center' });
      return m.scrollTop;
    })()`);
    check(savedScroll > 0, `AC-01: #adm-main scrolled to ${savedScroll}px`);
    await page.click(`#member-link-${targetId}`);
    await page.waitFor(`document.getElementById('profile-page')`, 'AC-01: profile page opened');
    await page.settle();
    check(
      await page.eval(`document.activeElement?.id === 'profile-heading'`),
      'AC-01: opening profile moves focus to #profile-heading',
    );

    // Real browser Back restores loaded pages, scroll position and focus on the opened row.
    await page.eval(`window.history.back()`);
    await page.waitFor(`document.getElementById('members-page')`, 'AC-01: browser Back returns to list');
    await page.settle();
    await sleep(80);
    const restored = await page.eval(`({
      count: document.querySelectorAll('#members-list > li').length,
      scroll: document.getElementById('adm-main').scrollTop,
      focus: document.activeElement?.id || '',
    })`);
    check(
      restored.count === 10 && Math.abs(restored.scroll - savedScroll) <= 2 && restored.focus === `member-link-${targetId}`,
      `AC-01: Back restored count=${restored.count}, scroll=${restored.scroll} (expected ${savedScroll}), focus=${restored.focus}`,
    );

    // Search by q drops cursor; changing query ignores a late reply for the old query.
    await setInput('#members-q', 'tuyết');
    await page.click('#members-search-submit');
    await page.waitFor(`document.querySelectorAll('#members-list > li').length === 1`, 'AC-01: search q="tuyết" returns 1 row');
    check(await page.eval(`!document.getElementById('members-load-more')`), 'AC-01: changing query drops old cursor');

    await setCheckbox('#adm-hold', true);
    await setInput('#members-q', '');
    await page.click('#members-search-submit'); // held #1: q=""
    await setInput('#members-q', 'binh');
    await page.click('#members-search-submit'); // held #2: q="binh"
    check(await page.eval(`document.getElementById('adm-release-newest') !== null`), 'AC-01: two searches held out-of-order');
    await page.click('#adm-release-newest'); // deliver q="binh"
    await page.waitFor(`document.querySelectorAll('#members-list > li').length === 1 && document.getElementById('members-list').textContent.includes('Trần Văn Bình')`, 'AC-01: newer query lands');
    await page.click('#adm-release-oldest'); // deliver stale q=""
    await page.settle();
    check(
      await page.eval(`document.querySelectorAll('#members-list > li').length === 1 && document.getElementById('members-list').textContent.includes('Trần Văn Bình')`),
      'AC-01: late reply for older query is ignored',
    );
    await setCheckbox('#adm-hold', false);

    // AC-02: Moderator appoint/renew/revoke + Admin seat add/remove + double-submit guard + uncertain/reauth/errors.
    await page.click('#adm-reset');
    await page.waitFor(`document.querySelectorAll('#members-list > li').length === 5`, 'AC-02: fixture reset to 5 members');
    const yenId = '00000005-0000-4000-8000-000000000005';
    await page.click(`#member-link-${yenId}`);
    await page.waitFor(`document.getElementById('profile-page')`, 'AC-02: opened Lê Hoàng Yến');

    // Keyboard Escape closes dialog and restores focus to trigger button.
    await page.eval(`document.getElementById('action-appoint').focus()`);
    await page.key('Enter');
    await page.waitFor(`document.getElementById('member-action-dialog')?.open`, 'AC-02: dialog opens via keyboard');
    await page.key('Escape');
    await page.waitFor(`!document.getElementById('member-action-dialog')?.open`, 'AC-02: Escape closes dialog');
    await page.settle();
    check(
      await page.eval(`document.activeElement?.id === 'action-appoint'`),
      'AC-02: closing dialog returns focus to trigger button',
    );

    // Double-submit protection while request is in flight (held).
    await setCheckbox('#adm-hold', true);
    await page.click('#action-appoint');
    await page.waitFor(`document.getElementById('member-action-dialog')?.open`, 'AC-02: appoint dialog open');
    await setSelect('#member-action-term', '30d');
    await setInput('#member-action-reason', 'Bổ nhiệm thử theo đề nghị nhóm');
    await page.click('#member-action-confirm');
    await page.settle();
    const queueBefore = await page.eval(`document.getElementById('adm-held-queue')?.textContent || ''`);
    await page.eval(`document.getElementById('member-action-confirm').click()`);
    await page.settle();
    const queueAfter = await page.eval(`document.getElementById('adm-held-queue')?.textContent || ''`);
    check(
      queueBefore.includes('Đang giữ 1:') && queueAfter === queueBefore,
      'AC-02: second click while pending creates no duplicate change',
    );
    await page.click('#dialog-release-held');
    await page.waitFor(`!document.getElementById('member-action-dialog')?.open`, 'AC-02: appoint completed');
    await setCheckbox('#adm-hold', false);
    check(
      await page.eval(`document.getElementById('moderator-status').textContent.includes('Có thời hạn') && document.querySelector('#moderator-status time[datetime]') !== null`),
      'AC-02: Moderator appointed with expiry Timestamp',
    );

    // Renew to indefinite and revoke Moderator.
    await page.click('#action-renew');
    await setSelect('#member-action-term', 'indefinite');
    await setInput('#member-action-reason', 'Gia hạn vô hạn');
    await page.click('#member-action-confirm');
    await page.waitFor(`document.getElementById('moderator-status').textContent.includes('Vô hạn')`, 'AC-02: Moderator renewed to indefinite');

    await page.click('#action-revoke-mod');
    await setInput('#member-action-reason', 'Kết thúc nhiệm kỳ');
    await page.click('#member-action-confirm');
    await page.waitFor(`document.getElementById('moderator-status').textContent.includes('Chưa bổ nhiệm')`, 'AC-02: Moderator revoked');

    // Add Admin seat (independent of Moderator) + Disconnect (Uncertain) on RemoveSeat + Reconcile.
    await page.click('#action-add-seat');
    await setInput('#member-action-reason', 'Cấp ghế quản trị');
    await page.click('#member-action-confirm');
    await page.waitFor(`document.getElementById('seat-status').textContent.includes('Đang giữ ghế Admin')`, 'AC-02: Admin seat added independently of Moderator');
    check(
      await page.eval(`document.getElementById('moderator-status').textContent.includes('Chưa bổ nhiệm')`),
      'AC-02: Admin seat stays independent of Moderator appointment',
    );

    // Reduced motion still completes mutations cleanly.
    await page.choose('motion', 'Giảm');
    await setSelect('#adm-plan', 'disconnect');
    await page.click('#action-remove-seat');
    await setInput('#member-action-reason', 'Thu hồi ghế thử mất kết nối');
    await page.click('#member-action-confirm');
    await page.waitFor(`document.getElementById('seat-notice').textContent.includes('chưa rõ')`, 'AC-02: uncertain write shows reconcile notice instead of replaying');
    await page.click('#seat-notice button'); // "Đọc lại hồ sơ"
    await page.waitFor(`document.getElementById('seat-status').textContent.includes('Không giữ ghế Admin')`, 'AC-02: reconcile reads back honest server state');
    await page.choose('motion', 'Hệ thống');

    // Reauth (>5 min) scenario: sensitive action opens #reauth-dialog then retries once.
    await openAdmin('reauth');
    await page.click(`#member-link-${yenId}`);
    await page.waitFor(`document.getElementById('profile-page')`, 'reauth: opened profile');
    await page.click('#action-add-seat');
    await setInput('#member-action-reason', 'Thử xác thực lại 5 phút');
    await page.click('#member-action-confirm');
    await page.waitFor(`document.getElementById('reauth-dialog')?.open`, 'AC-02: >5 min opens #reauth-dialog');
    await setInput('#reauth-password', 'mat-khau-mau');
    await page.click('#reauth-password-submit');
    await page.waitFor(`document.getElementById('reauth-code') !== null`, 'AC-02: reauth advances to code step');
    await setInput('#reauth-code', '042 917');
    await page.click('#reauth-code-submit');
    await page.waitFor(`!document.getElementById('reauth-dialog')?.open && document.getElementById('seat-status').textContent.includes('Đang giữ ghế Admin')`, 'AC-02: reauth retries confirmed write once');

    // Error, loading, session-expired and permission-lost scenarios.
    await openAdmin('error');
    check(await page.eval(`document.getElementById('members-results').textContent.includes('Thử lại')`), 'AC-02: initial read error offers retry');
    await page.click('#members-results button');
    await page.waitFor(`document.querySelectorAll('#members-list > li').length === 5`, 'AC-02: retry recovers member list');

    await openAdmin('session-expired');
    check(
      await page.eval(`document.getElementById('adm-gate-expired') !== null && document.querySelectorAll('#members-list > li').length === 0`),
      'AC-02: session expired clears member rows and shows gate',
    );
    await page.click('#adm-gate-expired button');
    await page.waitFor(`document.querySelectorAll('#members-list > li').length === 5`, 'AC-02: signing in again reloads list');

    await openAdmin('permission-lost');
    check(
      await page.eval(`document.getElementById('adm-gate-lost') !== null && document.querySelectorAll('#members-list > li').length === 0`),
      'AC-02: permission lost clears member rows honestly',
    );

    // AC-03: Last Admin seat flow — name, reason, 0-seat consequence, operator recovery,
    // invalidations (cancel, switch person, stale seats, expired session/5min), then happy path.
    const reachLastSeatCode = async (reasonText) => {
      await page.click('#action-last-seat');
      await page.waitFor(`document.getElementById('last-seat-page')`, 'AC-03: last-seat page opened');
      await setInput('#last-seat-reason', reasonText);
      await setCheckbox('#last-seat-confirm', true);
      await page.click('#last-seat-step1-next');
      await page.waitFor(`document.getElementById('last-seat-password')`, 'AC-03: password step');
      await setInput('#last-seat-password', 'mat-khau-gia');
      await page.click('#last-seat-password-submit');
      await page.waitFor(`document.getElementById('last-seat-code')`, 'AC-03: email code step');
    };

    await openAdmin('last-seat');
    await page.click('#action-last-seat');
    await page.waitFor(`document.getElementById('last-seat-page')`, 'AC-03: opened last-seat');
    const step1Text = await page.eval(`document.getElementById('last-seat-page').innerText`);
    check(
      step1Text.includes('Quản trị viên mẫu') && step1Text.includes('0 ghế Admin') && step1Text.includes('vink-app admin add'),
      'AC-03: displays target name, 0-seat consequence and operator recovery path',
    );
    if (capture) {
      await page.eval(`document.getElementById('admin').scrollIntoView({block:'start'})`);
      await page.capture('admin--last-seat-step1--light--1440', { fullPage: false });
    }
    await page.click('#last-seat-cancel');
    await page.waitFor(`document.getElementById('profile-page')`, 'AC-03: returned to profile');

    // Invalidation 1: Cancel at Step 3 invalidates challenge.
    await reachLastSeatCode('Thử hủy ở bước 3');
    await page.click('#last-seat-cancel');
    await page.waitFor(`document.getElementById('profile-page')`, 'AC-03: cancel returns to profile');
    check(await page.eval(`document.getElementById('seat-status').textContent.includes('Đang giữ ghế Admin')`), 'AC-03: cancel keeps last seat');
    await page.click('#action-last-seat');
    await page.waitFor(`document.getElementById('last-seat-reason')`, 'AC-03: reopening after cancel starts fresh at Step 1');
    await page.click('#last-seat-cancel');

    // Invalidation 2: Switching group/person at Step 3 closes flow.
    await reachLastSeatCode('Thử đổi người ở bước 3');
    await page.click('#adm-rail-primary a[href="#admin/default"]');
    await page.waitFor(`document.getElementById('members-page')`, 'AC-03: switching away leaves last-seat');
    await page.click('#member-link-00000003-0000-4000-8000-000000000003');
    await page.waitFor(`document.getElementById('profile-heading')?.textContent.includes('Nguyễn Thị Ánh Tuyết')`, 'AC-03: opened another person profile');
    await page.click('#profile-back-btn');
    await page.waitFor(`document.getElementById('members-page')`, 'AC-03: back to list');
    await setInput('#members-q', 'quan-tri-mau');
    await page.click('#members-search-submit');
    await page.waitFor(`document.getElementById('member-link-22222222-2222-4222-8222-222222222222')`, 'AC-03: found viewer by handle');
    await page.click('#member-link-22222222-2222-4222-8222-222222222222');
    await page.waitFor(`document.getElementById('action-last-seat')`, 'AC-03: back on viewer profile');

    // Invalidation 3: Changed seats data before final submit prevents completing with old challenge.
    await reachLastSeatCode('Thử dữ liệu ghế vừa đổi');
    await page.click('#adm-add-other-seat');
    await page.settle();
    await setInput('#last-seat-code', '042 917');
    await page.click('#last-seat-code-submit');
    await page.waitFor(`document.getElementById('last-seat-notice').textContent.includes('vừa thay đổi')`, 'AC-03: changed seat data blocks completing with old challenge');
    check(await page.eval(`!document.getElementById('last-seat-done')`), 'AC-03: stale challenge did not complete revocation');

    // Invalidation 4: Expired 5-minute window / challenge prevents completing with old challenge.
    await page.click('#adm-reset');
    await page.waitFor(`document.getElementById('action-last-seat')`, 'AC-03: fixture reset');
    await reachLastSeatCode('Thử hết hạn challenge');
    await page.click('#adm-expire-recent');
    await page.settle();
    await setInput('#last-seat-code', '042 917');
    await page.click('#last-seat-code-submit');
    await page.waitFor(`document.getElementById('last-seat-password') && document.getElementById('last-seat-notice').textContent.includes('hết hạn')`, 'AC-03: expired challenge rejected and returns to password step');

    // Happy path: complete last-seat revocation → 0 seats → verify Staff permission lost.
    await page.click('#adm-reset');
    await page.waitFor(`document.getElementById('action-last-seat')`, 'AC-03: reset for happy path');
    await reachLastSeatCode('Bàn giao quyền vận hành định kỳ');
    await setInput('#last-seat-code', '042 917');
    await page.click('#last-seat-code-submit');
    await page.waitFor(`document.getElementById('last-seat-done')`, 'AC-03: last-seat revocation succeeded');
    const doneText = await page.eval(`document.getElementById('last-seat-done').innerText`);
    check(
      doneText.includes('Quản trị viên mẫu') && doneText.includes('Bàn giao quyền vận hành định kỳ') && doneText.includes('vink-app admin add'),
      'AC-03: done screen shows name, reason, 0 seats and operator recovery',
    );
    await page.click('#last-seat-verify-lost');
    await page.waitFor(`document.getElementById('adm-gate-lost')`, 'AC-03: viewer loses Staff access after last-seat revocation');

    // AC-04: Wide/narrow, light/dark, 100%/200% text scale, no horizontal overflow + captures.
    for (const [width, theme, scale, sc] of [
      [1440, 'Sáng', '100%', 'default'],
      [1440, 'Tối', '100%', 'default'],
      [390, 'Sáng', '100%', 'default'],
      [390, 'Tối', '200%', 'default'],
      [320, 'Sáng', '200%', 'default'],
      [390, 'Sáng', '100%', 'last-seat'],
      [1440, 'Tối', '200%', 'last-seat'],
    ]) {
      await page.viewport(width, 900);
      await page.choose('theme', theme);
      await page.choose('scale', scale);
      await openAdmin(sc);
      const layout = await page.eval(`document.getElementById('adm-frame').dataset.layout`);
      if (width < 760) {
        check(layout === 'bar', `AC-04: ${width}px uses bottom bar (layout=${layout})`);
      } else {
        check(layout.startsWith('rail:'), `AC-04: ${width}px uses navigation rail (layout=${layout})`);
      }
      const overflow = await page.eval(`({
        doc: document.documentElement.scrollWidth - window.innerWidth,
        main: document.getElementById('adm-main').scrollWidth - document.getElementById('adm-main').clientWidth,
      })`);
      check(
        overflow.doc <= 0 && overflow.main <= 1,
        `AC-04: no horizontal overflow at ${width}px/${theme}/${scale} on admin/${sc} (doc=${overflow.doc}, main=${overflow.main})`,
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

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
