// AC-04 of #1223, on demand: what four pasted pictures cost the author who keeps typing, in the real
// Editor with a real App and store. About a minute, on a machine that does nothing else:
//   VINK_IMAGE_COST=1 cargo xtask verify web --release --scenario editor-chrome
// image-prepare-burst.mjs measures preparation alone, against the same work on the page's own thread.
import { execFileSync } from 'node:child_process';
import { CM, Traffic, ids, newDraft, sleep, until } from './editor-images-smoke.mjs';

const LINE = 'Mưa vừa tạnh bên thềm, tôi đi qua con ngõ cũ và nghe tiếng guốc khua';
const ROUNDS = 3;

/** Two photographs, a page of text and a drawing on clear paper, from the page's own canvas. */
const FOUR = `window.__four = async () => {
  const make = async (width, height, type, draw) => {
    const canvas = new OffscreenCanvas(width, height); draw(canvas.getContext('2d'), width, height);
    return new File([await canvas.convertToBlob({ type, quality: 0.92 })], 'anh', { type });
  };
  const photo = (at, width, height) => {
    const sky = at.createLinearGradient(0, 0, width, height);
    sky.addColorStop(0, '#6b8fb5'); sky.addColorStop(0.6, '#d9b38c'); sky.addColorStop(1, '#2d3b2f');
    at.fillStyle = sky; at.fillRect(0, 0, width, height);
    for (let i = 0; i < 9000; i++) { at.fillStyle = 'hsl(' + (i * 37 % 360) + ' 40% ' + (20 + i % 60) + '% / 0.5)';
      at.fillRect(i * 7919 % width, i * 104729 % height, 8 + i % 50, 6 + i % 34); }
  };
  const words = (at, width, height) => { at.fillStyle = '#fff'; at.fillRect(0, 0, width, height); at.fillStyle = '#111'; at.font = '28px serif';
    for (let y = 40; y < height; y += 44) at.fillText('${LINE}. '.repeat(3), 40, y); };
  const ink = (at, width, height) => { at.strokeStyle = '#241d2d'; at.lineWidth = 9;
    for (let i = 0; i < 160; i++) { at.beginPath(); at.arc(width / 2, height / 2, 20 + i * 7, i, i + 4); at.stroke(); } };
  return [await make(5712, 4284, 'image/jpeg', photo), await make(4032, 3024, 'image/jpeg', photo),
    await make(1080, 6000, 'image/png', words), await make(2400, 2400, 'image/png', ink)];
};`;

async function round(page, args, traffic, pictures) {
  await newDraft(page, args, `# Đường về\n\n${`${LINE}.\n`.repeat(120)}\n`);
  await page.eval(FOUR);
  const sizes = await page.eval(`(async () => { window.__files = ${pictures ? 'await __four()' : '[]'}; return __files.map(({ size }) => size); })()`);
  await page.eval(`(() => {
    window.__keys = []; window.__long = []; window.__gaps = [];
    let pressed;
    document.addEventListener('keydown', (event) => { pressed = event.timeStamp; }, true);
    document.addEventListener('input', () => { const from = pressed; requestAnimationFrame(() => {
      const { port1, port2 } = new MessageChannel(); port1.onmessage = () => __keys.push(performance.now() - from); port2.postMessage(0); }); }, true);
    new PerformanceObserver((list) => __long.push(...list.getEntries().map(({ duration }) => duration))).observe({ entryTypes: ['longtask'] });
    let last = performance.now(); const frame = (now) => { __gaps.push(now - last); last = now; requestAnimationFrame(frame); }; requestAnimationFrame(frame);
    const view = ${CM}; view.focus(); view.dispatch({ selection: { anchor: view.state.doc.length }, scrollIntoView: true });
  })()`);
  await sleep(800);
  const processes = async () => (await page.cdp.send('SystemInfo.getProcessInfo')).processInfo.filter(({ type }) => type === 'renderer');
  const cpu = async () => (await processes()).reduce((sum, { cpuTime }) => sum + cpuTime, 0);
  const renderers = (await processes()).map(({ id }) => id).join();
  const memory = () => execFileSync('ps', ['-o', 'rss=', '-p', renderers], { encoding: 'utf8' }).trim().split(/\s+/).reduce((sum, kib) => sum + Number(kib) / 1024, 0);
  const before = { cpu: await cpu(), memory: memory(), text: await page.body(), puts: traffic.images('PUT').length };
  let peak = before.memory;
  const started = Date.now();
  if (pictures) await page.eval(`(() => { const data = new DataTransfer(); for (const file of __files) data.items.add(file);
    __keys.length = __long.length = __gaps.length = 0;
    document.querySelector('.cm-content').dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true })); })()`);
  else await page.eval('__keys.length = __long.length = __gaps.length = 0');
  let typed = '', finished;
  const list = LINE.split(' ');
  // The same forty words with and without pictures, so both sides count the same work.
  for (let i = 0; i < 40; i++) {
    const word = list[i % list.length];
    for (let length = 1; length <= word.length; length++) {
      await page.send('Input.dispatchKeyEvent', { type: 'rawKeyDown', windowsVirtualKeyCode: 229, key: 'Process' });
      await page.send('Input.imeSetComposition', { text: word.slice(0, length), selectionStart: length, selectionEnd: length });
      await sleep(30);
    }
    await page.send('Input.insertText', { text: `${word} ` });
    typed += `${word} `;
    if (i % 4 === 0) peak = Math.max(peak, memory());
    if (pictures && !finished && await page.eval(`__cards().length === 0`)) finished = Date.now() - started;
  }
  const seen = await page.eval('({ keys: [...__keys], long: [...__long], gaps: [...__gaps] })');
  const spent = await cpu() - before.cpu;
  if (pictures) {
    await until(async () => ids(await page.body()).length === 4, 'four pictures in the text');
    finished ??= Date.now() - started;
  }
  await page.waitStatus('saved');
  const text = (await page.body()).replace(/!\[\]\(vink-media:[0-9a-f-]{36}\)\n\n/g, '');
  const loaded = await page.eval(`performance.getEntriesByType('resource').filter(({ name }) => /vink-(editor|image-worker)\\.js/.test(name)).map(({ name, encodedBodySize }) => [name.split('/').pop(), encodedBodySize])`);
  return { ...seen, spent, sizes, finished, loaded, added: peak - before.memory, kept: memory() - before.memory,
    puts: traffic.images('PUT').length - before.puts, intact: text.trimEnd() === (before.text + typed).trimEnd() };
}

export async function pictureCost(page, { args, check }) {
  console.log(`typing while four pictures are prepared, sent and written (#1223), ${ROUNDS} rounds each:`);
  await page.viewport(1440);
  const traffic = new Traffic(page);
  const runs = { none: [], four: [] };
  await round(page, args, traffic, false);
  for (let i = 0; i < ROUNDS; i++) for (const mode of Object.keys(runs)) runs[mode].push(await round(page, args, traffic, mode === 'four'));
  await traffic.close();
  const at = (values, share) => [...values].sort((a, b) => a - b)[Math.min(values.length - 1, Math.floor(values.length * share))] ?? 0;
  const { product } = await page.cdp.send('Browser.getVersion');
  console.log(`  ${product}, ${args['build-profile']} build, pictures ${JSON.stringify(runs.four[0].sizes)} bytes, scripts ${JSON.stringify(runs.four[0].loaded)} against ${JSON.stringify(runs.none[0].loaded)}`);
  console.log('  | pictures | keys | p50 ms | p95 ms | max ms | longest frame gap ms | long tasks (total ms) | page CPU s | memory added MiB | kept MiB | all landed ms |');
  console.log('  | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |');
  for (const [mode, list] of Object.entries(runs)) {
    const all = (key) => list.flatMap((run) => run[key]), mid = (key) => at(list.map((run) => run[key] ?? 0), 0.5);
    console.log(`  | ${[mode, all('keys').length, at(all('keys'), 0.5).toFixed(1), at(all('keys'), 0.95).toFixed(1), Math.max(...all('keys')).toFixed(1), Math.max(...all('gaps')).toFixed(0),
      `${all('long').length} (${all('long').reduce((a, b) => a + b, 0).toFixed(0)})`, mid('spent').toFixed(2), mid('added').toFixed(0), mid('kept').toFixed(0), mid('finished').toFixed(0)].join(' | ')} |`);
  }
  check([...runs.none, ...runs.four].every(({ intact }) => intact), 'every word typed in every round is in the text once');
  check(runs.four.every(({ puts }) => puts === 4) && runs.none.every(({ loaded }) => loaded.length === 1), 'four uploads a round, and a draft without pictures loads no image code');
}
