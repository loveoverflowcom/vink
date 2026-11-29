// Public UI actions exercise the real App, worker and native Identity on isolated test data.
import { dirname, join } from 'node:path';
import { writeFileSync } from 'node:fs';
import { fill, HYDRATED, registrationProof, STANDING } from './auth-smoke.mjs';
import { authorFixtureSql } from './author-fixtures.mjs';
import { recordTransport } from './web-request-ledger.mjs';

const rows = "document.querySelectorAll('.vk-rep-board ol > li').length";
const score = '#profile-vink-score';
const value = "document.querySelector('.vk-rep-score__value')?.textContent";
const profileReady = "document.querySelector('#author-works-heading')";
const ranking = '/?mode=ranking';

async function responsive(page, args, label) {
  for (const [width, theme, scale] of [
    [1440, 'light', '100'],
    [834, 'dark', '100'],
    [320, 'light', '200'],
    [390, 'dark', '200'],
  ]) {
    await page.viewport(width, 820);
    await page.eval(
      `document.documentElement.dataset.theme='${theme}'; document.documentElement.dataset.text='${scale}';`,
    );
    const target = label === 'growth' ? '.vk-rep-board li' : '#profile-vink-score';
    await page.eval(
      `document.querySelector('${target}').scrollIntoView({block:'start'}); document.fonts.ready`,
    );
    if (!(await page.eval('document.documentElement.scrollWidth <= innerWidth + 1'))) {
      throw new Error('horizontal overflow ' + [label, width, theme, scale].join('/'));
    }
    const { data } = await page.send('Page.captureScreenshot', {
      format: 'png',
      captureBeyondViewport: false,
    });
    writeFileSync(
      join(dirname(args.state), `rep-${label}-${width}-${theme}-${scale}.png`),
      Buffer.from(data, 'base64'),
    );
  }
  await page.viewport(1280, 800);
  await page.eval(
    'delete document.documentElement.dataset.text; delete document.documentElement.dataset.theme',
  );
}

export async function reputation(page, { args, check }) {
  const { base } = args;
  let phase = 'rating';
  const transport = recordTransport(page, base, () => phase);
  const reads = (key) =>
    transport.rows.filter((r) => r.phase === key && r.path.startsWith('/api/v1/reputation/'));
  try {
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
    await page.click('.vk-rep-board button');
    await page.waitFor(rows + ' === 40', 'retry appends page two');
    for (let n = 60; n <= 100; n += 20) {
      await page.eval("document.querySelector('.vk-rep-sentinel').scrollIntoView({block:'end'})");
      await page.waitFor(rows + ' === ' + n, 'cursor rows ' + n);
    }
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
    await page.click('nav[aria-label="Kỳ tăng trưởng"] a[href*="month"]');
    await page.waitFor(
      'document.querySelector(\'nav[aria-label="Kỳ tăng trưởng"] a[href*="month"][aria-current]\') && ' +
        rows +
        ' >= 20',
      'month ready',
    );
    await responsive(page, args, 'growth');
    check(
      reads('growth').some((r) => r.path.endsWith('/growth/week')) &&
        reads('growth').some((r) => r.path.endsWith('/growth/month')) &&
        !reads('growth').some((r) => r.path.includes('/authors/')),
      'both Growth calendars without per-author reads',
    );

    phase = 'profile';
    await page.goto(base + '/@rep-ten-cu', base + '/@rep-1');
    await page.waitFor(value + " === '1.010'", 'nonzero canonical profile score');
    check(
      reads('profile').every((r) => r.path.endsWith('/authors/rep-1')),
      'alias resolves before score read',
    );
    await page.eval("document.querySelector('#profile-vink-score summary').focus()");
    await page.key('Enter');
    check(
      await page.eval("document.querySelector('#profile-vink-score details').open"),
      'keyboard opens score explanation',
    );
    await responsive(page, args, 'profile');
    await page.goto(base + '/@rep-105');
    await page.waitFor(value + " === '1.000'", 'real confirmed baseline');
    await page.send('Network.setBlockedURLs', { urls: [base + '/api/v1/reputation/authors/rep-1'] });
    await page.goto(base + '/@rep-1');
    await page.waitFor(
      profileReady +
        " && document.querySelector('#profile-vink-score button') && !document.querySelector('.vk-rep-score__value')",
      'network failure leaves independent retry',
    );
    await page.send('Network.setBlockedURLs', { urls: [] });
    phase = 'retry';
    await page.click(score + ' button');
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
      "document.querySelector('#profile-vink-score button')",
      'retry available on second failure',
    );
    await page.send('Network.setBlockedURLs', { urls: [] });
    authorFixtureSql(
      "INSERT INTO principal_suspensions(id,principal_id,reason) VALUES(gen_random_uuid(),md5('vink-678-1')::uuid,'scratch standing')",
    );
    await page.click(score + ' button');
    await page.waitFor(
      profileReady + " && !document.querySelector('#profile-vink-score')",
      'terminal retry hides score with profile intact',
    );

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
    await page.goto(base + '/toi');
    await page.waitFor("document.querySelector('#use-registration')", 'native registration');
    await page.click('#use-registration');
    const username = 'rep678' + Date.now().toString(36);
    await registrationProof(page, args.outbox, username + '@example.test');
    await fill(page, '#password-register-username', username);
    await fill(page, '#password-register-password', 'Vink-678-scratch-only!');
    await page.click('#password-register-submit');
    await page.waitFor("document.querySelector('#pen-name')", 'native identity approved enrollment');
    await fill(page, '#pen-name', 'Độc giả Điểm Vink');
    await page.click('#pen-name-save');
    await page.waitFor(STANDING + " === 'active'", 'authenticated member');
    await page.goto(base + '/@rep-2');
    await page.waitFor(value + " === '1.010'", 'member sees public score');
  } catch (error) {
    console.error(
      'Reputation phase',
      phase,
      'browser errors',
      page.errors,
      await page.eval(
        "({url:location.pathname,hydrated:document.documentElement.dataset.hydrated,board:document.querySelector('.vk-rep-board')?.innerText.slice(0,240),profile:document.querySelector('#profile-vink-score')?.innerText.slice(0,240)})",
      ),
    );
    throw error;
  } finally {
    writeFileSync(join(dirname(args.state), 'rep-transport.json'), JSON.stringify(transport.rows, null, 2));
    transport.stop();
    await page.send('Network.setBlockedURLs', { urls: [] });
  }
}
