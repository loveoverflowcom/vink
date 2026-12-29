// #264 and #263 AC-04: real App/PG publication, authorized case snapshot and shared Reader render corpus.
import { createHash } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { collectElementAccessibility, evaluateAccessibleElement } from './visual-evidence.mjs';
import { reviewContrast } from './overlay-contrast.mjs';
import { submittedRevision } from './submitted-revision-smoke.mjs';

const corpus = JSON.parse(readFileSync(new URL('../../../services/vink-app/tests/fixtures/title-authority/render.json', import.meta.url)));
const poem = corpus.find(c => c.id === 'literary_markdown');
const security = corpus.find(c => c.id === 'network_and_html');
// Keep the historical Reader fixture intact. New drafts derive their title from a leading H1 (#1106).
const [epigraph, heading, ...body] = poem.source.split('\n\n');
const source = [heading, epigraph, ...body].join('\n\n') + '\n' + security.source;
// With the H1 moved first, the epigraph and stanza now share the opening section.
const opening = poem.description + ' Dòng đầu ❤️‍🔥 / dòng tiếp. / Dòng ngắt / Dòng cuối.';
const privateTitle = 'Nhịp mưa trong nháp mới';
const privateMarker = 'Dòng chỉ thuộc revision thứ hai.';
const networkHost = 'preview-network.invalid';
const ready = "document.documentElement.dataset.hydrated === 'true'";

async function request(base, path, { method = 'GET', body, etag } = {}) {
  const headers = {};
  if (!base.fetch) headers.Origin = base;
  if (body !== undefined) headers['Content-Type'] = 'application/json';
  if (etag) headers['If-None-Match'] = etag;
  const init = { method, headers, body: JSON.stringify(body) };
  const response = base.fetch ? await base.fetch(path, init) : await fetch(base + path, init);
  const text = await response.text();
  const data = text && response.headers.get('content-type')?.includes('application/json')
    ? JSON.parse(text) : null;
  return {
    status: response.status, text, data, etag: response.headers.get('etag'),
    cache: response.headers.get('cache-control'),
  };
}

function digest(title, text) {
  const hash = createHash('sha256').update('vink-document-content');
  for (const field of ['markdown', title, text]) {
    const bytes = Buffer.from(field);
    const length = Buffer.alloc(8);
    length.writeBigUInt64BE(BigInt(bytes.length));
    hash.update(length).update(bytes);
  }
  return hash.digest('hex');
}

function inspectSurface(selector, html) {
  const doc = html ? new DOMParser().parseFromString(html, 'text/html') : document;
  const host = doc.querySelector(selector);
  const root = host.querySelector('.vk-document');
  return {
    format: root.dataset.format,
    text: root.textContent,
    leading: [...(host.querySelector('#reader-header')?.children ?? [])].map(el => [el.tagName, el.id]),
    structure: [...root.querySelectorAll('h1,h2,h3,h4,h5,h6,blockquote,ol,ul,li,br,strong,em,code,pre,hr')]
      .map(el => [el.tagName, el.id, el.getAttribute('start')]),
    headings: [...host.querySelectorAll('h1,h2,h3,h4,h5,h6')].map(el => [el.id, el.textContent]),
    links: [...root.querySelectorAll('a')].map(a => [a.getAttribute('href'), a.textContent, a.rel]),
    alt: [...root.querySelectorAll('.vk-markdown__image')].map(el => el.textContent),
    executable: Boolean(root.querySelector('img,script,vink-inline,vink-raw,table,del,input,[src]')),
  };
}

const view = (page, selector, html = null) => page.eval(`(${inspectSurface})(${JSON.stringify(selector)}, ${JSON.stringify(html)})`);
const equal = (a, b) => JSON.stringify(a) === JSON.stringify(b);

/** #1000: the review dialog title's focus ring by opening modality, read from computed style. */
const reviewTitleFocus = page => page.eval(`(() => {
  const dialog = document.querySelector('#desk-review[open]');
  const title = dialog?.querySelector('.vk-ui-dialog__title');
  if (!title) return null;
  const rgb = color => { const x = document.createElement('canvas').getContext('2d'); x.fillStyle = color; x.fillRect(0, 0, 1, 1); return [...x.getImageData(0, 0, 1, 1).data].slice(0, 3); };
  const lum = color => rgb(color).map(v => v / 255).map(v => v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4).reduce((sum, v, i) => sum + v * [0.2126, 0.7152, 0.0722][i], 0);
  let surface = title;
  while (surface && getComputedStyle(surface).backgroundColor.replace(/\\s/g, '').match(/rgba\\(0,0,0,0\\)|transparent/)) surface = surface.parentElement;
  const style = getComputedStyle(title);
  const [low, high] = [lum(style.outlineColor), lum(getComputedStyle(surface || document.body).backgroundColor)].sort((a, b) => a - b);
  return { modality: dialog.dataset.openModality || null, focused: document.activeElement === title,
    outline: style.outlineStyle, width: parseFloat(style.outlineWidth) || 0, contrast: (high + 0.05) / (low + 0.05) };
})()`);

async function reviewMessageMatrix(page, check, expected, surface) {
  for (const width of [320, 390, 834, 1280, 1440]) for (const theme of ['light', 'dark']) for (const scale of [100, 150, 200]) {
    await page.viewport(width, 900);
    await page.eval(`document.documentElement.dataset.theme='${theme}'; document.documentElement.style.fontSize='${scale}%'`);
    check(await page.eval(`(() => { const content=document.querySelector('#desk-review-content'); const message=content?.querySelector('.vk-review-message'); return message?.querySelector('.vk-review-message__text')?.textContent.trim() === ${JSON.stringify(expected)} && message.scrollWidth <= message.clientWidth+1 && message.scrollHeight <= message.clientHeight+1 && content.scrollWidth <= content.clientWidth+1; })()`),
      `#706 ${surface} real long message reflows without clipping ${width}/${theme}/${scale}`);
    const fit = await page.eval(`(() => {
      const content = document.querySelector('#desk-review-content');
      const small = [...content.querySelectorAll('a[href], button')].filter(el => el.checkVisibility())
        .filter(el => el.getBoundingClientRect().height < 44).map(el => el.id || el.textContent.trim());
      return { small, spill: document.documentElement.scrollWidth - innerWidth };
    })()`);
    check(!fit.small.length && fit.spill <= 1,
      `#1003 AC-06 ${surface} actions stay >= 44px without horizontal spill ${width}/${theme}/${scale} ${JSON.stringify(fit)}`);
    if ((width === 390 && scale === 200) || (width === 1280 && scale === 100)) {
      await page.eval(`document.querySelector('.vk-review-message').scrollIntoView({block:'start'})`);
      await page.capture(`review-long-message-${surface}-${width}-${theme}-${scale}`);
    }
  }
  await page.eval(`document.documentElement.removeAttribute('data-theme'); document.documentElement.style.fontSize=''`);
}

async function matrix(page, check, textContrast, mode, selector) {
  const cells = [];
  await page.send('Page.bringToFront');
  for (const width of [320, 390, 834, 1024, 1440]) {
    await page.viewport(width, 1000);
    for (const theme of ['light', 'dark']) {
      for (const scale of [100, 200]) {
        const cell = await page.eval(`(async () => {
          const html = document.documentElement;
          html.dataset.theme = '${theme}';
          html.style.fontSize = '${scale}%';
          await document.fonts.ready;
          const region = document.querySelector(${JSON.stringify(selector)});
          const doc = region.querySelector('.vk-document');
          const title = region.querySelector('#muc-1');
          const code = doc.querySelector('pre');
          const rect = doc.getBoundingClientRect();
          return {
            page: html.scrollWidth - html.clientWidth,
            region: doc.scrollWidth - doc.clientWidth,
            left: rect.left, right: rect.right, width: html.clientWidth,
            code: code.scrollWidth - code.clientWidth,
            codeOverflow: getComputedStyle(code).overflowX,
            title: title.textContent, visible: title.checkVisibility(),
            fontPx: parseFloat(getComputedStyle(html).fontSize),
          };
        })()`);
        cells.push({ width, theme, scale, ...cell });
        const label = `${mode}-${width}-${theme}-${scale}`;
        if (width === 320 && scale === 200) {
          await textContrast(page, theme, `markdown-${mode}`, [
            `${selector} #muc-1`,
            `${selector} .vk-markdown p`,
            `${selector} .vk-markdown a`,
          ]);
        }
        if (mode === 'reader' && width === 1440 && scale === 100) {
          check(await page.eval(`(() => {
            const rail = document.querySelector('.vk-read-rail').getBoundingClientRect();
            const title = document.querySelector('#reader-header').getBoundingClientRect();
            return rail.top === title.top && rail.left - title.right === 40 && rail.width === 15 * 16 && title.width === 42 * 16;
          })()`), `${label}: public contents align with the title on the right`);
          await textContrast(page, theme, 'reader-contents', ['.vk-read-rail button', '.vk-read-rail a[aria-current]']);
        }
        if ([320, 1440].includes(width)) {
          await page.capture(`markdown-${label}`, {
            scenario: '#264', state: mode, viewport: { width, height: 1000 },
            textScale: scale, boundary: 'Chrome-CDP-root-font-size-geometry',
          });
        }
        check(cell.page <= 1 && cell.region <= 1 && cell.left >= -1 && cell.right <= cell.width + 1, `${label}: no page or reading-region spill ${JSON.stringify(cell)}`);
        check(cell.title === poem.title && cell.visible && cell.fontPx === 16 * scale / 100 && cell.codeOverflow === 'auto', `${label}: title and local code scroller survive real text scaling`);
        if (width === 320) check(cell.code > 0, `${label}: long code scrolls within its own block`);
      }
    }
  }
  await page.eval("document.documentElement.removeAttribute('data-theme'); document.documentElement.style.fontSize = ''");
  await page.viewport(1440);
  return cells;
}

export async function markdownReader(page, { args, staff, check, textContrast }) {
  console.log('#264 Markdown reader / snapshot on App and PostgreSQL:');
  const admin = args.base;
  const author = args['author-base'];
  const reviewer = args['reviewer-base'];
  const post = (base, path, body = {}) => request(base, path, { method: 'POST', body });
  const put = (path, body) => request(author, path, { method: 'PUT', body });
  const network = [];
  const observe = event => {
    if (event.sessionId === page.sessionId && event.method === 'Network.requestWillBeSent'
        && event.params.request.url.includes(networkHost)) network.push(event.params.request.url);
  };
  page.cdp.listeners.push(observe);
  await page.send('Network.setBlockedURLs', { urls: [`*${networkHost}*`] });
  const geometry = {};
  try {
    const draft = await post(author, '/api/v1/drafts', {work_id: crypto.randomUUID(), document: {format: 'markdown', source: 'Mưa'}});
    check(draft.status === 201 && draft.data.document.format === 'markdown', 'the author creates a private Markdown draft');
    const work = draft.data.work_id;
    const draftApi = `/api/v1/drafts/${work}`;
    const workApi = `/api/v1/works/${work}`;
    // Public Reader by ID (#1124). ASCII slugs of the r1 and r2 titles follow VDR-CANONICAL-URLS@r1 §C;
    // a stale or missing slug answers 301, so each step opens the path of the title it expects.
    const readerPath = `/w/${work}`;
    const r1Reader = readerPath + '/mua-tren-bac-cua-nang-amp-viet';
    const r2Reader = readerPath + '/nhip-mua-trong-nhap-moi';
    const readerAPI = workApi + '/reader';
    const save = await put(draftApi, { expected_version: draft.data.version, document: { format: 'markdown', source } });
    const stored = await request(author, draftApi);
    check(save.status === 200 && stored.status === 200 && stored.data.title === poem.title
      && stored.data.document.source === source && stored.data.version === save.data.version,
    'the saved title and source agree with the corpus byte for byte');
    const catalog = await request(author, '/api/v1/tags?facet=form');
    const firstTag = catalog.data.tags.find(t => t.label === 'Thơ');
    const nextTag = catalog.data.tags.find(t => t.label === 'Tản văn');
    check(firstTag && nextTag, 'the scratch catalog has the two form tags');
    const tags = await request(author, draftApi + '/tags');
    const firstMetadata = await put(draftApi + '/tags', { expected_version: tags.data.version, form: firstTag.tag_id, themes: [] });
    check(firstMetadata.status === 200, 'the author saves the first tag projection');

    const publicBefore = await request(admin, readerAPI, { etag: '*' });
    const draftHtml = await request(author, '/desk/' + work);
    check(publicBefore.status === 404 && publicBefore.cache === 'no-store' && !publicBefore.etag, 'a private Markdown work has no public validator');
    check(!draftHtml.text.includes(poem.title) && !draftHtml.text.includes(networkHost), 'the private draft is absent from SSR and hydration strings');
    await page.goto(author + '/desk/' + work);
    await page.waitFor(`${ready} && document.querySelector('.cm-content')`, 'real Markdown editor');
    check(!draftHtml.text.includes('id="draft-preview"') && !draftHtml.text.includes('id="preview"')
      && await page.eval("!document.querySelector('#preview, #draft-preview') && document.querySelector('.cm-content').textContent.includes('Lời đề')"),
    'SSR and hydrated Markdown retain the live editor without a standalone preview');

    const capture = (version, metadata, name) => post(author, workApi + '/snapshots', {
      command_key: name, expected_draft_version: version, expected_metadata_version: metadata,
    });
    const submit = (revision, generation, key) => post(author, workApi + '/publication/request-public', {
      command_key: key, revision_id: revision, expected_generation: generation,
    });
    const r1 = await capture(save.data.version, firstMetadata.data.version, 'markdown-reader-r1');
    check(r1.status === 201 && r1.data.content_hash === digest(poem.title, source), 'snapshot r1 binds the canonical format, title and exact source');
    const start = `# ${privateTitle}\n\n${privateMarker}\n\n`;
    const end = '\n\n## Hết bản dài\n';
    const changedSource = start + 'Việt viết văn. '.repeat(15_000).slice(0, 200_000 - [...(start + end)].length) + end;
    check([...changedSource].length === 200_000, 'the subsequent revision reaches 200,000 authored scalars');
    const edited = await put(draftApi, {
      expected_version: save.data.version, document: { format: 'markdown', source: changedSource },
    });
    const changedTags = await put(draftApi + '/tags', { expected_version: firstMetadata.data.version, form: nextTag.tag_id, themes: [] });
    const newerDraft = await request(author, draftApi);
    check(edited.status === 200 && newerDraft.data.title === privateTitle && changedTags.status === 200,
      'a later save changes the draft H1 and draft tag only');

    const automation = await request(staff, '/api/v1/staff/moderation/automation');
    if (automation.data.mode !== 'paused') {
      const paused = await post(staff, '/api/v1/staff/moderation/automation/mode', { expected_version: automation.data.version, mode: 'paused', reason: '#264 real human queue' });
      check(paused.status === 200, 'the admin pauses automation for the human review fixture');
    }
    const initial = await request(author, workApi + '/publication/state');
    const sent = await submit(r1.data.revision_id, initial.data.generation, 'markdown-reader-submit-r1');
    check(sent.status === 200 && (await request(admin, readerAPI)).status === 404, 'request-public admits Markdown to review and keeps the body private');
    const reviewCase = async revision => {
      const queue = await request(staff, '/api/v1/staff/moderation/works/queue');
      return queue.data.find(c => c.work_id === work && c.revision_id === revision);
    };
    const queued = await reviewCase(r1.data.revision_id);
    check(queued?.origin === 'automation_paused', 'the exact Markdown snapshot goes to the human queue');
    const caseAPI = '/api/v1/staff/moderation/works/cases/' + queued.id;
    const detail = await request(staff, caseAPI);
    check(detail.status === 200 && detail.cache === 'no-store' && detail.data.title === poem.title && detail.data.document.source === source, 'staff sees captured r1 with no-store');
    const firstClaim = await post(staff, caseAPI + '/claim', { expected_version: detail.data.version });
    check(firstClaim.status === 200, 'the admin claims the Markdown snapshot');
    const firstApproval = await post(staff, caseAPI + '/conclude', { expected_version: firstClaim.data.version, verdict: 'approved', reason: 'Duyệt đúng bản đã chụp.' });
    check(firstApproval.status === 200, 'the admin approves the exact revision through the API');

    const live = await request(reviewer, readerAPI);
    check(live.status === 200 && live.data.revision_id === r1.data.revision_id
      && live.data.title === poem.title && live.data.document.source === source
      && equal(live.data.tags.map(t => t.tag_id), [firstTag.tag_id]),
    'public Reader uses r1 title, source and captured tag, ignoring newer draft metadata');
    const readTag = '"' + createHash('sha256').update(live.text).digest('hex').slice(0, 32) + '"';
    check(live.etag === readTag && live.cache === 'private, no-cache'
      && (await request(reviewer, readerAPI, { etag: live.etag })).status === 304, 'unchanged JSON validates the bytes with a strong ETag and 304');
    const ssr = await request(reviewer, r1Reader, { etag: live.etag });
    check(ssr.status === 200 && !ssr.etag && !ssr.text.includes(privateMarker), 'HTML reads public r1 afresh and has no JSON ETag or private revision');
    await page.goto(reviewer + r1Reader);
    await page.waitFor(`${ready} && document.querySelector('#reader-paper .vk-markdown')`, 'hydrated real Markdown Reader');
    const beforeWasm = await view(page, '#reader-paper', ssr.text);
    const afterWasm = await view(page, '#reader-paper');
    check(afterWasm.format === 'markdown' && afterWasm.headings[0][0] === 'muc-1'
      && afterWasm.headings.filter(([, text]) => text === poem.title).length === 1
      && equal(afterWasm.leading, [['H1', 'muc-1'], ['DIV', '']])
      && !afterWasm.text.includes(poem.title), 'Reader shows the canonical leading H1 once, above the byline, with its source anchor');
    check(!afterWasm.executable && equal(afterWasm.alt, ['Ảnh bên ngoài', 'Ảnh'])
      && equal(afterWasm.links.map(([href]) => href), ['#muc-2', `https://${networkHost}/link`, '/', '#muc-1'])
      && afterWasm.links.every(([, text, rel]) => text && rel.includes('noreferrer'))
      && afterWasm.text.includes('<vink-inline') && afterWasm.text.includes('<img src='),
    'only named safe links remain; raw HTML and image alt are inert');
    check(afterWasm.structure.some(([tag, , start]) => tag === 'OL' && start === '3')
      && afterWasm.structure.some(([tag]) => tag === 'BR') && afterWasm.text.includes('Dòng đầu ❤️‍🔥\ndòng tiếp.')
      && afterWasm.text.includes('| --- | --- |') && afterWasm.text.includes('[ ] Việc vẫn bằng chữ'),
    'CommonMark structure, line breaks and unsupported extensions match the shared corpus');

    check(!live.data.images?.length && !ssr.text.includes('/reader/' + live.data.revision_id + '/images/') &&
      await page.eval("!document.querySelector('#reader-paper .vk-reader-picture')"),
      'old Markdown stays text-only in Reader JSON, SSR and hydration');
    check(equal(beforeWasm, afterWasm), 'SSR and hydrated Reader have identical projections');
    const byline = live.data.author_display_name;
    const expectedTitle = JSON.stringify(poem.title + ' — ' + byline + ' | Vink');
    check(await page.eval(`new DOMParser().parseFromString(${JSON.stringify(ssr.text)}, 'text/html').title === ${expectedTitle}
      && document.title === ${expectedTitle}
      && document.querySelector('meta[property="og:title"]').content === ${JSON.stringify(poem.title)}
      && document.querySelector('meta[name="description"]').content === ${JSON.stringify(opening)}
      && document.querySelector('link[rel="canonical"]').href === ${JSON.stringify(reviewer + r1Reader)}
      && document.querySelector('#reader-paper').dataset.revision === ${JSON.stringify(r1.data.revision_id)}`),
    'SSR and hydration expose the title, plain description, canonical URL and the approved revision');
    geometry.reader = await matrix(page, check, textContrast, 'reader', '#reader-paper');
    // The mobile contents also has a #muc-2 link, named after the target heading.
    // Assert it independently from the author's own "về mục" link.
    const sectionLink = '#reader-paper .vk-markdown a[href="#muc-2"]';
    check(await page.eval(`['.vk-read-rail', '#read-toc-sheet'].every(root =>
      document.querySelector(root + ' a[href="#muc-2"]')?.textContent === document.getElementById('muc-2').textContent)`),
      'both contents name the same public anchor as the document link');
    const ax = await collectElementAccessibility(page, sectionLink);
    const accessible = evaluateAccessibleElement(ax, { role: 'link', name: 'về mục' });
    check(accessible.ok, `a safe Markdown link has the expected Chrome AX role and name ${accessible.reasons.join('; ')}`);
    await page.key('Tab');
    await page.eval(`document.querySelector(${JSON.stringify(sectionLink)}).focus()`);
    check(await page.eval("document.activeElement.matches(':focus-visible') && getComputedStyle(document.activeElement).outlineStyle === 'solid'"), 'keyboard focus is visible on a named document link');
    await page.key('Enter');
    await page.waitFor("location.hash === '#muc-2' && document.querySelector('#muc-2')", 'fragment link lands at the projected heading');
    check(!network.length, 'no external manuscript request across editor and published Reader');

    await page.goto(reviewer + '/?q=' + encodeURIComponent('mua tren bac cua'));
    const exploreLink = `a.vk-public-row__link[href^="${r1Reader}"]`;
    await page.waitFor(`${ready} && document.querySelector(${JSON.stringify(exploreLink)})`, 'public title search at the stable work URL');
    check(await page.eval(`document.querySelector(${JSON.stringify(exploreLink)}).textContent.includes(${JSON.stringify(poem.title)})`), 'Khám phá uses the captured title');
    const draftOnlySearch = await request(reviewer, '/api/v1/works?q=' + encodeURIComponent(privateTitle));
    check(!draftOnlySearch.data.works.some(card => card.work_id === work), 'public search cannot match a draft H1');

    await page.goto(author + '/desk');
    // `#create-draft` lands above the search row with the first answer and moves it down: point at
    // the row only once that read has settled.
    const deskSettled = "document.querySelector('[data-testid=draft-content]')?.getAttribute('aria-busy') === 'false'";
    await page.waitFor(`${ready} && document.querySelector('#draft-search') && ${deskSettled}`, 'Desk search');
    await page.typeAtEnd('#draft-search', privateTitle);
    await page.click('.vk-draft-search button[type=submit]');
    const deskRow = `#draft-row-${work} .vk-draft-row__link[href="/w/${work}"]`;
    // The unfiltered list already holds this row; `#draft-filter` shows that the search applied.
    await page.waitFor(`document.querySelector('#draft-filter') && ${deskSettled}
      && document.querySelector(${JSON.stringify(deskRow)})?.textContent.includes(${JSON.stringify(privateTitle)})`, 'Desk search shows the later draft title');

    check(await page.eval(`document.querySelector('#draft-row-${work} [data-testid=author-work-edit]')?.getAttribute('href') === '/desk/${work}'`),
      'the draft title opens the public version and only Sửa opens the newer draft');
    const r2 = await capture(edited.data.version, changedTags.data.version, 'markdown-reader-r2');
    check(r2.status === 201 && r2.data.content_hash === digest(privateTitle, changedSource), 'new title and tag bind to a new immutable r2');
    const publicState = await request(author, workApi + '/publication/state');
    const resubmitted = await submit(r2.data.revision_id, publicState.data.generation, 'markdown-reader-submit-r2');
    check(resubmitted.status === 200 && (await request(reviewer, readerAPI, { etag: live.etag })).status === 304, 'r1 remains current while r2 waits for a decision');
    await page.goto(author + '/desk');
    const reviewTrigger = `#desk-review-note-${work}`;
    await page.waitFor(`document.querySelector('${reviewTrigger}')`, '#706 Desk row for r2 pending');
    check(await page.eval(`!document.querySelector('#desk-review-trigger-${work}')`), 'AC-03 no duplicate shield for pending r2');
    await page.click(reviewTrigger);
    await page.waitFor(`document.querySelector('#desk-review-content')?.innerText.includes('Bản khác đang công khai')`, '#706 r2 pending preserves r1 public pointer');
    const r8 = await page.eval(`(() => {
      const content = document.querySelector('#desk-review-content');
      const order = ['#review-verdict', '#review-publication', '#review-work-title', '#review-more-toggle', '.vk-review-history', '#review-actions'].map(s => content.querySelector(s));
      const status = getComputedStyle(content.querySelector('.vk-review-status'));
      const workTitle = getComputedStyle(content.querySelector('#review-work-title'));
      const sub = content.querySelector('#review-submitted'), pub = content.querySelector('#review-public-page');
      return {
        status: [status.fontSize, status.fontWeight], label: content.querySelector('.vk-review-status__label')?.textContent,
        workTitle: [workTitle.fontSize, workTitle.fontWeight],
        ordered: order.every((node, i) => node && (i === 0 || order[i - 1].compareDocumentPosition(node) & Node.DOCUMENT_POSITION_FOLLOWING)),
        decided: Boolean(content.querySelector('#review-decided-at, .vk-review-responder')), icon: Boolean(content.querySelector('.vk-review-status > svg')),
        named: document.querySelector('#desk-review-title')?.textContent.trim(), publicInMore: Boolean(content.querySelector('#review-more #review-public-page')),
        submitted: sub?.getAttribute('href'),
        submittedFilled: sub?.classList.contains('vk-ui-button--filled') ?? false,
        publicPage: pub?.getAttribute('href'),
        publicLabel: pub?.textContent.replace(/\s+/g, ' ').trim(),
        publication: content.querySelector('#review-publication')?.textContent.replace(/\s+/g, ' ').trim(),
        edit: Boolean(content.querySelector('#review-edit')), heading: content.querySelector('#review-work-title')?.tagName,
        leaked: content.innerText.includes(${JSON.stringify(r2.data.revision_id)}) || /Thời điểm|Mã bản/.test(content.innerText),
      };
    })()`);
    check(r8.named === 'Kiểm duyệt' &&
      r8.workTitle[0] === '26px' && r8.workTitle[1] === '600' && r8.status[0] === '15px' && r8.status[1] === '600' &&
      r8.label === 'Chờ duyệt' && r8.ordered && !r8.decided && r8.icon && r8.heading === 'H3' && !r8.leaked,
      `#1372 AC-05 a waiting revision shows its 15/600 chip and public state, then the 26/600 work title, with no time or responder ${JSON.stringify(r8)}`);
    check(r8.submitted === `/desk/${work}/revisions/${r2.data.revision_id}` && r8.submittedFilled && r8.publicInMore &&
      r8.publicPage === readerPath && r8.publicLabel === 'Xem bản khác đang công khai' &&
      r8.publication === 'Bản khác đang công khai' && !r8.edit,
      `#1372 AC-07 Xem bản đã gửi is primary for r2, Xem thêm names the other public revision, pending offers no Sửa bài ${JSON.stringify(r8)}`);
    const pointerFocus = await reviewTitleFocus(page);
    check(pointerFocus?.modality === 'pointer' && pointerFocus.focused && pointerFocus.outline === 'none',
      `#1000 a pointer press on the row focuses the title without a ring ${JSON.stringify(pointerFocus)}`);
    const deskHistory = '#desk-review-history';
    const historyToggle = '#review-more-toggle';
    const historyOpen = `Boolean(document.querySelector('${deskHistory}')?.checkVisibility())`;
    await page.waitFor(`document.querySelector('${historyToggle}')?.checkVisibility() && document.querySelector('${deskHistory}') && !${historyOpen}`, '#706 earlier r1 decision has collapsed history');
    const collapsedHistory = await collectElementAccessibility(page, historyToggle);
    check(!collapsedHistory.ax.ignored && collapsedHistory.ax.name?.includes('Xem thêm') && collapsedHistory.ax.states.expanded === false,
      '#706 Desk history exposes its name and collapsed state in Chrome AX');
    await page.click(historyToggle);
    const expandedHistory = await collectElementAccessibility(page, historyToggle);
    check(!expandedHistory.ax.ignored && expandedHistory.ax.name?.includes('Thu gọn') && expandedHistory.ax.states.expanded === true,
      '#706 Desk history exposes expanded state in Chrome AX');
    check(await page.eval(`(() => { const h=document.querySelector('${deskHistory}'); return h.checkVisibility() && h.querySelectorAll('.vk-review-history__entry').length === 1 && h.innerText.includes('Đã duyệt') && h.querySelector('a.vk-review-history__row')?.getAttribute('href') === ${JSON.stringify(`/desk/${work}/revisions/${r1.data.revision_id}`)}; })()`),
      '#706 Desk history keeps the approved public r1 while r2 is pending');
    const historyRequests = await page.eval(`performance.getEntriesByType('resource').filter(r => new URL(r.name).pathname.endsWith('/publication/review')).length`);
    await page.eval(`document.querySelector('${historyToggle}').focus()`);
    await page.key('Space');
    await page.waitFor(`!${historyOpen}`, '#706 Space collapses Desk history');
    check(await page.eval(`document.activeElement === document.querySelector('${historyToggle}') && document.activeElement.matches(':focus-visible')`),
      '#706 Desk history retains visible keyboard focus');
    await page.key('Enter');
    await page.waitFor(historyOpen, '#706 Enter reopens Desk history');
    for (const width of [320, 390, 834, 1280, 1440]) for (const theme of ['light', 'dark']) for (const scale of [100, 200]) {
      await page.viewport(width, 900);
      await page.eval(`document.documentElement.dataset.theme='${theme}'; document.documentElement.style.fontSize='${scale}%'`);
      check(await page.eval(`(() => { const h=document.querySelector('${deskHistory}'); const dialog=document.querySelector('#desk-review'); return h.checkVisibility() && dialog.scrollWidth <= dialog.clientWidth + 1 && h.scrollWidth <= h.clientWidth + 1 && h.innerText.includes('Đã duyệt'); })()`),
        `#706 Desk history remains readable without horizontal overflow ${width}/${theme}/${scale}`);
      if (scale === 100 && (width === 390 || width === 1280)) {
        await reviewContrast(page, { check, label: `Kiểm duyệt chờ duyệt, mở lịch sử ${width}/${theme}`,
          text: [historyToggle, '#review-public-page', `${deskHistory} .vk-review-history__title`, `${deskHistory} .vk-review-history__label`, `${deskHistory} .vk-review-history__time`],
          icons: [`${historyToggle} .vk-ui-icon`, '#review-public-page .vk-ui-icon', `${deskHistory} .vk-review-history__icon .vk-ui-icon`] });
      }
    }
    await page.viewport(390, 844);
    await page.eval(`document.documentElement.dataset.theme='light'; document.documentElement.style.fontSize=''`);
    await page.send('Emulation.setEmulatedMedia', {features:[{name:'prefers-reduced-motion',value:'reduce'}]});
    check(await page.eval(`getComputedStyle(document.querySelector('${historyToggle} .vk-review__chevron')).transitionProperty === 'none'`),
      '#706 Desk history chevron respects reduced motion');
    await page.send('Emulation.setEmulatedMedia', {features:[]});
    await page.eval(`document.querySelector('${historyToggle}').scrollIntoView({block:'center'})`);
    let point = await page.eval(`(() => { const r=document.querySelector('${historyToggle}').getBoundingClientRect(); return {x:r.x+r.width/2,y:r.y+r.height/2}; })()`);
    await page.send('Emulation.setTouchEmulationEnabled', {enabled:true,maxTouchPoints:1});
    await page.send('Input.dispatchTouchEvent', {type:'touchStart',touchPoints:[point]});
    await page.send('Input.dispatchTouchEvent', {type:'touchEnd',touchPoints:[]});
    await page.waitFor(`!${historyOpen}`, '#706 touch collapses Desk history');
    await page.eval(`document.querySelector('${historyToggle}').scrollIntoView({block:'center'})`);
    point = await page.eval(`(() => { const r=document.querySelector('${historyToggle}').getBoundingClientRect(); return {x:r.x+r.width/2,y:r.y+r.height/2}; })()`);
    await page.send('Input.dispatchTouchEvent', {type:'touchStart',touchPoints:[point]});
    await page.send('Input.dispatchTouchEvent', {type:'touchEnd',touchPoints:[]});
    await page.waitFor(historyOpen, '#706 touch reopens Desk history');
    await page.send('Emulation.setTouchEmulationEnabled', {enabled:false});
    check((await page.eval(`performance.getEntriesByType('resource').filter(r => new URL(r.name).pathname.endsWith('/publication/review')).length`)) === historyRequests,
      '#706 Desk history expansion makes no review request');
    await page.key('Escape');
    await page.waitFor(`location.search === '' && document.activeElement?.matches('${reviewTrigger}')`, '#706 Desk history closes to its row');
    await page.viewport(1440, 900);
    await page.eval(`document.documentElement.removeAttribute('data-theme'); document.documentElement.style.fontSize=''`);
    const next = await reviewCase(r2.data.revision_id);
    const nextAPI = '/api/v1/staff/moderation/works/cases/' + next.id;
    const claim = await post(staff, nextAPI + '/claim', { expected_version: next.version });
    const longReason = '#264 r2 review. ' + 'Cần điều chỉnh câu chữ cho rõ ràng và giữ nguyên ý tác giả. '.repeat(3).trim();
    const approved = await post(staff, nextAPI + '/conclude', { expected_version: claim.data.version, verdict: 'approved', reason: longReason });
    check(approved.status === 200, 'r2 gets its own verdict');
    const changed = await request(reviewer, readerAPI, { etag: live.etag });
    check(changed.status === 200 && changed.etag !== live.etag && changed.data.work_id === work
      && changed.data.revision_id === r2.data.revision_id && changed.data.title === privateTitle
      && changed.data.document.source === changedSource && changed.data.tags[0].tag_id === nextTag.tag_id,
    'a new public pointer changes JSON and keeps the stable URL');
    await page.goto(author + '/desk');
    const approvedTrigger = `#desk-review-trigger-${work}`;
    await page.waitFor(`document.querySelector('${approvedTrigger}')`, '#706 Desk row with the long real decision message');
    check(await page.eval(`!document.querySelector('${reviewTrigger}')`), 'AC-03 approved r2 no longer offers a pending review link');
    await page.click(approvedTrigger);
    await page.waitFor(`document.querySelector('#desk-review-content .vk-review-message__text')?.textContent.includes(${JSON.stringify(longReason)})`, '#706 Desk long decision message');
    await reviewMessageMatrix(page, check, longReason, 'desk');
    await page.key('Escape');
    await page.waitFor(`location.search === '' && document.activeElement?.matches('${approvedTrigger}')`, '#706 long Desk message returns focus');
    const thirdSave = await put(draftApi, {expected_version:edited.data.version, document:{format:'markdown', source:'# [Mẫu] Bản thứ ba\n\nMột bản mới chờ xét.'}});
    check(thirdSave.status === 200, '#706 saves a distinct third revision draft');
    const r3 = await capture(thirdSave.data.version, changedTags.data.version, 'markdown-reader-r3');
    check(r3.status === 201, '#706 captures a distinct third revision');
    const beforeThird = await request(author, workApi + '/publication/state');
    const thirdSubmission = await submit(r3.data.revision_id, beforeThird.data.generation, 'markdown-reader-submit-r3');
    check(thirdSubmission.status === 200, '#706 submits r3 for real review');
    const authorReview = await request(author, workApi + '/publication/review');
    const revisions = authorReview.data.state.revisions;
    const firstRevision = revisions.find(item => item.revision_id === r1.data.revision_id);
    const secondRevision = revisions.find(item => item.revision_id === r2.data.revision_id);
    check(authorReview.status === 200 && authorReview.data.state.pointer?.revision_id === r2.data.revision_id &&
      firstRevision?.created_at.slice(0,10) === secondRevision?.created_at.slice(0,10) &&
      Date.parse(firstRevision.created_at) < Date.parse(secondRevision.created_at),
      '#706 two approved revisions are distinct same-day snapshots and r2 remains public');
    await submittedRevision(page, {
      check, request, author, reviewer, work, r1: r1.data.revision_id, r2: r2.data.revision_id,
      poem, privateTitle, firstTag, nextTag, network,
    });
    await page.goto(author + '/desk');
    await page.waitFor(`document.querySelector('${reviewTrigger}')`, '#706 Desk row for three real revisions');
    await page.click(reviewTrigger);
    await page.waitFor(`document.querySelector('${historyToggle}')`, '#706 multi-revision Desk history');
    await page.click(historyToggle);
    const entries = await page.eval(`[...document.querySelectorAll('${deskHistory} .vk-review-history__entry')].map(entry => ({
      text: entry.innerText, revision: entry.dataset.reviewRevision, link: entry.querySelector('a.vk-review-history__row')?.getAttribute('href'), instant: entry.querySelector('time')?.dateTime,
    }))`);
    const groups = entries.map(entry => entry.text);
    // Each earlier row is its result and time; the reasons stay with their own decisions.
    const decidedAt = id => authorReview.data.decisions.find(item => item.revision_id === id && item.is_current)?.decided_at;
    check(groups.length === 2 && entries[0].instant === decidedAt(r2.data.revision_id) && entries[1].instant === decidedAt(r1.data.revision_id) &&
      groups.every(text => !text.includes(longReason) && !text.includes('Duyệt đúng bản đã chụp.')),
      `#1372 same-day revisions keep their own times, newest first, without repeating reasons ${JSON.stringify(entries)}`);
    check(entries[0].revision === r2.data.revision_id && entries[1].revision === r1.data.revision_id &&
      entries[0].link === `/desk/${work}/revisions/${r2.data.revision_id}` && entries[1].link === `/desk/${work}/revisions/${r1.data.revision_id}` &&
      groups.every(text => text.includes('Đã duyệt') &&
        ![work, r1.data.revision_id, r2.data.revision_id, privateTitle, poem.title].some(value => text.includes(value)) && !/Quyết định\s+\d/.test(text)),
      `#1372/#1003 AC-07 each earlier row links its own revision without raw IDs ${JSON.stringify(entries)}`);
    for (const width of [320, 390, 834, 1024, 1280, 1440]) for (const theme of ['light', 'dark']) for (const scale of [100, 150, 200]) {
      await page.viewport(width, 900);
      await page.eval(`document.documentElement.dataset.theme='${theme}'; document.documentElement.style.fontSize='${scale}%'`);
      check(await page.eval(`(() => { const h=document.querySelector('${deskHistory}'); const dialog=document.querySelector('#desk-review'); return h.checkVisibility() && dialog.scrollWidth <= dialog.clientWidth+1 && h.scrollWidth <= h.clientWidth+1 && [...h.querySelectorAll('a.vk-review-history__row')].every(row => row.getBoundingClientRect().height >= 44); })()`),
        `#1372 multi-revision rows reflow at 44px or more ${width}/${theme}/${scale}`);
      await page.eval(`document.querySelector('${deskHistory}').scrollIntoView({block:'start'})`);
      await page.capture(`review-history-multi-long-${width}-${theme}-${scale}`);
    }
    await page.eval(`document.documentElement.removeAttribute('data-theme'); document.documentElement.style.fontSize=''`);
    await page.key('Escape');
    await page.waitFor(`location.search === '' && document.activeElement?.matches('${reviewTrigger}')`, '#706 multi-revision history returns to its Desk row');
    await page.key('Enter');
    await page.waitFor(`document.activeElement?.matches('#desk-review[open] .vk-ui-dialog__title')`, '#1000 Enter on the focused row trigger opens the review');
    const keyboardFocus = await reviewTitleFocus(page);
    check(keyboardFocus?.modality === 'keyboard' && keyboardFocus.outline === 'solid' && keyboardFocus.width >= 2 && keyboardFocus.contrast >= 3,
      `#1000 a keyboard press on the row keeps a >=3:1 title ring ${JSON.stringify(keyboardFocus)}`);
    await page.key('Escape');
    await page.waitFor(`location.search === '' && document.activeElement?.matches('${reviewTrigger}')`, '#1000 Escape returns focus to the row after a keyboard open');
    await page.goto(`${author}/desk?review=${work}`);
    await page.waitFor(`document.activeElement?.matches('#desk-review[open] .vk-ui-dialog__title')`, '#1000 a direct review link opens the dialog');
    const unknownFocus = await reviewTitleFocus(page);
    check(unknownFocus?.modality === 'pointer' && unknownFocus.outline === 'none',
      `#1000 a direct link (unknown modality) follows the primitive heuristic: no title ring ${JSON.stringify(unknownFocus)}`);
    await page.key('Tab');
    check(await page.eval(`(() => {
      const active = document.activeElement, dialog = document.querySelector('#desk-review[open]');
      const style = getComputedStyle(active);
      return dialog?.contains(active) && !active.matches('.vk-ui-dialog__title') && active.matches(':focus-visible') &&
        style.outlineStyle !== 'none' && parseFloat(style.outlineWidth) >= 2 && !dialog.dataset.openModality;
    })()`), '#1000 the first Tab after an unknown-modality open shows the ring on the next control');
    await page.key('Escape');
    await page.waitFor(`!document.querySelector('#desk-review[open]') && location.search === ''`, '#1000 Escape closes the direct-link review');
    await page.goto(`${author}/desk?review=${work}`);
    await page.waitFor(`document.querySelector('#desk-review[open] #review-submitted')`, '#1003 the dialog links its submitted revision');
    await page.click('#review-submitted');
    await page.waitFor(`location.pathname === '/desk/${work}/revisions/${r3.data.revision_id}' && document.querySelector('#submitted-content')?.dataset.revision === ${JSON.stringify(r3.data.revision_id)}`,
      '#1003 AC-02 Xem bản đã gửi opens the revision on view');
    await page.eval('history.back()');
    await page.waitFor(`document.querySelector('#desk-review[open] ${historyToggle}')`, '#1003 Back reopens the dialog');
    await page.click(historyToggle);
    await page.click(`${deskHistory} .vk-review-history__entry[data-review-revision="${r1.data.revision_id}"] a.vk-review-history__row`);
    await page.waitFor(`location.pathname === '/desk/${work}/revisions/${r1.data.revision_id}' && document.querySelector('#submitted-content')?.dataset.revision === ${JSON.stringify(r1.data.revision_id)}`,
      '#1372 AC-07 an earlier row opens its own revision');
    const secondDecision = authorReview.data.decisions.find(item => item.revision_id === r2.data.revision_id && item.is_current);
    check(Number.isSafeInteger(secondDecision?.decision_version), '#706 exact r2 decision version comes from owner review');
    await page.goto(`${author}/desk?review=${work}&revision=${r2.data.revision_id}&decision=${secondDecision.decision_version}`);
    await page.waitFor(`document.querySelector('#desk-review-content .vk-review-message__text')?.textContent.includes(${JSON.stringify(longReason)})`, '#706 exact long decision message');
    await reviewMessageMatrix(page, check, longReason, 'exact');
    await page.goto(reviewer + r2Reader);
    await page.waitFor(`${ready} && document.querySelector('#muc-2')?.textContent === 'Hết bản dài'`, 'the full 200k Markdown revision hydrates');
    const beforeHide = await request(author, workApi + '/publication/state');
    const hidden = await post(author, workApi + '/publication/set-private', {
      expected_generation: beforeHide.data.generation, command_key: 'markdown-reader-hide',
    });
    check(hidden.status === 200, 'the author moves the Markdown work to private');
    const notice = await request(reviewer, readerAPI, { etag: changed.etag });
    const hiddenHtml = await request(reviewer, readerPath, { etag: changed.etag });
    check(notice.data.status === 'hidden' && notice.cache === 'no-store' && !notice.etag
      && hiddenHtml.cache === 'no-store' && !hiddenHtml.etag && !hiddenHtml.text.includes(privateMarker)
      && (await request(reviewer, workApi + '/publication', { etag: changed.etag })).status === 404,
    'old JSON validators never bypass the hidden projection or expose either revision');
    await page.reload();
    await page.waitFor("document.querySelector('[data-testid=reader-hidden]') && !document.querySelector('.vk-document, link[rel=canonical]')", 'the hydrated hidden page has no Markdown body');

    const restored = await submit(r1.data.revision_id, hidden.data.generation, 'markdown-reader-restore');
    const beforeReject = await request(reviewer, readerAPI);
    check(restored.status === 200 && beforeReject.data.revision_id === r1.data.revision_id,
      'the author can request the previously approved revision again by its exact ID');
    const grant = await post(staff, '/api/v1/staff/moderation/grants', {
      grantee_kind: 'principal', grantee_id: '77777777-7777-4777-8777-777777777777',
      capability: 'works', scope_kind: 'work', scope_work_id: work, expires_at: null,
    });
    check(grant.status === 422, 'a per-work appointment is refused for the Markdown work');
    const reviewPath = `/api/v1/moderation/works/${work}/revisions/${r1.data.revision_id}/cases`;
    const intervention = await post(reviewer, reviewPath);
    check(intervention.status === 201, 'the reviewer opens a case on the public Markdown revision');
    const interventionAPI = '/api/v1/moderation/works/cases/' + intervention.data.case_id;
    const held = await post(reviewer, interventionAPI + '/claim', { expected_version: 1 });
    const denied = await post(reviewer, interventionAPI + '/conclude', {
      expected_version: held.data.version, verdict: 'rejected', reason: '#264 review withdrawal',
    });
    const withdrawn = await request(reviewer, readerAPI, { etag: beforeReject.etag });
    check(denied.status === 200 && withdrawn.data.status === 'review_withdrawn'
      && withdrawn.cache === 'no-store' && !withdrawn.etag && !withdrawn.data.document,
    'a real Markdown rejection beats the old validator and exposes only the withdrawal notice');
  } finally {
    await page.send('Network.setBlockedURLs', { urls: [] });
    const index = page.cdp.listeners.indexOf(observe);
    if (index >= 0) page.cdp.listeners.splice(index, 1);
    writeFileSync(join(dirname(args.state), 'markdown-reader-matrix.json'), JSON.stringify({ geometry, network }, null, 2));
  }
}
