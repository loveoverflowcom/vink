// #1123 AC-02..AC-04: canonical URL redirects, private headers, active navigation and editor focused mode.
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, resolve } from 'node:path';

const FIXTURE_PATH = resolve(
  dirname(fileURLToPath(import.meta.url)),
  '../../../docs/architecture/canonical-urls-fixtures.json',
);

const FIXTURE = JSON.parse(readFileSync(FIXTURE_PATH, 'utf8'));

export async function canonicalUrlRedirectsAndNav(page, { base, check, ssr = false, sampleWork = '33333333-3333-4333-8333-333333333333' }) {
  // 1. Raw HTTP 301 on GET/HEAD, single-hop (no loop), 405 on POST, no-store & noindex, nofollow.
  const htmlHeaders = { Accept: 'text/html' };
  for (const item of FIXTURE.static_redirects) {
    for (const method of ['GET', 'HEAD']) {
      const response = await fetch(base + item.input, { method, headers: htmlHeaders, redirect: 'manual' });
      const location = response.headers.get('location');
      const cache = response.headers.get('cache-control') ?? '';
      const robots = response.headers.get('x-robots-tag') ?? '';
      check(
        response.status === item.status &&
          location === item.location &&
          cache.includes('no-store') &&
          robots.includes('noindex') &&
          robots.includes('nofollow'),
        `#1123 ${ssr ? 'SSR' : 'CSR'} ${method} ${item.input} -> ${item.status} ${item.location} (got ${response.status} ${location} cache=${cache} robots=${robots})`,
      );
      if (method === 'GET') {
        const target = item.location.split('#')[0];
        const hop = await fetch(base + target, { method: 'GET', headers: htmlHeaders, redirect: 'manual' });
        check(
          !(hop.status >= 300 && hop.status < 400),
          `#1123 ${ssr ? 'SSR' : 'CSR'} single-hop non-redirect at target ${target} (got ${hop.status})`,
        );
      }
    }
    const post = await fetch(base + item.input, { method: 'POST', headers: htmlHeaders, redirect: 'manual' });
    check(
      post.status === 405,
      `#1123 ${ssr ? 'SSR' : 'CSR'} POST ${item.input} is refused with 405, never 301 (got ${post.status})`,
    );
  }

  // 2. Private canonical documents keep no-store + X-Robots-Tag: noindex, nofollow (and meta robots in SSR).
  const canonicalPrivate = [
    '/me',
    '/me/saved',
    '/me/edit',
    '/settings',
    '/settings/account',
    '/settings/account/delete',
    '/settings/privacy',
    '/desk',
    '/desk/collections',
    `/desk/${sampleWork}`,
    `/desk/${sampleWork}/revisions/44444444-4444-4444-8444-444444444444`,
    '/moderation',
    `/moderation/cases/${sampleWork}`,
    '/notifications',
    `/notifications/comments/${sampleWork}/2`,
    `/notifications/works/${sampleWork}/endorsers/44444444-4444-4444-8444-444444444444`,
    '/?mode=following',
  ];
  for (const path of canonicalPrivate) {
    const response = await fetch(base + path, { headers: htmlHeaders, redirect: 'manual' });
    const cache = response.headers.get('cache-control') ?? '';
    const robots = response.headers.get('x-robots-tag') ?? '';
    const html = await response.text();
    const metaOk = !ssr || /<meta[^>]+name="robots"[^>]+content="noindex, nofollow"/.test(html);
    check(
      response.status === 200 &&
        cache.includes('no-store') &&
        robots.includes('noindex') &&
        robots.includes('nofollow') &&
        metaOk,
      `#1123 ${ssr ? 'SSR' : 'CSR'} private document ${path} keeps 200/no-store/noindex,nofollow (status=${response.status} cache=${cache} robots=${robots} metaOk=${metaOk})`,
    );
  }

  // 3. Browser navigation through legacy 301 with hostile next & real active navigation / focused mode.
  const ready = ssr
    ? "document.documentElement.dataset.hydrated === 'true' && Boolean(document.querySelector('#shell'))"
    : "Boolean(document.querySelector('#shell'))";
  const previousViewport = await page.eval('({ width: innerWidth, height: innerHeight })');
  try {
    await page.send('Page.navigate', { url: `${base}/toi?next=https%3A%2F%2Fevil.example%2Fphish` });
    await page.waitFor(
      `${ready} && location.pathname === '/me' && location.search === ''`,
      '#1123 legacy /toi with hostile next redirects 301 to /me and strips external next',
    );
    await page.send('Page.navigate', { url: `${base}/ban-viet/${sampleWork}/kiem-duyet` });
    await page.waitFor(
      `${ready} && location.pathname === '/desk' && location.search === '?review=${sampleWork}'`,
      '#1123 legacy /ban-viet/:id/kiem-duyet redirects 301 to /desk?review=:id',
    );

    const navChecks = [
      { path: '/desk/collections', navHref: '/desk', hideBar: false, label: '/desk/collections' },
      { path: `/desk/${sampleWork}`, navHref: '/desk', hideBar: true, label: '/desk/:id' },
      {
        path: `/desk/${sampleWork}/revisions/44444444-4444-4444-8444-444444444444`,
        navHref: '/desk',
        hideBar: false,
        label: '/desk/:id/revisions/:rev',
      },
      {
        path: '/bo-suu-tap/00000000-0000-4000-8000-000000000001',
        navHref: '/',
        hideBar: false,
        label: '/bo-suu-tap/:id',
      },
      { path: '/me', navHref: '/me', hideBar: false, label: '/me' },
      { path: '/me/edit', navHref: '/me', hideBar: false, label: '/me/edit' },
      { path: '/settings/privacy', navHref: '/me', hideBar: false, label: '/settings/privacy' },
      { path: '/settings/account/delete', navHref: '/me', hideBar: false, label: '/settings/account/delete' },
    ];
    await page.viewport(390, 844);
    for (const item of navChecks) {
      await page.goto(base + item.path);
      await page.waitFor(`${ready} && location.pathname === ${JSON.stringify(item.path)}`, `#1123 mounted ${item.label}`);
      const state = await page.eval(`(() => {
        const shell = document.querySelector('#shell');
        const active = document.querySelector('#bottom-navigation a[href="${item.navHref}"]')?.getAttribute('aria-current');
        const barVisible = Boolean(document.querySelector('#bottom-navigation')?.checkVisibility());
        const railActive = document.querySelector('#navigation a[href="${item.navHref}"]')?.getAttribute('aria-current');
        return {
          path: location.pathname,
          hideBar: shell?.hasAttribute('data-hide-bar') ?? false,
          active,
          railActive,
          barVisible,
        };
      })()`);
      check(
        state.path === item.path &&
          state.hideBar === item.hideBar &&
          state.barVisible === !item.hideBar &&
          state.active === 'page' &&
          state.railActive === 'page',
        `#1123 AC-04 ${ssr ? 'SSR' : 'CSR'} ${item.label} active nav and focused-mode (${JSON.stringify(state)})`,
      );
    }
  } finally {
    await page.viewport(previousViewport.width, previousViewport.height);
  }
}

// Exercise the independent Staff host, never the Product Worker or a client-side replacement.
export async function staffRedirects(origin, check) {
  const request = (path, method) => fetch(origin + path, { method, redirect: 'manual' });
  const privateHeaders = r => r.headers.get('x-robots-tag') === 'noindex, nofollow' &&
    r.headers.get('cache-control') === 'no-store' && r.headers.get('x-frame-options') === 'DENY' &&
    !r.headers.has('set-cookie');
  check(FIXTURE.staff_redirects.length === 15, 'complete Staff inventory');
  for (const { input, location, status } of FIXTURE.staff_redirects) {
    for (const method of ['GET', 'HEAD']) {
      const r = await request(input, method);
      check(r.status === status && privateHeaders(r) &&
        r.headers.get('location') === (status === 301 ? location : null),
        method + ' Staff ' + input + ' → ' + location);
      if (status === 301) {
        check((await r.text()) === '', '301 before SPA');
        const final = await request(location, method);
        check(final.status === 200 && !final.headers.has('location') && privateHeaders(final) &&
          final.headers.get('content-type')?.startsWith('text/html') &&
          (method === 'HEAD' || (await final.text()).includes('vink-admin-web-boot.js')),
          method + ' one hop to Admin HTML ' + location);
      }
    }
    const write = await request(input, 'POST');
    check(write.status === 405 && !write.headers.has('location'), 'Staff POST never redirects ' + input);
  }
  const query = await request('/thanh-vien/?q=m%E1%BB%B1c&cursor=a%2Fb&next=https://outside.invalid', 'GET');
  check(query.headers.get('location') === '/members?q=m%E1%BB%B1c&cursor=a%2Fb', 'only safe Staff query values');
  for (const path of ['/thanh-vien/invalid', '/phan-hoi/other/id', '/kiem-duyet%2fca', '/he-thong/other',
    '/api/v1/thanh-vien', '/api/v1/staff/auth/session', '/sitemap.xml']) {
    const r = await request(path, 'GET');
    check(!r.headers.has('location') && (path !== '/sitemap.xml' || r.status === 404),
      'Staff excludes ' + path);
  }
}
