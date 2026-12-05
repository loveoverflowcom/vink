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
