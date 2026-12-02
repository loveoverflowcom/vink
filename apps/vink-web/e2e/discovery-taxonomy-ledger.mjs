// #738 AC-05: which public reads the “Lọc thẻ” sheet causes, step by step, on the real App.
// The ledger records request kinds only (path class, no query values). The same journey runs on
// a develop baseline (single-tag sheet) and on Taxonomy V2, so the counts compare per step.

const kind = url => {
  const { pathname, searchParams } = new URL(url);
  if (pathname === '/api/v1/tags') return searchParams.has('parent') ? 'branch' : 'catalog';
  if (pathname.startsWith('/api/v1/tags/slugs/')) return 'slug';
  if (pathname === '/api/v1/works') return 'works';
  if (pathname.startsWith('/api/v1/')) return 'other_api';
  return null;
};

export async function taxonomyRequestLedger(page, { args, check, assert = true }) {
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
  page.cdp.listeners.push(observe);
  try {
    await page.viewport(1440, 900);
    await step('page_open', async () => {
      await page.goto(args.base + '/');
      await page.waitFor("document.documentElement.dataset.hydrated==='true' && document.querySelector('#open-tag-filters')", 'ledger page hydrated');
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
    await step('choose_form', async () => {
      if (!(await page.eval("!!document.querySelector('#tag-picker')?.open"))) await page.click('#open-tag-filters');
      await page.waitFor(`document.querySelector('#modal-tag-${form.tag_id}')`, 'ledger form offered');
      await page.click('#modal-tag-' + form.tag_id);
      await page.waitFor(`${tags}.includes(${JSON.stringify(form.slug)})`, 'ledger form chosen');
    });
    if (child) {
      await step('deep_link_child', async () => {
        await page.goto(args.base + '/?tag=' + encodeURIComponent(child.slug));
        await page.waitFor("document.documentElement.dataset.hydrated==='true' && document.querySelector('#open-tag-filters')", 'ledger deep link hydrated');
      });
    }
  } finally {
    page.cdp.listeners.splice(page.cdp.listeners.indexOf(observe), 1);
  }
  console.log('  ..  #738 AC-05 request ledger ' + JSON.stringify(steps));
  if (!assert) return steps;
  const n = (s, k) => steps[s]?.[k] ?? 0;
  // Opening the page or the sheet never lists a branch, resolves a slug or re-reads the catalog
  // (SSR already served them); a root reads exactly its own branch page once.
  check(['branch', 'slug', 'catalog'].every(k => n('page_open', k) === 0) && Object.keys(steps.sheet_open).length === 0,
    '#738 AC-05 opening Khám phá and the sheet reads no branch, slug or catalog in the client ' + JSON.stringify(steps));
  check(n('choose_root', 'branch') === 1 && n('choose_root', 'catalog') === 0 && n('choose_root', 'slug') === 0,
    '#738 AC-05 choosing a root reads one branch page and reuses the catalog ' + JSON.stringify(steps.choose_root));
  // The mount already knows the branch page and every child on it: narrowing, or choosing a
  // form while a child is selected, reads only works.
  check(['catalog', 'slug', 'branch'].every(k => n('choose_child', k) === 0 && n('choose_form', k) === 0),
    '#738 AC-05 choosing a child or a form within a known branch re-reads no tag fact ' + JSON.stringify([steps.choose_child, steps.choose_form]));
  return steps;
}
