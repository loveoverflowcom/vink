import { checkHover } from '../../../packages/ui-system/leptos/e2e/pointer-feedback.mjs';
import { ledger, burst } from './profile-wake.mjs';
// Public UI actions exercise the real App, worker and native Identity on isolated test data.
import { dirname, join } from 'node:path';
import { readFileSync, writeFileSync } from 'node:fs';
import { fill, HYDRATED, registrationProof, STANDING } from './auth-smoke.mjs';
import { holdAnswer } from './auth-browser-network.mjs';
import { authorFixtureSql } from './author-fixtures.mjs';
import { recordTransport } from './web-request-ledger.mjs';

const rows = "document.querySelectorAll('.vk-rep-board ol > li').length";
const score = '#profile-an';
const value = "document.querySelector('.vk-profile-score__number')?.textContent";
async function captureR7Profile(page, check, fixture, widths, scales) {
  await page.waitFor("document.querySelector('#collections-title')", 'public collections settled');
  for (const width of widths) {
    for (const theme of ['light', 'dark']) {
      for (const scale of scales) {
        await page.viewport(width, 900);
        await page.eval(`(async () => {
          const root = document.documentElement;
          root.dataset.theme = '${theme}';
          root.dataset.text = '${scale}';
          window.scrollTo(0, 0);
          await document.fonts.ready;
          await new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)));
        })()`);
        const scene = [fixture, width, theme, scale].join('-');
        const layout = await page.eval(`(${measureR7Profile})()`);
        for (const [assertion, passed] of Object.entries(layout)) check(passed, scene + ': ' + assertion);
        await page.capture('r7-profile-' + scene, {
          scenario: 'Author Profile R7', fixture, role: 'guest',
          textScale: scale, textScaleLane: 'dom-override-geometry-only',
          requiredTargets: ['#author-profile-heading', '#profile-an', '#author-works-tab', '#author-collections-tab'],
        });
      }
    }
  }
  await page.viewport(1280, 800);
  await page.eval('delete document.documentElement.dataset.theme; delete document.documentElement.dataset.text');
}

function measureR7Profile() {
  const by = selector => document.querySelector(selector);
  const rect = el => el.getBoundingClientRect();
  const type = el => {
    const {fontFamily, fontSize, fontWeight, lineHeight} = getComputedStyle(el);
    return [fontFamily, fontSize, fontWeight, lineHeight].join('/');
  };
  const header = by('.vk-profile-surface'), score = by('#profile-an');
  const amount = score.querySelector('strong'), label = by('#profile-an-help');
  const follower = by('#profile-followers-link .vk-rel-num');
  const following = by('#profile-following-link .vk-rel-num');
  const rank = by('#profile-rank'), help = label;
  const relations = [...header.querySelectorAll('.vk-rel-stat')];
  const mobileGrid = () => {
    if (innerWidth >= 760 || relations.length !== 2 || !rank) return true;
    const [a, b, c, d] = [...relations, score, rank].map(rect);
    return Math.abs(a.top - b.top) <= 1 && Math.abs(c.top - d.top) <= 1 &&
      c.top >= Math.max(a.bottom, b.bottom) && b.left > a.left &&
      Math.abs(a.left - c.left) <= 1 && Math.abs(b.left - d.left) <= 1;
  };
  const followerLabel = by('#profile-followers-link .vk-rel-label, #profile-followers-count .vk-rel-label');
  const works = by('#author-works-tab'), collections = by('#author-collections-tab');
  const worksEmpty = by('#author-works-panel').querySelector('.vk-profile-empty');
  const collectionsEmpty = by('#author-collections-panel').querySelector('.vk-profile-empty');
  const contentFits = el => {
    const range = document.createRange();
    range.selectNodeContents(el);
    const bounds = rect(header);
    return [...range.getClientRects()].every(r => r.left >= bounds.left - 1 && r.right <= bounds.right + 1);
  };
  const aligned = (metric, caption) => Math.abs(rect(metric).top - rect(score).top) > 1 ||
    Math.abs(rect(caption).top - rect(label).top) <= 1;
  return {
    mobileGrid: mobileGrid(),
    singleHeader: document.querySelectorAll('.vk-author-public .vk-profile-surface').length === 1 &&
      score.parentElement === header.querySelector('.vk-author-social__facts') &&
      getComputedStyle(score).backgroundColor === 'rgba(0, 0, 0, 0)',
    identityFits: ['#author-profile-heading', '.vk-ui-identity-handle', '.vk-author-bio'].map(by).filter(Boolean).every(contentFits),
    sharedMetrics: [follower, following].filter(Boolean).every(value => type(value) === type(amount) &&
      (Math.abs(rect(score).top - rect(value.closest('.vk-rel-stat')).top) > 1 || Math.abs(rect(value).top - rect(amount).top) <= 1)) &&
      rect(amount).bottom <= rect(label).top + 1 &&
      Number.parseFloat(getComputedStyle(amount).fontSize) > Number.parseFloat(getComputedStyle(label).fontSize),
    // Option A: the term is the help trigger, with no info icon or mark, and labels share a line.
    termAndRank: Boolean(!score.querySelector('.vk-ui-shape-mark, .vk-ui-icon') &&
      help.tagName === 'BUTTON' && help.textContent.trim() === 'Ấn' &&
      getComputedStyle(help).textDecorationStyle === 'dotted' &&
      (!followerLabel || aligned(followerLabel.closest('.vk-rel-stat'), followerLabel)) &&
      (!rank || (rank.parentElement === score.parentElement && rank.pathname === '/' &&
        rank.search === '?mode=ranking' && /^#\d{1,3}$/.test(rank.querySelector('strong').textContent.trim()) &&
        rank.getAttribute('aria-label').startsWith('Hạng ') && rect(rank).height >= 44 &&
        getComputedStyle(rank).textDecorationLine === 'none' &&
        aligned(rank, rank.querySelector('.vk-profile-metric__label'))))),
    sectionRhythm: Boolean(type(works) === type(collections) && rect(works).right <= rect(collections).left + 1 &&
      worksEmpty.getClientRects().length && !collectionsEmpty.getClientRects().length &&
      !worksEmpty.querySelector('img') && worksEmpty.querySelector('svg[data-illustration=works][aria-hidden="true"]') && collectionsEmpty.querySelector('svg[data-illustration=collections][aria-hidden="true"]')),
    noOverflow: document.documentElement.scrollWidth <= document.documentElement.clientWidth + 1 &&
      contentFits(amount) && (!rank || contentFits(rank)),
  };
}

const profileReady = "document.querySelector('#author-works-heading')";
const ranking = '/?mode=ranking';

async function responsive(page, args, label) {
  for (const [width, theme, scale] of [
    [1440, 'light', '100'],
    ...(label === 'profile' ? [[1440, 'dark', '100']] : []),
    [834, 'dark', '100'],
    [320, 'light', '200'],
    [390, 'dark', '200'],
  ]) {
    await page.viewport(width, 820);
    await page.eval(
      `document.documentElement.dataset.theme='${theme}'; document.documentElement.dataset.text='${scale}';`,
    );
    const target = label === 'growth' ? '.vk-rep-board li' : '#profile-an';
    await page.eval(
      `document.querySelector('${target}').scrollIntoView({block:'start'}); document.fonts.ready`,
    );
    if (!(await page.eval('document.documentElement.scrollWidth <= innerWidth + 1'))) {
      throw new Error('horizontal overflow ' + [label, width, theme, scale].join('/'));
    }
    if (label === 'profile') {
      const readable = await page.eval(`(() => {
        const status = document.querySelector('#follow-status');
        return !status?.textContent.trim() || status.clientWidth >= 4 * parseFloat(getComputedStyle(status).fontSize);
      })()`);
      if (!readable) throw new Error('follow status collapsed ' + [width, theme, scale].join('/'));
      const fit = await page.eval(`(() => { const value = document.querySelector('.vk-profile-score__number'); const card = document.querySelector('#profile-an'); const range = document.createRange(); range.selectNodeContents(value); const rects = [...range.getClientRects()]; const cardRect = card.getBoundingClientRect(); return rects.length === 1 && rects[0].left >= cardRect.left && rects[0].right <= cardRect.right; })()`);
      if (!fit) throw new Error('profile value wraps or overflows ' + [width, theme, scale].join('/'));
    }
    const { data } = await page.send('Page.captureScreenshot', {
      format: 'png',
      captureBeyondViewport: false,
    });
    writeFileSync(
      join(dirname(args.state), `rep-${label}-${width}-${theme}-${scale}.png`),
      Buffer.from(data, 'base64'),
    );
    if (label === 'profile') {
      await page.eval('document.activeElement.blur(); new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
      await page.eval("document.querySelector('#profile-an-help').focus()");
      await page.waitFor("!document.querySelector('#profile-an-help-tooltip').hidden && getComputedStyle(document.querySelector('#profile-an-help-tooltip')).visibility === 'visible'", 'profile help visible for capture');
      const contrast = await page.eval(`(() => { const s=getComputedStyle(document.querySelector('#profile-an-help-tooltip')), lum=c=>c.match(/[0-9.]+/g).slice(0,3).map(Number).map(v=>v/255).map(v=>v<=0.04045?v/12.92:((v+0.055)/1.055)**2.4).reduce((a,v,i)=>a+v*[0.2126,0.7152,0.0722][i],0), colors=[lum(s.color),lum(s.backgroundColor)].sort((a,b)=>b-a); return (colors[0]+0.05)/(colors[1]+0.05); })()`);
      if (contrast < 4.5) throw new Error('profile tooltip contrast ' + [width, theme, scale, contrast].join('/'));
      console.log('profile tooltip contrast ' + [width, theme, scale, contrast].join('/'));
      const {data: open} = await page.send('Page.captureScreenshot', {format:'png', captureBeyondViewport:false});
      writeFileSync(join(dirname(args.state), `rep-profile-help-${width}-${theme}-${scale}.png`), Buffer.from(open, 'base64'));
      await page.key('Escape');
    }
  }
  await page.viewport(1280, 800);
  await page.eval(
    'delete document.documentElement.dataset.text; delete document.documentElement.dataset.theme',
  );
}


async function rankingVisuals(page, args, check, view) {
  check(await page.eval(`!document.querySelector('main a[href^="/sketches"], main .vk-sketches')`),
    '#1522 Author ranking contains no editorial entries');
  await page.eval('document.activeElement.blur()');
  for (const [width, theme, scale] of [
    [1440, 'dark', '100'],
    [1440, 'light', '100'],
    [834, 'light', '100'],
    [390, 'dark', '100'],
    [320, 'light', '100'],
    [1440, 'dark', '200'],
    [390, 'light', '200'],
    [320, 'dark', '200'],
  ]) {
    await page.viewport(width, 900);
    await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 1, y: 1 });
    await page.eval(`document.documentElement.dataset.theme = '${theme}';
      document.documentElement.dataset.text = '${scale}';
      window.scrollTo(0, 0);
      document.fonts.ready`);
    const expectColumns = width >= 834 && scale === '100';
    const expectWeek = view === 'growth-week';
    const expectGrowth = view !== 'rating';
    const results = await page.eval(`(${inspectRanking})(${expectGrowth}, ${expectWeek}, ${expectColumns}, (${rankingColors})())`);
    const scene = [view, width, theme, scale].join('-');
    for (const [assertion, result] of Object.entries(results)) check(result, scene + ': ' + assertion);
    const { data } = await page.send('Page.captureScreenshot', { format: 'png', captureBeyondViewport: false });
    writeFileSync(join(dirname(args.state), 'ranking-' + scene + '.png'), Buffer.from(data, 'base64'));
  }
  await page.viewport(1280, 800);
  await page.eval('delete document.documentElement.dataset.text; delete document.documentElement.dataset.theme');
}

function rankingColors() {
  const parseChannels = (css) => {
    const srgb = css.match(/color\(\s*srgb\s+([\d.]+)\s+([\d.]+)\s+([\d.]+)/i);
    if (srgb) return [Number(srgb[1]) * 255, Number(srgb[2]) * 255, Number(srgb[3]) * 255];
    return (css.match(/[\d.]+/g) || [0, 0, 0]).slice(0, 3).map(Number);
  };
  const luminance = (css) => parseChannels(css).reduce((sum, channel, index) => {
    const value = channel / 255;
    return sum + (value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4) *
      [0.2126, 0.7152, 0.0722][index];
  }, 0);
  const contrast = (ink, paper) => {
    const colors = [luminance(ink), luminance(paper)].sort((a, b) => b - a);
    return (colors[0] + 0.05) / (colors[1] + 0.05);
  };
  return { luminance, contrast };
}

function inspectRanking(growth, week, wide, { luminance, contrast }) {
  const growthTile = document.querySelector('#ranking-metric-growth');
  const ratingTile = document.querySelector('#ranking-metric-rating');
  const tile = growth ? growthTile : ratingTile;
  const otherTile = growth ? ratingTile : growthTile;
  const periodGroup = document.querySelector('.vk-ranking-period');
  const [weekLink, monthLink] = document.querySelectorAll('.vk-ranking-period a');
  const period = week ? weekLink : monthLink;
  const otherPeriod = week ? monthLink : weekLink;
  const helpBtn = document.querySelector('#ranking-growth-help');
  const helpTip = document.querySelector('#ranking-growth-help-tooltip');
  const header = document.querySelector('.vk-rep-board__header');
  const list = document.querySelector('.vk-rep-board__list');
  const sample = [...list.children].slice(0, 3);
  const rankSample = list.children.length === 100 ? [...sample, list.lastElementChild] : sample;
  const columns = [...header.children];
  const rect = (element) => element.getBoundingClientRect();
  const style = (element) => getComputedStyle(element);
  const near = (a, b, tol = 1) => Math.abs(a - b) <= tol;
  const weight = (element) => Number(style(element).fontWeight);
  const textLeft = (element) => {
    const range = document.createRange();
    range.selectNodeContents(element.firstChild);
    return range.getBoundingClientRect().left;
  };
  const token = (element, name) => {
    const probe = document.createElement('span');
    probe.style.color = 'var(' + name + ')';
    element.append(probe);
    const color = style(probe).color;
    probe.remove();
    return color;
  };
  const brand = document.querySelector('#discovery-tools .vk-brand');
  const allTab = document.querySelector('#explore-mode-works');
  const bgPage = token(document.body, '--vk-bg-page');
  const bgContent = token(document.body, '--vk-bg-content');
  const first = sample[0];
  const growthValue = first.querySelector('.vk-rep-growth');
  const label = first.querySelector('dt');
  const sameRowMetrics = near(rect(growthTile).top, rect(ratingTile).top);
  return {
    'Growth-first DOM and visual order with distinct tooltips and no metric-nav help':
      !!growthTile && !!ratingTile &&
      Boolean(growthTile.compareDocumentPosition(ratingTile) & Node.DOCUMENT_POSITION_FOLLOWING) &&
      (sameRowMetrics ? rect(growthTile).right <= rect(ratingTile).left + 1 : rect(growthTile).bottom <= rect(ratingTile).top + 1) &&
      document.querySelectorAll('.vk-ranking-metrics a').length === 2 &&
      document.querySelectorAll('.vk-ranking-metrics :is(a,button,input)').length === 2 &&
      [growthTile, ratingTile].every(a => document.getElementById(a.getAttribute('aria-describedby'))?.getAttribute('role') === 'tooltip') &&
      ratingTile.getAttribute('aria-describedby') !== growthTile.getAttribute('aria-describedby') &&
      document.getElementById(ratingTile.getAttribute('aria-describedby')).textContent === 'Xếp theo Ấn hiện tại' &&
      document.getElementById(growthTile.getAttribute('aria-describedby')).textContent === 'Xếp theo điểm từ Thấm và Ưng trong kỳ',
    'two equal calm tonal metric tiles without heavy outline': !!tile && !!otherTile &&
      near(rect(tile).width, rect(otherTile).width) &&
      near(rect(tile).height, rect(otherTile).height) &&
      rect(tile).height >= 60 && rect(otherTile).height >= 60 &&
      (!wide || (sameRowMetrics && Math.abs(rect(ratingTile).left - rect(growthTile).right - 12) <= 2)) &&
      style(tile).borderRadius === '20px' && style(otherTile).borderRadius === '20px' &&
      style(tile).borderTopWidth === '0px' && style(tile).outlineStyle === 'none' && style(tile).boxShadow === 'none' &&
      style(otherTile).borderTopWidth === '0px' && style(otherTile).outlineStyle === 'none' && style(otherTile).boxShadow === 'none' &&
      style(tile).textDecorationLine === 'none' &&
      tile.getAttribute('aria-current') === 'page' && !otherTile.hasAttribute('aria-current') &&
      ratingTile.querySelector('[data-icon="military-tech"]') &&
      growthTile.querySelector('[data-icon="trending-up"]') &&
      contrast(style(tile).color, style(tile).backgroundColor) >= 4.5 &&
      contrast(style(otherTile).color, style(otherTile).backgroundColor) >= 4.5,
    'Tất cả label aligns with the header logo while preserving 48px target': !!brand && !!allTab &&
      rect(allTab).width >= 48 && rect(allTab).height >= 48 &&
      (!wide || near(textLeft(allTab), rect(brand).left, 1.5)),
    'period is connected tonal capsule with Growth-only REP-05 help': growth
      ? !!periodGroup && !!period && !!otherPeriod && !!helpTip &&
        !!helpBtn?.querySelector('[data-icon="info-outline"]') &&
        period.getAttribute('aria-current') === 'page' && !otherPeriod.hasAttribute('aria-current') &&
        style(periodGroup).paddingLeft === '0px' &&
        style(periodGroup).borderTopColor === 'rgba(0, 0, 0, 0)' &&
        style(periodGroup).backgroundColor === token(periodGroup, '--vk-surface-container-high') &&
        parseFloat(style(periodGroup).borderRadius) >= 20 &&
        style(period).backgroundColor === token(period, '--vk-primary') &&
        style(otherPeriod).backgroundColor === 'rgba(0, 0, 0, 0)' &&
        style(period).textDecorationLine === 'none' && style(period).borderTopWidth === '0px' &&
        rect(period).height >= 44 && (!wide || rect(period).height < rect(tile).height) &&
        weight(period) > weight(otherPeriod) &&
        contrast(style(period).color, style(period).backgroundColor) >= 4.5 &&
        contrast(style(otherPeriod).color, style(periodGroup).backgroundColor) >= 4.5 &&
        helpTip.textContent === 'Điểm ghi nhận từ Thấm và Ưng trong kỳ đang xem, không phải mức tăng của Ấn hay phần trăm.' &&
        (!wide || Math.abs(rect(helpBtn).right - rect(list).right) <= 2)
      : !weekLink && !monthLink && !helpBtn,
    'one aligned header without Hạng · Tác giả and semantic terms at both widths':
      !header.textContent.includes('Hạng · Tác giả') &&
      columns.length === (growth ? 2 : 1) &&
      (wide ? style(header).display === 'grid' && style(label).position === 'absolute'
        : style(header).display === 'none' && style(label).position === 'static') &&
      sample.every(row => {
        const values = [...row.querySelectorAll('dd')];
        return row.querySelector('dt').textContent === 'Ấn' && values.length === columns.length &&
          values.every((value, index) => style(value).fontVariantNumeric === 'tabular-nums' &&
            (!wide || near(rect(value).right, rect(columns[index]).right) && style(value).textAlign === 'end'));
      }),
    'calm tonal rows, 40px avatar, fixed rank track': sample.length === 3 &&
      near(rect(first.querySelector('.vk-ui-avatar')).width, 40) &&
      style(list).backgroundColor === 'rgba(0, 0, 0, 0)' &&
      sample.every(row => {
        const rowBg = style(row).backgroundColor;
        const deltaRow = Math.abs(luminance(rowBg) - luminance(bgPage));
        const deltaBaseline = Math.abs(luminance(bgContent) - luminance(bgPage));
        return rowBg !== bgPage && deltaRow < deltaBaseline &&
          style(row).borderRadius === '12px' && style(row).borderTopWidth === '0px' &&
          near(rect(row.firstElementChild).right, rect(first.firstElementChild).right);
      }),
    'visible rank is centered between the row edge and avatar, including rank 100': rankSample.every(row => {
      const rank = row.querySelector('.vk-rep-board__rank');
      const number = [...rank.childNodes].find(node => node.nodeType === Node.TEXT_NODE && node.textContent.trim());
      if (!number) return false;
      const range = document.createRange();
      range.selectNodeContents(number);
      const text = range.getBoundingClientRect();
      const leftGap = text.left - rect(row).left;
      const rightGap = rect(row.querySelector('.vk-ui-avatar')).left - text.right;
      return text.width > 0 && leftGap > 0 && rightGap > 0 && near(leftGap, rightGap);
    }),
    'points remain legible, Growth is emphasized without row icon, Ấn is secondary': growth
      ? growthValue.textContent.startsWith('+') && !growthValue.querySelector('[data-icon]') &&
        weight(growthValue) > weight(first.querySelector('dd')) &&
        style(first.querySelector('dd')).color === token(first, '--vk-on-surface-variant') &&
        contrast(style(first.querySelector('dd')).color, style(first).backgroundColor) >= 4.5 &&
        contrast(style(growthValue).color, style(first).backgroundColor) >= 4.5
      : weight(first.querySelector('dd')) === Number(style(first).getPropertyValue('--vk-type-section-weight')) &&
        contrast(style(first.querySelector('dd')).color, style(first).backgroundColor) >= 4.5,
    'viewport and each metric label fit': document.documentElement.scrollWidth <= innerWidth + 1 &&
      [tile, otherTile].every(link => link.scrollWidth <= link.clientWidth + 1),
  };
}

async function assertRankingKeyboard(page, check) {
  const focusTab = `document.querySelector('#ranking-metric-growth').focus()`;
  for (const media of [[], [{ name: 'forced-colors', value: 'active' }, { name: 'prefers-reduced-motion', value: 'reduce' }]]) {
    await page.send('Emulation.setEmulatedMedia', { features: media });
    await page.eval(focusTab);
    await page.key('Tab');
    check(await page.eval(`(() => {
      const growth = document.querySelector('#ranking-metric-growth');
      const active = document.activeElement;
      const ring = getComputedStyle(active);
      const current = getComputedStyle(document.querySelector('.vk-ranking-metrics a[aria-current="page"]'));
      const forced = matchMedia('(forced-colors: active)').matches;
      const gRect = growth.getBoundingClientRect();
      const aRect = active.getBoundingClientRect();
      return (!forced || current.outlineStyle === 'solid' && parseFloat(current.outlineWidth) >= 2) &&
        active.matches('#ranking-metric-rating:focus-visible') &&
        (aRect.left >= gRect.right - 1 || aRect.top >= gRect.bottom - 1) &&
        ring.outlineStyle === 'solid' && parseFloat(ring.outlineWidth) >= 2;
    })()`), 'keyboard tab moves from Đang lên to Đánh giá cao with visible focus');
  }
  await page.send('Emulation.setEmulatedMedia', { features: [] });
}

async function assertRankingHelpKeyboard(page, check, args) {
  await page.viewport(1280, 800);
  await page.eval("document.activeElement.blur(); document.documentElement.dataset.text='100'");
  const targets = ['#ranking-metric-growth', '#ranking-metric-rating'];
  if (await page.eval("!!document.querySelector('.vk-ranking-period')")) {
    targets.push('.vk-ranking-period a[aria-current]', '.vk-ranking-period a:not([aria-current])');
  }
  await checkHover(page, check, targets);
  for (const [width, height, scale] of [[1280, 800, '100'], [390, 800, '200'], [320, 800, '200'], [390, 641, '200'], [390, 640, '200'], [320, 641, '200'], [320, 640, '200'], [320, 320, '200']]) {
    await page.eval('document.activeElement.blur()');
    await page.viewport(width, height);
    await page.eval('document.documentElement.dataset.text = ' + JSON.stringify(scale) + '; window.scrollTo(0,0)');
    await page.eval('new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
    for (const [selector, id] of [['.vk-ranking-metrics a[href="/?mode=ranking"]','ranking-rating-tooltip'], ['.vk-ranking-metrics a[href*="board=growth"]','ranking-growth-tooltip']]) {
      const link = 'document.querySelector(' + JSON.stringify(selector) + ')';
      const tip = 'document.getElementById(' + JSON.stringify(id) + ')';
      await page.eval(link + '.focus()');
      await page.waitFor('!' + tip + '.hidden && getComputedStyle(' + tip + ').visibility === "visible"', 'focused link shows its tooltip');
      const placement = await page.eval(`(() => { const a=${link}, t=${tip}, r=a.getBoundingClientRect(), q=t.getBoundingClientRect(), nav=document.querySelector('.vk-ui-bottom-nav'), nr=nav?.getBoundingClientRect(), links=[...document.querySelectorAll('.vk-ranking-metrics a')]; const overlap=(x,y)=>x.left<y.right&&x.right>y.left&&x.top<y.bottom&&x.bottom>y.top; const hit=e=>{const b=e.getBoundingClientRect(), x=(b.left+b.right)/2,y=(b.top+b.bottom)/2, z=document.elementFromPoint(x,y);return {visible:x>=0&&x<innerWidth&&y>=0&&y<innerHeight, hit:!!z&&(z===e||e.contains(z))};}; return {focused:document.activeElement===a,clientWidth:document.documentElement.clientWidth,link:r.toJSON(),tip:q.toJSON(),nav:nr?.toJSON(),navVisible:!!nr&&nr.width>0&&nr.height>0,navClear:!nr||nr.width===0||nr.height===0||!overlap(q,nr),links:links.map(e=>({rect:e.getBoundingClientRect().toJSON(),clear:!overlap(q,e.getBoundingClientRect()),...hit(e)})),separate:!overlap(q,r),contentFit:t.scrollHeight<=t.clientHeight+1}; })()`);
      if (width === 320 && height === 320 && scale === '200') {
        const typography=await page.eval(`([...document.querySelectorAll('.vk-ranking-metrics a')].map(a=>{const label=a.querySelector('span'),icon=a.querySelector('.vk-ui-icon'),r=document.createRange();r.selectNodeContents(label);const s=getComputedStyle(label),e=getComputedStyle(a),rect=x=>x.getBoundingClientRect().toJSON();return {text:label.textContent,font:s.font,fontSize:s.fontSize,lineHeight:s.lineHeight,letterSpacing:s.letterSpacing,link:rect(a),label:rect(label),lines:[...r.getClientRects()].map(v=>v.toJSON()),icon:rect(icon),padding:e.padding,display:e.display,clientWidth:a.clientWidth,scrollWidth:a.scrollWidth};}))`);
        const savedTheme=await page.eval('document.documentElement.dataset.theme || null');
        for(const theme of ['light','dark']) {
          await page.eval(`document.documentElement.dataset.theme=${JSON.stringify(theme)}`);
          const contrast=await page.eval(`([...document.querySelectorAll('.vk-ranking-metrics a')].map(a=>{const s=getComputedStyle(a),parse=c=>{const m=c.match(/color\\(\\s*srgb\\s+([\\d.]+)\\s+([\\d.]+)\\s+([\\d.]+)/i);return m?[Number(m[1])*255,Number(m[2])*255,Number(m[3])*255]:(c.match(/[0-9.]+/g)||[0,0,0]).slice(0,3).map(Number);},lum=c=>parse(c).map(v=>v/255).map(v=>v<=0.04045?v/12.92:((v+0.055)/1.055)**2.4).reduce((x,v,i)=>x+v*[0.2126,0.7152,0.0722][i],0),p=[lum(s.color),lum(s.backgroundColor)].sort((a,b)=>b-a);return {ratio:(p[0]+0.05)/(p[1]+0.05),color:s.color,background:s.backgroundColor,outline:s.outlineStyle,outlineWidth:parseFloat(s.outlineWidth),focused:document.activeElement===a};}))`);
          check(contrast.every(v=>v.ratio>=4.5) && contrast.some(v=>v.focused && v.outline==='solid' && v.outlineWidth>=2), 'short viewport '+theme+' text contrast and focused outline '+JSON.stringify(contrast));
        }
        await page.eval(`if (${JSON.stringify(savedTheme)} === null) delete document.documentElement.dataset.theme; else document.documentElement.dataset.theme=${JSON.stringify(savedTheme)}`);
        check(typography.every(({link, lines, icon}) => [icon, ...lines].every(rect =>
          rect.left >= link.left + 5 && rect.right <= link.right - 5 &&
          rect.top >= link.top + 7 && rect.bottom <= link.bottom - 7)),
          'short viewport keeps text and icons clear of rounded edges');
        console.log('ranking short typography '+JSON.stringify(typography));
        check(typography.length===2 && Math.abs(typography[0].link.width-typography[1].link.width)<1 && Math.abs(typography[0].link.top-typography[1].link.top)<1 && typography.every(v=>v.fontSize==='32px' && v.icon.width>0 && v.icon.height>0 && v.scrollWidth<=v.clientWidth+1 && v.lines.length===2 && v.lines.every(r=>r.left>=v.link.left && r.right<=v.link.right && r.top>=v.link.top && r.bottom<=v.link.bottom)), 'short viewport equal tiles retain whole labels and glyphs without overflow '+JSON.stringify(typography));
      }
      console.log(`ranking tooltip geometry ${width}x${height}/${scale} ${id} ${JSON.stringify(placement)}`);
      const shot=await page.send('Page.captureScreenshot',{format:'png',captureBeyondViewport:false});
      const board=await page.eval(`new URL(location.href).searchParams.get('board') || 'rating'`);
      writeFileSync(join(dirname(args.state),`ranking-tooltip-${board}-${width}-${height}-${scale}-${id}.png`),Buffer.from(shot.data,'base64'));
      const routeBeforeEscape=await page.eval('location.href');
      await page.key('Escape');
      check(await page.eval(tip + '.hidden && document.activeElement === ' + link) && await page.eval('location.href')===routeBeforeEscape, 'Escape dismisses tooltip while retaining focus and route');
      const closedHits=await page.eval(`([...document.querySelectorAll('.vk-ranking-metrics a')].map(e=>{const r=e.getBoundingClientRect(),x=(r.left+r.right)/2,y=(r.top+r.bottom)/2,z=document.elementFromPoint(x,y);return {visible:x>=0&&x<innerWidth&&y>=0&&y<innerHeight,hit:!!z&&(z===e||e.contains(z)),owner:z?.closest('[class]')?.className?.toString()??z?.tagName??null};}))`);
      console.log(`ranking closed hits ${width}x${height}/${scale} ${id} ${JSON.stringify(closedHits)}`);
      check(placement.focused && placement.separate && placement.navClear && placement.contentFit && placement.tip.left>=0 && placement.tip.top>=0 && placement.tip.right<=placement.clientWidth && placement.tip.bottom<=height && placement.links.every((v,i)=>v.clear && v.visible && v.hit && closedHits[i].visible && closedHits[i].hit && v.rect.left>=0 && v.rect.top>=0 && v.rect.right<=placement.clientWidth && v.rect.bottom<=height && v.rect.width>=48 && v.rect.height>=48 && (!placement.navVisible || v.rect.bottom<=placement.nav.top)), `tooltip leaves both ranking links and nav clear ${width}x${height}/${scale} ${id} ${JSON.stringify({placement,closedHits})}`);
      await page.eval('document.activeElement.blur()');
      await page.send('Input.dispatchMouseEvent',{type:'mouseMoved',x:1,y:1});
      const point=await page.eval(`(() => { const r=${link}.getBoundingClientRect(); return {x:(r.left+r.right)/2,y:(r.top+r.bottom)/2}; })()`);
      await page.send('Input.dispatchMouseEvent',{type:'mouseMoved',...point});
      await page.waitFor('!' + tip + '.hidden && getComputedStyle(' + tip + ').visibility === "visible"', 'hover shows the link tooltip');
      const tunnel=await page.eval(`(() => {const a=${link}.getBoundingClientRect(),t=${tip}.getBoundingClientRect(),x=Math.max(t.left+2,Math.min((a.left+a.right)/2,t.right-2));return {x,from:(a.top+a.bottom)/2,to:(t.top+t.bottom)/2};})()`);
      for(let step=1;step<=8;step++) {
        await page.send('Input.dispatchMouseEvent',{type:'mouseMoved',x:tunnel.x,y:tunnel.from+(tunnel.to-tunnel.from)*step/8});
        check(await page.eval('!'+tip+'.hidden && getComputedStyle('+tip+').visibility === "visible"'), 'pointer tunnel keeps tooltip visible');
      }
      await page.send('Input.dispatchMouseEvent',{type:'mouseMoved',...point});
      check(await page.eval(`(() => { const a=${link}, r=a.getBoundingClientRect(), hit=document.elementFromPoint((r.left+r.right)/2,(r.top+r.bottom)/2); return hit===a || a.contains(hit); })()`), 'tooltip leaves the link hit-testable');
      await page.send('Input.dispatchMouseEvent',{type:'mouseMoved',x:1,y:1});
    }
  }
  await page.viewport(1280, 800);
  await page.eval('delete document.documentElement.dataset.text');
}

async function assertGrowthHelpInteractions(page, check) {
  const help = '#ranking-growth-help';
  const tip = '#ranking-growth-help-tooltip';
  const dlg = '#ranking-growth-help-dialog';
  await page.viewport(1440, 820);
  await page.eval("window.scrollTo(0, 0); document.activeElement.blur()");
  // Tooltips dismiss on resize. Let the CDP viewport and the responsive header settle
  // before moving focus, so this test measures keyboard focus in the requested viewport.
  await page.eval('new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
  const beforeUrl = await page.eval('location.href');
  await page.eval(`document.querySelector('${help}').focus()`);
  await page.waitFor(`!document.querySelector('${tip}').hidden && getComputedStyle(document.querySelector('${tip}')).visibility === 'visible'`,
    'keyboard focus shows Growth period help tooltip');
  await page.key('Escape');
  check(await page.eval(`document.querySelector('${tip}').hidden && document.activeElement === document.querySelector('${help}') && location.href === ${JSON.stringify(beforeUrl)}`),
    'Escape dismisses Growth help without moving focus or changing URL');
  await page.eval('document.activeElement.blur()');
  const point = await page.eval(`(() => { const r = document.querySelector('${help}').getBoundingClientRect(); return { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2, id: 1 }; })()`);
  await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: point.x, y: point.y });
  await page.waitFor(`!document.querySelector('${tip}').hidden && getComputedStyle(document.querySelector('${tip}')).visibility === 'visible'`,
    'hover shows Growth period help tooltip');
  await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 1, y: 1 });
  await page.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 1 });
  await page.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [point] });
  await page.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  await page.waitFor(`!document.querySelector('${tip}').hidden`, 'touch tap opens Growth help');
  // A tap near the first letter must dismiss help without activating the home link.
  const outside = await page.eval(`(() => { const r = document.querySelector('#explore-heading h1').getBoundingClientRect(); return { x: r.left + 8, y: r.top + 8, id: 2 }; })()`);
  await page.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [outside] });
  await page.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  await page.waitFor(`document.querySelector('${tip}').hidden`, 'outside tap dismisses Growth help');
  await page.send('Emulation.setTouchEmulationEnabled', { enabled: false });
  check(await page.eval(`location.href === ${JSON.stringify(beforeUrl)}`), 'Growth help interactions preserve route and calendar');

  // Short viewport fallback dialog check at 320x320 / 200%.
  await page.viewport(320, 320);
  await page.eval("document.documentElement.dataset.text='200'; document.querySelector('#ranking-growth-help').scrollIntoView({block:'center'})");
  await page.eval('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');
  await page.eval(`document.querySelector('${help}').click()`);
  await page.waitFor(`document.querySelector('${dlg}')?.open || (!document.querySelector('${tip}').hidden && getComputedStyle(document.querySelector('${tip}')).visibility === 'visible')`,
    'short viewport Growth help opens accessible disclosure');
  await page.key('Escape');
  await page.viewport(1280, 800);
  await page.eval("delete document.documentElement.dataset.text; window.scrollTo(0, 0)");
}

const rankingContextVisible = "(document.querySelector('#ranking-scroll-context')?.getClientRects().length ?? 0) > 0";

async function assertRankingScrolledContext(page, check, expectedSummary, board) {
  const scenes = [[1440, 820, 'light', 100], [1440, 820, 'dark', 100], [320, 320, 'dark', 200]];
  if (board === 'growth-month') scenes.push([390, 820, 'light', 100], [834, 600, 'light', 200]);
  for (const [width, height, theme, scale] of scenes) {
    await page.viewport(width, height);
    await page.eval(`document.documentElement.dataset.theme=${JSON.stringify(theme)};
      document.documentElement.dataset.text=${JSON.stringify(String(scale))};
      window.scrollTo(0, 0); document.fonts.ready`);
    await page.eval('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');
    const label = `ranking-${board}-${width}-${height}-${theme}-${scale}`;
    const captureEvidence = {
      scenario: 'ranking-scroll-context',
      boundary: 'real App + scratch PostgreSQL',
      requestedScene: { width, height, theme, scale },
      url: await page.eval('location.pathname + location.search'),
    };
    check(await page.eval(`!(${rankingContextVisible}) && scrollY === 0`),
      `${label} top hides redundant scroll context`);
    await page.capture(label + '-top', {
      ...captureEvidence, state: 'top', requiredTargets: ['#explore-mode-works', '.vk-ranking-metrics'],
    });
    await page.eval(`(() => {
      const row = document.querySelector('.vk-rep-board li:nth-child(4)');
      if (innerHeight > 320) {
        row.scrollIntoView({block:'start'});
      } else {
        const link = row.querySelector('a').getBoundingClientRect();
        const bar = document.querySelector('.vk-ui-bottom-nav').getBoundingClientRect();
        const readingCenter = (innerHeight / 3 + Math.min(innerHeight, bar.top)) / 2;
        window.scrollBy(0, link.top + link.height / 2 - readingCenter);
      }
      return document.fonts.ready;
    })()`);
    await page.waitFor(rankingContextVisible, `${label} scrolled shows contextual header`);
    const info = await page.eval(`(() => {
      const top = document.querySelector('.vk-explore__top');
      const ctx = document.querySelector('#ranking-scroll-context');
      const allLink = document.querySelector('#ranking-context-all');
      const rTop = ctx.getBoundingClientRect();
      const rLink = allLink.getBoundingClientRect();
      const hit = document.elementFromPoint(rLink.x + rLink.width / 2, rLink.y + rLink.height / 2);
      return {
        url: location.pathname + location.search,
        scrollY,
        summary: ctx.querySelector('.vk-ranking-context__summary')?.textContent,
        stickyPos: getComputedStyle(top).position,
        topY: rTop.top,
        contextHeight: rTop.height,
        viewportHeight: innerHeight,
        rowHittable: [...document.querySelectorAll('.vk-rep-board__row a')].some(link => {
          const rect = link.getBoundingClientRect();
          const x = rect.left + rect.width / 2, y = rect.top + rect.height / 2;
          return y >= rTop.bottom && link.contains(document.elementFromPoint(x, y));
        }),
        allHref: allLink.getAttribute('href'),
        allHeight: rLink.height,
        allHittable: hit === allLink || allLink.contains(hit),
        noOverflow: document.documentElement.scrollWidth <= innerWidth + 1,
      };
    })()`);
    check(info.url === captureEvidence.url && info.scrollY > 0 &&
      info.summary === expectedSummary && info.stickyPos === 'sticky' && Math.abs(info.topY) <= 1 &&
      info.allHref === '/' && info.allHeight >= 48 && info.allHittable && info.noOverflow &&
      info.contextHeight <= info.viewportHeight / 3 && info.rowHittable,
      `${label} sticky contextual header stays aligned and actionable`);
    await page.capture(label + '-scrolled', {
      ...captureEvidence, state: 'scrolled', rankingContext: info, requiredTargets: ['#ranking-context-all'],
    });
  }
  await page.eval("delete document.documentElement.dataset.theme; delete document.documentElement.dataset.text; window.scrollTo(0, 0)");
  // Let the ranking controls re-enter the observer before resizing or jumping
  // to rank 100. Otherwise the previous scrolled scene can still be active.
  await page.waitFor(`scrollY === 0 && !(${rankingContextVisible})`, 'top context settled after ranking scroll matrix');
}

function pendingGeometry({ contrast }) {
  const board = document.querySelector('.vk-rep-board');
  const slot = board.getBoundingClientRect();
  const indicators = board.querySelectorAll('[role=progressbar], .vk-ui-skeleton-list');
  const rows = indicators[0].querySelectorAll('.vk-ui-skeleton[data-shape=ranked]');
  const box = rows[0].getBoundingClientRect();
  const track = document.querySelector('.vk-ranking-period');
  const metrics = document.querySelector('.vk-ranking-metrics').getBoundingClientRect();
  const result = {
    count: indicators.length, rows: rows.length, name: indicators[0].closest('[role=status]').textContent.trim(), size: [box.width, box.height],
    dx: box.x - slot.x, dw: box.width - slot.width, dy: box.y - slot.y,
    left: box.left, controls: metrics.left, top: slot.top, height: slot.height,
    iterations: getComputedStyle(rows[0]).animationIterationCount,
  };
  if (track) {
    const active = getComputedStyle(track.querySelector('[aria-current=page]'));
    const other = getComputedStyle(track.querySelector('a:not([aria-current])'));
    let surface = track.parentElement;
    while (getComputedStyle(surface).backgroundColor === 'rgba(0, 0, 0, 0)' && surface.parentElement) surface = surface.parentElement;
    const bar = getComputedStyle(track).backgroundColor;
    const pill = active.backgroundColor;
    result.ratios = {
      track: contrast(bar, getComputedStyle(surface).backgroundColor),
      selected: contrast(pill, bar),
      activeText: contrast(active.color, pill),
      inactiveText: contrast(other.color, bar),
    };
  }
  return result;
}

async function checkBoardEnd(page, check, scene) {
  check(await page.eval(`(() => {
    const board = document.querySelector('.vk-rep-board');
    const last = board.querySelector('li:last-child');
    return last && !board.querySelector('[role=status], [role=progressbar], button') &&
      board.getBoundingClientRect().bottom - last.getBoundingClientRect().bottom <= 1;
  })()`), scene + ' ends at the last author with only the 1px observer sentinel');
}

// Keep the real pagination run separate from the zero/one-row provider examples.
async function rankingWake(page, check, reads) {
  const frames = 'new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)))';
  const hints = `document.dispatchEvent(new Event('visibilitychange'));
    for (const event of ['focus','online','pageshow']) window.dispatchEvent(new Event(event));`;
  await page.eval(`const target = document.querySelector('.vk-rep-board li:nth-child(75) a');
    target.scrollIntoView({block:'center',behavior:'instant'});
    target.focus({preventScroll:true}); ${frames}`);
  const y = await page.eval('scrollY');
  const stable = async () => y > 0 && await page.eval(`Math.abs(scrollY-${y}) <= 1 &&
    document.activeElement === document.querySelector('.vk-rep-board li:nth-child(75) a') &&
    ${rows} === 100 && !document.querySelector('.vk-rep-board [role=status], .vk-rep-board .vk-ui-skeleton')`);
  await page.eval(hints + frames);
  check(reads().length === 0 && await stable(), 'fresh wake keeps 100 rows, focus and scroll without reads');
  const head = await holdAnswer(page, 'GET', '/api/v1/reputation/boards/rating/week');
  try {
    await page.eval("window.dispatchEvent(new PageTransitionEvent('pageshow',{persisted:true}))");
    check(await head.held() === 200 && await stable(), 'persisted pageshow refreshes silently');
  } finally {
    await head.finish(false, true);
  }
  await page.eval(frames);
  check(reads().length === 1 && await stable(), 'same snapshot preserves pages two through five');
  const offline = await holdAnswer(page, 'GET', '/api/v1/reputation/boards/rating/week');
  try {
    await page.eval("window.dispatchEvent(new PageTransitionEvent('pageshow',{persisted:true}))");
    check(await offline.held() === 200, 'hold second head before transport failure');
  } finally {
    await offline.finish(true, true);
  }
  await page.eval(frames);
  await page.eval(hints + frames);
  check(reads().length === 2 && reads()[1].failed && await stable(), 'silent network failure backs off');
  console.log('ranking wake ' + JSON.stringify({ rows: 100, scrollY: y, fresh: 0, restores: 2, failed: 1 }));
}

// Explicit response fixtures for states not produced by the seeded score distribution.
async function scoreFixtures(page, check) {
  let payload = {score: 0};
  const listener = event => {
    if (event.sessionId !== page.sessionId || event.method !== 'Fetch.requestPaused') return;
    void page.send('Fetch.fulfillRequest', {
      requestId: event.params.requestId, responseCode: payload.state ? 503 : 200,
      responseHeaders: [{name: 'Content-Type', value: 'application/json'}],
      body: Buffer.from(JSON.stringify(payload)).toString('base64'),
    });
  };
  page.cdp.listeners.push(listener);
  await page.send('Fetch.enable', {patterns: [{urlPattern: '*/api/v1/reputation/authors/rep-1'}]});
  try {
    payload = {score: 1010, rating_rank: {state: 'ranked', position: 12}};
    await page.eval(burst);
    await page.waitFor("document.querySelector('#profile-rank strong')?.textContent === '#12'", 'fixture rank renders as the third metric');
    check(await page.eval("document.querySelector('#profile-rank').getAttribute('aria-label') === 'Hạng 12 trên bảng Đánh giá cao'"), 'rank has a full accessible name');
    await page.eval("document.querySelector('#profile-rank').focus()");
    payload = {score: 1010, rating_rank: {state: 'unranked'}};
    await page.eval(burst);
    await page.waitFor("!document.querySelector('#profile-rank')", 'outside the top 100 the rank is absent');
    check(await page.eval("document.activeElement.id === 'profile-an-help'"), 'focus returns to Ấn when the rank disappears');
    payload = {score: 1011, rating_rank: {state: 'unavailable'}};
    await page.eval(burst);
    await page.waitFor(value + " === '1.011'", 'unavailable rank still updates the score');
    check(await page.eval("!document.querySelector('#profile-rank') && !document.body.textContent.includes('ngoài top')"), 'an unproven board shows no rank and no claim');
    payload = {score: 0};
    await page.eval(burst);
    await page.waitFor(value + " === '0'", 'fixture renders zero');
    payload = {state: 'unavailable'};
    await page.eval(burst);
    await page.waitFor("document.querySelector('#profile-an-retry')", 'fixture temporary failure');
    check(await page.eval(value + " === '0'"), 'fixture retains zero alongside retry');
    payload = {state: 'disabled'};
    await page.eval("document.querySelector('#profile-an-retry').focus()");
    await page.key('Enter');
    await page.waitFor("!document.querySelector('#profile-an') && document.activeElement.id === 'author-profile-heading'",
      'fixture disabled hides the focused score and restores the heading');
  } finally {
    page.cdp.listeners = page.cdp.listeners.filter(item => item !== listener);
    await page.send('Fetch.disable');
  }
}

async function shortBoards(page, base, check) {
  let payload;
  let requests = 0;
  const listener = event => {
    if (event.sessionId !== page.sessionId || event.method !== 'Fetch.requestPaused') return;
    requests++;
    void page.send('Fetch.fulfillRequest', {
      requestId: event.params.requestId, responseCode: payload.state === 'incomplete' ? 409 : payload.state ? 503 : 200,
      responseHeaders: [{ name: 'Content-Type', value: 'application/json' }],
      body: Buffer.from(JSON.stringify(payload)).toString('base64'),
    });
  };
  page.cdp.listeners.push(listener);
  await page.send('Fetch.enable', { patterns: [{ urlPattern: '*/api/v1/reputation/boards/*' }] });
  try {
    for (const [board, calendar] of [['rating','week'], ['growth','week'], ['growth','month']]) {
      const example = JSON.parse(readFileSync(new URL(
        `../../../services/vink-app/contracts/http/v1/fixtures/reputation-${board}.json`, import.meta.url), 'utf8'));
      const url = base + ranking + (board === 'rating' ? '' : '&board=growth&calendar=' + calendar);
      payload = { state: 'incomplete' };
      await page.goto(url);
      await page.waitFor("document.querySelector('[data-illustration=ranking-calendar]')", 'incomplete period gets the calendar');
      check(await page.eval(`(() => {
        const state = document.querySelector('.vk-rep-board__state');
        return state.innerText.includes('${calendar === 'month' ? 'tháng này' : 'tuần này'}')
          && !state.querySelector('button') && !state.querySelector('[data-illustration=ranking]');
      })()`), 'incomplete is neither an empty result nor a retryable network fault');
      payload = { state: 'unavailable' };
      await page.goto(url);
      const retry = '.vk-rep-board__state button';
      await page.waitFor(`document.querySelector('${retry}')?.innerText.trim() === 'Thử lại'
        && !document.querySelector('.vk-rep-board__state [data-illustration]')`, '503 offers a retry without the empty or calendar artwork');
      payload = { state: 'incomplete' };
      const beforeRetry = requests;
      await page.click(retry);
      await page.waitFor("document.querySelector('[data-illustration=ranking-calendar]')", 'retry rechecks the same board');
      check(requests === beforeRetry + 1 && await page.eval(`!document.querySelector('${retry}') && location.href === ${JSON.stringify(url)}`),
        '409 after retry keeps the selected period and removes the action');
      for (const entries of [[], example.entries]) {
        payload = { ...example, calendar, entries, next_cursor: null,
          period_ends_at: new Date(Date.now() + 3600000).toISOString() };
        const before = requests;
        await page.goto(url);
        await page.waitFor(entries.length ? rows + ' === 1' :
          "document.querySelector('.vk-rep-board p')?.textContent === 'Chưa có tác giả trong bảng hiện hành.'",
          'terminal board ' + board + '/' + calendar);
        for (const [width, theme] of [[390, 'dark'], [1440, 'light']]) {
          await page.viewport(width, 820);
          await page.eval(`document.documentElement.dataset.theme='${theme}';
            document.querySelector('.vk-rep-sentinel').scrollIntoView();
            new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)))`);
          if (entries.length) await checkBoardEnd(page, check, [board, calendar, width, theme].join('/'));
        }
        check(await page.eval("!!document.querySelector('.vk-rep-board [data-illustration=ranking][aria-hidden=true]')") === !entries.length,
          'only a terminal empty board shows the laurel');
        check(requests === before + 1, 'no append without a cursor');
      }
    }
    // The final short fixture is Growth/month. Keep identity fixed while values change.
    const restore = "window.dispatchEvent(new PageTransitionEvent('pageshow',{persisted:true}))";
    const author = payload.entries[0];
    payload = { ...payload, snapshot: 'updated', entries: [
      { ...author, pen_name: 'Bút danh mới', score: 1234, growth_tenths: 85 },
      { ...author, handle: 'rep-other', pen_name: 'Khác' },
    ] };
    await page.eval(restore);
    await page.waitFor(`${rows} === 2 && document.querySelector('.vk-rep-board dd').textContent === '1.234' &&
      document.querySelector('.vk-rep-growth').textContent === '+8,5' &&
      document.querySelector('.vk-rep-board li a').getAttribute('aria-label').includes('Bút danh mới')`,
      'new snapshot updates existing author values');
    payload = { ...payload, snapshot: 'reordered', entries: payload.entries.reverse() };
    await page.eval(restore);
    await page.waitFor(`document.querySelector('.vk-rep-board li a').pathname === '/@rep-other' &&
      document.querySelector('.vk-rep-board li .vk-rep-board__rank').textContent === 'Hạng 1'`,
      'rank follows reordered author');
    payload = { state: 'disabled' };
    await page.eval(restore);
    await page.waitFor(`${rows} === 0 && document.querySelector('.vk-rep-board p')?.textContent === 'Xếp hạng chưa mở.'`,
      'authoritative disabled response withholds old rows');
  } finally {
    page.cdp.listeners = page.cdp.listeners.filter(item => item !== listener);
    await page.send('Fetch.disable');
    await page.eval('delete document.documentElement.dataset.theme');
  }
}

// Record the first state of the new keyed board in Chrome, before CDP polling can miss it.
function watchBoard(metric) {
  const link = document.querySelector('#ranking-metric-' + metric);
  const trace = window.__board = {};
  link.addEventListener('click', () => { trace.click = Math.floor(performance.now()); }, { capture: true, once: true });
  window.__boardReady = new Promise(resolve => {
    const observer = new MutationObserver(() => {
      const board = document.querySelector('.vk-rep-board');
      if (!board || !link.matches('[aria-current=page]') || (board.dataset.growth === 'true') !== (metric === 'growth')) return;
      const now = Math.floor(performance.now());
      const pending = board.querySelector('.vk-pending-list__rows');
      if (pending) {
        trace.mount ??= now;
        if (pending.dataset.shown === 'true') trace.shown ??= now;
        else trace.blank ??= now;
      } else if (board.querySelector('ol > li')) {
        observer.disconnect();
        trace.ready = now;
        trace.responseEnd = performance.getEntriesByType('resource').findLast(entry =>
          new URL(entry.name).pathname === '/api/v1/reputation/boards/' + metric + '/week')?.responseEnd;
        resolve(trace);
      }
    });
    observer.observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ['data-shown'] });
  });
}

// Leaving a board that is still waiting keeps waiting rows on screen instead of blanking for
// another 300 ms; a board opened after a settled one starts its own delay.
async function pendingHandoff(page, args, check) {
  const path = '/api/v1/reputation/boards/rating/week';
  const held = await holdAnswer(page, 'GET', path);
  try {
    await page.goto(args.base + ranking);
    check(await held.held() === 200, 'held the board being left');
    await page.waitFor(HYDRATED, 'ranking hydrated');
    await page.waitFor("document.querySelector('.vk-rep-board [data-shown=true]')", 'the first board is waiting');
    await page.eval(`(${watchBoard})('growth')`);
    await page.click('#ranking-metric-growth');
    const growth = await page.eval('__boardReady');
    check(growth.mount != null && growth.shown === growth.mount && growth.blank == null,
      'the next board continues the same wait ' + JSON.stringify(growth));
  } finally {
    // Release the old answer if the board has not already cancelled its read.
    await held.finish(false, true);
  }
  check(await page.eval(`${rows} > 0 && document.querySelectorAll('.vk-rep-board li .vk-rep-growth').length === ${rows}`),
    'only Growth rows after leaving Rating');

  const fresh = await holdAnswer(page, 'GET', path);
  try {
    await page.eval(`(${watchBoard})('rating')`);
    await page.click('#ranking-metric-rating');
    check(await fresh.held() === 200, 'held the board being opened');
    await page.waitFor("document.querySelector('.vk-rep-board [data-shown=true]')", 'the delay elapsed');
    const rating = await page.eval(`({...__board, beforeRelease: performance.now(), rows: ${rows}})`);
    check(rating.rows === 0 && rating.mount != null && rating.blank === rating.mount && rating.shown - rating.mount >= 300,
      'a board opened after a settled one starts its own delay ' + JSON.stringify(rating));
  } finally {
    await fresh.finish(false, true);
  }
  const ready = await page.eval('__boardReady');
  check(await page.eval(`${rows} > 0 && !document.querySelector('.vk-rep-growth') &&
    document.querySelector('.vk-rep-board li a').pathname === '/@rep-3'`),
    'only Rating rows after delivery ' + JSON.stringify(ready));
}

async function pendingBoards(page, args, check) {
  await page.send('Emulation.setEmulatedMedia', {features:[{name:'prefers-reduced-motion', value:'reduce'}]});
  for (const [board, calendar] of [['rating','week'], ['growth','week'], ['growth','month']]) {
    const path = '/api/v1/reputation/boards/' + board + '/' + calendar;
    const controlsTop = "document.querySelector('.vk-ranking-metrics').getBoundingClientRect().top";
    let pendingTop;
    const held = await holdAnswer(page, 'GET', path);
    try {
      const query = board === 'rating' ? '' : '&board=growth' + (calendar === 'month' ? '&calendar=month' : '');
      await page.goto(args.base + ranking + query);
      check(await held.held() === 200, 'held ' + board + '/' + calendar);
      await page.waitFor(HYDRATED, 'ranking hydrated');
      await page.waitFor("document.querySelector('.vk-rep-board [data-shown=true] .vk-ui-skeleton[data-shape=ranked]')", 'ranking gate elapsed');
      for (const [width,height] of [[320,820],[390,820],[834,820],[1440,820],[320,320]]) {
        await page.viewport(width,height);
        for (const theme of ['light','dark']) for (const scale of [100,200]) {
          const scene = [board,calendar,width,height,theme,scale].join('-');
          await page.eval(`document.documentElement.dataset.theme='${theme}'; document.documentElement.dataset.text='${scale}'; scrollTo(0,0)`);
          const {data} = await page.send('Page.captureScreenshot', {format:'png', captureBeyondViewport:false});
          writeFileSync(join(dirname(args.state), 'pending-' + scene + '.png'), Buffer.from(data, 'base64'));
          const g = await page.eval(`(${pendingGeometry})((${rankingColors})())`);
          console.log('pending ' + scene + ' ' + JSON.stringify(g));
          check(g.count === 1 && g.rows === 6 && g.name === 'Đang tải bảng xếp hạng' && g.iterations === '0' &&
            g.size[0] > 100 && g.size[0] <= width && g.size[1] >= 56 && Math.abs(g.dx) <= 1 && Math.abs(g.dw) <= 1 && Math.abs(g.dy) <= 1,
            scene + ' static waiting rows start and span like the ranking');
          if (board === 'growth') {
            const { selected, activeText, inactiveText } = g.ratios;
            check(selected >= 3 && activeText >= 4.5 && inactiveText >= 4.5, scene + ' period contrast');
          }
        }
      }
    } finally {
      await page.eval('delete document.documentElement.dataset.theme; delete document.documentElement.dataset.text');
      await page.viewport(1440,820);
      pendingTop = await page.eval(controlsTop);
      await held.finish(false,true);
    }
    await page.waitFor(rows + ' > 0 && !document.querySelector(".vk-rep-board [role=progressbar]")', 'pending board resolves');
    check(Math.abs(await page.eval(controlsTop) - pendingTop) <= 1, 'controls stay in place after loading');
  }
  await page.send('Emulation.setEmulatedMedia', {features:[{name:'forced-colors', value:'active'}]});
  check(await page.eval(`(() => {
    const group = document.querySelector('.vk-ranking-period');
    const selected = group.querySelector('a[aria-current=page]');
    return matchMedia('(forced-colors: active)').matches && getComputedStyle(group).borderTopStyle === 'solid' &&
      getComputedStyle(selected).outlineStyle === 'solid' && selected.getBoundingClientRect().height >= 44;
  })()`), 'forced colors keeps period boundary and current choice');
  await page.send('Emulation.setEmulatedMedia', {features:[]});
  const ratingPath = '/api/v1/reputation/boards/rating/week';
  await page.send('Network.setBlockedURLs', {urls:[args.base + ratingPath + '*']});
  await page.goto(args.base + ranking);
  await page.waitFor('document.querySelector(".vk-rep-board button")', 'initial failure offers retry');
  const error = await page.eval(`(() => {
    const board = document.querySelector('.vk-rep-board');
    const p = board.querySelector('p');
    const button = board.querySelector('button').getBoundingClientRect();
    const slot = board.getBoundingClientRect();
    return {margin:getComputedStyle(p).margin, align:getComputedStyle(p).textAlign,
      dx:button.x + button.width/2 - slot.x - slot.width/2, below:button.top >= p.getBoundingClientRect().bottom};
  })()`);
  check(error.margin === '0px' && error.align === 'center' && error.below && Math.abs(error.dx) <= 1,
    'initial retry is below centered message');
  await page.send('Network.setBlockedURLs', {urls:[]});
  await page.click('.vk-rep-board button');
  await page.waitFor(rows + ' === 20', 'retry resolves initial failure');
}

export async function reputation(page, { args, check }) {
  const { base } = args;
  let phase = 'rating';
  const transport = recordTransport(page, base, () => phase);
  const reads = (key) =>
    transport.rows.filter((r) => r.phase === key && r.path.startsWith('/api/v1/reputation/'));
  try {
    phase = 'pending';
    await pendingBoards(page, args, check);
    check(reads('pending').filter(r => r.path.endsWith('/rating/week') && r.response_status === 200).length === 2,
      'one initial Rating response and one successful retry');
    phase = 'handoff';
    await pendingHandoff(page, args, check);
    phase = 'short-boards';
    await shortBoards(page, base, check);
    phase = 'r7-profile';
    const loading = await holdAnswer(page, 'GET', '/api/v1/reputation/authors/rep-1');
    await page.goto(base + '/@rep-1');
    check(await loading.held() === 200, 'real profile score response held before app delivery');
    try {
      check(await page.eval(`Boolean(${profileReady} && document.querySelector('#profile-an [role=progressbar]') && !(${value}))`),
        'independent score loading leaves the profile available without an invented count');
    } finally {
      await loading.finish(false, true);
    }
    await page.waitFor(value + " === '1.010'", 'guest profile score loaded');
    await captureR7Profile(page, check, 'rep-1', [320, 390, 834, 1024, 1440], [100, 200]);
    check(reads('r7-profile').filter(row => row.path.endsWith('/authors/rep-1')).length === 1,
      'layout, theme, and scale changes issue no additional profile score reads');
    phase = 'profile-wake';
    await page.eval("performance.clearResourceTimings(); window.helpNode = document.querySelector('#profile-an-help'); helpNode.focus()");
    await page.eval(burst);
    await page.waitFor(`(${ledger}).some(r => r.endpoint.startsWith('reputation/'))`, 'score rechecked');
    await new Promise(resolve => setTimeout(resolve, 350));
    console.log('1121 score', await page.eval("document.activeElement === helpNode && helpNode.isConnected"),JSON.stringify(await page.eval(ledger)));
    const wakeReads = await page.eval(ledger);
    check(wakeReads.filter(r => r.endpoint.startsWith('reputation/')).length === 1 &&
      await page.eval('helpNode.isConnected && document.activeElement === helpNode'), 'score wake keeps focus and makes one check');
    const scoreUrl = base + '/api/v1/reputation/authors/rep-1';
    await page.send('Network.setBlockedURLs', { urls:[scoreUrl] });
    try {
      await page.eval(burst);
      await page.waitFor("document.querySelector('#profile-an-retry')", 'score background error can retry');
      check(await page.eval(value + " === '1.010' && helpNode.isConnected && document.activeElement === helpNode"),
        'score failure retains confirmed number and focus');
    } finally {
      await page.send('Network.setBlockedURLs', {urls:[]});
    }
    await page.click('#profile-an-retry');
    await page.waitFor("!document.querySelector('#profile-an-retry') && helpNode.isConnected", 'score recovers in place');
    phase = 'score-fixtures';
    await scoreFixtures(page, check);
    phase = 'r7-long';
    await page.goto(base + '/@rep-4-tac-gia-co-handle-dai-kiem-thu');
    await page.waitFor(value + " === '1.010'", 'long-profile fixture scored');
    await page.waitFor(`document.querySelector('#profile-followers-link .vk-rel-num')?.textContent === '100' &&
      document.querySelector('#profile-following-link .vk-rel-num')?.textContent === '1' &&
      document.querySelector('.vk-author-bio')?.textContent.includes('Một đoạn nữa')`, 'long bio and both visible count projections settled');
    await captureR7Profile(page, check, 'rep-4', [320, 390, 834, 1440], [100, 200]);
    phase = 'rating';
    const html = await fetch(base + ranking);
    check(html.ok && html.headers.get('cache-control') === 'no-store', 'ranking document no-store');
    await page.goto(base + ranking + '&calendar=month');
    await page.waitFor(HYDRATED, 'hydrated public board');
    await page.waitFor(rows + ' === 20', 'first 20 ranked authors');
    check(
      await page.eval('!document.querySelector(\'nav[aria-label="Kỳ tăng trưởng"]\')'),
      'Rating has no period selector',
    );
    await page.send('Network.setBlockedURLs', {
      urls: [base + '/api/v1/reputation/boards/rating/week?*cursor=*'],
    });
    await page.eval("document.querySelector('.vk-rep-sentinel').scrollIntoView({block:'end'})");
    await page.waitFor(
      rows + " === 20 && document.querySelector('.vk-rep-board button')",
      'network failure retains the valid first page',
    );
    await page.send('Network.setBlockedURLs', { urls: [] });
    const append = await holdAnswer(page, 'GET', '/api/v1/reputation/boards/rating/week', url => url.searchParams.has('cursor'));
    const links = "[...document.querySelectorAll('.vk-rep-board li a')].map(a => a.href)";
    const before = await page.eval(links);
    let pendingScroll;
    try {
      await page.click('.vk-rep-board button');
      check(await append.held() === 200, 'cursor retry held');
      pendingScroll = await page.eval('scrollY');
      const footer = await page.eval(`(() => {
        const slot = document.querySelector('.vk-rep-board__state').getBoundingClientRect();
        const indicators = document.querySelectorAll('.vk-rep-board :is([role=progressbar], .vk-ui-skeleton)');
        const box = indicators[0].getBoundingClientRect();
        return { count: indicators.length, name: indicators[0].ariaLabel, size: [box.width, box.height], height: slot.height,
          dx: box.x + box.width/2 - slot.x - slot.width/2, dy: box.y + box.height/2 - slot.y - slot.height/2 };
      })()`);
      check(footer.count === 1 && footer.name === 'Đang tải thêm tác giả' && footer.size.every(v => v === 24) &&
        footer.height <= 64 && Math.abs(footer.dx) <= 1 && Math.abs(footer.dy) <= 1 &&
        JSON.stringify(await page.eval(links)) === JSON.stringify(before), 'compact append retains ranked authors');
      await page.eval("document.querySelector('.vk-rep-board li:last-child a').focus({preventScroll:true})");
    } finally {
      await append.finish(false,true);
    }
    await page.waitFor(rows + ' === 40', 'retry appends page two');
    check(Math.abs(await page.eval('scrollY') - pendingScroll) <= 1 &&
      await page.eval("document.activeElement === document.querySelector('.vk-rep-board li:nth-child(20) a')"),
      'append preserves focus on existing row');
    for (let n = 60; n <= 100; n += 20) {
      await page.eval("document.querySelector('.vk-rep-sentinel').scrollIntoView({block:'end'})");
      await page.waitFor(rows + ' === ' + n, 'cursor rows ' + n);
    }
    await checkBoardEnd(page, check, 'Rating/week 100');
    check(
      reads('rating').filter((r) => r.response_status === 200).length === 5 &&
        reads('rating').filter((r) => r.failed).length === 1 &&
        reads('rating').every((r) => r.path.endsWith('/rating/week')),
      '100 authors in five successful Rating/week reads plus one interrupted append',
    );
    check(
      await page.eval(
        "new Set([...document.querySelectorAll('.vk-rep-board li a')].map(a=>a.href)).size===100",
      ),
      '100 distinct profile links',
    );
    check(
      await page.eval(`(() => {
        const ranks = document.querySelectorAll('.vk-rep-board__rank');
        const long = document.querySelector('.vk-rep-board a[href="/@rep-1"]');
        return ranks[0].getBoundingClientRect().width === ranks[99].getBoundingClientRect().width &&
          ranks[99].textContent === 'Hạng 100' &&
          long?.getAttribute('aria-label').includes('người viết về những ngày mưa trên phố');
      })()`),
      '100 fits the rank track and a long author retains the complete accessible name',
    );
    const { root: { nodeId } } = await page.send('DOM.getDocument');
    const { nodeId: rowId } = await page.send('DOM.querySelector', { nodeId, selector: '.vk-rep-board__row' });
    const { nodes } = await page.send('Accessibility.getPartialAXTree', { nodeId: rowId });
    check(nodes.some(node => node.role?.value === 'listitem') &&
      nodes.some(node => node.role?.value === 'list'), 'ranking rows retain native list semantics');
    const { nodeId: termId } = await page.send('DOM.querySelector', { nodeId, selector: '.vk-rep-board__values dt' });
    const { nodes: termNodes } = await page.send('Accessibility.getPartialAXTree', { nodeId: termId });
    check(termNodes.some(node => !node.ignored && node.name?.value === 'Ấn'),
      'visually hidden desktop term stays exposed to assistive technology');
    phase = 'rating-wake';
    await rankingWake(page, check, () => reads('rating-wake'));
    phase = 'rating';
    await rankingVisuals(page, args, check, 'rating');
    await assertRankingScrolledContext(page, check, 'Xếp hạng · Đánh giá cao', 'rating');
    await assertRankingKeyboard(page, check);
    await assertRankingHelpKeyboard(page, check, args);
    phase = 'growth';
    await page.eval("document.querySelector('.vk-ranking-metrics a[href*=growth]').focus()");
    await page.key('Enter');
    await page.waitFor(
      "document.querySelector('.vk-rep-growth')?.textContent.includes('+7,2')",
      'signed growth tenths',
    );
    check(
      await page.eval("document.querySelector('.vk-rep-board dd')?.textContent === '1.010'"),
      'same row includes real score',
    );
    await rankingVisuals(page, args, check, 'growth-week');
    await assertRankingScrolledContext(page, check, 'Xếp hạng · Đang lên · Tuần này', 'growth-week');
    await page.click('nav[aria-label="Kỳ tăng trưởng"] a[href*="month"]');
    await page.waitFor(
      'document.querySelector(\'nav[aria-label="Kỳ tăng trưởng"] a[href*="month"][aria-current]\') && ' +
        rows +
        ' >= 20',
      'month ready',
    );
    for (let n = 40; n <= 100; n += 20) {
      await page.eval("document.querySelector('.vk-rep-sentinel').scrollIntoView({block:'end'})");
      await page.waitFor(rows + ' === ' + n, 'growth/month cursor rows ' + n);
    }
    // The preceding scroll matrix ends at 320px, where each row has its own
    // labels. Compare column edges only in the layout with shared headers.
    await page.viewport(1440, 820);
    await page.waitFor("document.querySelector('.vk-rep-board__header')?.checkVisibility()",
      'growth/month shared column headers are visible');
    check(await page.eval(`(() => {
      const items = [...document.querySelectorAll('.vk-rep-board__list > li')];
      const first = items[0];
      const last = items[99];
      const longAuthor = document.querySelector('.vk-rep-board a[href="/@rep-4-tac-gia-co-handle-dai-kiem-thu"]');
      const ranks = document.querySelectorAll('.vk-rep-board__rank');
      const headerCols = [...document.querySelectorAll('.vk-rep-board__header > span')];
      const ddsFirst = [...first.querySelectorAll('dd')];
      const ddsLast = [...last.querySelectorAll('dd')];
      return items.length === 100 &&
        first.querySelector('dd')?.textContent === '5.000' &&
        first.querySelector('.vk-rep-growth')?.textContent === '+124,8' &&
        !!longAuthor &&
        ranks[99].textContent === 'Hạng 100' &&
        Math.abs(ranks[0].getBoundingClientRect().width - ranks[99].getBoundingClientRect().width) <= 1 &&
        last.querySelector('dd')?.textContent === '1.010' &&
        last.querySelector('.vk-rep-growth')?.textContent === '+0,8' &&
        Math.abs(ddsFirst[0].getBoundingClientRect().right - headerCols[0].getBoundingClientRect().right) <= 1 &&
        Math.abs(ddsLast[0].getBoundingClientRect().right - headerCols[0].getBoundingClientRect().right) <= 1 &&
        Math.abs(ddsFirst[1].getBoundingClientRect().right - headerCols[1].getBoundingClientRect().right) <= 1 &&
        Math.abs(ddsLast[1].getBoundingClientRect().right - headerCols[1].getBoundingClientRect().right) <= 1;
    })()`), 'Growth/month renders 5.000/+124,8, long handle/name, and rank 100 with 1.010/+0,8 aligned to column headers');
    await page.eval('window.scrollTo(0, 0)');
    await checkBoardEnd(page, check, 'Growth/month 100');
    await rankingVisuals(page, args, check, 'growth-month');
    await assertGrowthHelpInteractions(page, check);
    await assertRankingScrolledContext(page, check, 'Xếp hạng · Đang lên · Tháng này', 'growth-month');
    await page.viewport(1440, 820);
    await page.eval("document.documentElement.dataset.theme='light'; document.querySelector('.vk-rep-board__list > li:last-child').scrollIntoView({block:'center'}); document.fonts.ready");
    await page.waitFor(rankingContextVisible, 'end-of-board contextual header active');
    await page.capture('ranking-growth-month-1440-820-light-100-end', {
      scenario: 'ranking-scroll-context', state: 'end',
      boundary: 'real App + scratch PostgreSQL',
      requestedScene: { width: 1440, height: 820, theme: 'light', scale: 100 },
      url: await page.eval('location.pathname + location.search'),
      requiredTargets: ['#ranking-context-all', '.vk-rep-board__list > li:last-child'],
    });
    await page.viewport(320, 320);
    await page.eval("document.documentElement.dataset.text='200'; document.querySelector('.vk-rep-board__list > li:last-child').scrollIntoView({block:'center'})");
    await page.waitFor(rankingContextVisible, 'short 200% viewport keeps orientation through rank 100');
    check(await page.eval("getComputedStyle(document.querySelector('#bottom-navigation')).position === 'static'"),
      'short enlarged Ranking keeps the labeled mobile navigation in document flow');
    await page.eval("document.querySelector('#ranking-context-all').focus({preventScroll:true}); window.scrollTo(0, 0)");
    await page.waitFor("scrollY === 0 && !document.querySelector('.vk-explore__top').hasAttribute('data-ranking-stuck')",
      'settled board top while the link is focused');
    check(await page.eval(`(${rankingContextVisible}) && document.activeElement.id === 'ranking-context-all'`),
      'scrolling to the top does not remove a focused context link');
    await page.eval('document.activeElement.blur()');
    await page.waitFor(`!(${rankingContextVisible})`, 'top context hides after focus leaves');
    await page.viewport(1440, 820);
    await page.eval("delete document.documentElement.dataset.text; delete document.documentElement.dataset.theme; window.scrollTo(0, 0)");
    await assertRankingHelpKeyboard(page, check, args);
    await responsive(page, args, 'growth');
    check(
      reads('growth').some((r) => r.path.endsWith('/growth/week')) &&
        reads('growth').some((r) => r.path.endsWith('/growth/month')) &&
        !reads('growth').some((r) => r.path.includes('/authors/')),
      'both Growth calendars without per-author reads',
    );

    phase = 'history';
    await page.eval("document.activeElement.blur(); window.scrollTo(0, 0)");
    await page.waitFor(`scrollY === 0 && !(${rankingContextVisible})`, 'top context settled after responsive captures');
    await page.viewport(320, 320);
    await page.eval("document.documentElement.dataset.text='200'");
    await page.eval("document.querySelector('.vk-rep-board li:nth-child(10)').scrollIntoView({block:'start'})");
    await page.waitFor(rankingContextVisible, 'scrolled context link ready on short 200% viewport');
    // Click the sticky link where the reader sees it. Scrolling the link into view would
    // instead bring the header's original position into view and dismiss the link.
    const contextPoint = await page.eval(`(() => {
      const link = document.querySelector('#ranking-context-all');
      const rect = link.getBoundingClientRect();
      const x = rect.x + rect.width / 2, y = rect.y + rect.height / 2;
      return link.contains(document.elementFromPoint(x, y)) ? { x, y } : null;
    })()`);
    check(!!contextPoint, 'scrolled Tất cả is hittable without moving the scroll position');
    for (const type of ['mousePressed', 'mouseReleased']) {
      await page.send('Input.dispatchMouseEvent', { type, ...contextPoint, button: 'left', clickCount: 1 });
    }
    await page.waitFor("location.pathname === '/' && !location.search.includes('mode=ranking') && document.querySelector('#explore-mode-works[aria-current=page]')",
      'scrolled contextual Tất cả switches directly back to Khám phá Works');
    await page.viewport(1440, 820);
    await page.eval("delete document.documentElement.dataset.text; history.back()");
    await page.waitFor(`document.querySelector('.vk-ranking-period a:last-child[aria-current="page"]') && ${rows} >= 20`,
      'Back from Tất cả restores Growth/month');
    await page.eval('window.scrollTo(0, 0)');
    await page.eval('history.back()');
    await page.waitFor(`document.querySelector('.vk-ranking-period a:first-child[aria-current="page"]') &&
      ${rows} >= 20`, 'Back restores Growth/week');
    await page.eval('history.forward()');
    await page.waitFor(`document.querySelector('.vk-ranking-period a:last-child[aria-current="page"]') &&
      ${rows} >= 20`, 'Forward restores Growth/month');
    await page.click('.vk-rep-board li a');
    await page.waitFor(profileReady, 'author link opens profile');
    await page.eval('history.back()');
    await page.waitFor(`document.querySelector('.vk-ranking-period a:last-child[aria-current="page"]') &&
      ${rows} >= 20`, 'Back from author restores Growth/month');

    // Emulated touch activates the inactive native link with one tap; physical touch is separate.
    await page.viewport(320, 320);
    await page.eval(`document.documentElement.dataset.text='200'; document.activeElement.blur(); document.querySelector('.vk-ranking-metrics a[href="/?mode=ranking"]').scrollIntoView({block:'center'})`);
    await page.send('Input.dispatchMouseEvent',{type:'mouseMoved',x:1,y:1});
    const touch = await page.eval(`(() => {const r=document.querySelector('.vk-ranking-metrics a[href="/?mode=ranking"]').getBoundingClientRect();return {x:(r.left+r.right)/2,y:(r.top+r.bottom)/2,id:1};})()`);
    await page.send('Emulation.setTouchEmulationEnabled',{enabled:true,maxTouchPoints:1});
    await page.send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[touch]});
    await page.send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});
    await page.waitFor(`document.querySelector('.vk-ranking-metrics a[href="/?mode=ranking"][aria-current="page"]') && !document.querySelector('.vk-ranking-period')`, 'one touch selects Rating');
    check(await page.eval(`location.search === '?mode=ranking'`), 'one emulated touch navigates to the native Rating URL');
    // The URL commits before the Rating rows replace the loading indicator.
    // Let that layout and its sticky context settle before measuring the next tap.
    await page.waitFor(rows + ' >= 20', 'Rating page loaded before tapping Growth');
    await page.eval(`document.querySelector('.vk-ranking-metrics a[href*="board=growth"]').scrollIntoView({block:'center',behavior:'instant'});
      new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)))`);
    const growthTouch=await page.eval(`(() => {const a=document.querySelector('.vk-ranking-metrics a[href*="board=growth"]'),r=a.getBoundingClientRect(),x=(r.left+r.right)/2,y=(r.top+r.bottom)/2,h=document.elementFromPoint(x,y);return {x,y,id:2,hit:h===a||a.contains(h)};})()`);
    check(growthTouch.hit, 'short viewport Growth link is hit-testable before touch');
    await page.send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[{x:growthTouch.x,y:growthTouch.y,id:growthTouch.id}]});
    await page.send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});
    await page.waitFor(`document.querySelector('.vk-ranking-metrics a[href*="board=growth"][aria-current="page"]') && document.querySelector('.vk-ranking-period')`, 'one touch selects Growth');
    check(await page.eval(`new URL(location.href).searchParams.get('board')==='growth'`), 'one emulated touch navigates to native Growth URL');
    await page.send('Emulation.setTouchEmulationEnabled',{enabled:false});
    await page.eval(`delete document.documentElement.dataset.text`);

    phase = 'profile';
    await page.goto(base + '/@rep-ten-cu', base + '/@rep-1');
    await page.waitFor(value + " === '1.010'", 'nonzero canonical profile score');
    check(
      reads('profile').every((r) => r.path.endsWith('/authors/rep-1')),
      'alias resolves before score read',
    );
    const help = '#profile-an-help';
    const tooltip = '#profile-an-help-tooltip';
    await page.eval(`document.querySelector('${help}').scrollIntoView({block:'center'})`);
    const origin = await page.eval('({url:location.href, x:scrollX, y:scrollY})');
    const point = await page.eval(`(() => { const r = document.querySelector('${help}').getBoundingClientRect(); return {x:r.x+r.width/2,y:r.y+r.height/2,id:1}; })()`);
    await page.send('Emulation.setTouchEmulationEnabled', {enabled:true, maxTouchPoints:1});
    await page.send('Input.dispatchTouchEvent', {type:'touchStart', touchPoints:[point]});
    await page.send('Input.dispatchTouchEvent', {type:'touchEnd', touchPoints:[]});
    await page.waitFor(`!document.querySelector('${tooltip}').hidden && getComputedStyle(document.querySelector('${tooltip}')).visibility === 'visible'`, 'touch opens Ấn help');
    check(await page.eval(`location.href === ${JSON.stringify(origin.url)} && scrollX === ${origin.x} && scrollY === ${origin.y}`), 'help tap preserves URL and scroll');
    const outside = await page.eval(`(() => { const r = document.querySelector('.vk-ui-identity-handle').getBoundingClientRect(); return {x:r.x+r.width/2,y:r.y+r.height/2,id:1}; })()`);
    await page.send('Input.dispatchTouchEvent', {type:'touchStart', touchPoints:[outside]});
    await page.send('Input.dispatchTouchEvent', {type:'touchEnd', touchPoints:[]});
    await page.waitFor(`document.querySelector('${tooltip}').hidden`, 'outside non-focusable text dismisses help');
    await page.send('Emulation.setTouchEmulationEnabled', {enabled:false});
    await page.eval(`document.querySelector('${help}').focus()`);
    await page.waitFor(`!document.querySelector('${tooltip}').hidden`, 'keyboard focus opens help');
    const {root: {nodeId: profileRoot}} = await page.send('DOM.getDocument');
    const {nodeId: helpNode} = await page.send('DOM.querySelector', {nodeId:profileRoot, selector:help});
    const {nodes: helpAx} = await page.send('Accessibility.getPartialAXTree', {nodeId:helpNode});
    check(helpAx.some(node => node.role?.value === 'button' && node.name?.value === 'Ấn' && node.description?.value === 'Ấn từ Thấm và Ưng. Mốc đầu: 1.000.'), 'help has independent accessible name and description');
    check(await page.eval(`document.querySelector('${help}').getAttribute('aria-describedby') === '${tooltip.slice(1)}' && document.querySelectorAll('${tooltip}').length === 1`), 'help references one unique tooltip');
    await page.key('Escape');
    check(await page.eval(`document.querySelector('${tooltip}').hidden && document.activeElement === document.querySelector('${help}')`), 'Escape closes help without moving focus');
    await page.eval('document.activeElement.blur()');
    await page.send('Input.dispatchMouseEvent', {type:'mouseMoved', x:1, y:1});
    const mouse = await page.eval(`(() => { const r = document.querySelector('${help}').getBoundingClientRect(); return {x:r.x+r.width/2,y:r.y+r.height/2}; })()`);
    await page.send('Input.dispatchMouseEvent', {type:'mouseMoved', ...mouse});
    await page.waitFor(`!document.querySelector('${tooltip}').hidden && getComputedStyle(document.querySelector('${tooltip}')).visibility === 'visible'`, 'pointer opens help');
    const tipPoint = await page.eval(`(() => { const r = document.querySelector('${tooltip}').getBoundingClientRect(); return {x:r.x+r.width/2,y:r.y+r.height/2}; })()`);
    await page.send('Input.dispatchMouseEvent', {type:'mouseMoved', ...tipPoint});
    check(await page.eval(`!document.querySelector('${tooltip}').hidden`), 'pointer can enter tooltip');
    check(await page.eval(`(() => { const l=document.querySelector('#profile-rank'), r=l.getBoundingClientRect(), hit=document.elementFromPoint((r.left+r.right)/2,(r.top+r.bottom)/2); return !!hit && (hit===l||l.contains(hit)); })()`), 'ranking link remains independently hittable while help is open');
    await page.send('Input.dispatchMouseEvent', {type:'mouseMoved', x:1, y:1});
    // Native DOM activation is a separate input path: no synthetic hover or prior focus.
    // It does not claim physical touch or a named screen reader.
    for (const [label, width, height, scale, center] of [['wide', 1440, 820, '100', 410], ['short', 320, 320, '200', 84]]) {
      await page.viewport(width,height);
      await page.send('Input.dispatchMouseEvent',{type:'mouseMoved',x:1,y:1});
      await page.goto(base + '/@rep-1');
      await page.waitFor(value + " === '1.010'", 'fresh DOM activation profile');
      await page.eval(`document.documentElement.dataset.text=${JSON.stringify(scale)}; document.fonts.ready`);
      await page.eval('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))');
      await page.eval(`(() => {const h=document.querySelector('${help}'),r=h.getBoundingClientRect();scrollBy({top:r.top+r.height/2-${center},behavior:'instant'});})()`);
      await page.eval('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))');
      const before = await page.eval(`(() => {const h=document.querySelector('${help}');document.querySelector('#author-profile-heading').focus({preventScroll:true});return {url:location.href,x:scrollX,y:scrollY,active:document.activeElement.id,hover:h.matches(':hover'),focused:h.matches(':focus')};})()`);
      check(before.active==='author-profile-heading' && !before.hover && !before.focused, label+' DOM activation starts without hover or focus on invoker');
      await page.eval(`document.querySelector('${help}').click()`);
      if (label === 'wide') {
        await page.waitFor(`!document.querySelector('${tooltip}').hidden && getComputedStyle(document.querySelector('${tooltip}')).visibility === 'visible' && !document.querySelector('#profile-an-help-dialog').open`, 'wide DOM activation shows tooltip, not dialog');
        check(await page.eval(`document.activeElement === document.querySelector('${help}')`), 'wide DOM activation focuses its invoker');
      } else {
        await page.waitFor(`document.querySelector('#profile-an-help-dialog').open`, 'short DOM activation opens fallback');
      }
      const {data: domImage} = await page.send('Page.captureScreenshot',{format:'png',captureBeyondViewport:false});
      writeFileSync(join(dirname(args.state), 'rep-profile-dom-activation-'+label+'.png'),Buffer.from(domImage,'base64'));
      await page.key('Escape');
      await page.waitFor(`!document.querySelector('#profile-an-help-dialog').open && document.activeElement === document.querySelector('${help}')`, label+' DOM activation returns focus to invoker');
      check(await page.eval(`location.href===${JSON.stringify(before.url)} && scrollX===${before.x} && scrollY===${before.y}`), label+' DOM activation preserves URL and scroll');
      console.log('profile DOM activation '+label+' '+JSON.stringify(before));
    }
    // Simulate the prevented event produced by a disabled/pending IconButton; this is not an
    // end-to-end ActionState fixture. The actual press_handler has the same preventDefault path.
    await page.goto(base + '/@rep-1'); await page.waitFor(value + " === '1.010'", 'fresh prevented activation profile');
    await page.eval(`document.documentElement.dataset.text='200'; document.fonts.ready`);
    await page.eval(`(() => {const h=document.querySelector('${help}'),r=h.getBoundingClientRect();scrollBy({top:r.top+r.height/2-84,behavior:'instant'});document.querySelector('#author-profile-heading').focus({preventScroll:true});h.addEventListener('click',e=>e.preventDefault(),{capture:true,once:true});h.click();})()`);
    await page.eval('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))');
    check(await page.eval(`!document.querySelector('#profile-an-help-dialog').open && document.activeElement.id==='author-profile-heading'`), 'prevented activation does not open fallback or move focus');
    // Detaching a subtree immediately after click exercises the connected-node guard, but is
    // not claimed as a full Leptos owner-disposal race.
    await page.eval(`(() => {const card=document.querySelector('#profile-an');document.querySelector('${help}').click();card.remove();})()`);
    await page.eval('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))');
    check(await page.eval(`!document.querySelector('#profile-an-help-dialog')`), 'detached invoker does not open fallback');
    await page.viewport(1280,800); await page.goto(base + '/@rep-1');
    await page.waitFor(value + " === '1.010'", 'return from DOM activation fixtures');
    await page.eval('delete document.documentElement.dataset.text');
    for (const [width, scale] of [[1440, '100'], [320, '200']]) {
      await page.viewport(width, 820);
      await page.eval(`document.documentElement.dataset.text=${JSON.stringify(scale)}; document.fonts.ready; document.activeElement.blur()`);
      await page.eval('new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
      await page.eval(`document.querySelector('${help}').focus()`);
      await page.eval(`(() => {const r=document.querySelector('${help}').getBoundingClientRect(); scrollBy({top:r.top+r.height/2-410,behavior:'instant'});})()`);
      await page.eval('new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
      await page.waitFor(`!document.querySelector('${tooltip}').hidden && getComputedStyle(document.querySelector('${tooltip}')).visibility === 'visible'`, 'normal viewport help positioned');
      const geometry = await page.eval(`(() => {
        const box=s=>document.querySelector(s).getBoundingClientRect(), t=box('${tooltip}'), h=box('${help}'), v=box('.vk-profile-score__number'), l=box('#profile-rank');
        const overlap=(a,b)=>a.left<b.right&&a.right>b.left&&a.top<b.bottom&&a.bottom>b.top;
        const hit=(s,r)=>{const e=document.elementFromPoint((r.left+r.right)/2,(r.top+r.bottom)/2), target=document.querySelector(s);return !!e&&(e===target||target.contains(e));};
        return {tip:{left:t.left,right:t.right,top:t.top,bottom:t.bottom},score:{left:v.left,right:v.right,top:v.top,bottom:v.bottom},trigger:{left:h.left,right:h.right,top:h.top,bottom:h.bottom},link:{left:l.left,right:l.right,top:l.top,bottom:l.bottom},scoreClear:!overlap(t,v),triggerClear:!overlap(t,h),linkClear:!overlap(t,l),triggerHit:hit('${help}',h),linkHit:hit('#profile-rank',l)};
      })()`);
      console.log('profile preferred placement '+width+'/'+scale+' '+JSON.stringify(geometry));
      const {data} = await page.send('Page.captureScreenshot', {format:'png', captureBeyondViewport:false});
      writeFileSync(join(dirname(args.state), `rep-profile-preferred-${width}-${scale}.png`),Buffer.from(data,'base64'));
      check(geometry.scoreClear && geometry.triggerClear && geometry.linkClear && geometry.triggerHit && geometry.linkHit, 'normal '+width+'/'+scale+' help leaves score and controls unobstructed');
      await page.key('Escape'); await page.eval('document.activeElement.blur()');
    }
    await page.viewport(320, 320);
    await page.eval(`document.documentElement.dataset.text='200'; document.fonts.ready`);
    await page.eval('new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
    const scoreGeometry = await page.eval(`(() => { const v=document.querySelector('.vk-profile-score__number'), card=document.querySelector('#profile-an'), range=document.createRange(); range.selectNodeContents(v); const lines=[...range.getClientRects()], c=card.getBoundingClientRect(); return {lines:lines.length,left:lines[0].left,right:lines[0].right,cardLeft:c.left,cardRight:c.right}; })()`);
    const measurements = {};
    for (const placement of ['middle', 'lower', 'top', 'between', 'behind-nav', 'middle125', 'lower125', 'top125']) {
      const position = placement.replace(/125$/, '');
      if (placement === 'middle125') {
        await page.eval("document.documentElement.dataset.text='125'");
        await page.eval('document.fonts.ready');
      }
      await page.eval(`document.activeElement.blur(); document.querySelector('${help}').focus()`);
      await page.eval('new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
      await page.eval(`(() => { const r=document.querySelector('${help}').getBoundingClientRect(); const nav=document.querySelector('.vk-ui-bottom-nav').getBoundingClientRect(); const target=${JSON.stringify(position)} === 'middle' ? innerHeight/2 : ${JSON.stringify(position)} === 'lower' ? nav.top-r.height/2-4 : ${JSON.stringify(position)} === 'top' ? 32 : ${JSON.stringify(position)} === 'between' ? 84 : innerHeight-r.height/2-4; scrollBy({top:r.top+r.height/2-target,behavior:'instant'}); })()`);
      await page.eval('new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
      if (placement === 'between') {
        await page.eval(`(() => { const all=[...document.querySelectorAll('a[href],button:not([disabled]),[tabindex]:not([tabindex="-1"])')].filter(e=>e.getClientRects().length); all[all.indexOf(document.querySelector('${help}'))-1].focus({preventScroll:true}); })()`);
        await page.key('Tab');
        check(await page.eval(`document.activeElement === document.querySelector('${help}') && !document.querySelector('#profile-an-help-dialog').open`), 'Tab reaches help without opening fallback');
        await page.waitFor(`document.activeElement === document.querySelector('${help}') && getComputedStyle(document.querySelector('${tooltip}')).visibility === 'hidden' && !document.querySelector('#profile-an-help-dialog').open`, 'between focus hides unplaceable tooltip without opening dialog');
        const initial = await page.eval(`(() => {const h=document.querySelector('${help}'),r=h.getBoundingClientRect(),v=document.querySelector('.vk-profile-score__number').getBoundingClientRect(),n=document.querySelector('.vk-ui-bottom-nav').getBoundingClientRect(),e=document.elementFromPoint((r.left+r.right)/2,(r.top+r.bottom)/2);return {url:location.href,x:scrollX,y:scrollY,trigger:{top:r.top,bottom:r.bottom},score:{top:v.top,bottom:v.bottom,visible:v.top<n.top&&v.bottom>0,fullyVisible:v.top>=0&&v.bottom<=n.top},navTop:n.top,triggerHit:!!e&&(e===h||h.contains(e)),description:h.getAttribute('aria-describedby'),popup:h.getAttribute('aria-haspopup')};})()`);
        check(initial.triggerHit && !initial.description && initial.popup==='dialog', 'fallback focus leaves trigger hittable without duplicate description or automatic dialog');
        await page.key('Enter');
        await page.waitFor(`document.querySelector('#profile-an-help-dialog').open`, 'keyboard activates fallback dialog');
        const {root: {nodeId: modalRoot}} = await page.send('DOM.getDocument');
        const {nodeId: modalNode} = await page.send('DOM.querySelector',{nodeId:modalRoot,selector:'#profile-an-help-dialog'});
        const {nodes: modalAx} = await page.send('Accessibility.getPartialAXTree',{nodeId:modalNode});
        check(modalAx.filter(node => node.role?.value === 'dialog' && node.name?.value === 'Giới thiệu về Ấn' && node.description?.value === 'Ấn từ Thấm và Ưng. Mốc đầu: 1.000.').length === 1, 'fallback exposes one accessible dialog name and description');
        const dialog = await page.eval(`(() => {const d=document.querySelector('#profile-an-help-dialog'),r=d.getBoundingClientRect();return {left:r.left,right:r.right,top:r.top,bottom:r.bottom,scrollHeight:d.scrollHeight,clientHeight:d.clientHeight,text:d.innerText,focusInside:d.contains(document.activeElement),descriptions:document.querySelectorAll('#profile-an-help-dialog-context').length};})()`);
        const {data} = await page.send('Page.captureScreenshot', {format:'png', captureBeyondViewport:false});
        writeFileSync(join(dirname(args.state), 'rep-profile-fallback-320-200-between.png'), Buffer.from(data,'base64'));
        check(dialog.left>=0 && dialog.top>=0 && dialog.right<=320 && dialog.bottom<=320 && dialog.scrollHeight<=dialog.clientHeight+1 && dialog.focusInside && dialog.descriptions===1, 'fallback dialog content and focus fit viewport');
        await page.key('Escape');
        await page.waitFor(`!document.querySelector('#profile-an-help-dialog').open && document.activeElement === document.querySelector('${help}')`, 'Escape closes fallback and restores trigger focus');
        check(await page.eval(`location.href === ${JSON.stringify(initial.url)} && scrollX === ${initial.x} && scrollY === ${initial.y}`), 'fallback activation preserves URL and scroll');
        const touch = await page.eval(`(() => {const r=document.querySelector('${help}').getBoundingClientRect();return {x:(r.left+r.right)/2,y:(r.top+r.bottom)/2,id:1};})()`);
        await page.send('Emulation.setTouchEmulationEnabled',{enabled:true,maxTouchPoints:1});
        await page.send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[touch]});await page.send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});
        await page.waitFor(`document.querySelector('#profile-an-help-dialog').open`, 'emulated touch activates fallback');
        await page.click('#profile-an-help-dialog button');await page.waitFor(`!document.querySelector('#profile-an-help-dialog').open && document.activeElement === document.querySelector('${help}')`, 'fallback close button restores focus');
        await page.send('Emulation.setTouchEmulationEnabled',{enabled:false});
        await page.viewport(320,820);
        await page.eval('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))');
        check(await page.eval(`!document.querySelector('#profile-an-help-dialog').open`), 'resize does not open fallback automatically');
        await page.eval(`document.activeElement.blur();document.querySelector('${help}').focus()`);
        await page.waitFor(`!document.querySelector('${tooltip}').hidden && getComputedStyle(document.querySelector('${tooltip}')).visibility === 'visible'`, 'tooltip returns after resize to taller viewport');
        await page.viewport(320,320);
        await page.eval('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))');
        await page.eval(`(() => {const r=document.querySelector('${help}').getBoundingClientRect();scrollBy({top:r.top+r.height/2-84,behavior:'instant'});})()`);
        await page.eval('new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))');
        check(await page.eval(`!document.querySelector('#profile-an-help-dialog').open`), 'resize to short viewport does not open fallback automatically');
        await page.key('Enter');await page.waitFor(`document.querySelector('#profile-an-help-dialog').open`, 'activation after resize opens fallback');
        await page.key('Escape');await page.waitFor(`!document.querySelector('#profile-an-help-dialog').open && document.activeElement === document.querySelector('${help}')`, 'resize fallback restores focus');
        check(await page.eval(`(() => {const nav=document.querySelector('.vk-ui-bottom-nav'),a=nav.querySelector('a'),r=a.getBoundingClientRect(),e=document.elementFromPoint((r.left+r.right)/2,(r.top+r.bottom)/2);return !!e&&(e===a||a.contains(e));})()`), 'bottom navigation receives hit after fallback closes');
        console.log('profile fallback between '+JSON.stringify({initial,dialog}));
        measurements.between={initial,dialog};
        continue;
      }
      // At 200% the rank can wrap underneath the score. Test the dialog
      // only when the real tooltip cannot fit on either side of the metrics.
      const room = await page.eval(`(() => {
        const group = document.querySelector('.vk-author-social__facts').getBoundingClientRect();
        const nav = document.querySelector('.vk-ui-bottom-nav').getBoundingClientRect();
        const tip = document.querySelector('${tooltip}');
        if (tip.hidden || !tip.offsetHeight) throw new Error("cannot measure profile help");
        return Math.max(group.top, nav.top - group.bottom) >= tip.getBoundingClientRect().height + 8;
      })()`);
      if (room) {
        await page.waitFor(`!document.querySelector('${tooltip}').hidden && getComputedStyle(document.querySelector('${tooltip}')).visibility === 'visible'`, placement + ' viewport help positioned');
      } else {
        await page.waitFor(`document.querySelector('${help}').getAttribute('aria-haspopup') === 'dialog' &&
          getComputedStyle(document.querySelector('${tooltip}')).visibility === 'hidden' &&
          !document.querySelector('#profile-an-help-dialog').open`, placement + ' no room beside the metrics');
      }
      measurements[placement] = await page.eval(`(() => {
        const t=document.querySelector('${tooltip}'), h=document.querySelector('${help}'), l=document.querySelector('#profile-rank'), nav=document.querySelector('.vk-ui-bottom-nav');
        const box=e=>{const r=e.getBoundingClientRect();return {left:r.left,top:r.top,right:r.right,bottom:r.bottom,width:r.width,height:r.height}};
        const tip=box(t), trigger=box(h), link=box(l), navBox=box(nav), center={x:(trigger.left+trigger.right)/2,y:(trigger.top+trigger.bottom)/2};
        const overlap=(a,b)=>a.left<b.right&&a.right>b.left&&a.top<b.bottom&&a.bottom>b.top;
        const hit=document.elementFromPoint(center.x,center.y), hitOwner=hit?.closest('[class]')?.className?.toString() ?? hit?.tagName ?? null, lx=(link.left+link.right)/2, ly=(link.top+link.bottom)/2, linkVisible=lx>=0&&lx<innerWidth&&ly>=0&&ly<innerHeight, linkHit=linkVisible?document.elementFromPoint(lx,ly):null;
        const cs=getComputedStyle(t), lum=c=>c.match(/[0-9.]+/g).slice(0,3).map(Number).map(v=>v/255).map(v=>v<=0.04045?v/12.92:((v+0.055)/1.055)**2.4).reduce((a,v,i)=>a+v*[0.2126,0.7152,0.0722][i],0), colors=[lum(cs.color),lum(cs.backgroundColor)].sort((a,b)=>b-a);
        return {viewport:{width:innerWidth,height:innerHeight,clientWidth:document.documentElement.clientWidth},tip,trigger,link,nav:navBox,contrast:(colors[0]+0.05)/(colors[1]+0.05),above:trigger.top,below:innerHeight-trigger.bottom,
          contentFit:tip.left>=0&&tip.top>=0&&tip.right<=document.documentElement.clientWidth&&tip.bottom<=innerHeight&&t.scrollHeight<=t.clientHeight+1,
          navClear:!overlap(tip,navBox), triggerClear:!overlap(tip,trigger), triggerHit:!!hit&&(hit===h||h.contains(hit)), hitOwner, linkOverlap:overlap(tip,link), linkVisible, linkHitOpen:linkVisible?!!linkHit&&(linkHit===l||l.contains(linkHit)):null,
          scrollHeight:t.scrollHeight,clientHeight:t.clientHeight,focused:document.activeElement===h}; })()`);
      measurements[placement].room = room;
      if (!room && position !== 'behind-nav') {
        await page.key('Enter');
        await page.waitFor(`document.querySelector('#profile-an-help-dialog').open &&
          document.querySelector('#profile-an-help-dialog').contains(document.activeElement)`, placement + ' activates help without covering the link on focus');
      }
      const {data} = await page.send('Page.captureScreenshot', {format:'png', captureBeyondViewport:false});
      writeFileSync(join(dirname(args.state), `rep-profile-help-320-${placement.endsWith('125') ? 125 : 200}-${position}.png`), Buffer.from(data, 'base64'));
      await page.key('Escape');
      if (!room && position !== 'behind-nav') {
        await page.waitFor(`!document.querySelector('#profile-an-help-dialog').open && document.activeElement === document.querySelector('${help}')`, placement + ' returns focus');
      }
      measurements[placement].closedHit = await page.eval(`(() => { const h=document.querySelector('${help}'), r=h.getBoundingClientRect(), e=document.elementFromPoint((r.left+r.right)/2,(r.top+r.bottom)/2); return {trigger:!!e&&(e===h||h.contains(e)), owner:e?.closest('[class]')?.className?.toString() ?? e?.tagName ?? null}; })()`);
    }
    await page.key('Escape');
    await page.eval(`document.querySelector('#profile-rank').scrollIntoView({block:'center'})`);
    const rankingHit = await page.eval(`(() => { const l=document.querySelector('#profile-rank'), r=l.getBoundingClientRect(), hit=document.elementFromPoint((r.left+r.right)/2,(r.top+r.bottom)/2); return !!hit && (hit===l||l.contains(hit)); })()`);
    console.log('profile 320x320/200 geometry ' + JSON.stringify({scoreGeometry, measurements, rankingHit}));
    await page.click('#profile-rank');
    await page.waitFor(`location.search.includes('ranking') && ${rows} >= 20`, 'ranking link navigates independently');
    check(rankingHit, 'ranking link receives independent hit after help dismissal');
    check(scoreGeometry.lines===1 && scoreGeometry.left>=scoreGeometry.cardLeft && scoreGeometry.right<=scoreGeometry.cardRight, 'score remains on one line inside the facts at 320/200');
    check(Math.abs((measurements.middle.trigger.top + measurements.middle.trigger.bottom)/2-160)<=2, 'trigger is centered in 320x320 viewport');
    check(Math.abs(measurements.lower.nav.top-measurements.lower.trigger.bottom-4)<=2, 'lower trigger is immediately above usable viewport boundary');
    for (const placement of ['lower', 'middle', 'top', 'lower125', 'middle125', 'top125']) {
      const result = measurements[placement];
      const linkCenter = (result.link.top + result.link.bottom) / 2;
      if (linkCenter >= 0 && linkCenter < result.nav.top) {
        check(result.linkHitOpen, placement + ' visible rank receives pointer input with help focused');
      }
      if (!result.room) {
        check(!placement.endsWith('125') && result.focused && result.triggerHit && result.closedHit.trigger,
          placement + ' constrained disclosure preserves the trigger');
        continue;
      }
      check(measurements[placement].contrast>=4.5, placement + ' tooltip contrast is at least 4.5:1');
      check(measurements[placement].contentFit, placement + ' tooltip content fits viewport');
      check(measurements[placement].navClear, placement + ' tooltip does not cover bottom navigation');
      check(!measurements[placement].linkOverlap, placement + ' tooltip does not cover ranking link');
      check(measurements[placement].focused && measurements[placement].closedHit.trigger && measurements[placement].triggerClear && measurements[placement].triggerHit, placement + ' tooltip leaves focused trigger unobstructed');
    }
    await page.viewport(1280, 800);
    await page.eval('delete document.documentElement.dataset.text');
    await page.goto(base + '/@rep-1');
    await page.waitFor(value + " === '1.010'", 'return to profile');
    await responsive(page, args, 'profile');
    await page.goto(base + '/@rep-105');
    await page.waitFor(value + " === '1.000'", 'real confirmed baseline');
    await page.send('Network.setBlockedURLs', { urls: [base + '/api/v1/reputation/authors/rep-1'] });
    await page.goto(base + '/@rep-1');
    await page.waitFor(
      profileReady +
        " && document.querySelector('#profile-an-retry') && !document.querySelector('.vk-profile-score__number')",
      'network failure leaves independent retry',
    );
    const {data: failedCapture} = await page.send('Page.captureScreenshot', {format:'png', captureBeyondViewport:false});
    writeFileSync(join(dirname(args.state), 'rep-profile-retry-1280.png'), Buffer.from(failedCapture, 'base64'));
    await page.send('Network.setBlockedURLs', { urls: [] });
    phase = 'retry';
    await page.click('#profile-an-retry');
    await page.waitFor(value + " === '1.010'", 'score-only retry succeeds');
    check(
      reads('retry').length === 1 &&
        !transport.rows.some(
          (r) =>
            r.phase === 'retry' && (r.resource_type === 'Document' || r.path === '/api/v1/authors/rep-1'),
        ),
      'no document or profile reload during retry',
    );
    await page.send('Network.setBlockedURLs', { urls: [base + '/api/v1/reputation/authors/rep-1'] });
    await page.reload();
    await page.waitFor(
      "document.querySelector('#profile-an-retry')",
      'retry available on second failure',
    );
    await page.send('Network.setBlockedURLs', { urls: [] });
    authorFixtureSql(
      "INSERT INTO principal_suspensions(id,principal_id,reason) VALUES(gen_random_uuid(),md5('vink-678-1')::uuid,'scratch standing')",
    );
    await page.click('#profile-an-retry');
    await page.waitFor(
      profileReady + " && !document.querySelector('#profile-an')",
      'terminal retry hides score with profile intact',
    );
    check(await page.eval("!document.querySelector('.vk-author-social__facts a[href*=ranking]')"),
      'hidden score removes the entire group and ranking link');
    const {data: hiddenCapture} = await page.send('Page.captureScreenshot', {format:'png', captureBeyondViewport:false});
    writeFileSync(join(dirname(args.state), 'rep-profile-hidden-1280.png'), Buffer.from(hiddenCapture, 'base64'));

    phase = 'search';
    await page.goto(base + '/?search=authors&q=rep-2');
    await page.waitFor(
      HYDRATED + ' && document.querySelector("#author-search-results-heading")',
      'search active',
    );
    check(!reads('search').length, 'search does not read reputation');

    // The native scenario always runs both phases. Dot can run the guest phase separately
    // when this host cannot bind the pathname socket required for an authenticated session.
    if (args['guest-only'] === '1') return;
    phase = 'member';
    await page.goto(base + '/me');
    await page.waitFor("document.querySelector('#use-registration')", 'native registration');
    await page.click('#use-registration');
    const username = 'rep678' + Date.now().toString(36);
    await registrationProof(page, args.outbox, username + '@example.test');
    await fill(page, '#password-register-password', 'Vink-678-scratch-only!');
    await page.click('#password-register-submit');
    await page.waitFor("document.querySelector('#pen-name')", 'native identity approved enrollment');
    await fill(page, '#pen-name', 'Độc giả Ấn');
    await page.click('#pen-name-save');
    await page.waitFor(STANDING + " === 'active'", 'authenticated member');
    // Registration and suspension invalidate open snapshots. Wait for the real
    // worker's next refresh before exercising a single direct member board read.
    const deadline = Date.now() + 45_000;
    while (authorFixtureSql(`
      SELECT NOT EXISTS (
        SELECT FROM reputation_events WHERE kind IN ('work', 'comment', 'principal')
      ) AND EXISTS (
        SELECT FROM reputation_board_generations g
        JOIN reputation_periods p USING (calendar, period)
        CROSS JOIN reputation_statistics_state s
        WHERE g.board = 'growth' AND g.calendar = 'month' AND NOT g.closed
          AND p.ends_at > now() AND g.visibility = s.visibility AND NOT p.stale
      )`,
    ) !== 't') {
      if (Date.now() >= deadline) throw new Error('Reputation worker did not refresh the member board');
      await new Promise(resolve => setTimeout(resolve, 500));
    }
    await page.goto(base + '/@rep-2');
    await page.waitFor(value + " === '1.010'", 'member sees public score');
    await page.goto(base + ranking + '&board=growth&calendar=month');
    await page.waitFor(`document.querySelector('.vk-ranking-period a:last-child[aria-current="page"]') &&
      ${rows} >= 20`, 'authenticated member sees direct Growth/month');
    check(
      reads('member').filter(r => r.path.includes('/boards/')).length === 1 &&
        reads('member').some(r => r.path.endsWith('/growth/month')),
      'authenticated member reads only the requested board',
    );
  } catch (error) {
    console.error(
      'Reputation phase',
      phase,
      'browser errors',
      page.errors,
      await page.eval(
        "({url:location.pathname,hydrated:document.documentElement.dataset.hydrated,board:document.querySelector('.vk-rep-board')?.innerText.slice(0,240),profile:document.querySelector('#profile-an')?.innerText.slice(0,240)})",
      ),
    );
    throw error;
  } finally {
    writeFileSync(join(dirname(args.state), 'rep-transport.json'), JSON.stringify(transport.rows, null, 2));
    transport.stop();
    await page.send('Network.setBlockedURLs', { urls: [] });
  }
}
