// Request ledger for the “Lọc thẻ” sheet on the real App (#738, #740).
// Record path classes without query values so counts can be compared per navigation step.

const kind = url => {
  const { pathname, searchParams } = new URL(url);
  if (pathname === '/api/v1/tags') return searchParams.has('parent') ? 'branch' : 'catalog';
  if (pathname.startsWith('/api/v1/tags/slugs/')) return 'slug';
  if (pathname === '/api/v1/works') return 'works';
  if (pathname.startsWith('/api/v1/')) return 'other_api';
  return null;
};

export async function taxonomyRequestLedger(page, { args, check, assert = true, ssr = true }) {
  const catalog = await (await fetch(args.base + '/api/v1/tags')).json();
  const root = catalog.tags.find(t => t.label === 'Gia đình');
  const form = catalog.tags.find(t => t.label === 'Thơ');
  const branch = await fetch(args.base + '/api/v1/tags?parent=' + encodeURIComponent(root.slug)).then(r => r.ok ? r.json() : { tags: [] });
  const child = branch.tags.find(t => t.label === 'Tình mẹ');
  let seen = [];
  let last = Date.now();
  const observe = ({ sessionId, method, params }) => {
    if (sessionId !== page.sessionId || method !== 'Network.requestWillBeSent') return;
    const k = kind(params.request.url);
    if (k) { seen.push(k); last = Date.now(); }
  };
  const idle = async (quiet = 700, limit = 8000) => {
    const start = Date.now();
    while (Date.now() - last < quiet && Date.now() - start < limit) await new Promise(r => setTimeout(r, 50));
  };
  const count = list => list.reduce((acc, k) => ({ ...acc, [k]: (acc[k] ?? 0) + 1 }), {});
  const steps = {};
  const step = async (name, run) => {
    seen = []; last = Date.now();
    await run();
    await idle();
    steps[name] = count(seen);
  };
  const tags = "JSON.stringify(new URL(location.href).searchParams.getAll('tag'))";
  const ready = ssr
    ? "document.documentElement.dataset.hydrated==='true' && document.querySelector('#open-tag-filters')"
    : "document.querySelector('#open-tag-filters')";
  page.cdp.listeners.push(observe);
  try {
    await page.viewport(1440, 900);
    await step('page_open', async () => {
      await page.goto(args.base + '/');
      await page.waitFor(ready, 'ledger page ready');
    });
    await step('sheet_open', async () => {
      await page.click('#open-tag-filters');
      await page.waitFor(`document.querySelector('#tag-picker')?.open && document.querySelector('#modal-tag-${root.tag_id}')`, 'ledger sheet open');
    });
    await step('choose_root', async () => {
      await page.click('#modal-tag-' + root.tag_id);
      await page.waitFor(`${tags} === ${JSON.stringify(JSON.stringify([root.slug]))}`, 'ledger root chosen');
    });
    if (child) {
      await step('choose_child', async () => {
        await page.waitFor(`document.querySelector('#modal-tag-${child.tag_id}')`, 'ledger child offered');
        await page.click('#modal-tag-' + child.tag_id);
        await page.waitFor(`${tags} === ${JSON.stringify(JSON.stringify([child.slug]))}`, 'ledger child chosen');
      });
    }
    await step('sheet_reopen', async () => {
      await page.waitFor("!document.querySelector('#tag-picker')?.open", 'choosing the child closes the sheet');
      await page.click('#open-tag-filters');
      await page.waitFor(`document.querySelector('#tag-picker')?.open && document.querySelector('#modal-tag-${child.tag_id}[aria-current=true]')`, 'reopened sheet has the selected child');
    });
    await step('choose_form', async () => {
      await page.waitFor(`document.querySelector('#modal-tag-${form.tag_id}')`, 'ledger form offered');
      await page.click('#modal-tag-' + form.tag_id);
      await page.waitFor(`${tags}.includes(${JSON.stringify(form.slug)})`, 'ledger form chosen');
    });
    if (child) {
      await step('deep_link_child', async () => {
        await page.goto(args.base + '/?tag=' + encodeURIComponent(child.slug));
        await page.waitFor(ready, 'ledger deep link ready');
      });
      await step('deep_link_choose_form', async () => {
        await page.click('#open-tag-filters');
        await page.waitFor(`document.querySelector('#modal-tag-${child.tag_id}[aria-current=true]')`, 'ledger deep link child selected');
        await page.click('#modal-tag-' + form.tag_id);
        const selected = JSON.stringify([child.slug, form.slug].sort());
        await page.waitFor(`JSON.stringify(new URL(location.href).searchParams.getAll('tag').sort()) === ${JSON.stringify(selected)}
          && document.querySelector('#applied-filters .vk-applied-tag__context')?.textContent === 'Gia đình ›'`,
          'ledger deep link keeps the selected child after changing form');
      });
    }
  } finally {
    page.cdp.listeners.splice(page.cdp.listeners.indexOf(observe), 1);
  }
  const mode = ssr ? 'SSR/hydrate' : 'CSR';
  console.log('  ..  #740 request ledger ' + mode + ' ' + JSON.stringify(steps));
  if (!assert) return steps;
  const n = (s, k) => steps[s]?.[k] ?? 0;
  // A fresh SPA loads its own catalog; hydration already has the first catalog page.
  check(n('page_open', 'catalog') === (ssr ? 0 : 1) &&
    ['branch', 'slug'].every(k => n('page_open', k) === 0) && Object.keys(steps.sheet_open).length === 0,
    `#740 ${mode} opens the sheet without duplicate reads ${JSON.stringify(steps)}`);
  check(n('choose_root', 'branch') === 1 && n('choose_root', 'catalog') === 0 && n('choose_root', 'slug') === 0,
    '#738 AC-05 choosing a root reads one branch page and reuses the catalog ' + JSON.stringify(steps.choose_root));
  check(['catalog', 'slug', 'branch'].every(read => n('sheet_reopen', read) === 1) && n('sheet_reopen', 'works') === 0,
    `#740 ${mode} reopens with fresh taxonomy and keeps the works result ${JSON.stringify(steps.sheet_reopen)}`);
  check(!!child && ['choose_child', 'choose_form', 'deep_link_choose_form']
    .every(step => n(step, 'works') === 1 && Object.keys(steps[step]).length === 1),
    `#740 ${mode} reads only works when narrowing or changing form ${JSON.stringify(steps)}`);
  check(['catalog', 'slug', 'branch'].every(k => n('deep_link_child', k) === (ssr ? 0 : 1)),
    `#740 ${mode} loads fresh deep-link taxonomy facts once ${JSON.stringify(steps.deep_link_child)}`);
  return steps;
}
