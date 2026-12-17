// Read the same fields from raw HTTP (DOMParser) and the mounted browser document.
function inspectHead(doc) {
  const one = selector => {
    const elements = doc.head.querySelectorAll(selector);
    if (elements.length !== 1) throw Error(selector + ': ' + elements.length);
    return elements[0];
  };
  const content = selector => one(selector).content;
  const card = Object.fromEntries(['title', 'type', 'url', 'description', 'site_name', 'image']
    .map(key => [key, content('meta[property="og:' + key + '"]')]));
  return {
    title: one('title').textContent,
    description: content('meta[name="description"]'),
    canonical: one('link[rel="canonical"]').getAttribute('href'),
    card, twitter: content('meta[name="twitter:card"]'),
    schema: [...doc.head.querySelectorAll('script[type="application/ld+json"]')].map(el => JSON.parse(el.textContent)),
  };
}

export async function publicHeadMatrix(page, base, { work, profile, collection, tag }, check) {
  const inspect = '(' + inspectHead.toString() + ')';
  const read = () => page.eval(inspect + '(document)');
  async function locations(path, root) {
    const response = await fetch(base + path);
    check(response.status === 200 && response.headers.get('content-type')?.startsWith('application/xml'),
      'sitemap XML ' + path);
    const xml = await response.text();
    return page.eval(`(() => {
      const doc = new DOMParser().parseFromString(${JSON.stringify(xml)}, 'application/xml');
      if (doc.documentElement.localName !== ${JSON.stringify(root)} ||
          doc.documentElement.namespaceURI !== 'http://www.sitemaps.org/schemas/sitemap/0.9')
        throw Error('Invalid sitemap');
      return [...doc.querySelectorAll('loc')].map(el => el.textContent);
    })()`);
  }
  const pages = await locations('/sitemap.xml', 'sitemapindex');
  const published = [];
  for (const pageUrl of pages) {
    const child = new URL(pageUrl);
    check(child.origin === base, 'sitemap belongs to the public origin');
    for (const href of await locations(child.pathname, 'urlset')) {
      const url = new URL(href);
      check(url.origin === base && !url.search && !url.hash &&
        /^(?:\/|\/@[^/]+|\/(?:w|tags|collections)\/[a-f0-9-]{36}\/[a-z0-9-]{1,80})$/.test(url.pathname),
        'public canonical location ' + url.pathname);
      published.push(href);
    }
  }
  check(new Set(published).size === published.length, 'canonical URLs appear once');
  for (const path of ['/', work, profile, collection, tag]) {
    check(published.includes(base + path), 'sitemap includes ' + path);
  }
  const matrix = [
    ['/', 'WebSite'], [tag, null], [profile, null], [work, 'CreativeWork'], [collection, null],
  ];
  for (const [path, schemaType] of matrix) {
    const url = base + path;
    const response = await fetch(url, { headers: { accept: 'text/html' } });
    check(response.status === 200, 'public HTML ' + path);
    const html = await response.text();
    const head = html.slice(0, html.indexOf('</head>') + 7);
    const raw = await page.eval(inspect + '(new DOMParser().parseFromString(' + JSON.stringify(head) + ', "text/html"))');
    check(raw.canonical === url && raw.card.url === url && raw.card.site_name === 'Vink' &&
      raw.title.includes(raw.card.title) && raw.description && raw.description === raw.card.description &&
      raw.twitter === 'summary' && new URL(raw.card.image).origin === base, 'canonical and share fields ' + path);
    if (path === '/') {
      const icon = await page.eval(`new DOMParser().parseFromString(${JSON.stringify(head)}, 'text/html')
        .querySelector('link[rel="icon"][type="image/png"][sizes="96x96"]')?.getAttribute('href')`);
      check(icon === '/pkg/brand/ink-ring-badge-light-96.png', 'stable raster favicon in HTML');
      for (const [image, size] of [[new URL(icon, base), 96], [raw.card.image, 512]]) {
        for (const method of ['HEAD', 'GET']) {
          const reply = await fetch(image, { method });
          check(reply.status === 200 && reply.headers.get('content-type')?.startsWith('image/png'),
            method + ' public PNG ' + image);
          if (method === 'GET') {
            const bytes = Buffer.from(await reply.arrayBuffer());
            check(bytes.readUInt32BE(0) === 0x89504e47 && bytes.readUInt32BE(16) === size &&
              bytes.readUInt32BE(20) === size, 'square public PNG at ' + size + 'px');
          }
        }
      }
    }
    check(raw.schema.length === (schemaType ? 1 : 0) &&
      (!schemaType || raw.schema[0]['@type'] === schemaType && raw.schema[0].url === url), 'structured data ' + path);
    await page.goto(url);
    await page.waitFor("document.documentElement.dataset.hydrated === 'true'", 'hydrated ' + path);
    if (path === work) {
      check(await page.eval("!document.querySelector('.vk-document').closest('[data-nosnippet]') && !!document.querySelector('#navigation').closest('div[data-nosnippet]')"), 'article available to snippets, navigation excluded');
    }
    check(JSON.stringify(await read()) === JSON.stringify(raw), 'raw HTML matches mounted head ' + path);
  }
  const before = await read();
  const start = await page.eval('performance.timeOrigin');
  await page.click('.vk-collections__work-link');
  await page.waitFor("!!document.querySelector('#reader-paper')", 'collection to reader');
  const reader = await read();
  check(reader.canonical === base + work && reader.schema[0]?.name === reader.card.title, 'reader replaces the collection head');
  await page.eval('history.back()');
  await page.waitFor("!!document.querySelector('#collection-title')", 'Back to collection');
  check(await page.eval('performance.timeOrigin') === start &&
    JSON.stringify(await read()) === JSON.stringify(before), 'same-document Back restores one collection head');
}
