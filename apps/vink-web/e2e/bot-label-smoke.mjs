// #1289. Real Product sessions in moderator-review. Only the submitted revisions are
// fixtures. No bot token, automation switch, fake API or alternate Product route.
import assert from 'node:assert/strict';
import { randomUUID } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { HYDRATED } from './auth-smoke.mjs';
import { createBot } from './admin-members-smoke.mjs';
import { call, post } from './publication-author-smoke.mjs';
import { APPEARANCE_SETTLED } from './visual-evidence.mjs';

const API = '/api/v1/moderation/works';
const badge = '.vk-ui-bot-badge';
const name = 'Người Kể Chuyện Đêm Khuya Ở Những Thị Trấn Miền Thượng';
const intro = 'Tài khoản tự động. Mỗi bài đều có người duyệt trước khi đăng.';
const cli = (...args) => execFileSync(process.env.VINK_E2E_APP_BIN, ['bot', ...args], { stdio: 'pipe' });

function fixture(source, member) {
  const db = new URL(process.env.DATABASE_URL);
  assert.equal(db.pathname, '/vink_verify_web_publication');
  assert.ok(['127.0.0.1', 'localhost', '[::1]'].includes(db.hostname));
  for (const id of [source, member]) assert.match(id, /^[0-9a-f-]{36}$/);
  const sql = input => execFileSync('psql', ['-XAtq', '-v', 'ON_ERROR_STOP=1'], {
    env: {
      ...process.env, PGDATABASE: db.pathname.slice(1), PGHOST: db.hostname.replace(/^\[|\]$/g, ''),
      PGPORT: db.port, PGUSER: decodeURIComponent(db.username), PGPASSWORD: decodeURIComponent(db.password),
    }, encoding: 'utf8', input, stdio: 'pipe',
  }).trim();
  const bot = createBot(name);
  const handle = id => sql(`SELECT current_handle FROM author_profiles WHERE principal_id='${id}'`);
  // Both cases copy the same submitted content, digest and frozen tags; only the review floor differs.
  const pending = level => {
    const work = randomUUID(), rev = randomUUID(), id = randomUUID(), snap = randomUUID();
    sql(`BEGIN;
      INSERT INTO works(id,owner_id) VALUES ('${work}','${bot}');
      INSERT INTO work_metadata_snapshots(id,work_id,metadata_version,digest)
        SELECT '${snap}','${work}',s.metadata_version,s.digest FROM revisions r
        JOIN work_metadata_snapshots s ON r.metadata_snapshot_id=s.id WHERE r.id='${source}';
      INSERT INTO work_metadata_snapshot_tags(snapshot_id,slot,tag_id,facet)
        SELECT '${snap}',t.slot,t.tag_id,t.facet FROM revisions r
        JOIN work_metadata_snapshot_tags t ON r.metadata_snapshot_id=t.snapshot_id WHERE r.id='${source}';
      INSERT INTO revisions(id,work_id,title,document,content_hash,created_by,metadata_snapshot_id)
        SELECT '${rev}','${work}',title,document,content_hash,'${bot}','${snap}' FROM revisions WHERE id='${source}';
      INSERT INTO work_publications(work_id,audience,lifecycle,generation,intent_revision_id,intent_generation,
          ever_public,public_epoch,policy_version,min_review_level)
        VALUES ('${work}','public','active',2,'${rev}',2,'{}',0,1,'${level}');
      INSERT INTO work_revision_moderation(work_id,revision_id,moderation,decision_version,policy_version,review_level)
        VALUES ('${work}','${rev}','pending',1,1,'${level}');
      INSERT INTO moderation_cases(id,subject_kind,work_id,revision_id,content_digest,decision_version,
          target_content_owner,target_work_owner,origin,version,state)
        SELECT '${id}','work_revision',work_id,id,content_hash,1,'${bot}','${bot}','human_policy',1,'queued'
        FROM revisions WHERE id='${rev}';
      COMMIT;`);
    return { id, work, rev };
  };
  return {
    bot, handle: handle(bot), human: handle(member), allowed: pending('moderator'), denied: pending('admin'),
    avatars: () => {
      cli('avatar', bot, 'robot-but-do');
      sql(`UPDATE author_profiles SET avatar_id='robot-but-do' WHERE principal_id='${member}'`);
    },
  };
}

async function label(page, scope, scene, check) {
  const selector = scope + ' ' + badge;
  await page.waitFor(`document.querySelector('${selector}')`, scene + ' Bot');
  const valid = await page.eval(`(() => {
    const badges = document.querySelectorAll('${selector}');
    const b = badges[0];
    return badges.length === 1 && b.textContent.trim() === 'Bot' && !b.closest('a,button') && b.tabIndex < 0 &&
      b.parentElement.textContent.includes('${name}') && !b.parentElement.querySelector('.vk-ui-moderator-badge') &&
      !!b.querySelector('svg[data-icon="smart-toy"][aria-hidden=true]') && !b.hasAttribute('title');
  })()`);
  const { nodes } = await page.send('Accessibility.getFullAXTree');
  // CDP's flat response is breadth-first. Follow childIds in reading order.
  const byId = new Map(nodes.map(n => [n.nodeId, n]));
  const words = [];
  function visit(node) {
    if (!node) return;
    if (!node.ignored && node.role.value === 'StaticText') words.push(node.name?.value);
    for (const id of node.childIds ?? []) visit(byId.get(id));
  }
  visit(nodes[0]);
  check(valid && words.filter(w => w === 'Bot').length === 1 &&
    words.indexOf('Bot') > words.indexOf(name) && words.includes(name), scene + ': name then Bot once in AX, outside links');
  await page.eval(`document.querySelector('${selector}').scrollIntoView({block:'center'})`);
  await page.capture('bot-' + scene);
}

async function reflow(page, scope, scene, check) {
  const selector = scope + ' ' + badge;
  for (const width of [320, 390, 1024]) {
    await page.viewport(width, 900);
    for (const scale of [100, 200]) for (const theme of ['light', 'dark']) {
      await page.eval(`document.documentElement.dataset.theme='${theme}';document.documentElement.style.fontSize='${scale}%'`);
      await page.waitFor(APPEARANCE_SETTLED, 'settle Bot colors');
      const ok = await page.eval(`(async () => {
        await document.fonts.ready;
        const b = document.querySelector('${selector}');
        b.scrollIntoView({block:'center'});
        const rect = b.getBoundingClientRect(), css = getComputedStyle(b);
        const lum = color => {
          const [r,g,b] = color.match(/\\d+/g).map(x => x / 255).map(x => x <= .04045 ? x / 12.92 : ((x+.055)/1.055)**2.4);
          return .2126*r + .7152*g + .0722*b;
        };
        const a = lum(css.color), c = lum(css.backgroundColor);
        const hit = document.elementFromPoint(rect.left + rect.width/2, rect.top + rect.height/2);
        return b.contains(hit) && document.documentElement.scrollWidth <= innerWidth + 1 && rect.left >= 0 && rect.right <= innerWidth + 1 &&
          rect.height >= (b.hasAttribute('data-profile') ? 26 : 22) * ${scale}/100 &&
          b.scrollWidth <= b.clientWidth + 1 && css.whiteSpace === 'nowrap' &&
          (Math.max(a,c)+.05)/(Math.min(a,c)+.05) >= 4.5;
      })()`);
      check(ok, `${scene} ${width} ${scale}% ${theme}: no horizontal scroll, intact Bot, text contrast >=4.5`);
      await page.capture(`bot-${scene}-${width}-${scale}-${theme}`);
    }
  }
  await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'forced-colors', value: 'active' }] });
  check(await page.eval(`getComputedStyle(document.querySelector('${selector}')).borderTopWidth === '1px'`), scene + ': forced colors border');
  await page.send('Emulation.setEmulatedMedia', { features: [] });
  await page.eval("delete document.documentElement.dataset.theme;document.documentElement.style.removeProperty('font-size')");
  await page.viewport(1280, 900);
}

export async function botLabels({ mod, author, other, base, check, source, member }) {
  const { bot, handle, human, allowed, denied, avatars } = fixture(source, member);
  const { work, rev, id } = allowed;
  const profile = base + '/@' + handle;
  // Watch rendered frames, not temporary intermediate DOM mutations during replacement.
  const { identifier } = await author.send('Page.addScriptToEvaluateOnNewDocument', { source: `
    window.botFrames = { shown: 0, lost: 0 };
    function sample() {
      for (const host of document.querySelectorAll('.vk-author-identity__name, #reader-header, .vk-public-row__byline')) {
        if (host.textContent.includes('${name}')) {
          window.botFrames.shown++;
          if (host.querySelectorAll('${badge}').length !== 1) window.botFrames.lost++;
        }
      }
      requestAnimationFrame(sample);
    }
    requestAnimationFrame(sample);
  ` });
  const frames = async (scene) => {
    await author.eval('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');
    const { shown, lost } = await author.eval('window.botFrames');
    check(shown > 0 && lost === 0, scene + ': no frame with a confirmed name missing Bot (' + shown + ')');
  };
  const ready = async (page, url, selector) => {
    await page.goto(url);
    await page.waitFor(`${HYDRATED} && document.querySelector('${selector}')`, selector);
  };
  await ready(mod, base + '/moderation', '#mod-case-' + id);
  const queue = await call(mod, API + '/queue/page');
  check(queue.body?.items?.some(c => c.id === id && c.author_kind === 'bot') &&
    !queue.body.items.some(c => c.id === denied.id), 'server returns only the permitted bot case');
  await label(mod, '#mod-case-' + id, 'queue', check);
  await reflow(mod, '#mod-case-' + id, 'queue', check);
  check(await mod.eval(`!document.querySelector('#mod-case-${denied.id}')`), 'W17: Admin-only case absent');
  await mod.click(`#mod-case-${id} a`);
  check((await call(mod, API + '/cases/' + id)).body?.author_kind === 'bot', 'permitted detail carries bot kind');
  await label(mod, '#mod-case-manuscript', 'case', check);
  await reflow(mod, '#mod-case-manuscript', 'case', check);
  await ready(other, base + '/moderation/cases/' + denied.id, '[data-panel="error:not-found"]');
  check((await call(other, API + '/cases/' + denied.id)).status === 404 &&
    await other.eval(`!document.querySelector('#mod-case-manuscript, ${badge}') && !document.body.innerText.includes('${name}')`),
    'W18: same author, Admin-only detail returns 404 with no identity');

  // Even a bot without a work, image or bio has a public profile.
  await ready(author, profile, '#follow-action');
  await label(author, '.vk-author-identity', 'profile', check);
  check(await author.eval(`document.querySelector('.vk-author-bio')?.textContent === '${intro}' &&
    !!document.querySelector('.vk-author-seal .vk-ui-avatar__initials') &&
    !!document.querySelector('meta[name=vink-reputation-reads][content=enabled]') &&
    !document.querySelector('#profile-an,.vk-profile-work') && !document.querySelector('script[type="application/ld+json"]') &&
    !performance.getEntriesByType('resource').some(r => r.name.includes('/reputation/authors/'))`),
    'D2: fallback, initials, no works, no score or request, no structured person');
  await reflow(author, '.vk-author-identity', 'profile', check);
  await frames('profile hydration');
  await author.click('#follow-action');
  await author.waitFor(`document.querySelector('#follow-action')?.getAttribute('aria-pressed') === 'true'`, 'member follows bot');
  avatars();
  cli('bio', bot, 'Đọc và kể chuyện.');
  await author.reload();
  await author.waitFor(`document.querySelector('.vk-author-bio')?.textContent === 'Đọc và kể chuyện.'`, 'free introduction');
  const robot = () => author.eval("document.querySelector('.vk-author-seal img')?.getAttribute('src')");
  await author.waitFor("document.querySelector('.vk-author-seal img')?.naturalWidth > 0", 'bot robot image');
  const avatar = await robot();
  await ready(author, base + '/@' + human, '#author-profile-heading');
  await author.waitFor("document.querySelector('.vk-author-seal img')?.naturalWidth > 0", 'member robot image');
  check(avatar?.includes('robot-but-do') && avatar === await robot() && await author.eval(`!document.querySelector('${badge}')`),
    'a member with the same robot avatar has no Bot badge');

  await mod.click('#mod-claim');
  await mod.waitFor("document.querySelector('#mod-verdict label:has([value=approve])')", 'allowed bot can be reviewed');
  await mod.click('#mod-verdict label:has([value=approve])');
  await mod.click('#mod-decide');
  await mod.waitFor("document.querySelector('#mod-decision-title')?.innerText === 'Đã duyệt và công khai'", 'Moderator approves the test work');
  const publication = await call(author, '/api/v1/works/' + work + '/publication');
  check(publication.body?.author?.account_kind === 'bot', 'App confirms account_kind=bot');
  for (const [path, key] of [['works', work], ['profiles', handle], ['profiles', human]]) {
    check((await (await fetch(base + '/sitemap-' + path + '.xml')).text()).includes(key), path + ' sitemap still includes ' + (key === human ? 'member' : 'bot'));
  }
  const row = '#work-' + work;
  await ready(author, base + '/', row);
  await label(author, row, 'discover', check);
  await reflow(author, row, 'discover', check);
  await ready(author, base + '/?q=mua', row);
  await label(author, row, 'search', check);
  await reflow(author, row, 'search', check);
  await ready(author, base + '/?mode=following', row);
  await label(author, row, 'following', check);
  await reflow(author, row, 'following', check);
  await author.send('Network.enable');
  await author.send('Network.setBlockedURLs', { urls: ['*/api/v1/me/following-feed*'] });
  await author.eval("window.dispatchEvent(new Event('online'))");
  await author.waitFor("document.querySelector('#feed-retry')", 'retained feed on refresh failure');
  await frames('failed refresh');
  await author.send('Network.setBlockedURLs', { urls: [] });
  await author.click('#feed-retry');
  await author.waitFor("!document.querySelector('#feed-retry')", 'feed verified again');
  const reader = await author.eval(`document.querySelector('${row} .vk-public-row__link').href`);
  await author.click(row + ' .vk-public-row__link');
  await label(author, '#reader-header', 'reader', check);
  await reflow(author, '#reader-header', 'reader', check);
  check(await author.eval(`(() => {
    const data = JSON.parse(document.querySelector('script[type="application/ld+json"]').textContent);
    return data['@type'] === 'CreativeWork' && !('author' in data) && data.name === 'Đêm mưa bên bến cũ' &&
      document.title.includes('${name}') && data.description === document.querySelector('meta[name=description]').content;
  })()`), 'Reader keeps visible author, title and description, omits structured author');
  await author.eval("document.querySelector('#reader-author').focus()");
  await author.key('Tab');
  check(await author.eval(`!document.activeElement.closest('${badge}, #reader-author')`), 'Tab skips Bot');
  await author.eval('history.back()');
  await label(author, row, 'back', check);
  await frames('feed to Reader and Back');
  await ready(author, reader, '#reader-header');
  await author.reload();
  await label(author, '#reader-header', 'reload', check);
  await frames('Reader hydration after reload');
  await author.send('Page.removeScriptToEvaluateOnNewDocument', { identifier });
  await author.send('Emulation.setScriptExecutionDisabled', { value: true });
  try {
    for (const [url, scope, scene] of [[profile, '.vk-author-identity', 'profile'], [reader, '#reader-header', 'reader'],
      [base + '/', row, 'discover'], [base + '/?q=mua', row, 'search']]) {
      await author.goto(url);
      check(await author.eval(`!document.documentElement.dataset.hydrated && !document.querySelector('#profile-an')`),
        scene + ': served HTML with JS disabled');
      await label(author, scope, 'ssr-' + scene, check);
    }
  } finally {
    await author.send('Emulation.setScriptExecutionDisabled', { value: false });
  }
  await ready(author, profile, '#follow-action[aria-pressed=true]');
  await author.click('#follow-action');
  await author.click('#follow-confirm-unfollow');
  await author.waitFor(`document.querySelector('#follow-action')?.getAttribute('aria-pressed') === 'false'`, 'confirmed unfollow');

  const opened = await post(other, API + '/' + work + '/revisions/' + rev + '/cases');
  const path = API + '/cases/' + opened.body.case_id;
  const claim = await post(other, path + '/claim', { expected_version: 1 });
  const result = await post(other, path + '/conclude', { expected_version: claim.body.version, verdict: 'rejected', reason: 'Cần xem lại chính sách' });
  check(result.status === 200, 'second Moderator withdraws the fixture');
  await ready(author, reader, '[data-testid=reader-review-withdrawn]');
  await label(author, '#reader-header', 'withdrawn', check);
  await reflow(author, '#reader-header', 'withdrawn', check);
  const html = await (await fetch(reader)).text();
  check(html.includes('vk-ui-bot-badge') && !html.includes('application/ld+json'), 'withdrawn SSR keeps permitted attribution only');
}
