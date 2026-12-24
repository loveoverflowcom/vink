import { standaloneFixtureSql as sql } from './author-fixtures.mjs';
import { createHash, randomUUID } from 'node:crypto';
import { captureRequest, holdAnswer } from './auth-browser-network.mjs';
import { q } from './auth-smoke.mjs';
import { buildOverflowInspectionScript, evaluateOverflowReport } from './visual-evidence.mjs';

const list = '/api/v1/me/saved-works';
const open = (id) => '#saved-open-' + id;
const remove = (id) => '#saved-remove-' + id;
const row = (id) => '#saved-row-' + id;
const count = (n) => `document.querySelectorAll('#saved-list > li').length === ${n}`;

function seed(principal) {
  if (!/^[0-9a-f-]{36}$/.test(principal)) throw new Error('expected a scratch principal UUID');
  const authors = [
    ['Trịnh Uyên Khiết', 'trinh-uyen-khiet'], ['Minh An', 'minh-an'],
    ['Hoàng Nam', 'hoang-nam'], ['Nguyễn Phương Thảo Nguyên', 'thao-nguyen'],
  ].map(([name, handle]) => ({ id:randomUUID(), name, handle:'mau-' + handle }));
  const attribution = authors.map(({id, name, handle}) => `
    INSERT INTO principals(id,display_name) VALUES ('${id}', '${name}');
    INSERT INTO principal_bindings(principal_id,authority,subject_id) VALUES ('${id}','vink-identity','${id}');
    INSERT INTO author_handle_names(principal_id,handle) VALUES ('${id}', '${handle}');
    INSERT INTO author_profiles(principal_id,current_handle) VALUES ('${id}', '${handle}');`).join('\n');
  const titles = [
    'Mưa trên phố cũ', 'Những mùa đông đi qua phố', 'Đào tẩu nhân sinh', 'Chuyện bên hiên nhà gỗ',
    'Hồi ức mùa mưa', 'Từ bến sông xưa', 'Mây qua dốc nhỏ', 'Tháng chạp trên những mái nhà',
    'Lá trong vườn', 'Bức thư viết dở', 'Phía bên kia triền đê', 'Màu của gió',
    'Lời hẹn tháng ba', 'Con đường về biển', 'Giữa hai mùa nước', 'Ngày cũ',
  ];
  const records = Array.from({length: 23}, (_, n) => ({
    id: randomUUID(), title: titles[22 - n] ?? 'Đọc lại trong một chiều mưa ' + (n + 1), order: n,
  }));
  const statements = records.map(({ id, title, order }) => {
    const author = authors[order % authors.length].id;
    const source = 'Mưa bên bậc cửa rồi lặng.';
    const hash = createHash('sha256').update('vink-document-content');
    for (const text of ['default', title, source]) {
      const bytes = Buffer.from(text);
      const length = Buffer.alloc(8);
      length.writeBigUInt64BE(BigInt(bytes.length));
      hash.update(length).update(bytes);
    }
    return `
      INSERT INTO works(id,owner_id) VALUES ('${id}', '${author}');
      INSERT INTO revisions(id,work_id,title,document,content_hash,created_by) VALUES
        ('${id}', '${id}', '${title}', '${JSON.stringify({format:'default', source})}', '${hash.digest('hex')}', '${author}');
      INSERT INTO work_publications(work_id,audience,lifecycle,generation,intent_revision_id,intent_generation,
        pointer_revision_id,pointer_intent_generation,ever_public,public_epoch)
      VALUES ('${id}', 'public', 'active', 2, '${id}', 2, '${id}', 2, ARRAY['${id}'::uuid], 1);
      INSERT INTO publications(work_id,revision_id,generation,published_at)
      VALUES ('${id}', '${id}', 2, '2026-01-01');
      INSERT INTO saved_works(principal_id,work_id,generation,saved_at)
      VALUES ('${principal}', '${id}', 2, now() - (22 - ${order}) * interval '1 day');`;
  }).join('\n');
  sql(`BEGIN; ${attribution} ${statements} COMMIT;`);
  return records;
}

async function libraryPages(page, { base, check, principal, records }) {
  const recent = records.slice(-16).reverse();
  sql(`BEGIN;
    UPDATE author_profiles SET setup_complete=true WHERE principal_id='${principal}';
    DELETE FROM recent_reads WHERE principal_id='${principal}';
    INSERT INTO recent_reads(principal_id,work_id,opened_at) VALUES
    ${recent.map(({id}, i) =>
      "('" + principal + "', '" + id + "', now() - interval '" + (i * 3) + " hours')"
    ).reverse().join(',')};
    COMMIT;`);
  const row = q('#recent-works');
  await page.goto(base + '/me');
  await page.waitFor(`document.querySelectorAll('#recent-works li').length === 15 &&
    document.querySelectorAll('#saved-preview li').length === 3 && ${q('#view-profile-link')}`,
    '#1117 complete previews and confirmed account');
  check(await page.eval(`fetch('/api/v1/me/recent-reads', {
    headers:{'X-Vink-Expected-Principal':'${principal}'}, cache:'no-store'
  }).then(r => r.ok ? r.json() : null).then(data =>
    data?.items?.length === 16 && data.items.every(({work_id}, i) =>
      (i === 15 ? !document.getElementById('recent-open-' + work_id) :
      ${row}.children[i].firstElementChild.id === 'recent-open-' + work_id)))`),
    '#1117 API retains 16 and the account previews only the 15 newest in order');
  check(await page.eval(`!${q('section[aria-labelledby=recent-heading] .vk-library-head a')} &&
    ${q('#saved-profile-link')}.textContent.includes('Xem tất cả') &&
    [${q('#recent-prev')}, ${q('#recent-next')}].every(b => getComputedStyle(b).borderTopWidth === '0px')`),
    '#1117 borderless controls and only Saved has the full list link');
  const at = (first, visible) => `(() => {
    const row = ${row}, bounds = row.getBoundingClientRect();
    const hits = [...row.children].filter(li => {
      const r = li.getBoundingClientRect();
      return r.left >= bounds.left - 1 && r.right <= bounds.right + 1;
    });
    return hits.length === ${visible} && hits[0] === row.children[${first}] &&
      Math.abs(hits[0].getBoundingClientRect().left - bounds.left) <= 1;
  })()`;
  for (const [width, height, theme, size] of [[1440,960,'light',3], [834,960,'dark',3], [390,844,'light',2]]) {
    await page.viewport(width, height);
    await page.eval(`document.documentElement.dataset.theme = '${theme}';
      scrollTo(0,0); document.fonts.ready`);
    await page.waitFor(at(0, size) + " && " + q('#recent-prev') + ".getAttribute('aria-disabled') === 'true'",
      '#1117 first page at ' + width);
    check(await page.eval(`document.scrollingElement.scrollWidth <= innerWidth + 1 &&
      [...${row}.querySelectorAll('.vk-library-byline')].every(el =>
        el.clientHeight < 32 && el.scrollWidth <= el.clientWidth + 1)`),
      '#1117 compact author lines fit at ' + width);
    check(await page.eval(`[...document.querySelectorAll('.vk-library a.vk-library-card')].every(card => {
      const box = selector => card.querySelector(selector).getBoundingClientRect();
      const title = box('strong'), author = box('.vk-library-byline'), time = box('time');
      const saved = !!card.closest('#saved-preview');
      // Direction B: the public excerpt sits between title and author, except on the two-card
      // pages of Đọc gần đây; Đã lưu keeps its bookmark at the card's trailing edge.
      const excerpt = card.querySelector('.vk-library-excerpt');
      const shown = !!excerpt && getComputedStyle(excerpt).display !== 'none';
      const above = shown ? excerpt.getBoundingClientRect() : title;
      const excerptLayout = shown === (saved || ${size} > 2)
        && (!shown || (excerpt.textContent === 'Mưa bên bậc cửa rồi lặng.' && above.top >= title.bottom - 1));
      const trailing = !saved || card.getBoundingClientRect().right - box('.vk-ui-icon').right <= 25;
      // Đọc gần đây opens with “Đã đọc …” above the title; Đã lưu ends its author line with
      // the publication time.
      const layout = saved ? time.left > author.right && time.top < author.bottom
        : time.bottom <= title.top + 1 && card.querySelector('.vk-library-eyebrow')?.textContent.startsWith('Đã đọc');
      const nameStyle = getComputedStyle(card.querySelector('.vk-library-byline'));
      const titleStyle = getComputedStyle(card.querySelector('strong'));
      return layout && excerptLayout && trailing && author.top >= above.bottom + 3
        && nameStyle.color === titleStyle.color && nameStyle.fontFamily !== titleStyle.fontFamily
        && nameStyle.color !== getComputedStyle(card.querySelector('time')).color
        && time.right <= card.getBoundingClientRect().right + 1
        && (!saved || time.right < box('.vk-ui-icon').left);
    })`), 'Library keeps the title, excerpt and timestamps clear at ' + width);
    const capture = suffix => page.capture(`account-pages-${width}-${theme}-${suffix}`, {
      boundary:'real-reader-library', requiredTargets:['#settings-link','#recent-works','#saved-preview'],
    });
    const inspect = buildOverflowInspectionScript();
    const overflow = evaluateOverflowReport(await page.eval(inspect));
    check(overflow.ok && await page.eval(at(0, size)),
      'Recent cards fit on their own pages and inspection restores the first page at ' + width + ': ' + overflow.reasons.join('; '));
    // Negative control: move the last visible card across the right edge.
    check(await page.eval(`(() => {
      const card = ${row}.children[${size - 1}].firstElementChild;
      try {
        card.style.translate = '8px';
        return ${inspect}.clippedTargets.some(target => target.selector === '#' + card.id);
      } finally { card.style.removeProperty('translate'); }
    })()`), 'Partial clipping of a Recent card is still rejected at ' + width);
    await capture('first');
    if (width === 390) {
      await page.send('Emulation.setTouchEmulationEnabled', { enabled:true, maxTouchPoints:1 });
      try {
        const y = await page.eval(`${row}.getBoundingClientRect().top + 50`);
        const touch = (type, x) => page.send('Input.dispatchTouchEvent', {
          type, touchPoints:x ? [{x, y}] : [],
        });
        await touch('touchStart', 336);
        for (const x of [306, 260, 205, 150, 108, 60]) await touch('touchMove', x);
        await touch('touchEnd');
        await page.waitFor(at(2, 2), '#1117 swipe snaps to the next pair');
        await capture('swipe');
      } finally {
        await page.send('Emulation.setTouchEmulationEnabled', {enabled:false});
      }
    } else {
      for (let offset = size; offset < 15; offset += size) {
        await page.click('#recent-next');
        await page.waitFor(at(offset, Math.min(size, 15 - offset)), '#1117 page starts at ' + offset);
      }
      check(await page.eval(`${q('#recent-next')}.getAttribute('aria-disabled') === 'true'`),
        '#1117 last page has no forward action at ' + width);
      // Return by the real controls before changing breakpoints. Resizing mid-list
      // keeps the current snap target and is not a request to go to page one.
      for (let offset = Math.floor(14 / size) * size - size; offset >= 0; offset -= size) {
        await page.click('#recent-prev');
        await page.waitFor(at(offset, size), '#1117 previous page starts at ' + offset);
      }
    }
  }
  await page.viewport(1024, 900);
}

function hide(id) {
  sql(`BEGIN;
    DELETE FROM publications WHERE work_id='${id}';
    UPDATE work_publications SET audience='private', generation=generation+1,
      hidden_revision_id=pointer_revision_id, hidden_intent_generation=pointer_intent_generation,
      intent_revision_id=NULL, intent_generation=NULL, pointer_revision_id=NULL, pointer_intent_generation=NULL
    WHERE work_id='${id}';
    COMMIT;`);
}

function deleteByAuthor(id) {
  sql(`BEGIN;
    DELETE FROM publications WHERE work_id='${id}';
    UPDATE work_publications SET audience='private', lifecycle='author_deleted', generation=generation+1,
      deletion_provenance='tombstone', tombstone_revision_id=pointer_revision_id,
      tombstone_intent_generation=pointer_intent_generation,
      intent_revision_id=NULL, intent_generation=NULL, pointer_revision_id=NULL, pointer_intent_generation=NULL
    WHERE work_id='${id}';
    COMMIT;`);
}

function removeByAdmin(id) {
  sql(`BEGIN;
    DELETE FROM publications WHERE work_id='${id}';
    UPDATE work_publications SET audience='private', lifecycle='removed', generation=generation+1,
      intent_revision_id=NULL, intent_generation=NULL, pointer_revision_id=NULL, pointer_intent_generation=NULL
    WHERE work_id='${id}';
    COMMIT;`);
}

function restore(id) {
  sql(`BEGIN;
    UPDATE work_publications SET audience='public', generation=generation+1,
      intent_revision_id='${id}', intent_generation=generation+1,
      pointer_revision_id='${id}', pointer_intent_generation=generation+1,
      hidden_revision_id=NULL, hidden_intent_generation=NULL WHERE work_id='${id}';
    INSERT INTO publications(work_id,revision_id,generation,published_at) VALUES ('${id}','${id}',4,'2026-01-01');
    COMMIT;`);
}

async function projection(page, id) {
  return page.eval(`fetch('${list}').then(r => r.json()).then(p => {
    const row = p.items.find(row => row.work_id === '${id}');
    return row && {kind:row.kind, keys:Object.keys(row).sort(), savedAt:row.saved_at};
  })`);
}

export async function savedProfileLifecycle(page, { args, check, paths }) {
  const { base } = args;
  const { path } = paths;
  const principal = await page.eval("fetch('/api/v1/auth/session').then(r => r.json()).then(s => s.principal_id)");
  const records = seed(principal);
  const [secondPage] = records;
  const [withdrawn, deleted, admin] = records.slice(-3);
  const latest = records.at(-4);
  try {
    await libraryPages(page, { base, check, principal, records });
    removeByAdmin(admin.id);
    await page.goto(base + path);
    await page.waitFor(`${count(20)} && ${q('#saved-more')}`, '#389 first page has 20 shown rows');
    check(await page.eval(`${q('#saved-list li:first-child')}?.id === 'saved-row-${deleted.id}' && !${q(row(admin.id))}`),
      '#389 newest first and admin-removed source is omitted');
    const original = await projection(page, withdrawn.id);
    const append = await holdAnswer(page, 'GET', list);
    await page.click('#saved-more');
    check(await append.held() === 200, '#389 holds the real cursor page before testing transport failure');
    await append.finish(true, true);
    await page.waitFor(`${count(20)} && ${q('#saved-more')}?.textContent.trim() === 'Thử lại'`, '#389 append failure keeps the current page');
    await page.eval("document.querySelector('#saved-more').focus()");
    await page.key('Enter');
    await page.waitFor(`${count(records.length - 1)} && ${q(open(secondPage.id))}`, '#389 cursor retry appends each remaining row once');
    await page.waitFor(`document.activeElement?.id === 'saved-tail' &&
      ${q('#saved-tail')}.textContent.trim() === ''`, '#612 the exhausted list keeps the keyboard focus target without footer copy');

    await page.click(open(secondPage.id));
    await page.waitFor(`location.pathname.startsWith('/w/${secondPage.id}/') && ${q('#reader-paper')}`, '#389 opens a second-page work');
    await page.eval('history.back()');
    await page.waitFor(`${count(records.length - 1)} && document.activeElement?.id === 'saved-open-${secondPage.id}'`,
      '#389 revalidates both pages and restores a second-page anchor');

    await page.click(open(withdrawn.id));
    await page.waitFor(`location.pathname.startsWith('/w/${withdrawn.id}/') && ${q('#reader-paper')}`, '#389 prepares Back to a withdrawn work');
    hide(withdrawn.id);
    deleteByAuthor(deleted.id);
    await page.eval('history.back()');
    await page.waitFor(`${q(row(withdrawn.id))}?.textContent.includes('Nội dung đã được ẩn') &&
      ${q(row(deleted.id))}?.textContent.includes('Nội dung đã được tác giả xoá') && document.activeElement?.id === 'saved-heading'`,
      '#389 revoked Back anchor falls back to the verified heading');
    const projected = await Promise.all([projection(page, withdrawn.id), projection(page, deleted.id)]);
    check(projected[0]?.kind === 'hidden' && projected[0].keys.join() === 'generation,kind,work_id' &&
      projected[1]?.kind === 'author_deleted' &&
      projected[1].keys.join() === 'author,first_published_at,generation,kind,work_id' &&
      await page.eval(`[${q(row(withdrawn.id))}, ${q(row(deleted.id))}].every(el => !el.querySelector('a,.vk-public-row__title'))`),
      '#389 both neutral projections have only their permitted fields and render no Reader link');
    check(await page.eval(`!${q(row(withdrawn.id))}.querySelector('time,.vk-saved-byline') &&
      !!${q(row(deleted.id))}.querySelector('.vk-saved-byline__name')?.textContent.trim() &&
      !!${q(row(deleted.id))}.querySelector('time[datetime]') &&
      /^\\d{2}:\\d{2}, \\d{2}\\/\\d{2}\\/\\d{4}$/.test(${q(row(deleted.id))}.querySelector('time').textContent.trim()) &&
      !${q(row(deleted.id))}.textContent.includes('Đăng lần đầu') &&
      !${q(row(deleted.id))}.textContent.includes(${JSON.stringify(deleted.title)})`),
      'VDR-SAVED-WORKS@r3 only the deleted row names its author and first public date, never its title');
    check(await page.eval(`[${q(remove(withdrawn.id))}, ${q(remove(deleted.id))}].every(b =>
      b.textContent.trim() === 'Bỏ lưu' && b.getAttribute('aria-label')?.startsWith('Bỏ lưu nội dung'))`),
      '#389 neutral rows name the unsave action in text');
    await page.goto(base + '/me');
    await page.waitFor(`document.querySelectorAll('#saved-preview li').length === 3 &&
      !!document.querySelector('#saved-preview .vk-library-card--neutral')`, 'ACC-04 preview keeps the unreadable rows');
    check(await page.eval(`(() => {
      const cards = [...document.querySelectorAll('#saved-preview li > *')];
      const neutral = cards.filter(card => card.matches('.vk-library-card--neutral'));
      const readable = cards.filter(card => card.matches('a'));
      return neutral.length === 2 && readable.length === 1
        && neutral.some(card => card.textContent.includes('Nội dung đã được tác giả xoá'))
        && neutral.some(card => card.textContent.includes('Nội dung đã được ẩn'))
        && neutral.every(card => !card.querySelector('a,strong')
          && card.getBoundingClientRect().height <= readable[0].getBoundingClientRect().height * 1.25
          && card.getBoundingClientRect().height >= readable[0].getBoundingClientRect().height * 0.75)
        && neutral.filter(card => card.querySelector('.vk-saved-byline') && card.querySelector('time')).length === 1;
    })()`), 'ACC-04 unreadable cards sit with the others at a comparable height');
    for (const [width, height, theme] of [[390, 844, 'dark'], [1280, 900, 'light']]) {
      await page.viewport(width, height);
      await page.eval(`document.documentElement.dataset.theme = '${theme}'`);
      await page.capture(`account-saved-unreadable-${width}-${theme}`, {
        boundary: 'real-reader-library', requiredTargets: ['#saved-preview'],
      });
    }
    await page.goto(base + path);
    await page.waitFor(`${q(row(deleted.id))} && ${q(row(withdrawn.id))}`, 'ACC-04 full list still keeps both rows');
    await page.capture('saved-list-unreadable-1280-light', {
      boundary: 'real-reader-library', requiredTargets: ['#saved-list'],
    });
    await page.eval(`delete document.documentElement.dataset.theme`);
    await page.viewport(1024, 900);

    restore(withdrawn.id);
    await page.reload();
    await page.waitFor(q(open(withdrawn.id)), '#389 public restoration brings back the work');
    check((await projection(page, withdrawn.id))?.savedAt === original?.savedAt,
      '#389 restored publication keeps the original save time');
    await page.click(remove(deleted.id));
    await page.waitFor(`!${q(row(deleted.id))} && ${q('#saved-snack')}?.textContent.trim() === 'Đã bỏ lưu.'`,
      '#389 deleted row can be cleared with a neutral announcement');

    const pair = list + '/' + latest.id;
    const current = await page.eval(`fetch('${pair}').then(r => r.json()).then(pair => pair.generation)`);
    const advanced = await page.eval(`fetch('${pair}?expected_generation=${current}', {
      method:'PUT', headers:{'X-Vink-Expected-Principal':'${principal}'}
    }).then(r => r.status)`);
    check(advanced === 200, '#389 another intent advances the pair generation via the real API');
    const readback = captureRequest(page, 'GET', pair);
    const conflict = await holdAnswer(page, 'DELETE', pair);
    await page.click(remove(latest.id));
    check(await conflict.held() === 409, '#389 obsolete generation gets a real 409 and leaves the row in place');
    await conflict.finish(false, true);
    await page.waitFor(`${q(row(latest.id))}?.textContent.includes('Chưa bỏ lưu được.')`, '#389 checks the same pair after conflict');
    check(readback.count() === 1, '#389 409 triggers one authoritative read of the same pair');
    readback.close();
    await page.click(row(latest.id) + ' .vk-saved-row__error button');
    await page.waitFor(`!${q(row(latest.id))}`, '#389 an explicit retry uses the newly confirmed generation');
  } finally {
    // Memberships are private test data. The standalone runner drops the scratch DB and fixtures.
    sql(`DELETE FROM saved_works WHERE principal_id='${principal}' AND work_id IN (${records.map(({id}) => "'" + id + "'").join(',')});`);
  }
}
