import test from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { handler as testHandler } from '../worker.mjs';
import { handler, privateDocument, resolveStaticRedirect } from './worker.mjs';

const rev = 'a'.repeat(40), path = `/_v/${rev}/pkg/vink.js`;
const index = { [path]: { sha256: '1'.repeat(64), type: 'text/javascript' } };
const env = { ORIGIN_KEY: 'scratch-only', ASSETS: { fetch(request) {
  assert.equal(request.headers.has('cookie'), false);
  return new Response('js', { headers: { 'set-cookie': 'discard' } });
} } };
const send = (serve, pathname, options = {}, bindings = env) => serve(new Request('https://vink.forum' + pathname,
  { ...options, headers: { 'cf-connecting-ip': '192.0.2.2', ...options.headers } }), bindings);

test('Product Service Worker keeps one scope and revalidates across update and rollback', async () => {
  const path = '/vink-service-worker.js';
  const digest = body => createHash('sha256').update(body).digest('hex');
  const deployment = body => handler({ '/': {}, ...(body && {
    [path]: { sha256: digest(body), type: 'text/javascript', revision: rev },
  }) }, assert.fail, assert.fail);
  const bindings = body => ({ ASSETS: { fetch(req) {
    const target = new URL(req.url);
    assert.equal(target.pathname, path);
    assert.equal(target.search, '');
    assert.equal(req.headers.has('cookie'), false);
    assert.equal(req.headers.has('if-none-match'), false);
    return new Response(req.method === 'HEAD' ? null : body);
  } } });
  let cached;
  for (const script of ['/* predecessor */', '/* candidate */', '/* predecessor */']) {
    const serve = deployment(script);
    const asset = bindings(script);
    const options = { headers: { accept: 'text/html', cookie: 'private', 'if-none-match': cached ?? '' } };
    const changed = await send(serve, path + '?ignored', options, asset);
    assert.equal(changed.status, 200);
    assert.equal(await changed.text(), script);
    cached = `"${digest(script)}"`;
    assert.equal(changed.headers.get('etag'), cached);
    assert.equal(changed.headers.get('content-type'), 'text/javascript');
    assert.equal(changed.headers.get('service-worker-allowed'), '/');
    assert.equal(changed.headers.get('cache-control'), 'no-cache, no-transform');
    assert.equal(changed.headers.get('cdn-cache-control'), 'no-store');
    assert.equal(changed.headers.get('content-security-policy'), "default-src 'none'");
    assert.equal(changed.headers.get('x-vink-asset-revision'), rev);
    assert.equal((await send(serve, path, { method: 'HEAD' }, asset)).body, null);
    const verified = await send(serve, path, { headers: { 'if-none-match': `W/${cached}` } }, asset);
    assert.equal(verified.status, 304);
    assert.equal(verified.headers.get('cdn-cache-control'), 'no-store');
    assert.equal((await send(serve, path, { method: 'POST' }, asset)).status, 405);
    for (const host of ['vink-production.pages.dev', 'admin.vink.forum', 'preview.vink.forum', 'vink.forum:8443']) {
      assert.equal((await serve(new Request(`https://${host}${path}`), asset)).status, 404);
    }
    assert.equal((await send(serve, path + '/extra', options, asset)).status, 404);
  }
  assert.equal((await send(deployment(null), path, { headers: { accept: 'text/html' } })).status, 404);
  const storageFailure = { ASSETS: { fetch: () => new Response('<html>', { headers: { 'content-type': 'text/html' } }) } };
  const failed = await send(deployment('/* worker */'), path, {}, storageFailure);
  assert.equal(failed.status, 502);
  assert.equal(failed.headers.get('content-type'), 'text/plain; charset=utf-8');
});

test('inventory and retained fallback read only static bytes', async () => {
  const serve = handler(index, assert.fail, req => {
    assert.equal(new URL(req.url).host, 'r-' + 'b'.repeat(26) + '.vink-production.pages.dev');
    assert.equal(new URL(req.url).pathname, `/_v/${'b'.repeat(40)}/pkg/vink-editor.js`);
    assert.equal(req.headers.has('cookie'), false);
    assert.equal(req.headers.has('authorization'), false);
    return new Response('B', { headers: { 'x-vink-asset-revision': 'b'.repeat(40) } });
  });
  const js = await send(serve, path, { headers: { cookie: 'one' } });
  assert.equal(await js.text(), 'js');
  assert.equal(js.headers.get('set-cookie'), null);
  assert.equal(js.headers.get('content-type'), 'text/javascript');
  assert.match(js.headers.get('cache-control'), /immutable/);
  assert.equal((await send(serve, path, { headers: { 'if-none-match': js.headers.get('etag') } })).status, 304);
  assert.equal((await send(serve, path, { method: 'HEAD' })).body, null);
  assert.equal(js.headers.get('x-vink-asset-route'), 'inventory/r26');
  const lazy = await send(serve, `/_v/${'b'.repeat(40)}/pkg/vink-editor.js`, {
    headers: { cookie: 'one', authorization: 'Bearer scratch' },
  });
  assert.equal(await lazy.text(), 'B');
  assert.equal(lazy.headers.get('x-vink-asset-route'), 'fallback/r26');
  assert.equal((await send(serve, '/pkg/absent.wasm')).status, 404);
  assert.equal((await send(serve, path, { method: 'POST', body: 'private' })).status, 405);
  assert.equal((await send(serve, path, {}, { ASSETS: { fetch: () => new Response('<html>', {headers:{'content-type':'text/html'}}) } })).status, 502);
  assert.equal((await send(serve, path, {}, { ASSETS: { fetch: () => { throw Error(); } } })).status, 502);
});

test('versioned assets let the zone compress text and WebAssembly but keep binary bytes exact', async () => {
  const types = {
    'vink_bg.wasm': 'application/wasm', 'vink.js': 'text/javascript', 'vink.css': 'text/css',
    'brand/quote-mark-light.svg': 'image/svg+xml', 'brand/quote-manifest-light.webmanifest': 'application/manifest+json',
    'expressions/build.json': 'application/json', 'fonts/OFL-literata.txt': 'text/plain',
    'fonts/literata-variable.woff2': 'font/woff2', 'author-landscape.webp': 'image/webp',
    'brand/quote-badge-192.png': 'image/png', 'brand/quote-tile-180.png': 'image/png',
  };
  const exact = new Set(['font/woff2', 'image/webp', 'image/png']);
  const inventory = {};
  for (const [name, type] of Object.entries(types)) {
    const entry = { sha256: createHash('sha256').update(name).digest('hex'), type };
    inventory[`/_v/${rev}/pkg/${name}`] = entry;
    inventory[`/pkg/${name}`] = { ...entry, path: `/_v/${rev}/pkg/${name}` };
  }
  const bindings = { ASSETS: { fetch(request) {
    // Pages never sees client headers, so it cannot pick an encoding the Worker would mislabel.
    assert.equal(request.headers.has('accept-encoding'), false);
    assert.equal(request.headers.has('if-none-match'), false);
    return new Response(new URL(request.url).pathname.split('/pkg/')[1]);
  } } };
  const serve = handler(inventory, assert.fail, assert.fail);
  for (const [name, type] of Object.entries(types)) {
    const path = `/_v/${rev}/pkg/${name}`, tag = '"' + inventory[path].sha256 + '"';
    const cache = 'public, max-age=31536000, immutable' + (exact.has(type) ? ', no-transform' : '');
    const vary = exact.has(type) ? null : 'Accept-Encoding';
    for (const encoding of ['br, gzip, zstd', 'gzip', 'identity', null]) {
      const headers = encoding ? { 'accept-encoding': encoding } : {};
      const response = await send(serve, path, { headers }, bindings);
      assert.equal(response.status, 200);
      // The Worker never encodes: the edge compresses, so one inventory body serves every variant.
      assert.equal(await response.text(), name);
      assert.equal(response.headers.get('content-encoding'), null);
      assert.equal(response.headers.get('content-type'), type);
      assert.equal(response.headers.get('cache-control'), cache);
      assert.equal(response.headers.get('vary'), vary);
      assert.equal(response.headers.get('etag'), tag);
      assert.equal(response.headers.get('x-vink-asset-revision'), rev);
    }
    for (const condition of [tag, 'W/' + tag, '"other", W/' + tag, '*']) {
      const unchanged = await send(serve, path, { headers: { 'if-none-match': condition, 'accept-encoding': 'br' } }, bindings);
      assert.equal(unchanged.status, 304);
      assert.equal(unchanged.body, null);
      assert.equal(unchanged.headers.get('etag'), tag);
      assert.equal(unchanged.headers.get('cache-control'), cache);
      assert.equal(unchanged.headers.get('vary'), vary);
    }
    assert.equal((await send(serve, path, { headers: { 'if-none-match': 'W/"' + '0'.repeat(64) + '"' } }, bindings)).status, 200);
    const head = await send(serve, path, { method: 'HEAD', headers: { 'accept-encoding': 'br' } }, bindings);
    assert.equal(head.body, null);
    assert.equal(head.headers.get('cache-control'), cache);
    const alias = await send(serve, `/pkg/${name}`, { headers: { 'accept-encoding': 'br' } }, bindings);
    assert.equal(alias.headers.get('cache-control'), 'no-cache');
    assert.equal(alias.headers.get('vary'), vary);
    assert.equal(alias.headers.get('x-vink-asset-revision'), rev);
  }
});

test('an open tab retains its lazy asset on both Workers during the bridge', async () => {
  const next = 'b'.repeat(40);
  const lazy = `/_v/${rev}/pkg/vink-editor.js`;
  const body = 'old lazy asset';
  const fallback = () => assert.fail('retained old lazy asset must come from inventory');
  const previous = { ...index, [lazy]: { sha256: createHash('sha256').update(body).digest('hex'), type: 'text/javascript' } };
  const after = { ...previous, [path.replace(rev, next)]: index[path] };
  const bindings = { ASSETS: { fetch: request => {
    assert.equal(new URL(request.url).pathname, lazy);
    return new Response(body);
  } } };
  for (const inventory of [previous, after]) {
    const response = await send(handler(inventory, assert.fail, fallback), lazy, {}, bindings);
    assert.equal(await response.text(), body);
    assert.equal(response.headers.get('x-vink-asset-revision'), rev);
  }
});

test('Reader image rechecks the origin even for a known validator after withdrawal', async () => {
  const path = '/api/v1/works/ab/reader/cd/images/ef/content';
  let published = true;
  const tag = '"cd-ef"';
  const visits = [];
  const serve = handler({}, async (req, options) => {
    visits.push([req.method, req.headers.get('if-none-match'), options.cache]);
    if (!published) return new Response(null, { status: 404 });
    const headers = { etag: tag, 'cache-control': 'private, no-store' };
    return req.headers.has('if-none-match')
      ? new Response(null, { status: 304, headers })
      : new Response('image', { headers });
  });
  const first = await send(serve, path, {});
  assert.equal(first.headers.get('cache-control'), 'no-store');
  assert.equal(await first.text(), 'image');
  const headers = { 'if-none-match': first.headers.get('etag') };
  assert.equal((await send(serve, path, { headers })).status, 304);
  published = false;
  for (const method of ['GET', 'HEAD']) {
    const denied = await send(serve, path, { method, headers });
    assert.equal(denied.status, 404);
    assert.equal(denied.headers.get('cache-control'), 'no-store');
    assert.equal(denied.headers.has('etag'), false);
    assert.equal(await denied.text(), '');
  }
  assert.deepEqual(visits, [
    ['GET', null, 'no-store'], ['GET', tag, 'no-store'],
    ['GET', tag, 'no-store'], ['HEAD', tag, 'no-store'],
  ]);
});

test('automation account forwards Authorization to origin only and never caches a refusal or a success', async () => {
  const path = '/api/v1/auth/session/account';
  const authorization = 'Bearer scratch';
  const serve = handler({}, (req, options) => {
    assert.equal(new URL(req.url).pathname, path);
    assert.equal(options.cache, 'no-store');
    assert.equal(req.headers.has('cookie'), false);
    return new Response(null, {
      status: req.headers.get('authorization') === authorization ? 200 : 401,
      headers: { 'cache-control': 'public, max-age=60' },
    });
  });
  for (const [headers, status] of [[{authorization}, 200], [{}, 401]]) {
    const response = await send(serve, path, {headers});
    assert.equal(response.status, status);
    assert.equal(response.headers.get('cache-control'), 'no-store');
  }
});

test('canonical host and dynamic request preserve contracts and isolate private reads', async () => {
  const calls = [];
  const publicBody = '{"works":[]}';
  const publicTag = '"' + createHash('sha256').update(publicBody).digest('hex').slice(0, 32) + '"';
  const serve = handler({}, async (req, options) => {
    calls.push(req);
    assert.equal(options.cache, 'no-store');
    assert.equal(req.headers.get('x-vink-origin-key'), env.ORIGIN_KEY);
    assert.equal(req.headers.get('x-vink-client-ip'), '192.0.2.2');
    assert.equal(req.headers.get('x-forwarded-for'), null);
    assert.equal(req.redirect, 'manual');
    if (req.method === 'POST') {
      assert.equal(req.url, 'https://origin-prod.vink.forum/api/v1/auth/login?v=1');
      assert.equal(req.headers.get('origin'), 'https://vink.forum');
      assert.equal(await req.text(), 'body');
      return new Response(null, {status:303, headers:{location:'/toi', 'set-cookie':'one=1; Secure'}});
    }
    const url = new URL(req.url);
    if (url.pathname === '/api/v1/works') {
      const unchanged = req.headers.get('if-none-match') === publicTag;
      const headers = {etag:publicTag, 'cache-control':'private, no-cache'};
      if (url.searchParams.has('issue-cookie')) headers['set-cookie'] = 'new=1; Secure';
      return new Response(unchanged || req.method === 'HEAD' ? null : publicBody, {
        status: unchanged ? 304 : 200, headers,
      });
    }
    if (url.pathname === '/api/v1/me/notifications/count') {
      assert.equal(req.headers.get('x-vink-notification-scope'), 'scope-a');
      return new Response('{"freshness":{"status":"fresh","unseen_group_count":0,"count_is_lower_bound":false,"as_of_snapshot":"s1.0"}}',
        {headers:{'cache-control':'no-store'}});
    }
    return new Response(req.headers.get('cookie') || 'guest', {headers:{'cache-control':'public', 'x-robots-tag':'noindex'}});
  });
  for (const cookie of ['a=one','b=two','']) {
    const r = await send(serve, '/api/v1/me/profile', { headers:{cookie, 'x-forwarded-for':'invented', 'x-vink-client-ip':'invented'} });
    assert.equal(await r.text(), cookie || 'guest');
    assert.equal(r.headers.get('cache-control'), 'no-store');
    assert.equal(r.headers.get('x-robots-tag'), 'noindex');
  }
  const scoped = await send(serve, '/api/v1/me/notifications/count', {
    headers: { cookie: 'a=one', 'x-vink-notification-scope': 'scope-a', 'x-vink-client-ip': 'invented' },
  });
  assert.equal(scoped.status, 200);
  assert.equal(scoped.headers.get('cache-control'), 'no-store');
  const write = await send(serve, '/api/v1/auth/login?v=1', {method:'POST',body:'body',headers:{origin:'https://vink.forum'}});
  assert.equal(write.status,303);
  assert.equal(write.headers.get('location'),'/toi');
  assert.match(write.headers.get('set-cookie'),/one=1/);
  for (const encoding of ['identity', 'gzip', 'br']) {
    const pub = await send(serve, '/api/v1/works', {headers:{'accept-encoding':encoding}});
    assert.equal(pub.status, 200);
    assert.equal(await pub.text(), publicBody);
    assert.equal(pub.headers.get('etag'), publicTag);
    assert.equal(pub.headers.get('cache-control'), 'private, no-cache, no-transform');
    assert.equal(pub.headers.get('content-encoding'), null);
    assert.equal(pub.headers.get('x-robots-tag'), null);
    const unchanged = await send(serve, '/api/v1/works', {
      headers:{'accept-encoding':encoding, 'if-none-match':pub.headers.get('etag')},
    });
    assert.equal(unchanged.status, 304);
    assert.equal(await unchanged.text(), '');
    assert.equal(unchanged.headers.get('etag'), pub.headers.get('etag'));
    assert.equal(unchanged.headers.get('cache-control'), pub.headers.get('cache-control'));
  }
  for (const [pathname, headers] of [
    ['/api/v1/works', {cookie:'session=one'}],
    ['/api/v1/works', {authorization:'Bearer scratch'}],
    ['/api/v1/works?issue-cookie', {}],
  ]) {
    const privateRead = await send(serve, pathname, {headers});
    assert.equal(privateRead.headers.get('cache-control'), 'no-store');
  }
  assert.equal((await serve(new Request('https://www.vink.forum//other.example/x?q=1'),env)).headers.get('location'),'https://vink.forum//other.example/x?q=1');
  assert.equal((await serve(new Request('https://preview.pages.dev/toi'),env)).status,404);
  assert.equal((await send(serve,'/',{headers:{'x-vink-edge-hop':'1'}})).status,508);
  assert.equal((await send(handler({},()=>{throw Error()}),'/')).status,502);
  const offline = handler({}, () => new Response('Origin in maintenance', {status:503}));
  const waiting = await send(offline, '/api/v1/works', {headers:{'if-none-match':publicTag}});
  assert.equal(waiting.status, 503);
  assert.equal(waiting.headers.get('cache-control'), 'no-store');
  assert.equal(calls.length,14);
});

test('registration proof round trips through the canonical HTTPS route and its alias', async () => {
  const registration = '/api/v1/auth/password/register';
  const challenge = '__Host-vink_register=fixture; Secure; HttpOnly; SameSite=Strict; Path=/';
  const expired = '__Host-vink_register=; Secure; HttpOnly; SameSite=Lax; Path=/; Max-Age=0';
  const session = '__Host-vink_session=fixture; Secure; HttpOnly; SameSite=Lax; Path=/';
  const origin = 'https://vink.forum';
  const served = handler({}, (req, options) => {
    const url = new URL(req.url);
    assert.equal(url.origin, 'https://origin-prod.vink.forum');
    assert.equal(req.headers.get('origin'), origin);
    assert.equal(options.cache, 'no-store');
    if (url.pathname === registration + '/challenges') {
      assert.equal(req.headers.get('cookie'), null);
      return new Response('{}', { status: 202, headers: { 'set-cookie': challenge } });
    }
    assert.ok([registration, '/api/v1/auth/register'].includes(url.pathname));
    if (req.headers.get('cookie') !== '__Host-vink_register=fixture') {
      return new Response('{"error":{"code":"challenge_closed"}}', { status: 409 });
    }
    const headers = new Headers();
    headers.append('set-cookie', session);
    headers.append('set-cookie', expired);
    return new Response('{}', { status: 200, headers });
  });
  const post = (path, cookie) => send(served, path, {
    method: 'POST', body: '{}', headers: cookie ? { origin, cookie } : { origin },
  });
  const proof = await post(registration + '/challenges');
  assert.equal(proof.status, 202);
  assert.deepEqual(proof.headers.getSetCookie(), [challenge]);
  assert.equal(proof.headers.get('cache-control'), 'no-store');
  for (const path of [registration, '/api/v1/auth/register']) {
    const refusal = await post(path);
    assert.equal(refusal.status, 409);
    assert.equal(refusal.headers.get('cache-control'), 'no-store');
    assert.deepEqual(refusal.headers.getSetCookie(), []);
    const accepted = await post(path, challenge.split(';')[0]);
    assert.equal(accepted.status, 200);
    assert.equal(accepted.headers.get('cache-control'), 'no-store');
    assert.deepEqual(accepted.headers.getSetCookie(), [session, expired]);
  }
});

test('retirement returns 410 for old URLs and sensitive methods without redirect', async () => {
  const {default: retired} = await import('./test-retired.mjs');
  for (const method of ['GET', 'HEAD', 'POST', 'PUT', 'DELETE']) {
    const response = retired.fetch(new Request('https://test.vink.forum/api/v1/me/profile', {method}));
    assert.equal(response.status, 410);
    assert.equal(response.headers.get('location'), null);
    assert.equal(response.headers.get('set-cookie'), null);
    if (method === 'HEAD') assert.equal(response.body, null);
  }
});

test('static standalone documents work offline while dynamic documents fail closed', async () => {
  const apiCalls = [];
  const serve = handler({ ...index, '/': {type:'text/html'} }, req => {
    apiCalls.push(new URL(req.url).pathname);
    throw Error('offline');
  }, assert.fail);
  const bindings = { ...env, ASSETS: { fetch(req) {
    assert.equal(new URL(req.url).pathname, '/');
    assert.equal([...req.headers].length, 0);
    return new Response(req.method === 'HEAD' ? null : '<head></head>SPA', {headers: {'content-type': 'text/html'}});
  } } };
  for (const path of ['/', '/desk/123', '/duong-dan-la']) {
    for (const method of ['GET', 'HEAD']) {
      const res = await send(serve, path, {method, headers: {accept: 'text/html', cookie: 'private'}}, bindings);
      assert.equal(res.status, 200);
      assert.equal(res.headers.get('cache-control'), 'no-store');
      const meta = path === '/desk/123' ? '<meta data-vink-document name="robots" content="noindex, nofollow">' : '';
      assert.equal(await res.text(), method === 'GET' ? '<head>' + meta + '</head>SPA' : '');
    }
  }
  for (const path of ['/api', '/api/v2/absent', '/health/unknown', '/pkg/not.js', '/missing.wasm', '/_v/missing']) {
    assert.equal((await send(serve, path, {headers: {accept: 'text/html'}}, bindings)).status, 404);
  }
  assert.equal((await send(serve, '/me', {method:'POST'}, bindings)).status, 405);
  assert.equal((await send(serve, '/toi', {method:'POST'}, bindings)).status, 405);
  assert.equal((await send(serve, '/me', {headers:{accept:'application/json'}}, bindings)).status, 404);
  assert.equal((await send(serve, '/me', {headers:{accept:'text/html;q=0, */*'}}, bindings)).status, 404);
  assert.equal((await send(serve, '/me', {headers:{accept:'text/html;Q=0.5'}}, bindings)).status, 200);
  assert.equal((await send(serve, '/api/v1/not-found', {}, bindings)).status, 502);
  assert.equal((await send(serve, '/health/ready', {}, bindings)).status, 502);
  assert.deepEqual(apiCalls, ['/api/v1/not-found', '/health/ready']);
  for (const path of ['/@tacgia','/tac-pham/123']) {
    const response = await send(serve,path,{headers:{accept:'text/html'}},bindings);
    assert.equal(response.status,503);
    assert.equal(response.headers.get('cache-control'),'no-store');
    assert.equal(response.headers.get('location'),null);
  }
});

test('static groups stay at their content path and precompressed variants replace zone Brotli', async () => {
  const digest = 'c'.repeat(64), font = `/_h/${digest}/fonts/literata-variable.woff2`;
  const wasm = `/_v/${rev}/pkg/vink_bg.wasm`, sha = 'd'.repeat(64);
  const inventory = {
    [font]: { sha256: 'e'.repeat(64), type: 'font/woff2', bytes: 4 },
    [wasm]: { sha256: sha, type: 'application/wasm', bytes: 9, br: { bytes: 3, sha256: 'f'.repeat(64) } },
    [`/pkg/vink_bg.wasm`]: { sha256: sha, type: 'application/wasm', bytes: 9, path: wasm, br: { bytes: 3, sha256: 'f'.repeat(64) } },
  };
  const seen = [];
  const bindings = { ASSETS: { fetch(request) {
    assert.equal(request.headers.has('accept-encoding'), false);
    seen.push(new URL(request.url).pathname);
    return new Response(new URL(request.url).pathname.endsWith('.br') ? 'br!' : 'identity');
  } } };
  const serve = handler(inventory, assert.fail, assert.fail);

  const woff = await send(serve, font, {}, bindings);
  assert.equal(woff.status, 200);
  assert.equal(woff.headers.get('cache-control'), 'public, max-age=31536000, immutable, no-transform');
  assert.equal(woff.headers.get('x-vink-asset-revision'), digest);
  assert.equal(woff.headers.get('etag'), '"' + 'e'.repeat(64) + '"');
  // A content path unknown to this Worker is never guessed from a release alias.
  assert.equal((await send(serve, `/_h/${'9'.repeat(64)}/fonts/literata-variable.woff2`, {}, bindings)).status, 404);
  // Variant storage is internal: /_z/ answers 404 even for a stored file.
  assert.equal((await send(serve, `/_z/${sha}.br`, {}, bindings)).status, 404);

  const br = await send(serve, wasm, { headers: { 'accept-encoding': 'gzip, deflate, br, zstd' } }, bindings);
  assert.equal(seen.at(-1), `/_z/${sha}.br`);
  assert.equal(br.headers.get('content-encoding'), 'br');
  assert.equal(br.headers.get('etag'), `W/"${sha}"`);
  assert.equal(br.headers.get('vary'), 'Accept-Encoding');
  assert.equal(br.headers.get('cache-control'), 'public, max-age=31536000, immutable, no-transform');
  assert.equal(await br.text(), 'br!');
  const head = await send(serve, wasm, { method: 'HEAD', headers: { 'accept-encoding': 'br' } }, bindings);
  assert.equal(head.headers.get('content-encoding'), 'br');
  assert.equal(head.body, null);
  for (const etag of [br.headers.get('etag'), `"${sha}"`]) {
    const fresh = await send(serve, wasm, { headers: { 'accept-encoding': 'br', 'if-none-match': etag } }, bindings);
    assert.equal(fresh.status, 304);
    assert.equal(fresh.headers.get('content-encoding'), null);
  }

  // Without br (or with q=0) the identity bytes go out and the zone may still gzip them.
  for (const accept of [undefined, 'gzip', 'br;q=0, gzip', 'br; q=0.0']) {
    const plain = await send(serve, wasm, { headers: accept ? { 'accept-encoding': accept } : {} }, bindings);
    assert.equal(seen.at(-1), wasm);
    assert.equal(plain.headers.get('content-encoding'), null);
    assert.equal(plain.headers.get('cache-control'), 'public, max-age=31536000, immutable');
    assert.equal(plain.headers.get('etag'), `"${sha}"`);
    assert.equal(await plain.text(), 'identity');
  }
  // The bootstrap alias revalidates and shares the variant of the bytes it points at.
  const alias = await send(serve, '/pkg/vink_bg.wasm', { headers: { 'accept-encoding': 'br' } }, bindings);
  assert.equal(seen.at(-1), `/_z/${sha}.br`);
  assert.equal(alias.headers.get('cache-control'), 'no-cache, no-transform');
  assert.equal(alias.headers.get('content-encoding'), 'br');
});

test('reserved asset spaces never become documents', async () => {
  const { spaRoute } = await import('./worker.mjs');
  for (const path of ['/_h/x', '/_z', '/_z/a.br', '/_h']) assert.equal(spaRoute(path, 'GET', 'text/html'), 'missing');
});

test('Product API request scopes reach the App without trusting internal headers', async () => {
  const writes = [
    ['/api/v1/me/saved-works/work?expected_generation=1', 'PUT', 'X-Vink-Expected-Principal'],
    ['/api/v1/me/collections/collection/commands', 'POST', 'X-Vink-Expected-Principal'],
    ['/api/v1/me/following-feed?around=work', 'GET', 'X-Vink-Feed-Return-Scope'],
  ];
  for (const [path, method, scope] of writes) {
    let forwarded;
    const serve = handler({}, request => {
      forwarded = request;
      return new Response(null, {status:204});
    });
    const response = await send(serve, path, {method, headers:{
      [scope]: 'product-scope', 'X-Vink-Principal': 'untrusted-principal',
      'X-Vink-Origin-Key': 'untrusted-key', 'X-Vink-Client-IP': 'untrusted-ip',
    }});
    assert.equal(response.status, 204);
    assert.equal(forwarded.headers.get(scope), 'product-scope', path);
    assert.equal(forwarded.headers.get('X-Vink-Principal'), null);
    assert.equal(forwarded.headers.get('X-Vink-Origin-Key'), env.ORIGIN_KEY);
    assert.equal(forwarded.headers.get('X-Vink-Client-IP'), '192.0.2.2');
  }
});

test('crawler documents reach App with either package and private headers stay on their routes', async () => {
  for (const standalone of [false, true]) {
    const html = () => new Response('<head></head>Web', {headers: {'content-type': 'text/html'}});
    const serve = handler(standalone ? {...index, '/': {}} : index, req => {
      const path = new URL(req.url).pathname;
      if (path.endsWith('.xml') || path === '/robots.txt') {
        return new Response(req.method === 'HEAD' ? null : path, {headers: {
          'content-type': path.endsWith('.xml') ? 'application/xml' : 'text/plain',
        }});
      }
      return html();
    });
    const bindings = {...env, ASSETS: {fetch: html}};
    for (const path of ['/robots.txt', '/sitemap.xml', ...['works', 'profiles', 'tags', 'collections', 'sketches'].map(s => '/sitemap-' + s + '.xml')]) {
      for (const method of ['GET', 'HEAD']) {
        const response = await send(serve, path, {method}, bindings);
        assert.equal(response.status, 200);
        assert.equal(response.headers.get('cache-control'), 'no-store');
        assert.equal(response.headers.get('content-type'), path.endsWith('.xml') ? 'application/xml' : 'text/plain');
        assert.equal(await response.text(), method === 'HEAD' ? '' : path);
      }
      for (const host of ['admin.vink.forum', 'test.vink.forum', 'preview.pages.dev']) {
        const response = await serve(new Request('https://' + host + path), bindings);
        assert.equal(response.status, 404);
        assert.match(response.headers.get('x-robots-tag'), /noindex/);
      }
    }
    for (const path of ['/desk/edit', '/me', '/settings/privacy', '/notifications', '/@abc/da-luu', '/?mode=following', '/?mode=ranking&mode=following', '/notifications/works/123/endorsers/abc', '/']) {
      const response = await send(serve, path, {headers: {accept: 'text/html'}}, bindings);
      assert.equal(response.headers.get('x-robots-tag'),
        ['/'].includes(path) ? null : 'noindex, nofollow', path);
      if (standalone && path !== '/') assert.match(await response.text(), /name="robots" content="noindex, nofollow"/);
    }
  }
});

test('shared canonical URL fixture matches Worker GET/HEAD 301, POST refusal and private headers', async () => {
  const fixture = JSON.parse(readFileSync(new URL('../../../docs/architecture/canonical-urls-fixtures.json', import.meta.url), 'utf8'));
  const splitRaw = raw => {
    const noHash = raw.split('#')[0];
    const q = noHash.indexOf('?');
    return q === -1 ? [noHash, ''] : [noHash.slice(0, q), noHash.slice(q)];
  };

  for (const entry of fixture.static_redirects) {
    const [path, search] = splitRaw(entry.input);
    assert.equal(resolveStaticRedirect(path, search), entry.location, `raw ${entry.id}`);
    const [destPath, destSearch] = splitRaw(entry.location);
    assert.equal(resolveStaticRedirect(destPath, destSearch), null, `no loop on ${entry.id}`);
  }
  for (const raw of fixture.no_static_redirect) {
    const [path, search] = splitRaw(raw);
    assert.equal(resolveStaticRedirect(path, search), null, `must not redirect ${raw}`);
  }
  for (const entry of fixture.private_documents) {
    assert.equal(privateDocument(new URL(entry.url, 'https://vink.forum')), entry.private, entry.url);
  }

  for (const standalone of [false, true]) {
    const html = () => new Response('<head></head>Web', { headers: { 'content-type': 'text/html' } });
    const originCalls = [];
    const serve = handler(standalone ? { ...index, '/': {} } : index, req => {
      originCalls.push(new URL(req.url).pathname);
      if (req.method === 'POST') return new Response('Method not allowed', { status: 405 });
      if (new URL(req.url).pathname === '/@an-nhien/da-luu') return new Response(null, {status: 404});
      return html();
    }, assert.fail);
    const bindings = { ...env, ASSETS: { fetch: html } };

    for (const entry of fixture.static_redirects) {
      for (const method of ['GET', 'HEAD']) {
        // Raw GET/HEAD without Accept: text/html must still return 301 in one hop.
        const response = await send(serve, entry.input, { method }, bindings);
        assert.equal(response.status, entry.status, `${standalone ? 'spa' : 'ssr'} ${method} ${entry.input}`);
        assert.equal(response.headers.get('location'), entry.location, `${entry.id}`);
        assert.equal(response.headers.get('cache-control'), 'no-store', `${entry.id}`);
        assert.equal(response.headers.get('x-robots-tag'), 'noindex, nofollow', `${entry.id}`);
        assert.equal(await response.text(), '', `${method} 301 has empty body`);
      }
      const post = await send(serve, entry.input, { method: 'POST' }, bindings);
      assert.equal(post.status, 405, `POST ${entry.input} must not redirect`);
      assert.equal(post.headers.get('location'), null, `POST ${entry.input} has no Location`);
    }

    // /@handle/da-luu must never 301 at the edge (session-dependent owner verification).
    for (const method of ['GET', 'HEAD']) {
      const saved = await send(serve, '/@an-nhien/da-luu', { method, headers: { accept: 'text/html' } }, bindings);
      assert.equal(saved.status, 404);
      if (standalone && method === 'GET') assert.match(await saved.text(), /name="robots" content="noindex, nofollow"/);
      assert.equal(saved.headers.get('location'), null);
      assert.equal(saved.headers.get('x-robots-tag'), 'noindex, nofollow');
      assert.equal(saved.headers.get('cache-control'), 'no-store');
    }

    // Scheme/host canonicalization merges with legacy static redirect in a single hop.
    const wwwLegacy = await serve(new Request('https://www.vink.forum/toi/dia-chi', { headers: { 'cf-connecting-ip': '192.0.2.2' } }), bindings);
    assert.equal(wwwLegacy.status, 301);
    assert.equal(wwwLegacy.headers.get('location'), 'https://vink.forum/me/edit#dia-chi-tac-gia');
    assert.equal(wwwLegacy.headers.get('x-robots-tag'), 'noindex, nofollow');
    assert.equal(wwwLegacy.headers.get('cache-control'), 'no-store');

    const httpLegacy = await serve(new Request('http://vink.forum/ban-viet/bo-suu-tap', { headers: { 'cf-connecting-ip': '192.0.2.2' } }), bindings);
    assert.equal(httpLegacy.status, 301);
    const upgrade = await serve(new Request('http://vink.forum/me'), bindings);
    assert.equal(upgrade.status, 308);
    assert.equal(httpLegacy.headers.get('location'), 'https://vink.forum/desk/collections');
    assert.equal(httpLegacy.headers.get('x-robots-tag'), 'noindex, nofollow');
    assert.equal(httpLegacy.headers.get('cache-control'), 'no-store');
  }
});

test('document probe combines host and path, omits credentials and rejects external destinations', async () => {
  const fixture = JSON.parse(readFileSync(new URL('../../../docs/architecture/canonical-urls-fixtures.json', import.meta.url)));
  const bindings = {...env, ASSETS: {fetch: () => new Response('<head></head><body></body>', {headers:{'content-type':'text/html'}})}};
  for (const {input,filtered} of fixture.sketch_indexes) {
    for (const method of ['GET','HEAD']) {
      const serve = handler({'/':{}}, req => {
        assert.equal(req.method,'HEAD');
        assert.equal(new URL(req.url).search, new URL('https://vink.forum'+input).search);
        return new Response(null,{headers:{'x-vink-public-path':'/sketches'}});
      });
      const res = await serve(new Request('https://vink.forum'+input, {method, headers:{'CF-Connecting-IP':'192.0.2.1'}}),bindings);
      assert.equal(res.status,200);
      assert.equal(res.headers.get('cache-control'),'no-store');
      assert.equal(res.headers.has('x-robots-tag'),filtered);
      const html=await res.text();
      if(method==='HEAD') assert.equal(html,'');
      else {
        assert.ok(html.includes('rel="canonical" href="https://vink.forum/sketches"'));
        assert.ok(html.includes('<title>Nét — Vink</title>'));
        assert.equal(html.includes('name="robots"'),filtered);
      }
    }
  }
  for (const {input,location} of [...fixture.reader_documents, ...fixture.sketch_documents]) {
    for (const host of ['vink.forum','www.vink.forum']) for (const method of ['GET','HEAD']) {
      let calls = 0;
      const serve = handler({'/':{}}, req => {
        calls++;
        assert.equal(req.method,'HEAD');
        assert.equal(req.headers.get('x-vink-document'),'1');
        assert.equal(req.headers.get('cookie'),null);
        assert.equal(req.headers.get('authorization'),null);
        return new Response(null,location ? {status:301, headers:{location}} : {headers:{'x-vink-public-path':input}});
      });
      const res = await serve(new Request('https://' + host + input, {method, headers:{
        cookie:'private',authorization:'private','CF-Connecting-IP':'192.0.2.1'
      }}),bindings);
      assert.equal(calls,1);
      const target = host === 'vink.forum' ? location : 'https://vink.forum' + (location || input);
      assert.equal(res.status,target ? 301 : 200);
      assert.equal(res.headers.get('location'),target);
      assert.equal(res.headers.get('cache-control'),'no-store');
      const html=await res.text();
      if (method==='HEAD' || target) assert.equal(html,'');
      else {
        assert.equal(html.match(/rel="canonical"/g).length,1);
        assert.ok(html.includes('property="og:url" content="https://vink.forum'+input+'"'));
      }
    }
  }
  const path = fixture.reader_documents[0].input;
  for (const location of ['//other.example','https://other.example','/w/abc/..','/@a/%2f%2fother.example']) {
    const serve=handler({'/':{}},()=>new Response(null,{status:301,headers:{location}}));
    const res=await send(serve,path,{},bindings);
    assert.equal(res.status,503);
    assert.equal(res.headers.get('location'),null);
  }
  for (const status of [200,403,404,410,503]) {
    const serve=handler({'/':{}},()=>new Response(null,{status}));
    const res=await send(serve,path,{},bindings);
    assert.equal(res.status,status);
    assert.equal(res.headers.get('location'),null);
    assert.match(res.headers.get('x-robots-tag'),/noindex/);
    assert.doesNotMatch(await res.text(),/canonical|og:url|mau-mua/);
  }
});

test('public document normalization never redirects foreign hosts, API calls or writes', async () => {
  let probes = 0;
  const serve = handler({'/':{}}, () => { probes++; throw Error('unexpected origin request'); });
  const path = '/w/33333333-3333-4333-8333-333333333333';
  for (const [host, route, method, status] of [
    ['https://foreign.example', path, 'GET', 404],
    ['https://www.vink.forum', '/api/v1/works', 'GET', 404],
    ['http://vink.forum', '/api/v1/works', 'HEAD', 404],
    ['https://www.vink.forum', path, 'POST', 405],
    ['https://vink.forum', path, 'POST', 405],
  ]) {
    const response = await serve(new Request(host + route, {method, headers:{'CF-Connecting-IP':'192.0.2.1'}}), env);
    assert.equal(response.status, status);
    assert.equal(response.headers.get('location'), null);
  }
  assert.equal(probes, 0);
});

const testRelease = {origin: 'https://test.vink.forum', assets: [], origin_assets: [], asset_digest: 'a'.repeat(64)};

for (const [mode, host, worker] of [
  ['test', 'preview.pages.dev', testHandler(testRelease, originFetch)],
  ['production', 'vink.forum', handler({'/': {}}, originFetch)],
]) {
  test(`Google redirects, refusals and proxy errors stay private (${mode})`, async () => {
    for (const [method, suffix, status, headers = {}, bindings = env] of [
      ['GET', '/callback?state=fixture&code=fixture', 303],
      ['GET', '/callback?state=fixture&code=fixture', 508, {'x-vink-edge-hop': '1'}],
      ...(mode === 'production' ? [['GET', '/callback?state=fixture&code=fixture', 503, {}, {}]] : []),
      ['POST', '/start', 403],
      ['POST', '/link/complete', 503],
      ['DELETE', '', 502],
      ['GET', '/callback?error=fixture&state=fixture', 502],
    ]) {
      const url = 'https://' + host + '/api/v1/auth/google' + suffix;
      const request = new Request(url, {method, headers: {'cf-connecting-ip': '192.0.2.2', ...headers}});
      const res = await worker(request, bindings);
      assert.equal(res.status, status);
      assert.equal(res.headers.get('cache-control'), 'no-store');
      assert.equal(res.headers.get('referrer-policy'), 'no-referrer');
      assert.equal(res.headers.get('location'), status === 303 ? '/me?google=confirm' : null);
      assert.doesNotMatch(await res.text(), /fixture/);
    }
  });
}

function originFetch(request, options) {
  assert.equal(request.redirect, 'manual');
  assert.equal(options.cache, 'no-store');
  const url = new URL(request.url);
  if (request.method === 'DELETE' || url.searchParams.has('error')) throw Error('fixture');
  if (url.pathname.endsWith('/callback')) {
    assert.equal(url.searchParams.get('code'), 'fixture');
    return new Response(null, {status: 303, headers: {
      location: '/me?google=confirm', 'cache-control': 'public, max-age=60', 'referrer-policy': 'origin',
    }});
  }
  return new Response(null, {status: url.pathname.endsWith('/start') ? 403 : 503});
}
