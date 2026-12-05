// Local Preview only. Remove with the Hệ thống / Nhật ký draft when real Admin replaces it.
export async function adminAudit(page, { check, capture = true }) {
  const origin = new URL(await page.eval('location.href')).origin;
  let requests = 0;
  const unexpected = [];
  const observe = ({ sessionId, method, params }) => {
    if (sessionId !== page.sessionId || method !== 'Network.requestWillBeSent') return;
    const url = new URL(params.request.url);
    if (url.protocol === 'data:' || url.protocol === 'blob:') return;
    requests += 1;
    if (url.origin !== origin || !/^\/(?:$|vink-preview\.css$|(?:pkg|fonts|fixtures)\/)/.test(url.pathname)) {
      unexpected.push(url.pathname);
    }
  };

  const present = (id) => `document.getElementById(${JSON.stringify(id)})`;
  const waitFor = (id) => page.waitFor(present(id), `${id} opened`);
  const count = (n) => page.waitFor(
    `document.querySelectorAll('#audit-list > li').length === ${n}`,
    `Nhật ký shows ${n} events`,
  );
  const ids = () => page.eval(`[...document.querySelectorAll('#audit-list > li')].map(row => row.dataset.auditEvent).join(',')`);
  const textIn = (id, text) => page.eval(`${present(id)}?.textContent.includes(${JSON.stringify(text)})`);
  const focus = (id) => page.waitFor(`document.activeElement?.id === ${JSON.stringify(id)}`, `focus on ${id}`);
  const set = (id, value, event = 'change') => page.eval(`(() => {
    const input = ${present(id)};
    input.value = ${JSON.stringify(value)};
    input.dispatchEvent(new Event(${JSON.stringify(event)}, { bubbles: true }));
  })()`);
  const open = async (scenario) => {
    await page.eval(`location.hash = ${JSON.stringify(`#admin/${scenario}`)}`);
    await page.waitFor(`document.querySelector('#admin')?.dataset.scenario === ${JSON.stringify(scenario)}`, `admin/${scenario} mounted`);
    await page.settle();
  };
  const byKeyboard = async (id) => {
    await page.eval(`${present(id)}.focus()`);
    await page.key('Enter');
  };
  const captureFrame = async (name) => {
    if (!capture) return;
    await page.eval(`document.getElementById('adm-frame').scrollIntoView({block:'start'})`);
    await page.capture(name, { fullPage: false });
  };

  await page.send('Network.enable');
  page.cdp.listeners.push(observe);
  try {
    await page.viewport(1440, 900);
    await page.choose('theme', 'Sáng');
    await page.choose('scale', '100%');
    await page.choose('motion', 'Giảm');
    await page.send('Page.reload', { ignoreCache: true });
    await page.waitFor(`document.documentElement.dataset.ready === 'true' && document.querySelector('[data-draft-link="admin"]')`, 'gallery available offline from business services', 60000);
    await page.click('[data-draft-link="admin"]');
    await waitFor('members-page');

    // Epic journey in one Admin host. Cancel the demonstration before removing the sole seat.
    await open('last-seat');
    await byKeyboard('action-last-seat');
    await waitFor('last-seat-page');
    check(await textIn('last-seat-page', '0 ghế Admin'), '#832: last-seat warns about leaving no Admin');
    await page.click('#last-seat-cancel');
    await waitFor('seat-status');
    check(await textIn('seat-status', 'Đang giữ ghế Admin'), '#832: cancelling retains the last seat');

    await page.click('#adm-rail-primary a[href="#admin/moderation"]');
    await waitFor('moderation-page');
    await page.eval(`document.querySelector('#mod-list [id^="mod-item-work-"]').click()`);
    await waitFor('work-history-list');
    check(await page.eval(`Boolean(document.querySelector('#work-history-list [data-revision]'))`), '#832: moderation detail keeps revision-specific history');

    await page.click('#adm-rail-primary a[href="#admin/feedback"]');
    await waitFor('feedback-page');
    await page.click('#fb-item-a0000000-0000-7000-8000-000000000001');
    await waitFor('fb-escalation-reason');
    check(await textIn('fb-escalation-reason', 'Cần Staff xem thêm'), '#832: escalated feedback shows the handoff reason');

    await page.click('#adm-rail-primary a[href="#admin/system"]');
    await waitFor('system-page');
    check(await textIn('system-page', 'Đang hoạt động') && await textIn('system-page', 'Quản trị viên mẫu'), '#836 AC-01: Hệ thống shows the fixture Staff session');
    await captureFrame('admin--system--light--1440');
    await byKeyboard('system-audit-open');
    await focus('audit-heading');
    await count(3);
    await page.key('Tab');
    await focus('audit-actor');

    // Each facet participates in the query. Changing facets resets the current cursor.
    await set('audit-actor', '22222222-2222-4222-8222-222222222222');
    await set('audit-from', '2026-11-30', 'input');
    await set('audit-through', '2026-12-04', 'input');
    await page.click('#audit-apply');
    await count(3);
    check(await ids() === '06,04,03', '#836 AC-01: actor and inclusive UTC date range combine');
    await page.click('#audit-more');
    await count(5);
    check(await ids() === '06,04,03,02,01', '#836 AC-01: page two adds appeal and comment events');

    const savedScroll = await page.eval(`(() => {
      ${present('audit-item-02')}.scrollIntoView({block:'center'});
      return ${present('adm-main')}.scrollTop;
    })()`);
    await byKeyboard('audit-item-02');
    await focus('audit-event-heading');
    check(
      await textIn('audit-event-page', 'Ca phản đối A-015') &&
      await textIn('audit-event-page', 'chấp nhận phản đối mẫu') &&
      await page.eval(`Boolean(document.querySelector('#audit-event-page time[datetime^="2026-12-02"]'))`),
      '#836 AC-02: detail shows target, fixture reason and timestamp',
    );
    await byKeyboard('audit-back');
    await focus('audit-item-02');
    const restored = await page.eval(`({
      actor: ${present('audit-actor')}.value,
      from: ${present('audit-from')}.value,
      through: ${present('audit-through')}.value,
      scroll: ${present('adm-main')}.scrollTop,
    })`);
    check(
      await ids() === '06,04,03,02,01' && restored.actor.startsWith('22222222') &&
      restored.from === '2026-11-30' && restored.through === '2026-12-04' &&
      savedScroll > 0 && Math.abs(restored.scroll - savedScroll) <= 2,
      '#836 AC-02: Back restores filters, both pages, scroll and row focus',
    );
    await byKeyboard('audit-item-01');
    await waitFor('audit-event-page');
    await page.eval('history.back()');
    await focus('audit-item-01');
    await set('audit-subject', 'comment');
    await page.click('#audit-apply');
    await count(1);
    check(await ids() === '01' && !(await page.eval(present('audit-more') + ' !== null')),
      '#836 AC-01: changing subject resets pagination');
    await set('audit-action', 'hide');
    await page.click('#audit-apply');
    await page.waitFor(`${present('audit-results')}?.textContent.includes("Không có sự kiện khớp bộ lọc")`, 'filtered results explain the empty intersection');
    await page.click('#audit-results button');
    await count(3);

    await set('audit-from', '2026-12-05', 'input');
    await set('audit-through', '2026-12-04', 'input');
    await byKeyboard('audit-apply');
    await waitFor('audit-date-error');
    check(await ids() === '06,05,04', '#836 AC-02: invalid date range leaves the applied query intact');
    await page.click('#audit-clear');

    // Deliver an older page after the replacement query. Its events must stay discarded.
    await page.click('#adm-hold');
    await page.click('#audit-more');
    await set('audit-action', 'seat_removed');
    await page.click('#audit-apply');
    await page.click('#adm-release-newest');
    await count(1);
    await page.click('#adm-release-oldest');
    check(await ids() === '00', '#836 AC-01: late page cannot append to a new query');
    await page.click('#adm-hold');
    await byKeyboard('audit-item-00');
    await waitFor('audit-legacy');
    check(await textIn('audit-legacy', 'thiếu bằng chứng'), '#836 AC-02: legacy reason is marked missing');
    await byKeyboard('audit-back');
    await focus('audit-item-00');

    await set('adm-plan', 'disconnect');
    await page.click('#audit-clear');
    await page.waitFor(`${present('audit-results')}?.textContent.includes("Chưa tải được Nhật ký")`, 'read failure shows retry');
    await page.click('#audit-results button');
    await count(3);
    await set('adm-plan', 'session-expired');
    await page.click('#audit-more');
    await waitFor('adm-gate-expired');
    check(!(await page.eval(`${present('audit-list')} !== null`)), '#836 AC-02: expired Staff session removes audit data');
    await page.click('#adm-gate-expired button');
    await count(3);
    await page.click('#audit-back-system');
    await focus('system-audit-open');

    for (const width of [1440, 390]) {
      await page.viewport(width, 900);
      for (const theme of ['Sáng', 'Tối']) {
        await page.choose('theme', theme);
        await page.choose('scale', '200%');
        await open('system');
        await byKeyboard('system-audit-open');
        await focus('audit-heading');
        const layout = await page.eval(`${present('adm-frame')}.dataset.layout`);
        check(width === 390 ? layout === 'bar' : layout.startsWith('rail:'),
          `#832 AC-01: expected shell at ${width}px / ${theme} / 200%`);
        for (const screen of ['audit-page', 'audit-event-page']) {
          if (screen === 'audit-event-page') {
            await byKeyboard('audit-item-06');
            await focus('audit-event-heading');
          }
          check(await page.eval(`(() => {
            const main = ${present('adm-main')};
            return main.scrollWidth <= main.clientWidth + 1 && document.documentElement.scrollWidth <= window.innerWidth;
          })()`), `#836 AC-04: ${screen} fits at ${width}px / ${theme} / 200%`);
          await captureFrame(`admin--${screen}--${theme === 'Sáng' ? 'light' : 'dark'}--${width}--text200`);
        }
        await byKeyboard('audit-back');
        await focus('audit-item-06');
        await byKeyboard('audit-back-system');
        await focus('system-audit-open');
      }
    }
    check(requests > 0 && unexpected.length === 0,
      `#836 AC-04: ${requests} network requests during reload and four-group journey, Preview assets only (${unexpected.length} unexpected: ${unexpected.join(', ')})`);
  } finally {
    page.cdp.listeners = page.cdp.listeners.filter((listener) => listener !== observe);
    await page.send('Network.disable');
    await page.choose('theme', 'Sáng');
    await page.choose('scale', '100%');
    await page.choose('motion', 'Hệ thống');
    await page.viewport(1440, 900);
  }
}
