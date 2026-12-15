// Record only sizes and endpoint classes. Never print query, author or cursor.
export const ledger = `performance.getEntriesByType('resource').flatMap(entry => {
  const url = new URL(entry.name);
  if (!url.pathname.startsWith('/api/v1/')) return [];
  const endpoint = url.pathname.slice(8).replace(/(authors|collections|works)\\/[^/]+/, '$1/:id');
  if (!/^(authors|collections|works|reputation|me\\/(profile|follows))/.test(endpoint)) return [];
  return [{endpoint, handles:url.searchParams.get('handles')?.split(',').length,
    target:url.pathname.length+url.search.length, body:entry.encodedBodySize, status:entry.responseStatus}];
})`;
export const burst = `document.dispatchEvent(new Event('visibilitychange'));
  for (const name of ['focus','online','pageshow']) window.dispatchEvent(new Event(name));`;

export async function profileWake(page, sibling, selector, check) {
  await page.send('Page.bringToFront');
  await page.send('Emulation.setFocusEmulationEnabled', { enabled: false });
  await page.viewport(390, 300);
  await page.waitFor("document.documentElement.dataset.hydrated === 'true' && document.querySelector('#collections-title')", 'settled profile');
  await new Promise(resolve => setTimeout(resolve, 350));
  console.log('1121 initial', selector, JSON.stringify(await page.eval(ledger)));
  for (const reason of ['tab', 'burst']) {
    await page.eval(`window.wakeTarget = document.querySelector('${selector}');
      wakeTarget.focus(); window.scrollTo(0, 32); window.wakeY = scrollY; performance.clearResourceTimings()`);
    if (reason === 'tab') {
      await sibling.send('Page.bringToFront');
      await page.waitFor('document.hidden', 'profile tab hidden');
      await page.send('Page.bringToFront');
    } else {
      await page.eval(burst);
    }
    await page.waitFor(`(${ledger}).some(r => r.endpoint === 'authors/:id')`, 'profile permission revalidation');
    await new Promise(resolve => setTimeout(resolve, 350));
    const reads = await page.eval(ledger);
    const stable = await page.eval(`wakeTarget === document.querySelector('${selector}') &&
      document.activeElement === wakeTarget && wakeY > 0 && scrollY === wakeY`);
    console.log('1121', selector, reason, JSON.stringify({stable, reads}));
    const expected = ['authors/:id', 'authors/:id/collections'];
    if (selector === '#follow-action') expected.push('authors/:id/relationship/me');
    check(stable && reads.length === expected.length &&
      expected.every(path => reads.filter(r => r.endpoint === path && r.status === 200).length === 1),
      reason + ' keeps profile focus and scroll with one request per projection');
  }
  await page.viewport(1280);
  await page.send('Emulation.setFocusEmulationEnabled', { enabled: true });
  if (selector === '#follow-sign-in') {
    const profile = await page.eval("location.origin + '/api/v1/authors/' + location.pathname.slice(2)");
    await page.send('Network.setBlockedURLs', { urls:[profile] });
    try {
      await page.eval(burst);
      await page.waitFor("document.querySelector('#profile-refresh-error button')", 'profile refresh can retry in place');
      check(await page.eval('wakeTarget.isConnected && document.activeElement === wakeTarget'), 'offline keeps guest profile interactive');
    } finally {
      await page.send('Network.setBlockedURLs', { urls:[] });
    }
    await page.click('#profile-refresh-error button');
    await page.waitFor("!document.querySelector('#profile-refresh-error') && wakeTarget.isConnected", 'profile retry keeps the original projection');
  }
}
