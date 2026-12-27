// Loopback-only qualification host for Vink Admin (verify web). It serves the built package
// from `target/admin/site` like the planned admin.vink.forum origin: SPA routes fall back to
// index.html, assets are exact files, `/api/v1/staff/*` is proxied to the App with the browser's
// Origin unchanged, and every answer carries the security headers prepared for production.
import { createServer, request } from 'node:http';
import { createReadStream, statSync } from 'node:fs';
import { join, normalize, extname } from 'node:path';

const [site, port, apiPort] = process.argv.slice(2);
const types = {
  '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.css': 'text/css',
  '.wasm': 'application/wasm', '.svg': 'image/svg+xml', '.woff2': 'font/woff2', '.json': 'application/json',
  '.txt': 'text/plain; charset=utf-8', '.webp': 'image/webp',
};
const security = {
  'content-security-policy': "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; " +
    "style-src 'self'; font-src 'self'; img-src 'self' data:; connect-src 'self'; " +
    "base-uri 'none'; form-action 'self'; frame-ancestors 'none'",
  'x-content-type-options': 'nosniff',
  'referrer-policy': 'no-referrer',
  'x-frame-options': 'DENY',
  'x-robots-tag': 'noindex, nofollow',
};
const asset = path => {
  const file = normalize(join(site, path));
  if (!file.startsWith(normalize(site) + '/')) return null;
  try { return statSync(file).isFile() ? file : null; } catch { return null; }
};
createServer((req, res) => {
  if (req.headers.host !== 'localhost:' + port) { res.writeHead(400).end(); return; }
  res.setHeader('x-robots-tag', security['x-robots-tag']);
  res.setHeader('cache-control', 'no-store');
  if (req.url.startsWith('/api/v1/staff/')) {
    const upstream = request({ hostname: '127.0.0.1', port: apiPort, path: req.url,
      method: req.method, headers: req.headers }, reply => {
      res.writeHead(reply.statusCode, {...reply.headers,
        'x-robots-tag': security['x-robots-tag'], 'cache-control': 'no-store'});
      reply.on('error', () => res.destroy()).pipe(res);
    });
    upstream.on('error', () => res.headersSent ? res.destroy() : res.writeHead(502).end());
    res.on('close', () => upstream.destroy());
    req.pipe(upstream);
    return;
  }
  for (const [name, value] of Object.entries(security)) res.setHeader(name, value);
  if (req.method !== 'GET' && req.method !== 'HEAD') { res.writeHead(405).end(); return; }
  const [path, query = ''] = req.url.split(/\?(.*)/s);
  if (path.startsWith('/api/')) { res.writeHead(404).end(); return; }
  const target = staffLocation(path, query);
  if (target) { res.writeHead(301, { location: target }).end(); return; }
  // Files have an extension; every other path is an app route served by index.html.
  const file = extname(path) ? asset(path) : asset('/index.html');
  if (!file || path.endsWith('-manifest.json')) { res.writeHead(404).end(); return; }
  res.setHeader('content-type', types[extname(file)] ?? 'application/octet-stream');
  if (req.method === 'HEAD') { res.writeHead(200).end(); return; }
  createReadStream(file).on('error', () => res.destroy()).pipe(res);
}).listen(Number(port), '127.0.0.1');

// Match the raw request target before URL resolution can collapse dot segments.
// Never derive a destination from the authority, a query value or a decoded path.
const pages = new Map([
  ['/thanh-vien', '/members'], ['/kiem-duyet', '/moderation'], ['/phan-hoi', '/feedback'],
  ['/he-thong', '/system'], ['/he-thong/nhat-ky', '/system/audit-log'],
  ['/he-thong/thong-ke', '/system/analytics'],
]);
const details = new Map([
  ['/thanh-vien', '/members'], ['/kiem-duyet/ca', '/moderation/cases'],
  ['/kiem-duyet/tac-pham', '/moderation/works'], ['/kiem-duyet/phan-doi', '/moderation/appeals'],
  ['/kiem-duyet/nhan-xet', '/moderation/comments'], ['/phan-hoi/tai-khoan', '/feedback/accounts'],
  ['/phan-hoi/bao-cao', '/feedback/escalated'],
]);
function staffLocation(path, query) {
  const source = path.replace(/\/$/, '');
  let target = pages.get(source);
  if (!target) {
    const match = /^(.*)\/([\da-fA-F]{8}-(?:[\da-fA-F]{4}-){3}[\da-fA-F]{12})(\/ghe-cuoi)?$/.exec(source);
    if (!match) return;
    const [, prefix, id, seat] = match;
    if (!details.has(prefix) || (seat && prefix !== '/thanh-vien')) return;
    target = details.get(prefix) + '/' + id + (seat ? '/last-seat' : '');
  }
  const params = new URLSearchParams(query);
  const keep = new URLSearchParams();
  for (const key of ['q', 'cursor']) {
    const values = params.getAll(key);
    if (values.length === 1 && values[0] && !/[\x00-\x1f\x7f\ufffd]/.test(values[0])) {
      keep.set(key, values[0]);
    }
  }
  return target + (keep.size ? '?' + keep : '');
}
