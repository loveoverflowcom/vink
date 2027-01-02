// #490: the hydrated release loads each route's own code before it takes over the server's HTML.
// Every route group is opened directly, because that is where a missing chunk breaks hydration.
const WORK = '/w/e4202094-9563-02e5-519d-6f8fa6a1af4c/mau-100-kiem-thu-1';
const AUTHOR = '/@mau-kiem-thu-1';
const ID = '33333333-3333-4333-8333-333333333333';
const AUTHOR_LINK = `#noi-dung a[href="${AUTHOR}"]`;
const HYDRATED = "document.documentElement.dataset.hydrated==='true'";
const DIRECT = [
  ['/', null], ['/?q=kiem%20thu', null], ['/?search=authors&q=kiem', null], [WORK, null], ['/a/b/c', null],
  [AUTHOR, 'author'], [`${AUTHOR}/followers`, 'author'], ['/khong-co', 'author'],
  ['/sketches', 'sketches'],
  [`/sketches/${ID}`, 'sketches'],
  [`/collections/${ID}`, 'collection'], ['/desk/collections', 'collections'],
  ['/desk', 'desk'], [`/desk/${ID}/read`, 'desk'], [`/desk/${ID}`, 'editor'], ['/desk/new', 'editor'],
  ['/moderation', 'moderator_review'], [`/moderation/cases/${ID}`, 'moderator_review'],
  ['/notifications', 'notifications'], ['/me', 'account'], ['/settings', 'account'],
  ['/settings/account', 'account'], ['/me/edit', 'profile'], ['/settings/privacy', 'profile'],
  ['/privacy', 'legal'], ['/terms', 'legal'],
];

export async function hydrateSplit(page, { args, check }) {
  if (!(await fetch(`${args.base}/pkg/__wasm_split.js`)).ok) {
    console.log('hydrate split: unsplit bundle (VINK_WASM_SPLIT=0), nothing to check');
    return;
  }
  const { routes } = await (await fetch(`${args.base}/pkg/vink-split.json`)).json();
  const wasm = () => page.eval(`performance.getEntriesByType('resource')
    .map(entry => new URL(entry.name).pathname.split('/').pop()).filter(name => name.endsWith('.wasm')).sort()`);
  const closure = group => ['vink_bg.wasm', ...(group ? routes[group].map(name => name + '.wasm') : [])].sort();
  // Loading a module twice would show up as a repeated name.
  const loaded = async (group, label) => {
    const actual = await wasm();
    check(JSON.stringify(actual) === JSON.stringify(closure(group)), `${label} loads ${group ?? 'only the core'}: ${actual}`);
  };
  const open = async path => {
    await page.goto('about:blank');
    await page.send('Network.clearBrowserCache');
    const errors = page.errors.length;
    await page.send('Page.navigate', { url: args.base + path });
    return errors;
  };

  console.log('hydrate split: direct entry');
  for (const [path, group] of DIRECT) {
    const errors = await open(path);
    await page.waitFor(HYDRATED, `${path} hydrates`);
    await loaded(group, path);
    check(page.errors.length === errors, `${path} hydrates without errors: ${JSON.stringify(page.errors.slice(errors))}`);
  }

  console.log('hydrate split: navigation inside one document');
  let errors = await open('/?q=mau-kiem-thu&search=authors');
  await page.waitFor(HYDRATED, 'Explore hydrates');
  await page.eval('window.__sameDocument = true');
  for (const visit of ['first', 'second']) {
    await page.waitFor(`document.querySelector('${AUTHOR_LINK}')`, `author link before the ${visit} visit`);
    await page.eval(`document.querySelector('${AUTHOR_LINK}').click()`);
    await page.waitFor(`location.pathname.startsWith('/@') && !!document.querySelector('#noi-dung h1')`, `${visit} author visit`);
    await loaded('author', `${visit} author visit`);
    await page.eval('history.back()');
    await page.waitFor(`location.pathname === '/' && !!document.querySelector('${AUTHOR_LINK}')`, `Back after the ${visit} author visit`);
  }
  check(await page.eval('window.__sameDocument === true'), 'visits stay in one document');
  check(page.errors.length === errors, `navigation reports no errors: ${JSON.stringify(page.errors.slice(errors))}`);

  console.log('hydrate split: missing code');
  const notice = `[...document.querySelectorAll('#noi-dung .vk-read-failure button')].find(button => button.textContent.includes('Thử lại'))`;
  for (const [path, group] of [[AUTHOR, 'author'], ['/desk', 'desk']]) {
    await page.send('Network.setBlockedURLs', { urls: [`*/split_${group}.wasm*`] });
    try {
      errors = await open(path);
      await page.waitFor(notice, `${path} offers a retry`);
      check(await page.eval(`!(${HYDRATED}) && !!document.querySelector('nav a[href="/"]')`), `${path} keeps the server's page and its links`);
      if (group === 'author') {
        check(await page.eval(`document.querySelector('#noi-dung h1')?.textContent.trim().length > 0`), 'the author stays readable');
      }
      check(!page.errors.slice(errors).some(error => /panicked|unreachable/.test(error)), `${path} does not panic: ${JSON.stringify(page.errors.slice(errors))}`);
      page.errors.splice(errors);
    } finally {
      await page.send('Network.setBlockedURLs', { urls: [] });
    }
    await page.eval(`${notice}.click()`);
    await page.waitFor(HYDRATED, `${path} recovers after a retry`);
    check(await page.eval(`!(${notice})`), `${path} drops the notice`);
  }
}
