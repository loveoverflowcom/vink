import { holdAnswer } from './auth-browser-network.mjs';
import { recordTransport } from './web-request-ledger.mjs';

// #860: compare document coordinates even when the browser has moved the viewport.
export function measureLayout(page, selectors) {
  return page.eval('(' + String(function (selectors) {
    const scroll = [scrollX, scrollY];
    const rects = Object.fromEntries(Object.entries(selectors).map(([name, selector]) => {
      const rect = document.querySelector(selector)?.getBoundingClientRect();
      return [name, rect ? [rect.x + scrollX, rect.y + scrollY, rect.width, rect.height] : null];
    }));
    return { scroll, rects };
  }) + ')(' + JSON.stringify(selectors) + ')');
}

export function layoutDrift(before, after, anchors = Object.keys(before.rects)) {
  return Math.max(...anchors.flatMap(name => {
    const rect = before.rects[name], next = after.rects[name];
    return rect && next ? rect.map((value, i) => Math.abs(value - next[i])) : [Infinity];
  }));
}

export const readerActionAnchors = {
  pair: '#sv-pair',
  group: '#work-endorsement',
  save: '#save-work',
  endorse: '#endorse-work',
  discussion: '#feedback-region',
  heading: '#feedback-heading',
};

export function observeLayoutShifts(page) {
  return page.eval('(' + String(function () {
    window.vinkLayoutShiftObserver?.disconnect();
    window.vinkLayoutShifts = [];
    if (PerformanceObserver.supportedEntryTypes.includes('layout-shift')) {
      window.vinkLayoutShiftObserver = new PerformanceObserver(list => {
        window.vinkLayoutShifts.push(...list.getEntries().map(entry => ({
          value: entry.value,
          hadRecentInput: entry.hadRecentInput,
          sources: entry.sources.map(({ node }) => node?.id || node?.nodeName),
        })));
      });
      window.vinkLayoutShiftObserver.observe({ type: 'layout-shift' });
    }
  }) + ')()');
}

export const layoutShifts = page => page.eval('window.vinkLayoutShifts');

// The transport continues to the real scratch App. Only CDP delivery and the wake clock are controlled.
export async function traceDiscussionRefresh(page, base, work, trigger, selectors) {
  const anchors = { heading: '#feedback-heading', rootComposer: '#root-composer', list: '#root-list', ...selectors };
  const capture = async () => ({
    ...await measureLayout(page, anchors),
    ...await page.eval('(' + String(function () {
      const probe = window.vinkDiscussionProbe;
      return {
        sameDocument: performance.timeOrigin === probe.timeOrigin,
        sameNodes: Object.values(probe.nodes).every(node => node?.isConnected),
        removed: probe.removed,
        focus: document.activeElement === probe.focus,
        draftAndSelection: probe.focus.value === probe.value &&
          probe.focus.selectionStart === probe.selection[0] && probe.focus.selectionEnd === probe.selection[1] &&
          probe.focus.selectionDirection === probe.selection[2],
        empty: !!document.querySelector('.vk-discussion-empty'),
        own: !!document.querySelector('#own-comments'),
        skeleton: !!document.querySelector('.vk-discussion-skeleton-list'),
        longTasks: probe.longTasks,
      };
    }) + ')()'),
  });
  const path = '/api/v1/works/' + work + '/discussion';
  const ledger = recordTransport(page, base, () => trigger);
  await observeLayoutShifts(page);
  await page.eval('(' + String(function (anchors) {
    const nodes = Object.fromEntries(Object.entries(anchors).map(([key, selector]) => [key, document.querySelector(selector)]));
    const focus = document.activeElement;
    const probe = window.vinkDiscussionProbe = {
      nodes, focus, value: focus.value, selection: [focus.selectionStart, focus.selectionEnd, focus.selectionDirection],
      timeOrigin: performance.timeOrigin, removed: 0, longTasks: [],
    };
    probe.dom = new MutationObserver(records => {
      for (const record of records) for (const node of record.removedNodes) {
        probe.removed += Object.values(nodes).filter(anchor => anchor && (node === anchor || node.contains(anchor))).length;
      }
    });
    probe.dom.observe(document.querySelector('#feedback-region'), { childList: true, subtree: true });
    if (PerformanceObserver.supportedEntryTypes.includes('longtask')) {
      probe.performance = new PerformanceObserver(list => probe.longTasks.push(...list.getEntries().map(entry => entry.duration)));
      probe.performance.observe({ type: 'longtask' });
    }
  }) + ')(' + JSON.stringify(anchors) + ')');
  try {
    const before = await capture();
    if (trigger === 'wake') {
      await page.eval("window.dispatchEvent(new Event('focus')); document.dispatchEvent(new Event('visibilitychange')); window.dispatchEvent(new Event('online'))");
      await page.eval('new Promise(resolve => setTimeout(resolve, 180))');
    }
    const freshHeads = ledger.rows.filter(row => row.path === path + '/public' && row.method === 'GET').length;
    const answer = await holdAnswer(page, 'GET', path + '/public', url => !url.search);
    await page.eval(trigger === 'profile'
      ? "(() => { const channel = new BroadcastChannel('vink-profile-changes'); channel.postMessage(null); channel.close(); })()"
      : "(() => { const now = performance.now.bind(performance); performance.now = () => now() + 121000; window.dispatchEvent(new Event('focus')); document.dispatchEvent(new Event('visibilitychange')); window.dispatchEvent(new Event('online')); })()");
    const status = await answer.held();
    await page.eval('new Promise(resolve => setTimeout(resolve, 420))');
    const pending = await capture();
    await answer.finish(false, true);
    await page.waitFor('document.querySelector("#comments-mode")?.getAttribute("aria-busy") === "false"', 'held discussion response settles');
    await page.eval('new Promise(resolve => setTimeout(resolve, 180))');
    const after = await capture();
    const traffic = ledger.rows.filter(row => !['other', 'bundle'].includes(row.kind)).map(row => ({
      kind: row.kind, key: row.key_id, queryKeys: row.query_parameter_keys, id: row.request_id, method: row.method,
      initiator: row.initiator, start: row.started_s, finish: row.finished_s, status: row.response_status, bytes: row.encoded_bytes,
    }));
    const shifts = await layoutShifts(page);
    const evidence = { trigger, status, freshHeads, before, pending, after, traffic, shifts };
    console.log('#860 trace discussion ' + JSON.stringify(evidence));
    const headReads = traffic.filter(row => row.kind === 'public-discussion' && row.method === 'GET');
    if (status !== 200 || freshHeads !== 0 || headReads.length !== 1 ||
        [pending, after].some(snapshot =>
          !snapshot.sameDocument || !snapshot.sameNodes || snapshot.removed || !snapshot.focus ||
          !snapshot.draftAndSelection || snapshot.empty !== before.empty ||
          snapshot.own !== before.own || snapshot.skeleton || snapshot.scroll[1] !== before.scroll[1] ||
          layoutDrift(before, snapshot) > 1)) {
      throw new Error(`#860 ${trigger}: retained Discussion changed layout or editing state, or made extra head reads`);
    }
    await page.capture('discussion-860-' + trigger + '-' + (before.empty ? 'empty' : 'open-reply'), {
      target: '#feedback-region', boundary: 'held-real-public-discussion',
    });
  } finally {
    ledger.stop();
    await page.eval('window.vinkDiscussionProbe?.dom.disconnect(); window.vinkDiscussionProbe?.performance?.disconnect(); delete performance.now');
  }
}
