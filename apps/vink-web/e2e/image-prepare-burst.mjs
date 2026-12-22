// Measurement for AC-03 and CHOICE-01 of #1218, run on demand with a Chrome that nothing else uses:
//   node apps/vink-web/e2e/image-prepare-burst.mjs photo.jpg page.png ...
// Types Vietnamese through composition into the real editor bundle while the given pictures are prepared:
// not at all, in the worker, or with the same canvas work on the page's own thread.

import { readFileSync } from 'node:fs';
import { basename } from 'node:path';
import { LAYOUTS, openBrowser, startHost } from './image-prepare-host.mjs';

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const paths = process.argv.slice(2);
const rounds = Number(process.env.VINK_ROUNDS ?? 4);
const throttle = Number(process.env.VINK_THROTTLE ?? 1);
const files = new Map(paths.map((path) => [basename(path), readFileSync(path)]));
const LINE = 'Mưa vừa tạnh bên thềm, tôi đi qua con ngõ cũ và nghe tiếng guốc khua';
const host = await startHost(files, '<div class="vk-editor-paper"><div id="host" style="height:600px;overflow:auto"></div></div>');
const browser = await openBrowser('chrome');

/** Proportional memory of the renderer in MiB. Linux only. */
async function memory() {
  const { processInfo } = await browser.browser('SystemInfo.getProcessInfo');
  return processInfo.filter(({ type }) => type === 'renderer').reduce((sum, { id }) => {
    try {
      return sum + Number(readFileSync(`/proc/${id}/smaps_rollup`, 'utf8').match(/^Pss:\s+(\d+)/m)[1]) / 1024;
    } catch {
      return sum;
    }
  }, 0);
}

async function round(mode) {
  await browser.goto(host.url);
  await browser.call(async (dir, names, line) => {
    const { createEditor, getText } = await import(dir + 'vink-editor.js');
    const { createImagePreparer } = await import(dir + 'image-prepare.js');
    const text = '# Đường về\n\n' + (line + '.\n').repeat(150) + '\n';
    const editor = createEditor(document.querySelector('#host'), { text, labelledBy: '', describedBy: '', onChange() {}, onOutline() {} });
    editor.view.focus();
    // The runtime restores its own selection in the frames after focus.
    await new Promise((next) => setTimeout(next, 100));
    editor.view.dispatch({ selection: { anchor: text.length }, scrollIntoView: true });
    window.typed = () => getText(editor).slice(text.length);
    window.pictures = await Promise.all(names.map(async (name) => new File([await (await fetch('/files/' + name)).arrayBuffer()], name)));
    window.latencies = [];
    window.longTasks = [];
    window.gaps = [];
    let pressed;
    document.addEventListener('keydown', (event) => { pressed = event.timeStamp; }, true);
    document.addEventListener('input', () => {
      const from = pressed;
      requestAnimationFrame(() => {
        const { port1, port2 } = new MessageChannel();
        port1.onmessage = () => latencies.push(performance.now() - from);
        port2.postMessage(0);
      });
    }, true);
    new PerformanceObserver((list) => longTasks.push(...list.getEntries().map(({ duration }) => duration))).observe({ entryTypes: ['longtask'] });
    let last = performance.now();
    const frame = (now) => { gaps.push(now - last); last = now; requestAnimationFrame(frame); };
    requestAnimationFrame(frame);
    const onPage = async (file) => {
      const bitmap = await createImageBitmap(file);
      const scale = Math.min(1, 1920 / Math.sqrt(bitmap.width * bitmap.height));
      const canvas = document.createElement('canvas');
      canvas.width = Math.floor(bitmap.width * scale);
      canvas.height = Math.floor(bitmap.height * scale);
      const context = canvas.getContext('2d');
      context.imageSmoothingQuality = 'high';
      context.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
      bitmap.close();
      return new Promise((done) => canvas.toBlob(done, 'image/webp', 0.82));
    };
    window.burst = async (mode) => {
      const start = performance.now();
      if (mode === 'worker') {
        window.preparer = createImagePreparer();
        const outcomes = await Promise.all(pictures.map((file) => preparer.prepare(file).outcome));
        if (outcomes.some(({ status }) => status !== 'ready')) throw new Error(JSON.stringify(outcomes));
      } else if (mode === 'page') for (const file of pictures) await onPage(file);
      window.finished = performance.now() - start;
    };
  }, LAYOUTS.csr, [...files.keys()], LINE);
  await browser.send('Emulation.setCPUThrottlingRate', { rate: throttle });
  await sleep(400);
  const before = await memory();
  let peak = before;
  let sampling = true;
  const sampler = (async () => { while (sampling) { peak = Math.max(peak, await memory()); await sleep(25); } })();
  await browser.call((mode) => { latencies.length = longTasks.length = gaps.length = 0; burst(mode); }, mode);
  let expected = '';
  const deadline = Date.now() + 15_000;
  for (let done = mode === 'none' ? 0 : undefined, i = 0; (done === undefined || i < 12) && Date.now() < deadline; i++) {
    const word = LINE.split(' ')[i % LINE.split(' ').length];
    for (let length = 1; length <= word.length; length++) {
      await browser.send('Input.dispatchKeyEvent', { type: 'rawKeyDown', windowsVirtualKeyCode: 229, key: 'Process' });
      await browser.send('Input.imeSetComposition', { text: word.slice(0, length), selectionStart: length, selectionEnd: length });
      await sleep(35);
    }
    await browser.send('Input.dispatchKeyEvent', { type: 'rawKeyDown', windowsVirtualKeyCode: 229, key: 'Process' });
    await browser.send('Input.insertText', { text: `${word} ` });
    expected += `${word} `;
    await sleep(35);
    done ??= (await browser.call(() => window.finished)) ?? undefined;
  }
  const result = await browser.call(() => ({ latencies, longTasks, gaps, finished: window.finished, typed: typed() }));
  sampling = false;
  await sampler;
  const idle = await memory();
  await browser.call(() => window.preparer?.dispose());
  await sleep(500);
  await browser.send('Emulation.setCPUThrottlingRate', { rate: 1 });
  return { ...result, intact: result.typed === expected, added: peak - before, kept: idle - before, disposed: (await memory()) - before };
}

const modes = ['none', 'worker', 'page'];
const all = Object.fromEntries(modes.map((mode) => [mode, []]));
try {
  await round('none');
  for (let i = 0; i < rounds; i++) for (const mode of modes) all[mode].push(await round(mode));
} finally {
  await browser.close();
  host.close();
}
const at = (values, share) => [...values].sort((a, b) => a - b)[Math.min(values.length - 1, Math.floor(values.length * share))] ?? 0;
const median = (values) => at(values, 0.5);
console.log(`${browser.version}, ${rounds} rounds, page CPU throttled ${throttle}x, pictures: ${paths.map((path) => basename(path)).join(', ')}`);
console.log('| mode | keys | p50 ms | p95 ms | max ms | longest frame gap ms | long tasks (total ms) | burst ms | memory added MiB | kept | after dispose | text intact |');
console.log('| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |');
for (const mode of modes) {
  const runs = all[mode];
  const keys = runs.flatMap((run) => run.latencies);
  const long = runs.flatMap((run) => run.longTasks);
  console.log(`| ${[mode, keys.length, at(keys, 0.5).toFixed(1), at(keys, 0.95).toFixed(1), Math.max(...keys).toFixed(1),
    Math.max(...runs.flatMap((run) => run.gaps)).toFixed(0), `${long.length} (${long.reduce((a, b) => a + b, 0).toFixed(0)})`,
    median(runs.map((run) => run.finished ?? 0)).toFixed(0), ...['added', 'kept', 'disposed'].map((key) => median(runs.map((run) => run[key])).toFixed(0)),
    runs.every((run) => run.intact)].join(' | ')} |`);
}
