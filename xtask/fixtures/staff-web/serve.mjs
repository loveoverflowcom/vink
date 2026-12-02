// Loopback-only browser qualification host. The App receives the browser Origin unchanged.
import { createServer, request } from 'node:http';
import { createReadStream } from 'node:fs';
import { join } from 'node:path';

const [site, port, apiPort] = process.argv.slice(2);
const assets = new Map([
  ['/', ['index.html', 'text/html; charset=utf-8']],
  ['/staff-fixture.js', ['staff-fixture.js', 'text/javascript']],
  ['/staff-fixture.css', ['staff-fixture.css', 'text/css']],
  ['/staff-fixture_bg.wasm', ['staff-fixture_bg.wasm', 'application/wasm']],
]);
createServer((req, res) => {
  res.setHeader('cache-control', 'no-store');
  if (req.headers.host !== 'localhost:' + port) {
    res.writeHead(400).end(); return;
  }
  if (req.url.startsWith('/api/v1/staff/')) {
    const upstream = request({ hostname: '127.0.0.1', port: apiPort, path: req.url,
      method: req.method, headers: req.headers }, reply => {
      res.writeHead(reply.statusCode, reply.headers);
      reply.on('error', () => res.destroy()).pipe(res);
    });
    upstream.on('error', () => res.headersSent ? res.destroy() : res.writeHead(502).end());
    res.on('close', () => upstream.destroy());
    req.pipe(upstream);
    return;
  }
  const asset = assets.get(req.url);
  if (!asset || req.method !== 'GET') { res.writeHead(404).end(); return; }
  res.setHeader('content-type', asset[1]);
  createReadStream(join(site, asset[0])).on('error', () => res.destroy()).pipe(res);
}).listen(Number(port), '127.0.0.1');
