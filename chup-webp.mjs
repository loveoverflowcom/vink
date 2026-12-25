// Chụp WebP từ lien-ket-tac-gia.html nằm cùng thư mục. Cần Node 22+ và Chrome.
//   node chup-webp.mjs [đường dẫn Chrome]
import { spawn } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const here = import.meta.dirname;
const profile = mkdtempSync(join(tmpdir(), 'vink-preview-'));
const chrome = spawn(process.argv[2] ?? '/usr/bin/google-chrome',
  ['--headless=new', '--no-sandbox', '--remote-debugging-port=0', `--user-data-dir=${profile}`, 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'] });
const url = await new Promise(resolve => { let log = ''; chrome.stderr.on('data', d => { log += d; const m = log.match(/ws:\/\/\S+/); if (m) resolve(m[0]); }); });
const socket = new WebSocket(url);
await new Promise(resolve => { socket.onopen = resolve; });
let id = 0, sessionId;
const waiting = new Map();
socket.onmessage = ({ data }) => { const m = JSON.parse(data); if (m.id) { waiting.get(m.id)(m); waiting.delete(m.id); } };
const send = (method, params = {}) => new Promise((resolve, reject) => {
  waiting.set(++id, m => m.error ? reject(new Error(m.error.message)) : resolve(m.result));
  socket.send(JSON.stringify({ id, method, params, sessionId }));
});
const evaluate = async expression => {
  const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description);
  return r.result.value;
};
const { targetId } = await send('Target.createTarget', { url: 'about:blank' });
({ sessionId } = await send('Target.attachToTarget', { targetId, flatten: true }));
await send('Emulation.setDeviceMetricsOverride', { width: 1100, height: 900, deviceScaleFactor: 2, mobile: false });
await send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'reduce' }] });
await send('Page.navigate', { url: 'file://' + join(here, 'lien-ket-tac-gia.html') });

const SHOTS = [
  ['chua-xac-nhan', 1024, 'light', 100], ['chua-xac-nhan', 390, 'light', 100], ['chua-xac-nhan', 390, 'dark', 100],
  ['hop-thoai', 390, 'light', 100], ['co-lien-ket-cu', 390, 'light', 100], ['het-luot', 390, 'light', 100],
  ['cho-ket-qua', 390, 'light', 100], ['dia-chi-dai', 320, 'light', 100], ['dia-chi-dai', 320, 'dark', 200],
];
let failed = false;
for (const [scene, width, theme, scale] of SHOTS) {
  const facts = await evaluate(`(async () => {
    while (!document.getElementById('view')?.dataset.ready) await new Promise(r => setTimeout(r, 30));
    for (const [k, v] of Object.entries(${JSON.stringify({ scene, width, theme, scale })})) document.getElementById(k).value = v;
    draw();
    const view = document.getElementById('view');
    while (view.dataset.ready !== '${scene}') await new Promise(r => setTimeout(r, 30));
    const doc = view.contentDocument;
    await doc.fonts.ready; await new Promise(r => setTimeout(r, 350));
    doc.activeElement?.blur?.();
    const row = doc.querySelector('#dia-chi-tac-gia'); if (${scale} > 100) row.scrollIntoView({ block: 'center' });
    const box = s => { const r = doc.querySelector(s)?.getBoundingClientRect(); return r && [r.left, r.top, r.width, r.height].map(Math.round); };
    const f = view.getBoundingClientRect();
    return { clip: { x: f.x, y: f.y, width: f.width, height: f.height, scale: 1 }, overflow: doc.documentElement.scrollWidth - doc.documentElement.clientWidth,
      title: box('#h'), link: box('#own-handle-public-link'), pencil: box('#author-handle-open'), font: doc.fonts.check('16px "Be Vietnam Pro"') };
  })()`);
  const { clip, ...measured } = facts;
  const { data } = await send('Page.captureScreenshot', { format: 'webp', quality: 88, clip });
  const name = `${scene}-${width}-${theme}${scale === 100 ? '' : '-' + scale}.webp`;
  writeFileSync(join(here, name), Buffer.from(data, 'base64'));
  console.log(name, JSON.stringify(measured));
  failed ||= facts.overflow > 0;
}
chrome.kill();
await new Promise(resolve => chrome.once('exit', resolve));
rmSync(profile, { recursive: true, force: true, maxRetries: 5 });
process.exit(failed ? 1 : 0);
