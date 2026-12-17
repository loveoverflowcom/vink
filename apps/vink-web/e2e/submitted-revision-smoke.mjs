// #1002 (PUB-SUBMITTED-READ-01, LayoutSpec R8 #submitted-revision): the author's read-only
// Bản đã gửi on real App/PostgreSQL revisions, beside the Markdown review fixture of #264.
// r1 is approved and no longer public, r2 is approved and public; the reviewer is another account.

const ready = "document.documentElement.dataset.hydrated === 'true'";
const TITLE = 'Bản đã gửi — Bàn viết — Vink';

/** Reads every value of every IndexedDB store, localStorage and sessionStorage of the page. */
const storageText = page => page.eval(`(async () => {
  const parts = [JSON.stringify({ ...localStorage }), JSON.stringify({ ...sessionStorage })];
  for (const { name } of await indexedDB.databases()) {
    const db = await new Promise((ok, fail) => { const r = indexedDB.open(name); r.onsuccess = () => ok(r.result); r.onerror = fail; });
    for (const store of db.objectStoreNames) {
      const rows = await new Promise((ok, fail) => {
        const r = db.transaction(store).objectStore(store).getAll(); r.onsuccess = () => ok(r.result); r.onerror = fail;
      });
      parts.push(JSON.stringify(rows));
    }
    db.close();
  }
  const cached = typeof caches === 'undefined' ? [] : await caches.keys();
  parts.push(JSON.stringify(cached));
  return parts.join('\\n');
})()`);

/** Pauses matching API calls and answers each by the current mode; records every method seen. */
async function interceptor(page, patterns) {
  const seen = [];
  const held = [];
  let mode = 'pass';
  const listener = event => {
    if (event.sessionId !== page.sessionId || event.method !== 'Fetch.requestPaused') return;
    const { request, requestId } = event.params;
    seen.push({ method: request.method, path: new URL(request.url).pathname });
    if (mode === 'pass') {
      page.send('Fetch.continueRequest', { requestId }).catch(() => {});
    } else if (mode === 'hold') {
      held.push(requestId);
    } else {
      const status = mode === '401' ? 401 : 503;
      const code = status === 401 ? 'unauthenticated' : 'unavailable';
      page.send('Fetch.fulfillRequest', {
        requestId, responseCode: status,
        responseHeaders: [{ name: 'Content-Type', value: 'application/json' }, { name: 'Cache-Control', value: 'no-store' }],
        body: Buffer.from(JSON.stringify({ error: { code, message: code } })).toString('base64'),
      }).catch(() => {});
    }
  };
  page.cdp.listeners.push(listener);
  await page.send('Fetch.enable', { patterns: patterns.map(urlPattern => ({ urlPattern })) });
  return {
    seen,
    set mode(next) { mode = next; },
    release() { for (const requestId of held.splice(0)) page.send('Fetch.continueRequest', { requestId }).catch(() => {}); },
    async stop() {
      mode = 'pass';
      this.release();
      await page.send('Fetch.disable');
      const index = page.cdp.listeners.indexOf(listener);
      if (index >= 0) page.cdp.listeners.splice(index, 1);
    },
  };
}

export async function submittedRevision(page, { check, request, author, reviewer, work, r1, r2, poem, privateTitle, firstTag, nextTag, network }) {
  console.log('#1002 Bản đã gửi (author-only, read-only):');
  const pagePath = revision => `/desk/${work}/revisions/${revision}`;
  const apiPath = revision => `/api/v1/works/${work}/revisions/${revision}`;
  const banner = '#submitted-banner';
  const content = '#submitted-content';
  const networkBefore = network.length;

  const own = await request(author, apiPath(r1));
  const foreign = await request(reviewer, apiPath(r1));
  check(own.status === 200 && own.cache === 'no-store' && own.data.title === poem.title
    && own.data.tags.map(t => t.tag_id).join() === firstTag.tag_id && Object.keys(own.data).length === 6,
  '#1002 the author reads r1 exactly as submitted (six fields, captured tag, no-store)');
  check(foreign.status === 404 && !foreign.text.includes(poem.title), '#1002 another account gets the same 404 with no content');

  // AC-03: the server renders only the frame.
  const html = await request(author, pagePath(r1));
  check(html.status === 200 && html.cache === 'no-store'
    && ![poem.title, privateTitle, 'Lời đề'].some(text => html.text.includes(text))
    && html.text.includes('noindex') && !/property="og:|rel="canonical"/.test(html.text),
  '#1002 SSR is no-store, noindex and carries no title, body or Open Graph');

  // AC-01/02: direct URL, banner V1 (not the public revision).
  await page.goto(author + pagePath(r1));
  await page.waitFor(`${ready} && document.querySelector('${content}')?.textContent.includes(${JSON.stringify(poem.title)}) && document.querySelector('#submitted-verdict') && document.querySelector('#submitted-edit')`, '#1002 r1 opens from its URL');
  const v1 = await page.eval(`(() => {
    const banner = document.querySelector('${banner}'), content = document.querySelector('${content}');
    const edit = document.querySelector('#submitted-edit');
    return {
      title: document.querySelector('#submitted-banner-title')?.textContent,
      verdict: document.querySelector('#submitted-verdict')?.textContent.trim(),
      created: document.querySelector('#submitted-created')?.textContent,
      note: document.querySelector('#submitted-private')?.textContent.trim(),
      publicLink: Boolean(document.querySelector('#submitted-public-page')),
      edit: edit?.getAttribute('href'), editNote: document.getElementById(edit?.getAttribute('aria-describedby'))?.textContent,
      back: document.querySelector('#submitted-back')?.getAttribute('href'),
      tags: [...content.querySelectorAll('.vk-reader-tags a')].map(a => a.textContent),
      markdown: Boolean(content.querySelector('.vk-document[data-format="markdown"]')),
      headings: [...content.querySelectorAll('h1')].map(h => h.textContent),
      revision: content.dataset.revision,
      leaked: document.body.innerText.includes(${JSON.stringify(r1)}),
      extras: Boolean(document.querySelector('.cm-content, #work-endorsement, #reader-paper, .vk-discussion, [data-testid^="discussion"]')),
      externalRel: [...content.querySelectorAll('a[href^="http"]')].every(a => a.rel.split(' ').includes('noreferrer')),
      docTitle: document.title,
      head: Boolean(document.querySelector('meta[property^="og:"], link[rel="canonical"]')),
      robots: document.querySelector('meta[name="robots"]')?.content,
      font: getComputedStyle(content.querySelector('.vk-document')).fontFamily,
    };
  })()`);
  check(v1.title === 'Bản bạn đã gửi duyệt' && v1.verdict === 'Đã duyệt' && v1.created?.startsWith('Tạo lúc ')
    && v1.note === 'Bản này không thay đổi được · Chỉ bạn mở được trang này.' && !v1.publicLink,
  `#1002 V1 banner: verdict chip from the review, Tạo lúc and the private line ${JSON.stringify(v1)}`);
  check(v1.edit === `/desk/${work}` && v1.editNote === 'Mở bản nháp hiện tại trong Bàn viết' && v1.back === `/desk?review=${work}`,
    '#1002 Sửa bài is a real link to the draft with its note; the back link names this work');
  check(v1.markdown && v1.headings.filter(text => text === poem.title).length === 1 && v1.tags.includes(firstTag.label)
    && !v1.tags.includes(nextTag.label) && v1.revision === r1 && !v1.leaked && /Literata/.test(v1.font),
  '#1002 the Reader renderer shows r1 title, source and captured tag; no raw RevisionId on screen');
  check(!v1.extras && v1.externalRel && v1.docTitle === TITLE && !v1.head && v1.robots === 'noindex, nofollow',
    '#1002 no editor, Thấm, Nhận xét or Open Graph; external links keep noreferrer; generic title');
  const stored = await storageText(page);
  check(![r1, r2, poem.title, privateTitle].some(text => stored.includes(text)),
    '#1002 nothing of the revision reaches localStorage, sessionStorage, IndexedDB or Cache Storage');

  await page.reload();
  await page.waitFor(`${ready} && document.querySelector('${content}')?.textContent.includes(${JSON.stringify(poem.title)}) && document.querySelector('#submitted-private')`, '#1002 reload reads r1 again');

  // AC-04: geometry, contrast and 44px actions at 320/390/1280, light/dark, 100/200%.
  await page.send('Page.bringToFront');
  for (const width of [320, 390, 1280]) for (const theme of ['light', 'dark']) for (const scale of [100, 200]) {
    await page.viewport(width, 900);
    await page.eval(`document.documentElement.dataset.theme='${theme}'; document.documentElement.style.fontSize='${scale}%'`);
    // Let the scaffold reserve the measured mobile bar before scrolling to the last tag.
    await page.waitFor(`(() => {
      const bar = document.getElementById('bottom-navigation');
      return !bar.getClientRects().length || Math.abs(bar.getBoundingClientRect().height -
        parseFloat(getComputedStyle(bar).getPropertyValue('--vk-ui-bar-height'))) < 1;
    })()`, 'submitted revision has reserved the bottom navigation height');
    const cell = await page.eval(`(async () => {
      await document.fonts.ready;
      const html = document.documentElement, banner = document.querySelector('${banner}');
      const doc = document.querySelector('${content} .vk-document');
      // A Reader tag pill keeps its 36px look and reaches 44px through its hit area (#1003 fix):
      // probe the pill's own target 22px above and below its centre.
      const hit = el => { const r = el.getBoundingClientRect(), x = r.left + Math.min(r.width / 2, 12), y = r.top + r.height / 2;
        return [y - 21.9, y + 21.9].every(at => el.contains(document.elementFromPoint(x, at))); };
      const small = ['#submitted-back', '#submitted-edit'].map(s => document.querySelector(s)).filter(Boolean)
        .filter(el => el.getBoundingClientRect().height < 44).map(el => el.id || el.className)
        .concat([...document.querySelectorAll('.vk-reader-tags a')].filter(el => { el.scrollIntoView({block:'center'}); return !hit(el); }).map(el => el.className));
      return { page: html.scrollWidth - html.clientWidth, banner: banner.scrollWidth - banner.clientWidth,
        doc: doc.scrollWidth - doc.clientWidth, small };
    })()`);
    check(cell.page <= 1 && cell.banner <= 1 && cell.doc <= 1 && !cell.small.length,
      `#1002 ${width}/${theme}/${scale}: no horizontal spill, actions >= 44px ${JSON.stringify(cell)}`);
    if (scale === 200 && width === 320) {
      await page.eval(`document.querySelector('${banner}').scrollIntoView({block:'start'})`);
    }
    if (width !== 1280 || scale === 100) {
      await page.eval('scrollTo(0, 0)');
      await page.capture(`submitted-revision-v1-${width}-${theme}-${scale}`, {
        scenario: '#1002', state: 'v1-private', viewport: { width, height: 900 }, textScale: scale,
        boundary: 'Chrome-CDP-root-font-size-geometry',
      });
    }
  }
  await page.eval(`document.documentElement.removeAttribute('data-theme'); document.documentElement.style.fontSize=''`);
  await page.viewport(1440, 900);

  // V2: the public revision names the Reader link instead of the private line.
  await page.goto(author + pagePath(r2));
  await page.waitFor(`${ready} && document.querySelector('${content} #muc-2')?.textContent === 'Hết bản dài' && document.querySelector('#submitted-public')`, '#1002 the long public r2 opens');
  const v2 = await page.eval(`(() => ({
    note: document.querySelector('#submitted-public')?.textContent.replace(/\\s+/g, ' ').trim(),
    link: document.querySelector('#submitted-public-page')?.getAttribute('href'),
    privateLine: Boolean(document.querySelector('#submitted-private')),
    verdict: document.querySelector('#submitted-verdict')?.textContent.trim(),
    spill: document.documentElement.scrollWidth - document.documentElement.clientWidth,
  }))()`);
  check(v2.note === 'Bản này đang công khai · Xem trang công khai' && v2.link === `/w/${work}` && !v2.privateLine && v2.verdict === 'Đã duyệt' && v2.spill <= 1,
    `#1002 V2 banner: only the pointer revision says “đang công khai” and links to the Reader ${JSON.stringify(v2)}`);
  for (const theme of ['light', 'dark']) {
    await page.eval(`document.documentElement.dataset.theme='${theme}'`);
    await page.capture(`submitted-revision-v2-1440-${theme}-100`, { scenario: '#1002', state: 'v2-public', viewport: { width: 1440, height: 900 }, textScale: 100 });
  }
  await page.eval(`document.documentElement.removeAttribute('data-theme')`);

  // AC-05 + history: Kiểm duyệt reopens this work's dialog; Back and Forward restore each view.
  await page.click('#submitted-back');
  await page.waitFor(`location.pathname === '/desk' && new URLSearchParams(location.search).get('review') === ${JSON.stringify(work)} && document.querySelector('#desk-review[open]')`, '#1002 Kiểm duyệt opens the dialog of the right work');
  await page.eval('history.back()');
  await page.waitFor(`location.pathname === ${JSON.stringify(pagePath(r2))} && document.querySelector('${content} #muc-2')`, '#1002 Back returns to the submitted revision');
  await page.eval('history.back()');
  await page.waitFor(`location.pathname === ${JSON.stringify(pagePath(r1))} && document.querySelector('${content}')?.textContent.includes(${JSON.stringify(poem.title)})`, '#1002 Back again reaches r1');
  await page.eval('history.forward()');
  await page.waitFor(`location.pathname === ${JSON.stringify(pagePath(r2))} && document.querySelector('#submitted-public')`, '#1002 Forward restores r2');

  // AC-04 states, by holding or answering the two reads in the browser.
  const fetches = await interceptor(page, [`*${apiPath(r1)}`, `*/api/v1/works/${work}/publication/review`]);
  try {
    fetches.mode = 'hold';
    await page.goto(author + pagePath(r1));
    await page.waitFor(`${ready} && document.querySelector('#submitted-revision .vk-pending-read')`, '#1002 a held read shows the loading state');
    check(!(await page.eval(`Boolean(document.querySelector('${content}'))`)), '#1002 nothing is drawn before the content answers');
    fetches.mode = 'pass';
    fetches.release();
    await page.waitFor(`document.querySelector('${content}') && document.querySelector('#submitted-verdict')`, '#1002 the held reads complete');

    fetches.mode = '503';
    await page.goto(author + pagePath(r1));
    await page.waitFor(`${ready} && document.querySelector('#submitted-unavailable #submitted-retry')`, '#1002 503 offers Thử lại');
    fetches.seen.length = 0;
    fetches.mode = 'pass';
    await page.click('#submitted-retry');
    await page.waitFor(`document.querySelector('${content}')?.textContent.includes(${JSON.stringify(poem.title)})`, '#1002 Thử lại reads the content again');
    check(fetches.seen.length > 0 && fetches.seen.every(call => call.method === 'GET'), `#1002 Thử lại sends only GET ${JSON.stringify(fetches.seen)}`);

    fetches.mode = '401';
    await page.goto(author + pagePath(r1));
    await page.waitFor(`${ready} && document.querySelector('#submitted-sign-in')`, '#1002 401 invites signing in');
    check(await page.eval(`(() => { const a = document.querySelector('#submitted-sign-in-link');
      return !a || decodeURIComponent(new URL(a.href).searchParams.get('next')) === ${JSON.stringify(pagePath(r1))}; })()`)
      && !(await page.eval(`document.body.innerText.includes(${JSON.stringify(poem.title)})`)),
    '#1002 the sign-in link returns to this revision and no content stays on screen');
  } finally {
    await fetches.stop();
  }

  // AC-02: the review fails alone; the content stays and Thử lại recovers the chip.
  const reviewOnly = await interceptor(page, [`*/api/v1/works/${work}/publication/review`]);
  try {
    reviewOnly.mode = '503';
    await page.goto(author + pagePath(r1));
    await page.waitFor(`${ready} && document.querySelector('${content}') && document.querySelector('#submitted-review-retry')`, '#1002 the content survives a review failure');
    check(await page.eval(`!document.querySelector('#submitted-verdict') && Boolean(document.querySelector('#submitted-immutable')) && !document.querySelector('#submitted-private, #submitted-public')`),
      '#1002 without the review the banner has no verdict and claims no visibility');
    reviewOnly.seen.length = 0;
    reviewOnly.mode = 'pass';
    await page.click('#submitted-review-retry');
    await page.waitFor(`document.querySelector('#submitted-verdict')?.textContent.includes('Đã duyệt') && !document.querySelector('#submitted-review-retry')`, '#1002 Thử lại restores the verdict chip');
    check(reviewOnly.seen.every(call => call.method === 'GET'), '#1002 the review retry is a GET');
  } finally {
    await reviewOnly.stop();
  }

  // QĐ-04: another account sees one refusal.
  await page.goto(reviewer + pagePath(r1));
  await page.waitFor(`${ready} && document.querySelector('#submitted-not-found')`, '#1002 another account gets “Không mở được bản này”');
  check(await page.eval(`document.querySelector('#submitted-not-found').innerText.includes('Không mở được bản này') && !document.body.innerText.includes(${JSON.stringify(poem.title)})`),
    '#1002 the refusal names no work and shows no content');
  await page.capture('submitted-revision-not-found-1440-light-100', { scenario: '#1002', state: 'not-found', viewport: { width: 1440, height: 900 }, textScale: 100 });
  check(network.length === networkBefore, '#1002 no external manuscript request from the submitted revision');
}
