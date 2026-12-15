import { burst } from './profile-wake.mjs';

// Capture endpoint names only, never the query, cursor or text.
export async function pagedWake(page, check, label, selector, rows, count, due = false) {
  await page.send('Page.bringToFront');
  await page.eval(`(() => {
    const node = document.querySelector(${JSON.stringify(selector)});
    node.focus();
    node.scrollIntoView({block:'center'});
    window.pagedProbe = {node, y:node.getBoundingClientRect().top};
    performance.clearResourceTimings();
    if (${due}) {
      const clock = performance.now.bind(performance);
      performance.now = () => clock() + 136000;
    }
    ${burst}
  })()`);
  await new Promise(resolve => setTimeout(resolve, 750));
  const report = await page.eval(`(() => {
    const {node,y} = window.pagedProbe;
    const requests = performance.getEntriesByType('resource').flatMap(entry => {
      const url = new URL(entry.name);
      if (!url.pathname.startsWith('/api/v1/')) return [];
      return [url.pathname.replace(/authors\\/[^/]+/, 'authors/:id') + (url.searchParams.has('cursor') ? '+cursor' : '')];
    });
    return {requests, count:${rows}, connected:node.isConnected,
      focused:node === document.activeElement, delta:node.getBoundingClientRect().top-y};
  })()`);
  console.log('1122', label, JSON.stringify(report));
  const workReads = report.requests.filter(r => r.startsWith('/api/v1/works'));
  if (label === 'work-list' || label === 'tag') {
    check(workReads.length === Math.ceil(count / 12) && workReads.filter(r => r.endsWith('+cursor')).length === Math.ceil(count / 12) - 1,
      label + ' revalidates each visible page once');
  }
  if (label === 'relationship') check(report.requests.filter(r => r.startsWith('/api/v1/authors/:id/followers')).length === 2,
    'one fresh head and one relationship continuation');
  if (label === 'desk-fresh') check(report.requests.every(r => !r.includes('author/works') && !r.includes('drafts')), 'fresh Desk skips its list read');
  if (label === 'combined') check(workReads.length === 1, 'one combined works refresh');
  if (label === 'feed') {
    check(report.requests.filter(r => r.startsWith('/api/v1/me/following-feed')).length === 2, 'feed verifies both pages');
  }
  check(report.connected && report.focused && report.count === count && Math.abs(report.delta) <= 2,
    label + ' keeps the focused row and viewport on wake');
}
