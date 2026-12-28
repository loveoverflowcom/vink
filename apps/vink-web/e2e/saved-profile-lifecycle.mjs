import { standaloneFixtureSql as sql } from './author-fixtures.mjs';
import { createHash, randomUUID } from 'node:crypto';
import { captureRequest, holdAnswer } from './auth-browser-network.mjs';
import { q } from './auth-smoke.mjs';
import { buildOverflowInspectionScript, evaluateOverflowReport } from './visual-evidence.mjs';

const list = '/api/v1/me/saved-works';
const open = (id) => '#saved-open-' + id;
const explain = (id) => '#saved-explain-' + id;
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
    INSERT INTO author_profiles(principal_id,current_handle,avatar_id) VALUES ('${id}', '${handle}', 'literary-fountain-nib');`).join('\n');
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
  // A lone recent read fills its row and keeps the excerpt at every width.
  sql(`BEGIN;
    DELETE FROM recent_reads WHERE principal_id='${principal}';
    INSERT INTO recent_reads(principal_id,work_id,opened_at) VALUES ('${principal}', '${recent[0].id}', now());
    COMMIT;`);
  await page.goto(base + '/me');
  await page.waitFor(`document.querySelectorAll('#recent-works li').length === 1 &&
    document.querySelectorAll('#saved-preview li').length === 3`, 'one recent read beside the saved preview');
  for (const width of [1440, 834, 390, 320]) {
    await page.viewport(width, 900);
    await page.eval('new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
    const lone = await page.eval(`(() => {
      const row = document.querySelector('#recent-works'), card = row.querySelector('a');
      const gap = document.querySelector('#saved-preview-heading').closest('section').getBoundingClientRect().top
        - row.closest('section').getBoundingClientRect().bottom;
      return { fills: Math.abs(card.getBoundingClientRect().width - row.clientWidth) <= 1,
        still: row.scrollWidth <= row.clientWidth + 1 && document.querySelector('#recent-next').getClientRects().length === 0,
        excerpt: getComputedStyle(card.querySelector('.vk-library-excerpt')).display !== 'none', gap: Math.round(gap) };
    })()`);
    check(lone.fills && lone.still && lone.excerpt && lone.gap === (width >= 760 ? 24 : 16),
      `a lone recent read fills the row and the sections stay apart at ${width}px ` + JSON.stringify(lone));
    if (width === 1440 || width === 390) await page.capture(`account-library-lone-${width}`, {
      boundary:'real-reader-library', requiredTargets:['#recent-works','#saved-preview'] });
  }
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
  await page.waitFor(`document.querySelectorAll('#recent-works li').length === 8 &&
    document.querySelectorAll('#saved-preview li').length === 3 && ${q('#view-profile-link')}`,
    '#1117 complete previews and confirmed account');
  check(await page.eval(`fetch('/api/v1/me/recent-reads', {
    headers:{'X-Vink-Expected-Principal':'${principal}'}, cache:'no-store'
  }).then(r => r.ok ? r.json() : null).then(data =>
    data?.items?.length === 16 && data.items.every(({work_id}, i) =>
      (i >= 8 ? !document.getElementById('recent-open-' + work_id) :
      ${row}.children[i].firstElementChild.id === 'recent-open-' + work_id)))`),
    '#1117 API retains 16 and the account previews only the 8 newest in order');
  check(await page.eval(`!${q('section[aria-labelledby=recent-heading] .vk-library-head a')} &&
    ${q('#saved-profile-link')}.textContent.includes('Xem tất cả') &&
    [${q('#recent-prev')}, ${q('#recent-next')}].every(b => getComputedStyle(b).borderTopWidth === '0px')`),
    '#1117 borderless controls and only Saved has the full list link');
  // Card n rests at the leading edge; at the start the next one peeks past the trailing edge.
  const at = first => `Math.abs(${row}.children[${first}].getBoundingClientRect().left - ${row}.getBoundingClientRect().left) <= 1`;
  for (const [width, height, theme] of [[1440,960,'light'], [834,960,'dark'], [390,844,'light'], [320,844,'dark']]) {
    await page.viewport(width, height);
    await page.eval(`document.documentElement.dataset.theme = '${theme}';
      scrollTo(0,0); document.fonts.ready`);
    await page.waitFor(at(0) + " && " + q('#recent-prev') + ".getAttribute('aria-disabled') === 'true'",
      '#1117 first card at ' + width);
    const peek = await page.eval(`(() => {
      const page = document.documentElement.clientWidth, row = ${row}, edge = Math.min(row.getBoundingClientRect().right, page), first = row.children[0].getBoundingClientRect();
      const cut = [...row.children].map(li => li.getBoundingClientRect()).find(r => r.left < edge && r.right > edge + 1);
      const heading = document.querySelector('#recent-heading').getBoundingClientRect();
      return { page, shown: cut ? Math.round(edge - cut.left) : 0, card: Math.round(first.width), whole: first.right <= edge,
        aligned: Math.abs(first.left - heading.left) <= 1, bleeds: innerWidth >= 760 || Math.abs(edge - page) <= 1 };
    })()`);
    check(peek.whole && peek.aligned && peek.bleeds && peek.shown >= 24 && (width >= 760 || Math.abs(peek.card - (peek.page - 64)) <= 1) && (width !== 1440 || peek.card === 340),
      '#1117 one whole card starts on the heading axis and the next one peeks at ' + width + ' ' + JSON.stringify(peek));
    check(await page.eval(`['#edit-profile-link', '#settings-link'].every(id => {
      const link = document.querySelector(id), face = link.getBoundingClientRect(), range = document.createRange();
      range.selectNodeContents(link);
      const label = range.getBoundingClientRect();
      return label.left >= face.left + 4 && label.right <= face.right - 4;
    })`), 'Chỉnh hồ sơ and Cài đặt keep their labels inside the buttons at ' + width);
    check(await page.eval(`document.scrollingElement.scrollWidth <= innerWidth + 1 &&
      [...${row}.querySelectorAll('.vk-library-meta')].every(el =>
        el.clientHeight < 32 && el.scrollWidth <= el.clientWidth + 1)`),
      '#1117 author and time stay on one line at ' + width);
    check(await page.eval(`[...document.querySelectorAll('#recent-works a.vk-library-card')].every(card => {
      const box = selector => card.querySelector(selector).getBoundingClientRect();
      const title = box('strong'), excerpt = box('.vk-library-excerpt'), author = box('.vk-library-byline'), time = box('.vk-library-time');
      return card.querySelector('.vk-library-excerpt').textContent === 'Mưa bên bậc cửa rồi lặng.' && excerpt.top >= title.bottom - 1
        && author.top >= excerpt.bottom && time.left >= author.right && time.right <= card.getBoundingClientRect().right + 1
        && card.querySelector('.vk-library-time').textContent.startsWith('·Đọc ')
        && getComputedStyle(card.querySelector('.vk-library-byline')).color === getComputedStyle(card).color
        && getComputedStyle(card.querySelector('time')).color !== getComputedStyle(card).color;
    })`), 'Recent cards show title, excerpt, then author and reading time at ' + width);
    check(await page.eval(`(() => {
      const rows = [...document.querySelectorAll('#saved-preview > .vk-saved-row')], heading = document.querySelector('#saved-preview-heading').getBoundingClientRect();
      return rows.length === 3 && rows.every((row, index) => {
        const box = selector => row.querySelector(selector).getBoundingClientRect(), edge = row.getBoundingClientRect();
        const title = box('h3'), excerpt = box('.vk-library-excerpt'), foot = box('.vk-saved-row__meta'), mark = box('.vk-saved-row__action svg');
        const style = getComputedStyle(row), face = getComputedStyle(row.querySelector('.vk-saved-card'));
        return Math.abs(title.left - heading.left) <= 1 && excerpt.top >= title.bottom - 1 && foot.top >= excerpt.bottom - 1
          && Math.abs(foot.width - edge.width) <= 1 && title.right <= mark.left && Math.abs(mark.right - edge.right) <= 1
          && face.backgroundColor === 'rgba(0, 0, 0, 0)' && style.borderTopWidth === (index ? '1px' : '0px')
          && box('.vk-saved-row__action button').height >= 48;
      });
    })()`), 'Saved preview uses flat rows on the heading axis, parted by a hairline, at ' + width);
    const capture = suffix => page.capture(`account-pages-${width}-${theme}-${suffix}`, {
      boundary:'real-reader-library', requiredTargets:['#settings-link','#recent-works','#saved-preview'],
    });
    const inspect = buildOverflowInspectionScript();
    const overflow = evaluateOverflowReport(await page.eval(inspect));
    check(overflow.ok && await page.eval(at(0)),
      'Each Recent card fits once scrolled to and inspection restores the first card at ' + width + ': ' + overflow.reasons.join('; '));
    // Negative control: push the resting card across the leading edge.
    check(await page.eval(`(() => {
      const card = ${row}.children[0].firstElementChild;
      try {
        card.style.translate = '-8px';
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
        await page.waitFor(at(1), '#1117 swipe snaps to the next card');
        await capture('swipe');
      } finally {
        await page.send('Emulation.setTouchEmulationEnabled', {enabled:false});
      }
    } else {
      const last = `${q('#recent-next')}.getAttribute('aria-disabled') === 'true'`;
      const whole = n => `(() => { const r = ${row}.children[${n}].getBoundingClientRect(), b = ${row}.getBoundingClientRect(); return r.left >= b.left - 1 && r.right <= b.right + 1; })()`;
      for (let card = 1; !await page.eval(last); card++) {
        await page.click('#recent-next');
        await page.waitFor(`${at(card)} || (${last} && ${whole(7)})`, '#1117 Bài sau moves one card to ' + card);
      }
      check(await page.eval(whole(7)), '#1117 the eighth card is whole at the last stop at ' + width);
    }
    // Return by the real controls before changing breakpoints.
    for (let step = 0; step < 8 && !await page.eval(at(0)); step++) {
      const from = await page.eval(`${row}.scrollLeft`);
      await page.click('#recent-prev');
      await page.waitFor(`${row}.scrollLeft < ${from} - 2 && [...${row}.children].some(li =>
        Math.abs(li.getBoundingClientRect().left - ${row}.getBoundingClientRect().left) <= 1)`, '#1117 Bài trước moves back one card');
    }
    await page.waitFor(at(0) + " && " + q('#recent-prev') + ".getAttribute('aria-disabled') === 'true'", '#1117 back at the first card');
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

async function checkNeutralLayout(page, check, selector) {
  const cards = `[...document.querySelectorAll('${selector}')]`;
  await page.waitFor(`${cards}.slice(0,2).every(row => row.querySelector('.vk-saved-byline img')?.naturalWidth > 0)`,
    'both neutral rows show their real profile images in ' + selector);
  check(await page.eval(`(() => {
    const [deleted, hidden] = ${cards};
    return deleted.querySelector('.vk-saved-byline__name').textContent === 'Minh An'
      && hidden.querySelector('.vk-saved-byline__name').textContent === 'Trịnh Uyên Khiết'
      && deleted.querySelector('.vk-saved-neutral__mark').innerHTML === hidden.querySelector('.vk-saved-neutral__mark').innerHTML
      && [deleted, hidden].every(el => el.querySelector('.vk-ui-avatar').getBoundingClientRect().width === 20
        && !!el.querySelector('time[datetime]') && !el.querySelector('a,strong,.vk-saved-row__excerpt')
        && !el.textContent.includes('Mưa bên bậc cửa rồi lặng.') && !el.textContent.includes('Đăng lần đầu'));
  })()`), 'deleted then hidden, same icon, 20px avatar, author and date in ' + selector);
  await captureNeutralRows(page, check, selector, selector.startsWith('#saved-preview') ? 'account-saved' : 'saved-list');
}

async function explainRows(page, check, selector, name) {
  const modal = '#saved-explanation';
  for (const [index, reason, author, kind] of [
    [1, 'không còn trên Vink', 'Minh An', 'deleted'],
    [2, 'hiện không công khai', 'Trịnh Uyên Khiết', 'hidden'],
  ]) {
    const trigger = selector + ':nth-child(' + index + ') button[aria-haspopup=dialog]';
    const pair = await page.eval(`${q(trigger)}.id.slice('saved-explain-'.length)`);
    const deletes = captureRequest(page, 'DELETE', list + '/' + pair);
    if (index === 1) {
      await page.click(trigger);
    } else {
      await page.eval(`${q(trigger)}.focus()`);
      await page.key('Space');
    }
    await page.waitFor(`${q(modal)}?.matches(':modal') && ${q(modal)}.contains(document.activeElement)`,
      'a native dialog owns focus for ' + kind);
    check(await page.eval(`(() => {
      const d = ${q(modal)}, title = ${q(modal + '-title')}, context = ${q(modal + '-context')};
      return title.textContent === ${q(trigger)}.querySelector('.vk-saved-neutral__title').textContent
        && context.textContent.includes('${author}') && context.textContent.includes('${reason}')
        && context.textContent.includes('Đã lưu') && !d.querySelector('a')
        && d.scrollWidth <= d.clientWidth + 1 && !!d.querySelector('.vk-ui-dialog__icon')
        && ${q(modal + '-close')}.textContent.trim() === 'Đóng'
        && ${q(modal + '-remove')}.textContent.trim() === 'Bỏ lưu';
    })()`), name + ' explains ' + kind + ' and offers an explicit choice');
    await page.capture(name + '-' + kind, { boundary:'real-reader-library', requiredTargets:[modal] });
    if (index === 1) await page.click(modal + '-close');
    else await page.key('Escape');
    await page.waitFor(`!${q(modal)}.open && document.activeElement === ${q(trigger)}`, 'dismissal returns focus to the same item');
    check(deletes.count() === 0, 'opening and closing never unsaves ' + kind);
    deletes.close();
  }
}

async function captureNeutralRows(page, check, selector, prefix) {
  const scenes = [
    [1280, 900, 'light', 100], [1280, 900, 'dark', 100],
    [390, 844, 'light', 100], [390, 844, 'dark', 100],
    [320, 920, 'light', 100], [320, 920, 'light', 200], [320, 920, 'dark', 200],
  ];
  const prepare = async ([width, height, theme, scale]) => {
    await page.viewport(width, height);
    await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 1, y: 1 });
    await page.eval(`document.documentElement.dataset.theme = '${theme}';
      document.documentElement.style.fontSize = '${scale}%';
      document.fonts.ready`);
    await page.eval(`document.querySelector('${selector}').scrollIntoView({block:'start',behavior:'instant'});
      window.scrollBy({top:-90,behavior:'instant'});
      new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))`);
    check(await page.eval(`innerWidth === ${width} && parseFloat(getComputedStyle(document.documentElement).fontSize) === ${16 * scale / 100}`),
      prefix + ' viewport ' + width + ' and text ' + scale + '%');
    return `${prefix}-unreadable-${width}-${theme}-${scale}`;
  };
  // Capture the resting library before any click or keyboard focus from the dialog tests.
  for (const scene of scenes) {
    const [width, , , scale] = scene;
    const name = await prepare(scene);
    await page.waitFor(`[...document.querySelectorAll('${selector} button')].every(b =>
      getComputedStyle(b, '::after').opacity === '0')`, name + ' finishes any pointer transition');
    check(await page.eval(`[...document.querySelectorAll('${selector}')].slice(0,2).every(li => {
      const action = li.querySelector('.vk-ui-icon-button');
      return !li.matches(':hover,:focus-within') && action?.dataset.surface === 'standard'
        && getComputedStyle(action).backgroundColor === 'rgba(0, 0, 0, 0)';
    })`), name + ' has transparent bookmarks and no hover or focus at rest');
    const metrics = await page.eval(`[...document.querySelectorAll('${selector}')].slice(0,3).map(li => {
      const card = li.firstElementChild, box = card.getBoundingClientRect(), style = getComputedStyle(card);
      const rect = sel => li.querySelector(sel)?.getBoundingClientRect();
      return { h: Math.round(box.height), padding: style.paddingBlock, scroll: document.scrollingElement.scrollWidth,
        action: rect('.vk-ui-icon-button')?.height, targetWidth: rect('.vk-ui-icon-button')?.width,
        gap: rect('.vk-saved-neutral__detail')?.top - rect('.vk-saved-neutral__title')?.bottom,
        overflow: [...li.querySelectorAll('.vk-saved-neutral__title,.vk-saved-byline,time,button')].filter(el => {
          const r = el.getBoundingClientRect();
          // The bookmark's glyph ends at the row edge, so its 48px target reaches 12px into the gutter.
          const edge = el.matches('.vk-ui-icon-button') ? el.querySelector('svg').getBoundingClientRect() : r;
          return r.left < box.left - 1 || edge.right > box.right + 1 || r.bottom > box.bottom + 1
            || r.right > document.documentElement.clientWidth
            || el.scrollWidth > el.clientWidth + 1;
        }).map(el => el.className) };
    })`);
    const neutral = metrics.slice(0, 2);
    check(neutral.every(row => !row.overflow.length && row.scroll <= width + 1
      && row.action >= 48 && row.targetWidth >= 48
      && (scale === 200 || (row.padding === '16px' && row.gap >= 5 && row.gap <= 7))
      && (width !== 1280 || (row.h >= 76 && row.h <= 88))),
      name + ' ' + JSON.stringify(metrics));
    await page.capture(name, {boundary: 'real-reader-library', requiredTargets: [selector]});
  }
  for (const scene of scenes) {
    const [width, , theme, scale] = scene;
    if (width === 390 || (width === 1280 && theme === 'light') || scale === 200) {
      await explainRows(page, check, selector, await prepare(scene));
    }
  }
  await page.eval("document.documentElement.style.fontSize = ''; delete document.documentElement.dataset.theme");
  await page.viewport(1280, 900);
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
    check(projected[0]?.kind === 'hidden' && projected[1]?.kind === 'author_deleted' &&
      projected.every(item => item.keys.join() === 'author,first_published_at,generation,kind,work_id'),
      '#389 both neutral projections have only their permitted fields');
    for (const work of [withdrawn, deleted]) {
      check(await page.eval(`(() => {
        const el = ${q(row(work.id))};
        return !el.querySelector('a,.vk-public-row__title') && !el.textContent.includes(${JSON.stringify(work.title)})
          && /^\\d{2}:\\d{2}, \\d{2}\\/\\d{2}\\/\\d{4}$/.test(el.querySelector('time').textContent.trim());
      })()`), 'VDR-SAVED-WORKS@r3 only the first public time remains with the author, never a title or link');
    }
    check(await page.eval(`[${q(remove(withdrawn.id))}, ${q(remove(deleted.id))}].every(b =>
      b.querySelector('[data-icon=bookmark-border]') && b.getAttribute('aria-label')?.startsWith('Bỏ lưu nội dung'))`),
      '#389 neutral rows use the same named bookmark action');
    await page.goto(base + '/me');
    await page.waitFor(`document.querySelectorAll('#saved-preview li').length === 3 &&
      !!document.querySelector('#saved-preview .vk-saved-card[data-neutral]')`, 'ACC-04 preview keeps the unreadable rows');
    check(await page.eval(`(() => {
      const cards = [...document.querySelectorAll('#saved-preview li > *')];
      const neutral = cards.filter(card => card.matches('.vk-saved-card[data-neutral]'));
      const readable = cards.filter(card => card.matches('.vk-saved-card:not([data-neutral])') && card.querySelector('h3 a'));
      return neutral.length === 2 && readable.length === 1
        && neutral.some(card => card.textContent.includes('Nội dung đã được tác giả xoá'))
        && neutral.some(card => card.textContent.includes('Nội dung đã được ẩn'))
        && neutral.every(card => !card.querySelector('a,strong')
          && card.querySelector('button[aria-haspopup=dialog]')
          && card.querySelector('.vk-ui-icon-button [data-icon=bookmark-border]')
          && card.querySelector('.vk-ui-icon-button').getAttribute('aria-label')?.startsWith('Bỏ lưu nội dung')
          && card.getBoundingClientRect().height < readable[0].getBoundingClientRect().height
          && Math.abs(card.getBoundingClientRect().width - readable[0].getBoundingClientRect().width) <= 1)
        && neutral.filter(card => card.querySelector('.vk-saved-byline') && card.querySelector('time')).length === 2;
    })()`), 'ACC-04 unreadable cards keep the same width and fit two compact lines');
    await checkNeutralLayout(page, check, '#saved-preview > li');
    await page.click('#saved-profile-link');
    await page.waitFor(`${q(row(deleted.id))} && ${q(row(withdrawn.id))}`, 'ACC-04 full list still keeps both rows');
    await checkNeutralLayout(page, check, '#saved-list > li');
    await page.viewport(1024, 900);

    sql(`INSERT INTO social_retirements(principal_id, operation_id)
      SELECT owner_id, '${randomUUID()}' FROM works WHERE id='${deleted.id}'`);
    restore(withdrawn.id);
    await page.reload();
    await page.waitFor(q(open(withdrawn.id)), '#389 public restoration brings back the work');
    check((await projection(page, withdrawn.id))?.savedAt === original?.savedAt,
      '#389 restored publication keeps the original save time');
    check(await page.eval(`${q(row(deleted.id))}.querySelector('.vk-saved-byline__name').textContent === 'Tài khoản đã xóa'
      && !${q(row(deleted.id))}.querySelector('.vk-ui-avatar,a,img') && !!${q(row(deleted.id))}.querySelector('time')
      && !${q(row(deleted.id))}.textContent.includes('Minh An')`),
      'a retired account retains only the neutral label and first date');
    await page.click(explain(deleted.id));
    await page.waitFor(`${q('#saved-explanation')}.open`, 'retired account explanation opens');
    check(await page.eval(`!${q('#saved-explanation')}.textContent.includes('Minh An')
      && !${q('#saved-explanation')}.querySelector('img,a')`), 'dialog never revives a retired author');
    await page.key('Escape');
    await page.waitFor(`!${q('#saved-explanation')}.open`, 'closed retired account explanation');
    const unsave = await holdAnswer(page, 'DELETE', list + '/' + deleted.id);
    await page.eval(`${q(remove(deleted.id))}.focus()`);
    await page.key('Enter');
    check(await unsave.held() === 200 && await page.eval(`document.activeElement === ${q(remove(deleted.id))}
      && !!${q(row(deleted.id))}`), 'the neutral button keeps focus and its row while awaiting ACK');
    await unsave.finish();
    await page.waitFor(`!${q(row(deleted.id))} && ${q('#saved-snack')}?.textContent.trim() === 'Đã bỏ lưu.'
      && document.activeElement === ${q(open(withdrawn.id))}`,
      '#389 ACK clears the deleted row with a neutral announcement and focuses the next link');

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

    // Exercise both buttons through the Account entry point with a real write and lost ACK.
    const nextDeleted = records.at(-5);
    hide(withdrawn.id);
    deleteByAuthor(nextDeleted.id);
    await page.viewport(390, 844);
    await page.goto(base + '/me');
    await page.waitFor(`${q(remove(withdrawn.id))} && ${q(remove(nextDeleted.id))}`, 'both preview actions mounted');
    const three = "document.querySelectorAll('#saved-preview > li').length === 3";
    const previewDelete = await holdAnswer(page, 'DELETE', list + '/' + withdrawn.id);
    await page.eval(`${q(remove(withdrawn.id))}.focus()`);
    await page.key('Enter');
    check(await previewDelete.held() === 200 && await page.eval(`${three} &&
      !${q('#saved-explanation')}.open && document.activeElement === ${q(remove(withdrawn.id))} && ${q(remove(withdrawn.id))}.getAttribute('aria-busy') === 'true'`),
      'preview keeps the hidden row and keyboard focus until ACK');
    await previewDelete.finish();
    await page.waitFor(`${three} && !${q(remove(withdrawn.id))} && document.activeElement === ${q(remove(nextDeleted.id))}
      && ${q('#saved-snack')}?.textContent.trim() === 'Đã bỏ lưu.'`, 'preview refills after ACK and focuses the next action');
    const pairDeleted = list + '/' + nextDeleted.id;
    const deletes = captureRequest(page, 'DELETE', pairDeleted);
    const lost = await holdAnswer(page, 'DELETE', pairDeleted);
    await page.click(explain(nextDeleted.id));
    await page.waitFor(`${q('#saved-explanation')}.open`, 'dialog opens before offering to unsave');
    await page.click('#saved-explanation-remove');
    check(await lost.held() === 200 && await page.eval(`!${q('#saved-explanation')}.open && !!${q(row(nextDeleted.id))}
      && ${q(remove(nextDeleted.id))}.getAttribute('aria-busy') === 'true'`), 'dialog invokes the same pending unsave');
    await lost.finish(true, true);
    const recovery = row(nextDeleted.id) + ' .vk-saved-row__error button';
    await page.waitFor(`${q(recovery)}?.textContent.trim() === 'Kiểm tra lại'`, 'lost preview ACK retains the row for recovery');
    await page.click(recovery);
    await page.waitFor(`${three} && !${q(remove(nextDeleted.id))} && location.pathname === '/me'`,
      'checking the pair confirms removal and refills the preview in place');
    check(deletes.count() === 1, 'preview readback never sends a second DELETE');
    deletes.close();
    await page.viewport(1024, 900);
  } finally {
    // Memberships are private test data. The standalone runner drops the scratch DB and fixtures.
    sql(`DELETE FROM saved_works WHERE principal_id='${principal}' AND work_id IN (${records.map(({id}) => "'" + id + "'").join(',')});`);
  }
}
