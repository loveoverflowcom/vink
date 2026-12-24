// Test host of the image preparer (#1218): the real bundles behind the Edge's CSP, in a real browser.
// No App, database or Leptos. editor-images-smoke.mjs covers the Editor that calls it (#1219).

import { execFileSync, spawn } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { homedir, tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../../../', import.meta.url));
const editor = join(root, 'apps/vink-web/editor');
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/** Faults are prepended to the worker script; the shipped sources have no test hook. */
const AFTER_PROBE = (body) => `{ const real = self.createImageBitmap; let calls = 0;
  self.createImageBitmap = (...args) => (++calls === 1 ? real(...args) : (() => { ${body} })()); }`;
const COUNT = `const probe = new BroadcastChannel('image-probe'); let live = 0, peak = 0, decodes = 0, encodes = 0;
  const report = () => probe.postMessage({ live, peak, decodes, encodes });
  { const real = self.createImageBitmap, close = ImageBitmap.prototype.close;
    self.createImageBitmap = async (...args) => {
      const bitmap = await real(...args); peak = Math.max(peak, ++live); decodes++; report(); return bitmap; };
    ImageBitmap.prototype.close = function () { if (this.width) { live--; report(); } close.call(this); }; }
  { const real = OffscreenCanvas.prototype.convertToBlob;
    OffscreenCanvas.prototype.convertToBlob = function (options) { encodes++; return real.call(this, options); }; }
  probe.addEventListener('message', ({ data }) => { if (data === 'ping') report(); });`;
const FAULTS = {
  counted: COUNT,
  // Holds every decode after the capability probe until the page answers.
  gated: `${COUNT} { const real = self.createImageBitmap; let calls = 0;
    self.createImageBitmap = async (...args) => { const bitmap = await real(...args);
      if (++calls > 1) await new Promise((open) => probe.addEventListener('message', ({ data }) => data === 'open' && open()));
      return bitmap; }; }`,
  'no-canvas': 'delete self.OffscreenCanvas;',
  'no-context': 'OffscreenCanvas.prototype.getContext = () => null;',
  'context-lost': `{ const real = OffscreenCanvas.prototype.getContext;
    OffscreenCanvas.prototype.getContext = function (...args) { return this.width === 16 ? real.apply(this, args) : null; }; }`,
  // What Safari answers: PNG bytes for a WebP request.
  'no-webp': `{ const real = OffscreenCanvas.prototype.convertToBlob;
    OffscreenCanvas.prototype.convertToBlob = function (options) {
      return real.call(this, options.type === 'image/webp' ? { type: 'image/png' } : options); }; }`,
  // What a privacy mode answers: a valid picture of something else.
  noise: `{ const real = OffscreenCanvas.prototype.convertToBlob;
    OffscreenCanvas.prototype.convertToBlob = function (options) {
      const context = this.getContext('2d'); context.fillStyle = 'white'; context.fillRect(0, 0, this.width, this.height);
      return real.call(this, options); }; }`,
  'decode-memory': AFTER_PROBE(`return Promise.reject(new RangeError('Array buffer allocation failed'));`),
  'decode-fails': AFTER_PROBE(`return Promise.reject(new DOMException('cannot decode', 'InvalidStateError'));`),
  'decode-hangs': AFTER_PROBE('return new Promise(() => {});'),
  'encode-fails': `{ const real = OffscreenCanvas.prototype.convertToBlob;
    OffscreenCanvas.prototype.convertToBlob = function (options) {
      return this.width === 16 ? real.call(this, options) : Promise.reject(new DOMException('no memory', 'EncodingError')); }; }`,
  crash: `throw new Error('worker did not start');`,
  missing: null,
};

/** The one policy the Edge sends with product documents, read from its source. */
export function edgePolicy() {
  const source = readFileSync(join(root, 'infra/cloudflare/production/worker.mjs'), 'utf8');
  const policies = new Set([...source.matchAll(/"content-security-policy": "([^"]+)"/g)].map((match) => match[1]));
  if (policies.size !== 1) throw new Error(`expected one product CSP on the Edge, found ${[...policies]}`);
  return [...policies][0];
}

async function bundles() {
  const { build } = createRequire(join(editor, 'package.json'))('esbuild');
  const bundle = async (entry, format) => {
    const { outputFiles, metafile } = await build({
      absWorkingDir: editor, entryPoints: [entry], bundle: true, format, minify: true, target: 'es2022',
      write: false, metafile: true, logLevel: 'error',
    });
    return { code: outputFiles[0].text, inputs: Object.keys(metafile.inputs) };
  };
  const [editorJs, prepare, worker] = await Promise.all([
    bundle('src/editor.ts', 'esm'), bundle('src/images/prepare.ts', 'esm'), bundle('src/images/worker.ts', 'iife'),
  ]);
  return { editor: editorJs, prepare, worker };
}

export function corpus() {
  const lines = readFileSync(join(root, 'services/vink-media/fixtures/image-corpus.txt'), 'utf8').split('\n');
  return new Map(lines.filter((line) => line && !line.startsWith('#')).map((line) => {
    const [name, data] = line.split(' ');
    return [name, Buffer.from(data, 'base64')];
  }));
}

/**
 * Safari on the iOS Simulator has no protocol to drive it from here, so the page asks for its work:
 * each POST carries the last answer and is held until the next expression. An empty body is a page
 * that has just loaded.
 */
export const AGENT = `(async () => { let last = ''; for (;;) {
  const code = await (await fetch('/agent', { method: 'POST', body: last })).text();
  try { last = JSON.stringify({ value: await (0, eval)(code) }); }
  catch (error) { last = JSON.stringify({ error: String(error) + ' ' + error?.stack }); } } })()`;

export function remotePage() {
  let idle, answered, loaded = () => {};
  const within = (promise, what) => {
    let timer;
    const late = new Promise((_, reject) => { timer = setTimeout(() => reject(new Error(`${what}: no answer within 90 s`)), 90_000); });
    return Promise.race([promise, late]).finally(() => clearTimeout(timer));
  };
  return {
    async take(request, response) {
      let body = '';
      for await (const chunk of request) body += chunk;
      idle = response;
      if (body) answered?.(JSON.parse(body));
      else loaded();
    },
    /** Resolves when the page that `open` brings up asks for work. */
    async load(open) {
      const ready = new Promise((resolve) => { loaded = resolve; });
      await open();
      await within(ready, 'page load');
    },
    async evaluate(expression) {
      const answer = new Promise((resolve) => { answered = resolve; });
      idle.writeHead(200, { 'content-type': 'text/plain; charset=utf-8', 'cache-control': 'no-store' }).end(expression);
      const { value, error } = await within(answer, 'page');
      if (error) throw new Error(error);
      return value;
    },
  };
}

/** CSR serves the bundles under a revision, the legacy host under /pkg. */
export const LAYOUTS = { csr: `/_v/${'a'.repeat(40)}/pkg/`, legacy: '/pkg/' };

export async function startHost(files = new Map(), page = '') {
  const built = await bundles();
  const policy = edgePolicy();
  const requests = [];
  const remote = remotePage();
  const server = createServer((request, response) => {
    const { pathname, search } = new URL(request.url, 'http://host');
    if (pathname === '/agent') return void remote.take(request, response);
    requests.push(`${request.method} ${pathname}`);
    const send = (type, body) => {
      response.writeHead(200, { 'content-type': type, 'content-security-policy': policy, 'cache-control': 'no-store', 'x-content-type-options': 'nosniff' });
      response.end(body);
    };
    if (pathname === '/') return send('text/html; charset=utf-8', `<!doctype html><html lang="vi"><title>ảnh</title><input type="file">${page}${search === '?agent' ? `<script>${AGENT}</script>` : ''}`);
    if (pathname.startsWith('/files/')) {
      const file = files.get(decodeURIComponent(pathname.slice(7)));
      if (file) return send('application/octet-stream', file);
    }
    const [, fault = '', name] = pathname.match(/^\/(?:fault\/([\w-]+)\/|_v\/a{40}\/)?pkg\/([\w-]+\.js)$/) ?? [];
    const prelude = fault ? FAULTS[fault] : '';
    if (name === 'vink-editor.js') return send('text/javascript', built.editor.code);
    if (name === 'image-prepare.js') return send('text/javascript', built.prepare.code);
    if (name === 'vink-image-worker.js' && typeof prelude === 'string') {
      return send('text/javascript', `${prelude}\n${built.worker.code}`);
    }
    response.writeHead(404).end();
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  return { url: `http://127.0.0.1:${server.address().port}/`, requests, built, remote, close: () => { server.close(); server.closeAllConnections(); } };
}

/** One JSON-over-WebSocket client for both protocols: CDP (Chrome) and WebDriver BiDi (Firefox). */
async function connect(url) {
  const socket = new WebSocket(url);
  await new Promise((resolve, reject) => {
    socket.onopen = resolve;
    socket.onerror = () => reject(new Error(`cannot open ${url}`));
  });
  const pending = new Map();
  let last = 0;
  socket.onmessage = ({ data }) => {
    const message = JSON.parse(data);
    const settle = pending.get(message.id);
    pending.delete(message.id);
    settle?.(message);
  };
  return (method, params = {}, sessionId) => new Promise((resolve, reject) => {
    const id = ++last;
    const timer = setTimeout(() => reject(new Error(`${method}: no answer within 60 s`)), 60_000);
    pending.set(id, (message) => {
      clearTimeout(timer);
      if (message.error) reject(new Error(`${method}: ${message.message ?? message.error.message}`));
      else resolve(message.result);
    });
    socket.send(JSON.stringify({ id, method, params, sessionId }));
  });
}

const callIn = (evaluate) => async (fn, ...args) => {
  const json = await evaluate(`(async () => JSON.stringify(await (${fn})(...${JSON.stringify(args)})))()`);
  return json === undefined ? undefined : JSON.parse(json);
};

/** Safari on the simulator `VINK_IOS_DEVICE` (default: the booted one). Its page must run AGENT. */
export function openSimulator(remote) {
  const device = process.env.VINK_IOS_DEVICE ?? 'booted';
  const simctl = (...args) => execFileSync('xcrun', ['simctl', ...args], { encoding: 'utf8' });
  const { devices } = JSON.parse(simctl('list', 'devices', 'booted', '--json'));
  const [found] = Object.entries(devices).flatMap(([runtime, list]) => list
    .filter(({ udid }) => device === 'booted' || udid === device).map(({ name }) => `${name}, ${runtime.split('.').at(-1)}`));
  if (!found) throw new Error('no booted iOS simulator: xcrun simctl boot <device>');
  return {
    kind: 'ios', version: `Safari on ${found} simulator`, evaluate: remote.evaluate, call: callIn(remote.evaluate),
    goto: (url) => remote.load(() => simctl('openurl', device, url)),
    async close() {},
  };
}

/** `kind` is chrome, firefox or ios. `call(fn, ...args)` runs a function in the page and returns its JSON value. */
export async function openBrowser(kind, { prefs = {}, flags = [], host } = {}) {
  if (kind === 'ios') {
    const simulator = openSimulator(host.remote);
    return { ...simulator, goto: (url) => simulator.goto(`${url}?agent`) };
  }
  const firefox = kind === 'firefox';
  // A snap-packaged Firefox only sees its own folder.
  const parent = firefox && process.platform === 'linux' ? join(homedir(), 'snap/firefox/common') : tmpdir();
  const profile = mkdtempSync(join(parent, 'vink-image-'));
  const binary = firefox ? process.env.VINK_FIREFOX ?? 'firefox' : process.env.VINK_CHROME ?? 'google-chrome';
  const args = firefox
    ? ['--headless', '--no-remote', '--profile', profile, '--remote-debugging-port', '0', 'about:blank']
    : ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profile}`, '--no-first-run',
      '--disable-extensions', '--disable-gpu', '--window-size=1280,900', '--lang=vi-VN', ...flags, 'about:blank'];
  if (firefox) {
    writeFileSync(join(profile, 'user.js'),
      Object.entries(prefs).map(([name, value]) => `user_pref(${JSON.stringify(name)}, ${JSON.stringify(value)});\n`).join(''));
  }
  const child = spawn(binary, args, { stdio: ['ignore', 'ignore', 'pipe'] });
  let output = '';
  child.stderr.on('data', (chunk) => (output += chunk));
  let endpoint;
  for (let i = 0; i < 300 && !endpoint; i++) {
    endpoint = output.match(/(?:DevTools|WebDriver BiDi) listening on (ws:\S+)/)?.[1];
    await sleep(100);
  }
  if (!endpoint) throw new Error(`${kind} did not open its remote port: ${output}`);
  const send = await connect(firefox ? `${endpoint}/session` : endpoint);
  let evaluate;
  let session;
  if (firefox) {
    await send('session.new', { capabilities: {} });
    const context = (await send('browsingContext.getTree')).contexts[0].context;
    evaluate = async (expression) => {
      const { type, result, exceptionDetails } = await send('script.evaluate',
        { expression, awaitPromise: true, target: { context } });
      if (type === 'exception') throw new Error(exceptionDetails.text);
      return result.value;
    };
    session = { goto: (url) => send('browsingContext.navigate', { context, url, wait: 'complete' }) };
  } else {
    const { targetId } = await send('Target.createTarget', { url: 'about:blank' });
    const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true });
    const page = (method, params) => send(method, params, sessionId);
    await page('Page.enable');
    evaluate = async (expression) => {
      const { result, exceptionDetails } = await page('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
      if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
      return result.value;
    };
    session = {
      send: page, browser: send,
      async goto(url) {
        await page('Page.navigate', { url });
        while (!(await evaluate(`location.href === ${JSON.stringify(url)} && document.readyState === 'complete'`))) await sleep(20);
      },
    };
  }
  return {
    kind, ...session,
    version: firefox ? 'Firefox' : (await send('Browser.getVersion')).product,
    call: callIn(evaluate),
    async close() {
      // Asked over the protocol: a snap-confined Firefox refuses signals from outside.
      const exited = new Promise((resolve) => child.once('exit', resolve));
      await send(firefox ? 'browser.close' : 'Browser.close').catch(() => child.kill());
      await exited;
      rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
    },
  };
}
