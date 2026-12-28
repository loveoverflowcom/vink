import { confirmTwice, checkPending } from './confirm-dialog.mjs';
import { appearanceValue, chooseAppearance } from './appearance-menu.mjs';
import { openSettings } from './auth-smoke.mjs';
// #292/#293. Real Chrome, password sessions, App and scratch PostgreSQL.
// The works/comments and retirement are controlled fixtures, not account deletion.
import { createHash, randomUUID } from 'node:crypto';
import { requestBody, SCHEMAS } from './protobuf-request.mjs';
import { authorFixtureSql } from './author-fixtures.mjs';
import { fill, q } from './auth-smoke.mjs';
import { captureRequest } from './auth-browser-network.mjs';
import { avatarPicker, holdAvatarAccountSwitch } from './avatar-picker-smoke.mjs';

const API = '/api/v1/me/profile';
const EDIT = '/me/edit';
const NAME = '#profile-pen-name';
const BIO = '#profile-bio';
const BACK = '#profile-back';
const BIO_SCOPE = '#profile-bio-policy';
const BIO_PUBLIC = BIO_SCOPE + '-everyone';
const BIO_PRIVATE = BIO_SCOPE + '-self';
const save = field => field + '-save';
const cancel = field => field + '-cancel';
const retriesBio = `${q(save(BIO))}?.getAttribute('aria-label')==='Thử lại: Giới thiệu'`;
const checksBio = `${q(save(BIO))}?.getAttribute('aria-label')==='Kiểm tra lần lưu: Giới thiệu'`;
const SAME_NAME = 'Một bút danh tiếng Việt rất dài dùng chung trên tác phẩm và nhận xét';
const own = (page) => page.eval(`fetch('${API}').then(r => r.json())`);
const selector = (id) => '#' + id;

async function edit(page, base) {
  await page.goto(base + EDIT);
  await page.waitFor(q(NAME), 'profile fields for the confirmed account');
}

async function commitName(page) {
  await page.key('Enter');
  await page.waitFor(`${q(NAME + '-feedback')}?.textContent.includes('Đã lưu')`, 'name acknowledged');
}

function literal(text) {
  return "'" + text.replaceAll("'", "''") + "'";
}

function fixture(a, b) {
  const ids = {
    a: randomUUID(), b: randomUUID(), root: randomUUID(),
    reply: randomUUID(), tail: randomUUID(), thread: randomUUID(), tag: randomUUID()
  };
  const works = [a, b].map((actor, i) => {
    const id = i ? ids.b : ids.a;
    const rev = randomUUID();
    const snapshot = randomUUID();
    const title = i ? 'Tác phẩm thứ hai của riêng người viết B' : 'Tác phẩm thứ nhất của riêng người viết A';
    const source = 'Mưa bên bậc cửa rồi lặng.';
    const digest = createHash('sha256').update('vink-document-content');
    for (const text of ['default', title, source]) {
      const bytes = Buffer.from(text);
      const length = Buffer.alloc(8);
      length.writeBigUInt64BE(BigInt(bytes.length));
      digest.update(length).update(bytes);
    }
    return `
      INSERT INTO works(id,owner_id) VALUES (${literal(id)}, ${literal(actor)});
      INSERT INTO revisions(id,work_id,title,document,content_hash,created_by)
      VALUES (${literal(rev)},${literal(id)},${literal(title)},
        ${literal(JSON.stringify({format:'default', source}))},${literal(digest.digest('hex'))},${literal(actor)});
      INSERT INTO work_metadata_snapshots(id, work_id, metadata_version, digest)
      VALUES (${literal(snapshot)},${literal(id)},1,work_metadata_digest(${literal(ids.tag)}, ARRAY[]::uuid[]));
      INSERT INTO work_metadata_snapshot_tags(snapshot_id, slot, tag_id, facet)
      VALUES (${literal(snapshot)},0,${literal(ids.tag)},'form');
      INSERT INTO publications(work_id,revision_id,generation,published_at,metadata_snapshot_id)
      VALUES (${literal(id)},${literal(rev)},1,clock_timestamp(),${literal(snapshot)});`;
  });
  authorFixtureSql(`BEGIN;
    INSERT INTO tags(id,facet,label,slug,status) VALUES (${literal(ids.tag)},'form','Tản văn','tản-văn','active');
    INSERT INTO tag_names(slug,tag_id,kind) VALUES ('tản-văn',${literal(ids.tag)},'canonical');
    UPDATE tag_catalog SET version = version + 1;
    INSERT INTO tag_catalog_changes(catalog_version,operation,tag_id,slug,changed,authority)
    SELECT version,'create',${literal(ids.tag)},'tản-văn',true,'operator' FROM tag_catalog;
    ${works.join('\n')}
    INSERT INTO discussion_threads(id,work_id) VALUES (${literal(ids.thread)},${literal(ids.a)});
    INSERT INTO comments(id,thread_id,kind,root_id,root_kind,reply_to_id,replied_to_reply,author_id,body,review,moderation_version,admission_policy,admission_reason,created_at)
    VALUES
      (${literal(ids.root)},${literal(ids.thread)},'root',NULL,NULL,NULL,false,${literal(a)},'Nhận xét tại gốc','pending',1,'premoderation.v1','policy_premoderation',now()),
      (${literal(ids.reply)},${literal(ids.thread)},'reply',${literal(ids.root)},'root',NULL,false,${literal(b)},'Lời đáp thứ nhất','pending',1,'premoderation.v1','policy_premoderation',now() + interval '1 second'),
      (${literal(ids.tail)},${literal(ids.thread)},'reply',${literal(ids.root)},'root',${literal(ids.reply)},true,${literal(a)},'Gửi lại người vừa trả lời','pending',1,'premoderation.v1','policy_premoderation',now() + interval '2 seconds');
    UPDATE comments SET review='approved', moderation_version=2 WHERE thread_id=${literal(ids.thread)};
    COMMIT;`);
  return ids;
}

async function captureLayouts(page, check, name, target) {
  for (const width of [320, 390, 834, 1024, 1440]) {
    for (const theme of ['light', 'dark']) {
      for (const scale of [100, 200]) {
        await page.viewport(width);
        const facts = await page.eval(`(async () => {
          const root = document.documentElement;
          root.dataset.theme = '${theme}';
          root.style.fontSize = '${scale}%';
          await document.fonts.ready;
          await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
          const targets = [...document.querySelectorAll(${JSON.stringify(target)})];
          const stats = document.querySelector('.vk-profile-work > .vk-work-stats');
          const rem = parseFloat(getComputedStyle(root).fontSize);
          const box = stats?.getBoundingClientRect(), row = stats?.parentElement.getBoundingClientRect();
          const edge = row?.width < 20 * rem ? 'left' : 'right';
          return {
            quiet: !!stats && Math.abs(box[edge] - row[edge]) <= 1
              && parseFloat(getComputedStyle(stats).fontSize) === 0.875 * rem
              && getComputedStyle(stats).columnGap === '14px'
              && [...stats.children].every(el => getComputedStyle(el).columnGap === '5px'
                && el.querySelector('[data-icon]').getBoundingClientRect().width === 20),
            width: root.clientWidth, scroll: root.scrollWidth, targets: targets.length,
            inside: targets.every(el => {
              const rect = el.getBoundingClientRect();
              return rect.width > 0 && rect.left >= -1 && rect.right <= root.clientWidth+1;
            })
          };
        })()`);
        check((name !== 'public' || facts.quiet) && facts.targets > 0 && facts.inside && facts.scroll <= facts.width + 1,
          `#292/#293 ${name} ${width}px ${theme} ${scale}% ${JSON.stringify(facts)}`);
        if (width === 320 && theme === 'dark' && scale === 200 ||
            width === 1440 && theme === 'light' && scale === 100) {
          await page.eval(`${q(target)}.scrollIntoView({block:'start'})`);
          await page.capture(`author-${name}-${width}-${theme}-${scale}`,
            {boundary:'Chrome + App + native Identity + scratch PG', scenario:name, textScale:scale});
        }
      }
    }
  }
  await page.eval("document.documentElement.style.fontSize=''; delete document.documentElement.dataset.theme");
  await page.viewport(1280);
}

// Preserve the caller's real appearance settings across each trip to the profile.
async function profileSettingsLayouts(page, check, route, heading) {
  const previous = await page.eval("document.documentElement.getAttribute('data-theme')");
  const applyTheme = theme => page.eval(`(async () => {
    document.documentElement.dataset.theme = ${JSON.stringify(theme)};
    await document.fonts.ready;
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  })()`);
  try {
    await page.viewport(1280, 900);
    for (const theme of ['light', 'dark']) {
      await applyTheme(theme);
      await page.eval('window.scrollTo(0, 0)');
      await page.capture(`478-settings-${route}-1280-${theme}`, {
        scenario: '478 Profile Settings', role: 'signed-in owner', textScale: 100,
        requiredTargets: [heading, '#quyen-rieng-tu'],
      });
    }
    await page.viewport(320, 800);
    await page.eval("document.documentElement.style.fontSize='200%'");
    await applyTheme('dark');
    const facts = await page.eval(`(() => {
      const root = document.documentElement;
      const rows = [...document.querySelectorAll('#quyen-rieng-tu fieldset')];
      return {
        viewportFits: root.scrollWidth <= root.clientWidth + 1,
        rootFont: getComputedStyle(root).fontSize,
        rows: rows.length,
        stackFits: rows.every(row => {
          const legend = row.querySelector('legend').getBoundingClientRect();
          const tiles = row.querySelector('.vk-ui-segmented').getBoundingClientRect();
          return tiles.top >= legend.bottom - 1 && tiles.left >= 0 && tiles.right <= root.clientWidth + 1;
        }),
      };
    })()`);
    check(facts.viewportFits && facts.rootFont === '32px' && facts.rows === 4 && facts.stackFits,
      `#478 ${route} at 320px and 200% stacks privacy controls without overflow ${JSON.stringify(facts)}`);
  } finally {
    await page.eval(`((theme) => {
      const root = document.documentElement;
      if (theme === null) delete root.dataset.theme;
      else root.dataset.theme = theme;
      root.style.fontSize = '';
    })(${JSON.stringify(previous)})`);
    await page.viewport(1280, 900);
  }
}

async function accountR5Layouts(page, check) {
  const backToHub = async () => {
    await page.click('#library-back');
    await page.waitFor(q('#edit-profile-link'), 'return to account');
  };
  await openSettings(page);
  const choose = (group, value) => chooseAppearance(page, group, value);
  const previous = await page.eval(`[${appearanceValue('theme')}, ${appearanceValue('text')}]`);
  for (const width of [390, 1440]) {
    await page.viewport(width);
    for (const theme of ['light', 'dark']) {
      await choose('theme', theme);
      for (const scale of ['100', '125']) {
        await choose('text', scale);
        await page.waitFor(`document.documentElement.dataset.theme === '${theme}' &&
          (document.documentElement.dataset.text || '100') === '${scale}'`,
          'actual account appearance reached its selected theme and scale');
        await backToHub();
        const header = await page.eval(`(async () => {
          const hero = ${q('.vk-account-status')}, title = ${q('#me-title')};
          hero.scrollIntoView({block:'start'});
          await document.fonts.ready;
          const h = hero.getBoundingClientRect(), t = title.getBoundingClientRect();
          const a = hero.querySelector('.vk-account-avatar').getBoundingClientRect();
          return { parent:h.width, title:t.width, below:t.top>=a.bottom-1,
            inside:t.left>=-1 && t.right<=innerWidth+1 && document.documentElement.scrollWidth<=innerWidth+1 };
        })()`);
        check(header.inside && (width > 390 || header.below && Math.abs(header.parent - header.title) <= 1),
          `account identity reflows at ${width}/${theme}/${scale}`);
        await page.capture(`r5-account-${width}-${theme}-${scale}`, {
          textScale:Number(scale), textScaleLane:'app-appearance-control', requiredTargets:['#me-title'],
        });
        if (scale === '100') {
          await openSettings(page);
          const link = '#profile-privacy-link';
          const privacy = await page.eval(`(() => {
            const row = ${q(link)}, icon = row.querySelector('[data-slot="leading"] svg');
            row.scrollIntoView({block:'center'});
            const r = row.getBoundingClientRect();
            return {glyph:icon.dataset.icon, hidden:icon.getAttribute('aria-hidden'),
              label:row.textContent.trim(), href:row.getAttribute('href'),
              fits:r.left>=0 && r.right<=innerWidth && r.height>=44};
          })()`);
          check(privacy.glyph === 'verified-user-outline' && privacy.hidden === 'true' &&
            privacy.label === 'Quyền riêng tư' && privacy.href === '/settings/privacy' && privacy.fits,
            `Account privacy link and outlined shield at ${width}/${theme}`);
          await page.capture(`r7-account-privacy-${width}-${theme}`, {
            scenario:'Author Profile R7', role:'signed-in owner', textScale:100, requiredTargets:[link],
          });
          await backToHub();
        }
        await page.click('#edit-profile-link');
        await page.waitFor(q(NAME), 'R5 opens from the account');
        const facts = await page.eval(`(() => {
          const back = ${q(BACK)}, r = back.getBoundingClientRect();
          back.scrollIntoView({block:'start'});
          return { hit:r.width>=48 && r.height>=48, inline:!document.querySelector('#profile-save, .vk-profile-form [type=submit]'),
            name:back.getAttribute('aria-label'), href:back.getAttribute('href'),
            inside:document.documentElement.scrollWidth<=innerWidth+1 };
        })()`);
        check(facts.hit && facts.inline && facts.inside && facts.name === 'Về Tài khoản' &&
          facts.href === '/me#edit-profile-link', `profile Back, form and viewport at ${width}/${theme}/${scale}`);
        await page.capture(`r5-profile-${width}-${theme}-${scale}`, {
          textScale:Number(scale), textScaleLane:'app-appearance-control',
          requiredTargets:[BACK, '#edit-profile-heading', NAME],
        });
        await page.click(BACK);
        await page.waitFor("document.activeElement?.id === 'edit-profile-link'", 'R5 Back returns to its account entry');
        await openSettings(page);
      }
    }
  }
  await page.viewport(1280);
  await choose('theme', previous[0]);
  await choose('text', previous[1]);
  await backToHub();
}

// A synthetic persisted event exercises the live-document branch even on a Chrome
// configuration that chooses a fresh document for the real Back traversal below.
async function restoredAttribution(page, check, holdAnswer, { url, endpoint, links, labels, content }) {
  await page.goto(url);
  await page.send('Page.bringToFront');
  const targets = Object.entries(links);
  const linked = targets.map(([selector, href]) =>
    `${q(selector)}?.getAttribute('href')===${JSON.stringify(href)}`).join(' && ');
  await page.waitFor(`document.documentElement.dataset.hydrated==='true' &&
    document.visibilityState==='visible' && ${linked}`, 'fresh linked document before history event');
  await page.eval(`(async () => {
    window.dispatchEvent(new PageTransitionEvent('pageshow'));
    await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
  })()`);
  check(await page.eval(linked), 'ordinary pageshow does not suppress fresh attribution');

  const response = await holdAnswer(page, 'GET', endpoint);
  await page.eval("window.dispatchEvent(new PageTransitionEvent('pageshow', {persisted:true}))");
  check(await response.held() === 200, `persisted pageshow immediately reads ${endpoint}`);
  try {
    const fenced = targets.map(([selector]) => `!${q(selector + '[href]')}`);
    const safe = labels.map(selector =>
      `${q(selector)}?.textContent.includes('Chưa xác nhận được tác giả') &&
        !${q(selector)}.textContent.includes(${JSON.stringify(SAME_NAME)})`);
    await page.waitFor(`${q(content)} && ${[...fenced, ...safe].join(' && ')}`,
      'stale names and links are absent while the current projection is pending');
  } finally {
    await response.finish();
  }
  await page.waitFor(linked, 'the current projection restores the correct links');
}

async function underlineFieldFocus(page, check, theme) {
  const fields = await page.eval(`(async () => {
    const rgb = color => color.match(/[\\d.]+/g).map(Number);
    const luminance = color => rgb(color).slice(0, 3)
      .map(v => v / 255)
      .map(v => v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)
      .reduce((sum, v, i) => sum + v * [0.2126, 0.7152, 0.0722][i], 0);
    const surfaceBg = el => {
      for (; el; el = el.parentElement) {
        const bg = getComputedStyle(el).backgroundColor;
        const alpha = rgb(bg)[3] ?? 1;
        if (alpha === 1) return bg;
      }
      return getComputedStyle(document.body).backgroundColor;
    };
    const settle = async el => {
      await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
      await Promise.all(el.getAnimations().map(animation => animation.finished));
    };
    const facts = [];
    for (const selector of ${JSON.stringify([NAME, BIO])}) {
      const input = document.querySelector(selector);
      const control = input.closest('.vk-ui-field__control');
      input.blur();
      await settle(input);
      const idleShadow = getComputedStyle(input).boxShadow;
      input.focus();
      await settle(input);
      const style = getComputedStyle(input);
      const controlStyle = getComputedStyle(control);
      const stroke = style.boxShadow.match(/rgba?\\([^)]+\\)/)?.[0];
      const fill = surfaceBg(input);
      const colors = stroke && [luminance(stroke), luminance(fill)].sort((a, b) => b - a);
      const focusedStroke = stroke && style.boxShadow.replace(stroke, '').trim().split(/\\s+/);
      facts.push({
        selector, focused: document.activeElement === input,
        transparentInput: style.backgroundColor === 'rgba(0, 0, 0, 0)',
        transparentControl: controlStyle.backgroundColor === 'rgba(0, 0, 0, 0)',
        shadowChanged: style.boxShadow !== idleShadow,
        twoPixelInset: focusedStroke?.includes('inset') &&
          focusedStroke.filter(part => part !== 'inset').join(' ') === '0px -2px 0px 0px',
        controlOutline: controlStyle.outlineStyle, inputOutline: style.outlineStyle,
        contrast: colors ? (colors[0] + 0.05) / (colors[1] + 0.05) : 0,
      });
      input.blur();
    }
    return facts;
  })()`);
  check(fields.every(field => field.focused && field.transparentInput && field.transparentControl &&
    field.shadowChanged && field.twoPixelInset && field.controlOutline === 'none' && field.inputOutline === 'none' && field.contrast >= 3),
    `#921 ${theme} underline fields have a single 2px focus indicator (WCAG 1.4.11) ${JSON.stringify(fields)}`);
}

async function invalidFieldForcedColors(page, check) {
  await page.send('Emulation.setEmulatedMedia', {features:[{name:'forced-colors', value:'active'}]});
  try {
    const outlines = await page.eval(`(() => {
      const input = ${q(NAME)};
      const state = () => {
        const style = getComputedStyle(input);
        return {
          width: style.outlineWidth, style: style.outlineStyle, color: style.outlineColor,
          bottomWidth: style.borderBottomWidth, bottomStyle: style.borderBottomStyle,
        };
      };
      const focused = state();
      input.blur();
      const idle = state();
      input.focus();
      return {forced: matchMedia('(forced-colors: active)').matches,
        invalid: input.getAttribute('aria-invalid') === 'true', focused, idle};
    })()`);
    check(outlines.forced && outlines.invalid && outlines.idle.bottomStyle === 'solid' &&
      outlines.idle.bottomWidth === '2px' && outlines.idle.style === 'none' &&
      outlines.focused.style === 'solid' && outlines.focused.width === '2px',
      `#921 forced colors distinguishes focus from the idle underline error edge ${JSON.stringify(outlines)}`);
  } finally {
    await page.send('Emulation.setEmulatedMedia', {features:[]});
  }
}

// Only ✓ or the keyboard sends. Leaving the field keeps the text, ✕ returns the stored one.
async function confirmPair(page, {check, writes, a}) {
  const box = () => page.eval(`(() => {
    const r = ${q(BIO)}.getBoundingClientRect(), n = ${q(NAME)}.getBoundingClientRect();
    return [n.height, r.top - n.top, r.height].map(Math.round).join();
  })()`);
  await page.waitFor(`!${q(save(NAME))} && !${q(cancel(NAME))}`, 'stored text shows no pair');
  await page.eval(`${q(NAME)}.blur()`);
  const idle = await box();
  await fill(page, NAME, 'Tên chưa bấm lưu');
  await page.waitFor(`${q(save(NAME))} && ${q(cancel(NAME))}`, 'changed text offers ✓ and ✕');
  await page.eval(`${q(BIO)}.focus()`);
  await page.waitFor(`${q(NAME+'-feedback')}?.textContent.includes('Chưa lưu')`, 'leaving the field says it is not saved');
  check(writes.length===0 && (await own(page)).pen_name===a.pen_name &&
    await page.eval(`${q(NAME)}.value==='Tên chưa bấm lưu'`), 'leaving the field sends nothing and keeps the text');
  check(await box()===idle, 'the pair and its status move neither field');
  check(await page.eval(`${q(save(NAME))}.getAttribute('aria-label')==='Lưu bút danh' &&
    ${q(cancel(NAME))}.getAttribute('aria-label')==='Hủy thay đổi bút danh'`), 'actions name the affected field');
  await page.click(cancel(NAME));
  check(await page.eval(`document.activeElement===${q(BIO)}`), 'pointer cancellation leaves focus in the other field');
  await page.waitFor(`${q(NAME)}.value===${JSON.stringify(a.pen_name)} && !${q(save(NAME))}`, '✕ returns the stored name');
  await fill(page, NAME, 'Tên gõ rồi trả lại');
  await fill(page, NAME, a.pen_name);
  await page.waitFor(`!${q(save(NAME))} && !${q(NAME+'-feedback')}`, 'typing back to the stored name leaves nothing to save');
  await fill(page, NAME, '   ');
  await page.key('Tab');
  await page.waitFor(`document.activeElement===${q(save(NAME))}`, 'Tab reaches ✓ after the field');
  await page.key('Enter');
  await page.waitFor(`${q(NAME)}.getAttribute('aria-invalid')==='true' && document.activeElement===${q(NAME)}`,
    'an invalid ✓ returns focus to the text');
  await page.key('Tab');
  await page.key('Tab');
  await page.waitFor(`document.activeElement===${q(cancel(NAME))}`, 'Tab reaches ✕ after ✓');
  await page.key('Enter');
  await page.waitFor(`${q(NAME)}.value===${JSON.stringify(a.pen_name)} && document.activeElement===${q(NAME)}`,
    'a keyboard ✕ returns focus to the text');
  check(writes.length===0, 'cancel and invalid text send no request');

  // Simulate an IME which reports its final value after blur and click.
  await fill(page, BIO, 'Viê');
  await page.eval(`${q(BIO)}.dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true}))`);
  await page.click(save(BIO));
  await page.waitFor(`document.activeElement===${q(BIO)}`, 'a still-composing click returns focus for completion');
  await page.eval(`(() => {
    const el = ${q(BIO)};
    el.value = 'Việt';
    el.dispatchEvent(new CompositionEvent('compositionend',{bubbles:true}));
    ${q(NAME)}.focus();
  })()`);
  await page.waitFor(`${q(BIO+'-feedback')}?.textContent==='Chưa lưu.'`, 'late composition end leaves a draft');
  check(writes.length===0 && (await own(page)).bio===a.bio &&
    await page.eval(`${q(BIO)}.value==='Việt'`), 'neither click during composition nor blur sends a partial word');
  await page.click(cancel(BIO));
}

async function shortcutRecovery(page, {base, openPage, check, holdAnswer, bio}) {
  const peer = await openPage();
  const writes = captureRequest(page, 'PUT', API);
  await page.send('Page.bringToFront');
  try {
    for (const [field, modifiers, stored] of [[NAME, 0, SAME_NAME], [BIO, 2, bio]]) {
      const enter = (type, autoRepeat = false) => page.send('Input.dispatchKeyEvent', {
        type, modifiers, autoRepeat, key:'Enter', code:'Enter', windowsVirtualKeyCode:13,
        nativeVirtualKeyCode:13, ...(type === 'keyDown' ? {text:'\r'} : {}),
      });
      const before = writes.count();
      const held = await holdAnswer(page, 'PUT', API);
      await fill(page, field, 'Nội dung tab một');
      await enter('keyDown');
      check(await held.held() === 200, 'first keydown commits before its response is lost');
      await edit(peer, base);
      await peer.waitFor(`${q(field)}.value==='Nội dung tab một'`, 'peer sees the first write');
      await fill(peer, field, stored);
      await peer.key('Enter', modifiers);
      await peer.waitFor(`${q(field+'-feedback')}?.textContent.includes('Đã lưu')`, 'peer saves newer text');
      const version = (await own(peer)).profile_version;
      await held.finish(true);
      const retry = `${q(save(field))}?.ariaLabel?.startsWith('Thử lại')`;
      await page.waitFor(retry, 'read-back still requires explicit retry');
      await enter('keyDown', true);
      await enter('keyUp');
      const current = await own(page);
      check(writes.count() === before + 1 && current.profile_version === version &&
        current.pen_name === SAME_NAME && current.bio === bio &&
        await page.eval(`${retry} && ${q(field)}.value==='Nội dung tab một'`),
        'holding Enter never overwrites the peer or edits the draft in ' + field);
      await page.key('Escape');
      await page.waitFor(`${q(field)}.value===${JSON.stringify(stored)}`, 'Escape restores peer text');
    }
  } finally {
    writes.close();
    await peer.send('Page.close');
  }
}

async function invalidDraftDuringRecovery(page, {check, holdAnswer}) {
  const writes = captureRequest(page, 'PUT', API);
  const held = await holdAnswer(page, 'PUT', API);
  await fill(page, NAME, 'Tên trước lỗi');
  await page.key('Enter');
  check(await held.held() === 200, 'valid name committed before the invalid draft');
  await fill(page, NAME, '   ');
  await page.key('Enter');
  await page.send('Network.setBlockedURLs', {urls:['*' + API]});
  try {
    await held.finish(true);
    const feedback = q(NAME + '-feedback');
    await page.waitFor(`${q(NAME)}.ariaInvalid==='true' && ${feedback}?.checkVisibility() &&
      ${feedback}.textContent.includes('để kiểm tra.')`, 'validation leaves recovery instructions visible');
  } finally {
    await page.send('Network.setBlockedURLs', {urls:[]});
  }
  await page.click(save(NAME));
  await page.waitFor(`${q(save(NAME))}?.ariaLabel==='Lưu bút danh' && ${q(NAME)}.ariaInvalid==='true'`,
    'successful read-back returns to the validation error');
  check(writes.count() === 1 && (await own(page)).pen_name === 'Tên trước lỗi', 'checking does not resubmit');
  writes.close();
  await fill(page, NAME, SAME_NAME);
  await commitName(page);
}

async function inlineCommits(page, {check, holdAnswer, a, bio}) {
  const writes = [];
  const watch = event => {
    if (event.sessionId !== page.sessionId || event.method !== 'Network.requestWillBeSent') return;
    const {request} = event.params;
    if (request.method === 'PUT' && new URL(request.url).pathname === API) writes.push(requestBody(request, SCHEMAS.saveProfile));
  };
  page.cdp.listeners.push(watch);
  await fill(page, NAME, '   ');
  await page.key('Enter');
  await page.waitFor(`${q(NAME)}.getAttribute('aria-invalid')==='true' && document.activeElement===${q(NAME)}`, 'invalid name retains focus');
  check(await page.eval(`${q(NAME)}.value==='   '`) && writes.length===0, 'invalid name stays local');
  await invalidFieldForcedColors(page, check);
  await page.key('Escape');
  await page.waitFor(`${q(NAME)}.value===${JSON.stringify(a.pen_name)}`, 'Escape restores the acknowledged name');
  await fill(page, NAME, '  ' + a.pen_name + '  ');
  await page.key('Enter');
  check(writes.length===0,'normalized identical name sends no request');
  await confirmPair(page, {check, writes, a});
  // The real fields can hold separate drafts (e.g. user re-entry). Seed the second
  // native input without moving focus, then use keyboard commits on the active field.
  await page.eval(`(() => {
    const el=${q(BIO)};el.value='Đang viết dở';el.dispatchEvent(new InputEvent('input',{bubbles:true}));
  })()`);
  await fill(page, NAME, 'Thử tên');
  await page.eval(`${q(NAME)}.dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true}))`);
  await page.key('Enter');
  check(writes.length===0,'IME Enter cannot commit a partial name');
  await page.eval(`${q(NAME)}.dispatchEvent(new CompositionEvent('compositionend',{bubbles:true}))`);
  const lost = await holdAnswer(page, 'PUT', API);
  await page.key('Enter');
  check(await lost.held()===200 && writes.length===1 && writes[0].bio===a.bio &&
    writes[0].expected_version===a.profile_version && writes[0].pen_name==='Thử tên',
    'first full PUT excludes the unfinished bio');
  check(await page.eval(`${q(save(NAME))}.getAttribute('aria-busy')==='true' &&
    ${q(save(NAME))}.getAttribute('aria-disabled')==='true' && !${q(cancel(NAME))}`), 'the same intent is busy');
  await page.click(save(NAME));
  await page.key('Enter');
  await fill(page, NAME, 'Bản giữa');
  await page.key('Enter');
  await fill(page, NAME, SAME_NAME.normalize('NFD'));
  await page.eval(`${q(BIO)}.focus()`);
  await page.waitFor(`${q(NAME+'-feedback')}?.textContent==='Chưa lưu.'`, 'pending receipt does not describe newer typing');
  await page.eval(`${q(NAME)}.focus()`);
  await page.key('Enter');
  check(writes.length===1 && await page.eval(`!${q(BIO)}.readOnly && !${q(NAME)}.readOnly`),
    'later name commits coalesce and fields stay editable while the real ACK is held');
  await lost.finish(true);
  await page.waitFor(`${q(NAME)}.value===${JSON.stringify(SAME_NAME)} && ${q(NAME+'-feedback')}?.textContent.includes('Đã lưu')`,
    'read-back reconciles lost ACK before sending the latest normalized intent');
  check(writes.length===2 && writes[1].expected_version===a.profile_version+1 && writes[1].bio===a.bio &&
    (await own(page)).pen_name===SAME_NAME && await page.eval(`${q(BIO)}.value==='Đang viết dở'`),
    'one successor write preserves the newer intent, draft and durable version');
  await fill(page, BIO, 'Dòng đầu');
  await page.key('Enter');
  check(writes.length===2,'plain Enter in multiline bio does not save');
  await fill(page, BIO, bio);
  const delayed = await holdAnswer(page, 'PUT', API);
  await page.key('Enter',2);
  check(await delayed.held()===200, 'hold the Bio receipt while tabbing');
  await page.key('Tab');
  await page.waitFor(`document.activeElement===${q(save(BIO))}`, 'pending save receives keyboard focus');
  await delayed.finish();
  await page.waitFor(`${q(BIO+'-feedback')}?.textContent.includes('Đã lưu') &&
    document.activeElement===${q(BIO)}`,'Ctrl+Enter saves bio and removal of the focused action returns focus');
  check((await own(page)).bio===bio && writes.length===3, 'bio read back from the real server');
  page.cdp.listeners=page.cdp.listeners.filter(l=>l!==watch);
  const textWithoutAck = 'Giữ chữ khi mất phản hồi';
  const dropped = await holdAnswer(page,'PUT',API);
  await fill(page,BIO,textWithoutAck);
  await page.key('Enter',2);
  check(await dropped.held()===200 && (await own(page)).bio===textWithoutAck,
    'the real Bio commit is visible to GET while its write response is held');
  await dropped.finish(true);
  await page.waitFor(`${retriesBio} && ${q(cancel(BIO))}`,
    'a matching read-back after a lost ACK offers manual retry');
  check(await page.eval(`${q(BIO)}.value===${JSON.stringify(textWithoutAck)} &&
    !${q(BIO+'-feedback')}?.textContent.includes('Đã lưu')`),
    'matching read-back keeps the text and does not claim a write receipt');
  await fill(page,BIO,bio);
  await page.key('Enter',2);
  await page.waitFor(`${q(BIO+'-feedback')}?.textContent.includes('Đã lưu')`,'restore Bio through a fresh acknowledged write');
  // Drop the next PUT before delivery and its first read-back. Other routes,
  // including session checks, stay connected to their real owners.
  const failed = [];
  const offline = event => {
    if (event.sessionId!==page.sessionId || event.method!=='Fetch.requestPaused') return;
    const {requestId,request}=event.params;
    if (new URL(request.url).pathname===API && !failed.includes(request.method)) {
      failed.push(request.method);
      page.send('Fetch.failRequest',{requestId,errorReason:'InternetDisconnected'}).catch(()=>{});
    } else page.send('Fetch.continueRequest',{requestId}).catch(()=>{});
  };
  page.cdp.listeners.push(offline);
  await page.send('Fetch.enable',{patterns:[{urlPattern:'*'+API,requestStage:'Request'}]});
  await fill(page,BIO,'Chữ chưa lưu');
  await page.key('Enter',2);
  await page.waitFor(`${checksBio} && !${q(cancel(BIO))} && ${q(BIO+'-feedback')}?.textContent.includes('để kiểm tra.')`,'unknown result offers read-back and no way to undo it');
  page.cdp.listeners=page.cdp.listeners.filter(l=>l!==offline);
  await page.send('Fetch.disable');
  check(failed.join(',')==='PUT,GET' && (await own(page)).bio===bio,'unreachable write leaves durable bio alone');
  await page.click(BACK);
  await page.waitFor(q('#profile-leave[open]'),'unknown result protected on Back');
  await page.click('#profile-leave-keep');
  await page.waitFor(q('#edit-profile-link'),'return to Account during unknown result');
  await page.click('#edit-profile-link');
  await page.waitFor(`${q(BIO)}?.value==='Chữ chưa lưu' && ${checksBio}`,
    'route re-entry keeps the uncertain command');
  const retryWrites = captureRequest(page, 'PUT', API);
  await page.click(save(BIO));
  await page.waitFor(`${retriesBio} && ${q(cancel(BIO))} && ${q(BIO+'-feedback')}?.textContent.includes('Chưa xác nhận được lần lưu. Bấm dấu tích để thử lại.')`,'unchanged read-back requires explicit retry');
  check((await own(page)).bio===bio && retryWrites.count()===0,'read-back does not replay an unseen command');
  await page.click(save(BIO));
  await page.waitFor(`${q(BIO+'-feedback')}?.textContent.includes('Đã lưu')`,'explicit retry stored the requested bio');
  check(retryWrites.count()===1 && (await own(page)).bio==='Chữ chưa lưu','one explicit retry writes exactly once');
  retryWrites.close();
  await fill(page,BIO,'');
  await page.click(save(BIO));
  await page.waitFor(`${q(BIO+'-feedback')}?.textContent.includes('Đã lưu')`,'✓ clears the stored bio');
  check((await own(page)).bio===null,'clearing bio is persisted as null');
  // Chromium finishes a native composition on pointer blur before the click.
  const restore = await holdAnswer(page, 'PUT', API);
  const ending = 'nữa.';
  await fill(page,BIO,bio.slice(0,-ending.length));
  await page.send('Input.imeSetComposition', { text:ending, selectionStart:ending.length, selectionEnd:ending.length });
  await page.click(save(BIO));
  check(await restore.held()===200, 'pointer save commits after composition');
  await page.eval(`${q(NAME)}.focus()`);
  await restore.finish();
  await page.waitFor(`${q(BIO+'-feedback')}?.textContent.includes('Đã lưu')`,'✓ restores the bio');
  check(await page.eval(`document.activeElement===${q(NAME)}`), 'a late receipt leaves focus in the new field');
  check((await own(page)).bio===bio, 'pointer save includes the final composed text');
}

async function lateProfileWrites(page, staleTab, readTab, {base, check, holdAnswer, openPage, switchActor, b, bio}) {
  // Hold the profile GET, profile PUT and avatar PUT across one sign-in cycle.
  // Gate the profile PUT first at transport, then before WASM receives its body.
  // Arm both tabs before navigation. Ctrl+Enter can issue the PUT immediately.
  const transport=await holdAnswer(staleTab,'PUT',API);
  // The tab still shows the public profile, which reads the same path when another tab saves.
  const lateOwn=await holdAnswer(readTab,'GET',API,()=>true,{nextDocument:true});
  await readTab.goto(base+EDIT);
  check(await lateOwn.held()===200,'hold A’s real own profile');
  await staleTab.send('Page.bringToFront');
  await fill(staleTab,BIO,'Chờ trả kết quả');
  await staleTab.eval(`(() => {
    const original=window.fetch;
    let release;
    const gate=new Promise(resolve=>{release=resolve});
    window.profileAckGate={release, status:null};
    window.fetch=async function(input,init) {
      const response=await original.call(this,input,init);
      if (new URL(response.url).pathname===${JSON.stringify(API)} && (init?.method ?? input.method)==='PUT') {
        window.fetch=original;
        await response.clone().arrayBuffer();
        window.profileAckGate.status=response.status;
        await gate;
      }
      return response;
    };
  })()`);
  check(await staleTab.eval(`document.activeElement===${q(BIO)} && ${q(BIO)}.value==='Chờ trả kết quả'`),
    'the original account has the intended Bio focused before Ctrl+Enter');
  await staleTab.key('Enter',2);
  check(await transport.held()===200,'hold the real PUT response before Chrome completes the transaction');
  check((await own(page)).bio==='Chờ trả kết quả','A write reached durable commit before sign-out');
  await fill(staleTab,BIO,'Lệnh xếp hàng của phiên cũ');
  await staleTab.key('Enter',2);
  const avatar = await holdAvatarAccountSwitch(await openPage(), {base, check});
  await page.send('Page.bringToFront');
  await switchActor('b');
  await staleTab.waitFor(`!${q(BIO)} || ${q(BIO)}.value===''`,'old private UI fenced while the transport ACK is paused');
  await readTab.waitFor(`${q(BIO)}?.value===''`,'B has its own profile with the old GET outstanding');
  const currentB=await own(page);
  check(currentB.principal_id===b.principal_id && currentB.bio===null,'independent B session and its persisted bio are unchanged');
  await transport.finish(false,true);
  await staleTab.waitFor("window.profileAckGate.status===200",'real PUT body is still gated before application delivery');
  await staleTab.waitFor(`${q(BIO)}?.value==='' && !${q(BIO+'-feedback')}`,'B never adopts A’s draft or pending status');
  await avatar.checkReplacement(b.principal_id);
  await switchActor('a');
  await readTab.waitFor(`${q(BIO)}?.value==='Chờ trả kết quả'`,'A returns with a new generation');
  await fill(readTab,BIO,'Nháp của phiên mới');
  const disposition=await lateOwn.finish(false,true);
  check(await readTab.eval(`${q(BIO)}.value==='Nháp của phiên mới'`),
    `old A response cannot overwrite the new A form (${disposition})`);
  await readTab.key('Escape');
  await staleTab.waitFor(`${q(BIO)}?.value==='Chờ trả kết quả'`,'new A observes only the persisted value');
  await fill(staleTab,BIO,'Chữ mới chưa chốt');
  await staleTab.eval(`(async()=>{
    window.profileAckGate.release();
    await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));
    delete window.profileAckGate;
  })()`);
  check(await staleTab.eval(`${q(BIO)}.value==='Chữ mới chưa chốt' &&
    (${q(BIO+'-feedback')}?.textContent ?? '')===(document.activeElement===${q(BIO)} ? '' : 'Chưa lưu.') &&
    ${q(save(BIO))}?.getAttribute('aria-label')==='Lưu giới thiệu' && !!${q(cancel(BIO))}`) &&
    (await own(staleTab)).bio==='Chờ trả kết quả','late ACK cannot erase new text, claim Saved or send the old queue');
  await fill(staleTab,BIO,bio);
  await staleTab.key('Enter',4);
  await staleTab.waitFor(`${q(BIO+'-feedback')}?.textContent.includes('Đã lưu')`,'Cmd+Enter commits in the new A session');
  check(staleTab.errors.length===0,'session switches with a focused editor and pending writes leave no browser errors');
  await avatar.restoreOriginal();
  await page.send('Page.bringToFront');
}

async function accountProfileRead(page, { base, check, holdAnswer }) {
  const editLink = '#edit-profile-link';
  const read = captureRequest(page, 'GET', API);
  try {
    const pending = await holdAnswer(page, 'GET', API, () => true, { nextDocument: true });
    await page.goto(base + EDIT);
    check(await pending.held() === 200, 'Account journey starts with a real profile read');
    await page.click(BACK);
    await page.waitFor(`location.pathname === '/me' && document.activeElement?.id === 'edit-profile-link'`,
      'return during the first read restores Edit focus');
    check(await page.eval(`!${q('.vk-account-hero .vk-pending-read')} && ${q(editLink)}.querySelector('svg').dataset.icon === 'edit-outline'`),
      'return during the read exposes the Edit link without an address spinner');
    await page.click(editLink);
    await page.waitFor(q('.vk-profile-edit .vk-pending-read'), 'second visit awaits the same initial read');
    check(read.count() === 1, 'navigating within Account and Edit does not restart the pending read');
    await pending.finish(false, true);
    await page.waitFor(q(NAME), 'the shared response makes the form interactive');

    for (let turn = 0; turn < 10; turn++) {
      await page.click(BACK);
      await page.waitFor(`document.activeElement?.id === 'edit-profile-link' &&
        !${q('.vk-account-hero .vk-pending-read')}`, 'warm return keeps the account ready');
      await page.key('Enter');
      await page.waitFor(q(NAME), 'keyboard reopens the warm form');
    }
    check(read.count() === 1, 'ten warm round trips send no additional own-profile GET');
    await page.click(BACK);
    await page.waitFor(q(editLink), 'return to Account for the settings checks');
  } finally {
    read.close();
  }
}

export async function authorProfiles(page, other, {base, openPage, check, holdAnswer, switchActor, textContrast}) {
  console.log('Author Profile and bylines (#292/#293):');
  // The preceding multi-account scenario last opened a different tab.
  await page.send('Page.bringToFront');
  await page.goto(base + '/me');
  await page.waitFor(q('#edit-profile-link'), 'Me shows the profile entry');
  await accountR5Layouts(page, check);
  await accountProfileRead(page, { base, check, holdAnswer });
  await openSettings(page);
  await page.eval(`${q('#profile-privacy-link')}.focus()`);
  await page.key('Enter');
  await page.waitFor("location.pathname === '/settings/privacy' && !location.hash && document.activeElement?.id === 'privacy-heading'",
    'keyboard opens the top-level privacy settings from Account');
  await page.waitFor(q('#profile-followers-list'), 'owner privacy controls loaded');
  await profileSettingsLayouts(page, check, 'privacy', '#privacy-heading');
  for (const part of ['list', 'count']) {
    const id = '#profile-followers-' + part;
    const key = 'followers_' + part;
    const otherKey = part === 'list' ? 'followers_count' : 'followers_list';
    await page.eval(`${q(id+'-everyone')}.focus()`);
    await page.key('ArrowDown');
    await page.waitFor(q(id+'-self:checked:enabled'), 'hide ' + part + ' immediately');
    const hidden = await own(page);
    check(hidden.policies[key] === 'self' && hidden.policies[otherKey] === 'everyone',
      'hiding one Followers field preserves the other');
    await page.eval(`${q(id+'-self')}.focus()`);
    await page.key('ArrowUp');
    await page.waitFor(q(id+'-dialog[open]'), 'confirmation opens for ' + part);
    check(await page.eval(`(() => {
      const cancel = ${q(id+'-cancel')};
      const style = getComputedStyle(cancel);
      return ${q(id+'-self')}.checked && cancel.classList.contains('vk-ui-button--tonal') &&
        parseFloat(style.borderRadius) > 0 && style.backgroundColor !== 'rgba(0, 0, 0, 0)';
    })()`) && (await own(page)).profile_version === hidden.profile_version,
      'a rounded tonal Cancel appears before any public write');
    const writes = captureRequest(page, 'PUT', API);
    const ack = await holdAnswer(page, 'PUT', API);
    await confirmTwice(page, id.slice(1) + '-dialog', check);
    check(await ack.held() === 200, 'the App commits the privacy change');
    await checkPending(page, id.slice(1) + '-dialog', check);
    await ack.finish();
    await page.waitFor(`!${q(id+'-dialog[open]')} && document.activeElement === ${q(id+'-row')}`,
      'focus returns to the privacy row after the write');
    check(writes.count() === 1, 'one privacy change for two confirmations');
    writes.close();
    await page.waitFor(q(id+'-everyone:checked:enabled'), 'confirmation restores ' + part);
    const shown = await own(page);
    check(shown.policies[key] === 'everyone' && shown.policies[otherKey] === 'everyone',
      'only the confirmed field changes');
  }
  await page.click('#privacy-back');
  await page.waitFor(q('#profile-privacy-link'), 'Account restores the settings entry');
  await page.click('#library-back');
  await page.waitFor(q('#edit-profile-link'), 'Account restores Edit');
  await page.eval(`${q('#edit-profile-link')}.focus()`);
  await page.key('Enter');
  await page.waitFor(q(NAME), 'keyboard opens edit from Me');
  await profileSettingsLayouts(page, check, 'edit', '#edit-profile-heading');
  const a = await own(page);
  const bio = 'Viết bằng mực tím.\n\nMột đoạn nữa.';
  await inlineCommits(page, {check, holdAnswer, a, bio});
  await shortcutRecovery(page, {base, openPage, check, holdAnswer, bio});
  await invalidDraftDuringRecovery(page, {check, holdAnswer});
  await page.click(BACK);
  await page.waitFor(`${q('#me-title')}?.textContent.trim() === ${JSON.stringify(SAME_NAME)}`, 'stored long name returns on Account');
  await page.viewport(320, 800);
  const stress = await page.eval(`(async () => {
    const root = document.documentElement;
    root.style.fontSize = '200%';
    const title = ${q('#me-title')};
    title.closest('.vk-account-status').scrollIntoView({block:'start'});
    await document.fonts.ready;
    const node = [...title.childNodes].find(node => node.nodeType === Node.TEXT_NODE && node.textContent.trim());
    const wholeWords = node && [...node.textContent.matchAll(/\\S+/gu)].every(word => {
      const range = document.createRange();
      range.setStart(node, word.index);
      range.setEnd(node, word.index + word[0].length);
      return new Set([...range.getClientRects()].map(rect => Math.round(rect.top))).size === 1;
    });
    const avatar = title.closest('.vk-account-status').querySelector('.vk-account-avatar');
    const identity = title.getBoundingClientRect();
    const bottom = avatar.getBoundingClientRect().bottom;
    return {wholeWords, stacked: identity.top >= bottom-1, fits: root.scrollWidth<=root.clientWidth+1,
      scale: getComputedStyle(root).fontSize};
  })()`);
  check(stress.wholeWords && stress.stacked && stress.fits && stress.scale === '32px',
    `320px Account root 200% keeps the long name readable and clear of avatar (${JSON.stringify(stress)})`);
  await page.capture('r5-account-320-stress-200', {
    textScale:200, textScaleLane:'dom-override-geometry-only', requiredTargets:['#me-title'],
  });
  await page.eval("document.documentElement.style.fontSize=''");
  await page.viewport(1280);
  await page.click('#edit-profile-link');
  await page.reload();
  await page.waitFor(`${q(BIO)}?.value === ${JSON.stringify(bio)}`, 'Bio survives reload');
  check(await page.eval(`!!document.querySelector('a[aria-current="page"][href="/me"]')`),
    'Tôi is active in the profile editor');
  const r5 = await page.eval(`(() => {
    const name = document.querySelector('#profile-pen-name'), bio = document.querySelector('#profile-bio');
    const describes = (el, id) => (el.getAttribute('aria-describedby') || '').split(' ').includes(id);
    const oneLine = el => el.getBoundingClientRect().height < 1.5 * parseFloat(getComputedStyle(el).lineHeight);
    const rowIds = ['profile-bio-policy', 'profile-followers-list', 'profile-followers-count', 'profile-following-visibility'];
    const rows = rowIds.map(id => {
      const fieldset = document.getElementById(id);
      const heading = fieldset.querySelector('legend');
      const legend = heading.getBoundingClientRect();
      const tiles = fieldset.querySelector('.vk-ui-segmented').getBoundingClientRect();
      const labels = [...fieldset.querySelectorAll('.vk-ui-segmented__target .vk-ui-choice__label')];
      const help = document.getElementById(id + '-help');
      const style = help && getComputedStyle(help);
      return {
        description: describes(fieldset, id + '-help') && Boolean(help?.textContent.trim()) &&
          style.position === 'absolute' && style.clipPath === 'inset(50%)',
        sameLine: tiles.left >= legend.right - 1 &&
          Math.abs((tiles.top + tiles.bottom) - (legend.top + legend.bottom)) < 32 &&
          oneLine(heading) && labels.length === 2 && labels.every(oneLine),
      };
    });
    return {
      described: describes(name, 'profile-pen-name-note') && describes(bio, 'profile-bio-note') &&
        document.getElementById('profile-pen-name-note').hidden && document.getElementById('profile-bio-note').hidden,
      noVisibleHelp: [name, bio].every(input => {
        const help = input.closest('.vk-ui-field').querySelectorAll('.vk-ui-field__help, .vk-ui-field__required');
        return ![...help].some(el => el.checkVisibility());
      }),
      required: name.required, label: document.querySelector('label[for=profile-bio]').textContent.trim() === 'Giới thiệu',
      noHandle: getComputedStyle(bio).resize === 'none',
      privacyDescriptions: rows.every(row => row.description),
      privacyRowsInline: rows.every(row => row.sameLine),
      grouped: ['profile', 'followers', 'following'].every(id =>
        document.querySelector('#profile-privacy-' + id + ' > .vk-profile-settings-list')),
    };
  })()`);
  check(Object.values(r5).every(Boolean),
    `#478 R5 keeps hints in semantics and each privacy row on one line at 1280px ${JSON.stringify(r5)}`);
  await captureLayouts(page, check, 'edit', '#profile-pen-name, #profile-bio, .vk-profile-form .vk-ui-segmented');
  for (const theme of ['light', 'dark']) {
    await page.eval(`document.documentElement.dataset.theme='${theme}'`);
    await page.waitFor(`!document.getAnimations().some(a => a.playState==='running' &&
      a.effect.target?.checkVisibility() && Number.isFinite(a.effect.getComputedTiming().endTime))`,
      'profile colors settled');
    await textContrast(page, theme, 'profile', [NAME, BIO, '#profile-privacy-followers-label']);
    await underlineFieldFocus(page, check, theme);
  }
  await page.eval("delete document.documentElement.dataset.theme");
  await page.viewport(320, 580);
  await page.eval("document.documentElement.style.fontSize='200%'");
  const followingScope = '#profile-following-visibility';
  await page.eval(`${q(followingScope+'-self')}.focus()`);
  await page.key('ArrowUp');
  await page.waitFor(q(followingScope+'-dialog[open]'), 'public confirmation opens at 200%');
  await page.eval(`${q(followingScope+'-cancel')}.focus()`);
  await page.key('Tab');
  await page.waitFor(`(() => {
    const el=${q(followingScope+'-confirm')}, r=el.getBoundingClientRect();
    return document.activeElement===el && el.contains(document.elementFromPoint(r.x+r.width/2,r.y+r.height/2));
  })()`, 'Tab reaches the unobscured confirmation at 320px/200%');
  await page.capture('author-edit-short-viewport', {scenario:'privacy confirmation focused',textScale:200});
  await page.key('Escape');
  await page.waitFor(`document.activeElement===${q(followingScope+'-self:checked')}`, 'Escape keeps the pair private');
  await page.viewport(1280);
  await page.eval("document.documentElement.style.fontSize=''");
  await fill(page, BIO, 'Nháp trước khi về Tôi');
  await page.click(BACK);
  await page.waitFor(q('#profile-leave[open]'), 'leaving with an unfinished bio asks first');
  const leaveWrites = captureRequest(page, 'PUT', API);
  await page.eval(`window.profileDepartures = 0;
    ${q(BACK)}.addEventListener('click', () => window.profileDepartures++)`);
  await confirmTwice(page, 'profile-leave', check);
  check((await own(page)).bio===bio,'pointer navigation did not publish an unfinished bio');
  await page.waitFor("document.activeElement?.id==='edit-profile-link'", 'cancel returns focus to Me entry');
  check(leaveWrites.count() === 0 && await page.eval('window.profileDepartures === 1'),
    'leaving follows the return link once and keeps the draft local');
  leaveWrites.close();
  await page.key('Enter');
  await page.waitFor(`${q(BIO)}?.value==='Nháp trước khi về Tôi'`, 'cancel preserves draft in the same session');
  await page.eval(`${q(BIO)}.focus()`);
  await page.key('Escape');

  await edit(other, base);
  const b = await own(other);
  await fill(other, NAME, SAME_NAME);
  await commitName(other);
  const ids = fixture(a.principal_id, b.principal_id);
  const aPath = '/@' + a.handle;
  const bPath = '/@' + b.handle;
  const profileApi = '/api/v1/authors/' + a.handle;
  const readerPath = '/w/' + ids.a + '/tac-pham-thu-nhat-cua-rieng-nguoi-viet-a';
  const context = await page.cdp.send('Target.createBrowserContext', {disposeOnDetach:false});
  const guest = await openPage(context.browserContextId);
  await avatarPicker(page, {base, mode:'hydrate', check, openPage, guest, work:ids.a, comment:ids.root});
  await guest.goto(base + aPath);
  await guest.waitFor(q('.vk-author-bio'), 'guest receives the public Bio');
  check(await guest.eval(`${q('.vk-author-bio')}.textContent===${JSON.stringify(bio)}
    && ${q(selector('profile-work-' + ids.a))} && !${q(selector('profile-work-' + ids.b))}
    && !${q('#own-profile-edit-link')}`), 'public profile lists the correct principal and no owner action');
  await guest.waitFor("document.documentElement.dataset.hydrated==='true'", 'public profile hydrated');
  // #587: one editorial row per work. The title link is the only target, its overlay covers the
  // row, and only the public facts the fixture has appear: the form tag, the exact first public
  // time, excerpt and the public counters from DISC-CARD-01 (#1191).
  const row = await guest.eval(`(async () => {
    const link = ${q(selector('profile-work-' + ids.a))}, item = link?.closest('li');
    if (!item) return {};
    const api = await fetch(${JSON.stringify(profileApi)}).then(r => r.json());
    const work = api.publications?.works?.find(w => w.work_id === ${JSON.stringify(ids.a)});
    const first = work?.first_published_at ?? null;
    const stats = work?.stats;
    const expected = stats ? [[stats.tham, 'Thấm'], [stats.comments, 'nhận xét']] : [];
    if (stats?.views) expected.push([stats.views.count, 'lượt xem']);
    const statsEl = item.querySelector('[data-testid=public-work-stats]');
    const counters = [...(statsEl?.querySelectorAll('.vk-work-stat') ?? [])];
    const probe = document.createElement('span');
    probe.style.color = 'var(--vk-on-surface-variant)';
    document.body.append(probe);
    const expectedStatColor = getComputedStyle(probe).color;
    probe.remove();
    const statsStyle = statsEl ? getComputedStyle(statsEl) : null;
    const itemBox = item.getBoundingClientRect();
    const statsBox = statsEl?.getBoundingClientRect();
    const rem = parseFloat(getComputedStyle(document.documentElement).fontSize);
    item.scrollIntoView({block:'center'});
    const meta = item.querySelector('.vk-profile-work__meta'), excerpt = item.querySelector('.vk-profile-work__excerpt');
    const title = item.querySelector('h3'), r = excerpt?.getBoundingClientRect();
    const hit = r && document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
    const time = item.querySelector('time');
    const label = time ? new Intl.DateTimeFormat('vi-VN', {}).format(new Date(time.dateTime)) : null;
    return {
      row: item.classList.contains('vk-profile-work'), heading: title?.contains(link),
      name: link.textContent, href: link.getAttribute('href'), back: link.dataset.profileReturn,
      targets: item.querySelectorAll('a, button').length, meta: meta?.textContent ?? null, first, label,
      date: !!first && item.querySelectorAll('time').length === 1 && time.getAttribute('datetime') === first
        && time.getAttribute('aria-description')?.startsWith('Công khai lần đầu: ') && !!meta?.contains(time) && !time.closest('a') && time.textContent === label,
      excerpt: excerpt?.textContent ?? null,
      above: !!meta && meta.getBoundingClientRect().bottom <= title.getBoundingClientRect().top + 1,
      whole: hit === link, chevron: !!document.querySelector('.vk-author-works .vk-ui-link'),
      noByline: !item.textContent.includes(${JSON.stringify(SAME_NAME)}),
      publicCounters: !!stats && counters.length === expected.length && expected.every(([count, name], i) => {
        const label = (count === 0 ? 'Chưa có' : count) + ' ' + name;
        const counter = counters[i];
        return counter.title.split(', tính từ ')[0] === label &&
          counter.querySelector('.vk-ui-visually-hidden')?.textContent === counter.title;
      }),
      quietStats: !!statsEl && statsEl.dataset.variant === 'quiet'
        && statsStyle.color === expectedStatColor && statsStyle.fontSize === '14px'
        && statsStyle.fontWeight === '400' && statsStyle.columnGap === '14px'
        && counters.every(c => c.querySelector('[data-icon]')?.getBoundingClientRect().width === 20
          && getComputedStyle(c).columnGap === '5px')
        && (itemBox.width < 20 * rem
          ? Math.abs(statsBox.left - itemBox.left) <= 2
          : Math.abs(statsBox.right - itemBox.right) <= 2),
    };
  })()`);
  check(row.row && row.heading && row.name === 'Tác phẩm thứ nhất của riêng người viết A' &&
    row.href === readerPath && row.back === 'true' && row.targets === 1 &&
    row.date && row.meta === 'Tản văn · ' + row.label && row.excerpt === 'Mưa bên bậc cửa rồi lặng.' &&
    row.above && row.whole && !row.chevron && row.noByline && row.publicCounters && row.quietStats,
    `#587/#1346 editorial row keeps one link, public facts and quiet trailing stats ${JSON.stringify(row)}`);
  await guest.capture('author-public-desktop', {scenario:'guest with Bio and works', textScale:100});
  check(await guest.eval("!document.querySelector('#profile-an') && !document.querySelector('.vk-author-social__facts a[href*=ranking]')"),
    'with Reputation reads disabled, the public profile has no empty score slot or ranking link');
  await captureLayouts(guest, check, 'public', '#author-profile-heading, .vk-author-bio, #author-works-tab, #author-collections-tab, .vk-author-works a, .vk-profile-work__excerpt');
  await guest.eval(`window.addEventListener('pageshow', event => {
    if (event.persisted) sessionStorage.setItem('fixture-public-bfcache', 'restored');
  });`);
  await guest.goto(base + '/me');
  const staleTab = await openPage();
  await edit(staleTab, base);
  await fill(staleTab, BIO, 'Bản nháp còn ở tab kia');
  const viewing = await openPage();
  await viewing.goto(base + aPath);
  await viewing.send('Page.bringToFront');
  await viewing.waitFor(`document.documentElement.dataset.hydrated==='true' &&
    document.visibilityState==='visible' && ${q('.vk-author-bio')} && ${q('#own-profile-edit-link')}`,
    'hydrated public profile and own entry in a foreground tab');
  // Hold complete bytes of the old public response. PostgreSQL/HTTP checks the 304 path.
  await viewing.send('Network.setCacheDisabled', {cacheDisabled:true});
  const delayed = await holdAnswer(viewing, 'GET', profileApi);
  await viewing.eval("window.dispatchEvent(new FocusEvent('focus'))");
  check(await delayed.held() === 200, 'hold a real public response before policy changes');
  const control = q(BIO_SCOPE);
  const pub = q(BIO_PUBLIC), priv = q(BIO_PRIVATE);
  await page.send('Page.bringToFront');
  await page.eval(`${pub}.scrollIntoView({block:"center"}); ${pub}.focus()`);
  check(await page.eval(`Boolean(
    ${control}.matches('fieldset[role="radiogroup"]') && ${control}.querySelector('legend') &&
    ${pub}.checked && !${priv}.checked &&
    !${control}.querySelector('.vk-ui-segmented__icon') &&
    Math.abs(${pub}.closest('label').offsetWidth - ${priv}.closest('label').offsetWidth) <= 1 &&
    getComputedStyle(${pub}.closest('label').querySelector('.vk-ui-segmented__check')).visibility === 'visible' &&
    getComputedStyle(${priv}.closest('label').querySelector('.vk-ui-segmented__check')).visibility === 'hidden'
  )`), 'equal tiles check only the stored value');
  await page.capture('r6-profile-privacy-segmented', {
    scenario:'#778 segmented privacy row focused by keyboard', requiredTargets:[BIO_SCOPE],
  });
  // Delay the other tab's broadcast refresh so that its first PUT really
  // reaches the server with a stale version. Its conflict GET passes the gate.
  const remoteRefresh=await holdAnswer(staleTab,'GET',API);
  const staleWrites=[];
  const watchPut=event=>{
    if (event.sessionId===staleTab.sessionId && event.method==='Network.requestWillBeSent' &&
        event.params.request.method==='PUT' && new URL(event.params.request.url).pathname===API) {
      staleWrites.push(requestBody(event.params.request, SCHEMAS.saveProfile));
    }
  };
  staleTab.cdp.listeners.push(watchPut);
  await page.key('ArrowDown');
  await page.waitFor(`${priv}.checked && !${priv}.disabled && !${q(BIO_SCOPE+'-dialog[open]')}`,
    'hiding commits immediately without locking the row');
  await page.waitFor(`${q('#profile-message')}.textContent.includes('Quyền xem Giới thiệu. Đã lưu.')`,
    'the live region identifies the privacy setting separately from the bio text');
  await page.eval(`${priv}.focus()`);
  await page.key('ArrowUp');
  await page.waitFor(`${priv}.checked && document.activeElement===${q(BIO_SCOPE+'-cancel')}`,
    'the stored value remains checked while Cancel receives focus');
  await page.key('Escape');
  await page.waitFor(`document.activeElement===${priv} && ${priv}.checked`, 'Escape keeps the saved choice');
  const narrowed = await own(page);
  const widen = {principal_id:narrowed.principal_id, expected_version:narrowed.profile_version,
    pen_name:narrowed.pen_name, bio:narrowed.bio, policies:{...narrowed.policies, bio:'everyone'}};
  const refused = await page.eval(`fetch('${API}', {method:'PUT', headers:{'content-type':'application/json'},
    body:${JSON.stringify(JSON.stringify(widen))}}).then(async r => [r.status, (await r.json()).error?.field])`);
  check(refused[0] === 422 && refused[1] === 'policies' && (await own(page)).policies.bio === 'self',
    'the real API independently rejects disclosure without explicit confirmation');
  await viewing.waitFor(`${q('#author-profile-heading')} && !${q('.vk-author-bio')}`, 'broadcast invalidates the previous public view');
  await viewing.eval(`window.revokedBioShown = false;
    new MutationObserver(records => {
      if (records.some(record => [...record.addedNodes].some(node => node.nodeType===1 &&
          (node.matches('.vk-author-bio') || node.querySelector('.vk-author-bio'))))) window.revokedBioShown = true;
    }).observe(document.getElementById('noi-dung'), {childList:true, subtree:true});
  `);
  const publicDisposition = await delayed.finish(false, true);
  check(await viewing.eval(`${q('#author-profile-heading')} && !${q('.vk-author-bio')} && !window.revokedBioShown`),
    `late public answer cannot restore a revoked Bio (${publicDisposition})`);
  await guest.send('Page.bringToFront');
  await guest.eval('history.back()');
  await guest.waitFor(`location.pathname===${JSON.stringify(aPath)} && ${q('#author-profile-heading')} &&
    !${q('.vk-author-bio')} && !${q('#noi-dung')}.inert`, 'native Back does not restore the revoked Bio');
  console.log('  profile revoke Back used BFCache:', await guest.eval("sessionStorage.getItem('fixture-public-bfcache')==='restored'"));
  await guest.eval("window.dispatchEvent(new FocusEvent('focus'))");
  await guest.waitFor(`${q('#author-profile-heading')} && !${q('.vk-author-bio')}`, 'isolated guest revalidates upon focus');
  check(authorFixtureSql('UPDATE author_handle_rollout SET ready=false WHERE singleton AND ready RETURNING 1;') === '1',
    'closed the profile read gate in this scratch database only');
  try {
    await guest.reload();
    await guest.waitFor(`${q('#author-profile-heading')}?.textContent==='Chưa tải được hồ sơ' &&
      ${q('#profile-retry')}`, 'unavailable public profile offers retry');
    await guest.capture('author-public-retry', {scenario:'real read gate unavailable', textScale:100});
  } finally {
    check(authorFixtureSql('UPDATE author_handle_rollout SET ready=true WHERE singleton AND NOT ready RETURNING 1;') === '1',
      'reopened the scratch profile read gate');
  }
  await guest.click('#profile-retry');
  await guest.waitFor(`${q('#author-profile-heading')}?.textContent===${JSON.stringify(SAME_NAME)} &&
    ${q(selector('profile-work-' + ids.a))} && !${q('.vk-author-bio')}`, 'retry loads the current profile and works');
  check(await remoteRefresh.held()===200,'a real own-profile refresh is held after privacy changed');
  await staleTab.eval(`${q(BIO)}.focus()`);
  await staleTab.key('Enter',2);
  await staleTab.waitFor(`${q(BIO+'-feedback')}?.textContent.includes('Đã lưu')`, 'bio commits independently of a remotely narrowed policy');
  check(staleWrites.length===2 && staleWrites[1].expected_version===staleWrites[0].expected_version+1 &&
    staleWrites[0].policies.bio==='everyone' && staleWrites[1].policies.bio==='self' &&
    (await own(staleTab)).policies.bio==='self', 'real stale PUT rebases once, retaining the remotely hidden field');
  await remoteRefresh.finish(false,true);
  staleWrites.length = 0;
  await page.waitFor(`${q(BIO)}?.value==='Bản nháp còn ở tab kia'`,'peer refresh reached the new Bio before editing the same field');
  await fill(staleTab,BIO,'Một đoạn nữa.');
  const sameFieldRefresh = await holdAnswer(staleTab,'GET',API);
  await fill(page,BIO,bio);
  await page.key('Enter',2);
  await page.waitFor(`${q(BIO+'-feedback')}?.textContent.includes('Đã lưu')`, 'remote tab commits a divergent bio');
  await staleTab.send('Page.bringToFront');
  check(await sameFieldRefresh.held()===200, 'hold the same-field broadcast refresh before the stale submit');
  await staleTab.eval(`${q(BIO)}.focus()`);
  await staleTab.key('Enter',2);
  await staleTab.waitFor(`${q(BIO+'-feedback')}?.textContent.includes('Đã lưu')`,
    'the second valid intent on the same field saves without asking for a version');
  check(staleWrites.length===2 && staleWrites[1].expected_version===staleWrites[0].expected_version+1 &&
    staleWrites[1].bio==='Một đoạn nữa.', 'a real same-field 409 retries the last intentional Bio once');
  await sameFieldRefresh.finish(false,true);
  staleTab.cdp.listeners=staleTab.cdp.listeners.filter(l=>l!==watchPut);
  check((await own(staleTab)).bio==='Một đoạn nữa.' &&
    await staleTab.eval(`document.activeElement===${q(BIO)} && ${q(BIO)}.value==='Một đoạn nữa.' &&
      !${q(save(BIO))} && !${q(NAME)}.readOnly`),
    'the durable winner keeps focus and the other fields stay editable');
  await staleTab.capture('author-profile-same-field-saved',{scenario:'final intentional Bio save', textScale:100});
  await fill(staleTab,BIO,bio);
  await staleTab.key('Enter',2);
  await staleTab.waitFor(`${q(BIO+'-feedback')}?.textContent.includes('Đã lưu') && ${q(BIO)}?.value===${JSON.stringify(bio)}`,
    'restore the shared fixture for the late-write and account-switch checks');
  await lateProfileWrites(page, staleTab, viewing, {base, check, holdAnswer, openPage, switchActor, b, bio});

  const discovery = '/?q=rieng&tag=' + encodeURIComponent('tản-văn');
  await guest.goto(base + discovery);
  const cardA = selector('work-' + ids.a + '-author');
  const cardB = selector('work-' + ids.b + '-author');
  const rowA = selector('work-' + ids.a);
  const titleA = rowA + ' .vk-public-row__link';
  await guest.waitFor(`document.documentElement.dataset.hydrated==='true' && ${q(cardA)}`, 'linked bylines in hydrated discovery');
  check(await guest.eval(`!document.querySelector('a a') &&
    ${q(cardA)}.getAttribute('href')===${JSON.stringify(aPath)} && ${q(cardB)}.getAttribute('href')===${JSON.stringify(bPath)}`),
    'two cards with one pen name have distinct sibling destinations');
  await captureLayouts(guest, check, 'byline', rowA + ' a');
  await guest.viewport(320);
  await guest.eval("document.documentElement.style.fontSize='200%'");
  await guest.eval(`${q(titleA)}.focus()`);
  await guest.key('Tab');
  check(await guest.eval(`document.activeElement===${q(cardA)}`), 'Tab goes from the work to its author');
  await guest.key('Tab', 8); // CDP Shift modifier.
  check(await guest.eval(`document.activeElement===${q(titleA)}`), 'Shift+Tab returns to the same work title');
  await guest.key('Enter');
  await guest.waitFor(`location.pathname===${JSON.stringify(readerPath)} && ${q('#reader-paper')}`, 'the sibling work link opens the Reader');
  await guest.eval('history.back()');
  // A cached row withholds its author link until the list is confirmed again.
  await guest.waitFor(`document.activeElement===${q(titleA)} && ${q(cardA)}`,
    'Reader Back restores the same work title and the confirmed author link');
  await guest.key('Tab');
  await guest.key('Enter');
  await guest.waitFor(`location.pathname===${JSON.stringify(aPath)} && ${q('#author-profile-heading')}`, 'Enter opens the right profile');
  await guest.eval('history.back()');
  await guest.waitFor(`document.activeElement===${q(cardA)}`, 'Back restores the validated card link');
  check(await guest.eval(`(() => {
    const query = new URLSearchParams(location.search);
    return location.pathname==='/' && query.get('q')==='rieng' && query.getAll('tag').join()==='tản-văn';
  })()`), 'Back preserves query and tag scope');
  // #352: avatar, pen name and @handle are one shared AuthorByline target.
  for (const part of ['vk-ui-avatar', 'vk-ui-byline__name', 'vk-ui-byline__handle']) {
    await guest.click(cardA + ' .' + part);
    await guest.waitFor(`location.pathname===${JSON.stringify(aPath)} && ${q('#author-profile-heading')}`,
      'clicking the ' + part + ' opens the same author profile');
    await guest.eval('history.back()');
    await guest.waitFor(`document.activeElement===${q(cardA)}`, 'Back from the ' + part + ' restores the byline');
  }
  await guest.send('Emulation.setTouchEmulationEnabled', {enabled:true, maxTouchPoints:1});
  const point = await guest.eval(`(() => {
    const el=${q(cardB + ' .vk-ui-byline__handle')};
    el.scrollIntoView({block:'center'});
    const rect=el.getBoundingClientRect();
    return {x:rect.x+rect.width/2, y:rect.y+rect.height/2};
  })()`);
  await guest.send('Input.dispatchTouchEvent', {type:'touchStart', touchPoints:[point]});
  await guest.send('Input.dispatchTouchEvent', {type:'touchEnd', touchPoints:[]});
  await guest.waitFor(`location.pathname===${JSON.stringify(bPath)} && ${q('#author-profile-heading')}`, 'touch opens the other author');
  await guest.send('Emulation.setTouchEmulationEnabled', {enabled:false});
  await guest.viewport(1280);

  await guest.goto(base + readerPath);
  await guest.waitFor("document.documentElement.dataset.hydrated==='true'", 'Reader navigation listeners are hydrated');
  const bylines = [
    ['#reader-author', aPath],
    [selector('comment-' + ids.root + '-author'), aPath],
    [selector('comment-' + ids.reply + '-author'), bPath],
    [selector('comment-' + ids.tail + '-context-author'), bPath],
  ];
  for (const [link, target] of bylines) {
    await guest.waitFor(`${q(link)}?.getAttribute('href')===${JSON.stringify(target)}`, 'verified byline link');
    await guest.click(link);
    await guest.waitFor(`location.pathname===${JSON.stringify(target)} && ${q('#author-profile-heading')}`, 'byline opens correct public profile');
    await guest.eval('history.back()');
    try {
      await guest.waitFor(`${q(link)} && document.activeElement===${q(link)}`, `Back restores ${link}`);
    } catch (error) {
      console.error('Byline Back state:', await guest.eval(`({
        path: location.pathname, hash: location.hash, state: history.state,
        active: document.activeElement?.id || document.activeElement?.tagName,
        href: ${q(link)}?.getAttribute('href')
      })`), guest.errors);
      throw error;
    }
    console.log('  ok  Back restores', link);
  }
  // Join the real byline navigation with a member's Follow and the profile's per-field policy.
  await page.send('Page.bringToFront');
  await page.goto(base + readerPath);
  await page.waitFor(`${q(bylines[2][0])} && document.documentElement.dataset.hydrated === 'true'`,
    'member can open the other author from a verified reply byline');
  await page.eval(`${q(bylines[2][0])}.focus()`);
  await page.key('Enter');
  await page.waitFor(`location.pathname === ${JSON.stringify(bPath)} &&
    ${q('#follow-action')}?.getAttribute('aria-pressed') === 'false'`, 'reply author has a real member Follow action');
  await page.click('#follow-action');
  await page.waitFor(`${q('#follow-action')}?.getAttribute('aria-pressed') === 'true'`,
    'profile reached from reply confirms the Follow');
  await page.click('#profile-followers-link');
  await page.waitFor(`${q('#relationship-title')} && ${q('#rel-person-' + a.handle)}`,
    'public follower list includes the member who followed from the reply');
  await page.eval('history.back()');
  await page.waitFor(`${q('#author-profile-heading')} && ${q('#follow-action')}?.getAttribute('aria-pressed') === 'true'`,
    'Back returns to the same author and confirmed state');
  check(await page.eval(`!${q('#profile-following-link')}`), 'the other author’s private Following list remains hidden');
  await page.click('#follow-action');
  await page.click('#follow-confirm-unfollow');
  await page.waitFor(`${q('#follow-action')}?.getAttribute('aria-pressed') === 'false'`, 'clean up the confirmed fixture edge');
  await guest.send('Page.bringToFront');

  const commentHash = '#comment-' + ids.reply;
  const jump = '#comment-' + ids.tail + ' a[href="' + commentHash + '"]';
  check(await guest.eval(`!!${q(jump)}`), 'reply context still has a separate comment jump');
  await guest.eval(`${q('#comment-' + ids.tail)}.scrollIntoView({block:'center'})`);
  await guest.capture('author-reply-context', {scenario:'reader discussion bylines', textScale:100});
  await guest.click(jump);
  await guest.waitFor(`location.hash===${JSON.stringify(commentHash)}`, 'reply context jumps to the replied-to comment');
  const workApi = '/api/v1/works/' + ids.a;
  await guest.send('Network.setCacheDisabled', {cacheDisabled:true});
  await restoredAttribution(guest, check, holdAnswer, {
    url:base + discovery, endpoint:'/api/v1/works', links:{[cardA]:aPath, [cardB]:bPath},
    labels:[rowA + ' .vk-ui-byline__name', '#work-' + ids.b + ' .vk-ui-byline__name'], content:titleA,
  });
  await restoredAttribution(guest, check, holdAnswer, {
    url:base + readerPath, endpoint:workApi + '/reader', links:{'#reader-author':aPath},
    labels:['.vk-work-byline'], content:'#reader-paper',
  });
  await restoredAttribution(guest, check, holdAnswer, {
    url:base + readerPath, endpoint:workApi + '/discussion/public',
    links:Object.fromEntries(bylines.slice(1)),
    labels:['#comment-' + ids.root + ' .vk-discussion-byline .vk-ui-byline__name', '#comment-' + ids.reply + ' .vk-discussion-byline .vk-ui-byline__name',
      '#comment-' + ids.tail + ' .vk-discussion-context'], content:'#comment-' + ids.root,
  });
  await guest.send('Network.setCacheDisabled', {cacheDisabled:false});
  console.log('  ok  persisted pageshow revalidates Discovery, Reader and reply context before restoring links');
  // Freeze a document carrying B's byline before retiring B in this disposable fixture.
  await guest.goto(base + readerPath);
  await guest.waitFor(`document.documentElement.dataset.hydrated==='true' && ${q(bylines[2][0])}`,
    'linked byline is hydrated before controlled retirement');
  const readerHistory = await guest.send('Page.getNavigationHistory');
  const readerEntry = readerHistory.entries[readerHistory.currentIndex].id;
  await guest.eval('window.fixtureProfileDocument = true');
  await guest.eval(`window.addEventListener('pageshow', event => {
    if (event.persisted) sessionStorage.setItem('fixture-profile-bfcache', 'restored');
  });`);
  // Create a newer SPA entry in the same document, then traverse straight past it.
  await guest.click('#reader-author');
  await guest.waitFor(`location.pathname===${JSON.stringify(aPath)} && ${q('#author-profile-heading')}`, 'same-document Profile entry before freeze');
  check(await guest.eval('window.fixtureProfileDocument === true'), 'Reader and linked profile share the same document before freeze');
  await guest.goto(base + bPath);
  check(authorFixtureSql(`UPDATE author_profiles SET current_handle=NULL, version=version+1
    WHERE principal_id=${literal(b.principal_id)} AND current_handle=${literal(b.handle)} RETURNING 1;`) === '1',
    'retired exactly the B fixture');
  await guest.reload();
  await guest.waitFor(`${q('#author-profile-heading')}?.textContent==='Hồ sơ không còn trên Vink'`, 'B profile is gone');
  const history = await guest.send('Page.getNavigationHistory');
  check(history.entries[history.currentIndex - 2]?.id === readerEntry,
    'two-step Back targets the earlier Reader entry in the frozen document');
  const missed = [];
  const onMiss = (message) => {
    if (message.sessionId === guest.sessionId && message.method === 'Page.backForwardCacheNotUsed') {
      missed.push(...(message.params.notRestoredExplanations || []).map(item => item.reason));
    }
  };
  guest.cdp.listeners.push(onMiss);
  await guest.eval('history.go(-2)');
  try {
    await guest.waitFor(`location.pathname===${JSON.stringify(readerPath)} &&
      ${q('#comment-' + ids.reply)}?.textContent.includes('Tài khoản đã xóa') &&
      !${q('a[href="' + bPath + '"]')}`, 'Back does not restore retired attribution');
  } catch (error) {
    console.error('Controlled Back state:', await guest.eval(`({
      path: location.pathname,
      hydrated: document.documentElement.dataset.hydrated,
      visibility: ${q('#noi-dung')} && getComputedStyle(${q('#noi-dung')}).visibility,
      frozenDocument: window.fixtureProfileDocument === true,
      restored: sessionStorage.getItem('fixture-profile-bfcache'),
      author: ${q('#comment-' + ids.reply)}?.textContent,
      retiredLink: !!${q('a[href="' + bPath + '"]')}
    })`), guest.errors);
    throw error;
  }
  console.log('  controlled Back used BFCache:', await guest.eval("sessionStorage.getItem('fixture-profile-bfcache')==='restored'"),
    'reported misses:', missed);
  for (const tab of [guest, viewing, staleTab]) {
    check(tab.errors.length === 0, `profile/byline tab console and hydration: ${tab.errors.join(' | ')}`);
  }
  await page.cdp.send('Target.disposeBrowserContext', {browserContextId:context.browserContextId});

  // Keep the original password/Handle scenario identities and restore its foreground page.
  check(authorFixtureSql(`DELETE FROM publications
    WHERE work_id IN (${literal(ids.a)}, ${literal(ids.b)}) RETURNING 1;`) === '1\n1',
    'removed both profile fixtures from the public corpus before the zero-work Handle checks');
  await edit(page, base);
  await fill(page, NAME, a.pen_name);
  await commitName(page);
  await page.send('Page.bringToFront');
  await page.goto(base + '/me');
}
