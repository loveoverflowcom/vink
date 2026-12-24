// AC-03 of #1223, on demand: the picture journey in Safari on a booted iOS simulator, against a
// running App that takes pictures (VINK_MEDIA_UPLOADS=enabled, fixture author):
//   node apps/vink-web/e2e/image-safari.mjs http://127.0.0.1:PORT OUT_DIR
// WebKit has no protocol to drive it from here. A proxy adds the agent script to each page and
// passes everything else to the App unchanged, so the pages, the codec and the layout are Safari's.
// Input is scripted: no on-screen keyboard, no finger, no VoiceOver, no real device.
import { execFileSync } from 'node:child_process';
import { mkdirSync } from 'node:fs';
import { createServer, request as forward } from 'node:http';
import { join } from 'node:path';
import { CM, PICTURES, READY, ids } from './editor-images-smoke.mjs';
import { AGENT, openSimulator, remotePage } from './image-prepare-host.mjs';

const [base, out] = process.argv.slice(2);
mkdirSync(out, { recursive: true });
const app = new URL(base), remote = remotePage(), sent = [];
const proxy = createServer((request, response) => {
  if (request.url === '/agent') return void remote.take(request, response);
  const headers = { ...request.headers, host: app.host, 'accept-encoding': 'identity' };
  if (headers.origin) headers.origin = app.origin;
  if (headers.referer) headers.referer = headers.referer.replace(/^http:\/\/[^/]+/, app.origin);
  if (request.method === 'PUT' && request.url.endsWith('/content')) sent.push(`${headers['content-type']} ${headers['content-length']}`);
  request.pipe(forward({ host: app.hostname, port: app.port, method: request.method, path: request.url, headers }, (answer) => {
    if (!answer.headers['content-type']?.startsWith('text/html')) {
      response.writeHead(answer.statusCode, answer.headers);
      return void answer.pipe(response);
    }
    const parts = [];
    answer.on('data', (part) => parts.push(part)).on('end', () => {
      const { 'content-length': _, ...kept } = answer.headers;
      response.writeHead(answer.statusCode, kept).end(Buffer.concat(parts).toString('utf8').replace('</body>', `<script>${AGENT}</script></body>`));
    });
  }).on('error', () => response.destroy()));
});
await new Promise((done) => proxy.listen(0, '127.0.0.1', done));
const origin = `http://127.0.0.1:${proxy.address().port}`;
const page = openSimulator(remote);
const failures = [];
const check = (ok, words) => { console.log(`  ${ok ? 'ok ' : 'FAIL'}  ${words}`); if (!ok) failures.push(words); };
const shoot = (name) => execFileSync('xcrun', ['simctl', 'io', process.env.VINK_IOS_DEVICE ?? 'booted', 'screenshot', join(out, `${name}.png`)], { stdio: 'ignore' });
const waitFor = async (expression, what) => {
  for (const end = Date.now() + 30_000; Date.now() < end; await new Promise((next) => setTimeout(next, 200))) {
    if (await page.evaluate(`Boolean(${expression})`)) return;
  }
  throw new Error(`timed out waiting for ${what}`);
};
const type = (text) => page.evaluate(`document.execCommand('insertText', false, ${JSON.stringify(text)})`);
const caretAt = (text) => page.evaluate(`(() => { const view = ${CM}; view.focus();
  view.dispatch({ selection: { anchor: view.state.doc.toString().indexOf(${JSON.stringify(text)}) }, scrollIntoView: true }); })()`);
const body = () => page.evaluate(`${CM}.state.doc.toString()`);

try {
  console.log(page.version);
  await page.goto(`${origin}/desk`);
  await waitFor(`document.documentElement.dataset.hydrated === 'true' && document.querySelector('#create-draft')`, 'the desk');
  console.log('  agent', await page.evaluate('navigator.userAgent'), await page.evaluate('[innerWidth, innerHeight, devicePixelRatio].join()'));
  await page.evaluate(`document.querySelector('#create-draft').click()`);
  await waitFor(READY, 'an empty draft');
  await page.evaluate(PICTURES);
  await page.evaluate(`${CM}.focus()`);
  const poem = '# Mưa qua ngõ\n\nMưa vừa tạnh bên thềm\n  lá còn run khe khẽ\n\nTôi đi qua con ngõ cũ';
  await page.evaluate(`(() => { const view = ${CM}; view.dispatch({ changes: { from: 0, insert: ${JSON.stringify(poem)} } }); })()`);
  await caretAt('Tôi đi qua');
  await page.evaluate(`__paste({ pictures: [1, 2, 3] })`);
  await type('Bỗng đường mưa. ');
  await waitFor(`location.pathname !== '/desk/new' && __cards().length === 0`, 'three pictures in the text');
  const source = await body();
  check(ids(source).length === 3 && source.replace(/!\[\]\(vink-media:[0-9a-f-]{36}\)\n\n/g, '') === poem.replace('Tôi', 'Bỗng đường mưa. Tôi'), `the words stand once around three pictures ${JSON.stringify(source)}`);
  check(sent.length === 3, `three uploads, as ${JSON.stringify(sent)}`);
  await waitFor(`document.querySelector('[data-testid=save-status]')?.dataset.status === 'saved'`, 'autosave');
  await page.evaluate(`document.querySelector('.vk-image-slot').scrollIntoView({ block: 'center' })`);
  const editor = await page.evaluate(`(() => { const column = document.querySelector('.cm-content').getBoundingClientRect();
    return { overflow: document.documentElement.scrollWidth - innerWidth, cards: [...document.querySelectorAll('.vk-image-slot')].map((card) => {
      const img = card.querySelector('img'), box = img.getBoundingClientRect();
      return { drawn: img.naturalWidth, fits: box.left >= column.left - 1 && box.right <= column.right + 1, ratio: Math.abs(box.width / box.height - 16 / 9) < 0.02,
        targets: [...card.querySelectorAll('button')].every((b) => b.offsetHeight >= 44 && b.offsetWidth >= 44) }; }) }; })()`);
  check(editor.overflow <= 1 && editor.cards.length > 0 && editor.cards.every((c) => c.drawn && c.fits && c.ratio && c.targets), `cards fit the column with 44px actions ${JSON.stringify(editor)}`);
  shoot('safari-editor');

  const draft = await page.evaluate(`location.pathname.split('/').pop()`);
  await page.goto(`${origin}/desk/${draft}`);
  await waitFor(READY, 'the draft again');
  check(await body() === source, 'a fresh document opens the same text');
  await caretAt('lá còn');
  await waitFor(`[...document.querySelectorAll('.vk-image-slot[data-asset] img')].some((img) => img.naturalWidth === 640)`, 'stored pictures');
  await page.goto(`${origin}/desk/${draft}/read`);
  await waitFor(`document.querySelectorAll('#draft-read-content img').length === 3`, 'the private view');
  await page.evaluate(`(async () => { for (const img of document.querySelectorAll('#draft-read-content img')) { img.scrollIntoView({ block: 'center' }); await img.decode(); } })()`);
  const read = await page.evaluate(`({ overflow: document.documentElement.scrollWidth - innerWidth, order: [...document.querySelectorAll('#draft-read-content img')].map((img) => new URL(img.src).pathname.split('/').at(-2)),
    kinds: [...document.querySelectorAll('#draft-read-content img')].every((img) => img.naturalWidth === 640 && img.getBoundingClientRect().width <= innerWidth) })`);
  check(read.overflow <= 1 && read.kinds && JSON.stringify(read.order) === JSON.stringify(ids(source)), `the private view shows them in order ${JSON.stringify(read)}`);
  shoot('safari-read');
} catch (error) {
  shoot('safari-failure');
  failures.push(error.message);
  console.error(error);
} finally {
  proxy.close();
  proxy.closeAllConnections();
}
console.log(failures.length ? `image-safari: FAIL ${failures.length}` : 'image-safari: PASS');
process.exit(failures.length ? 1 : 0);
