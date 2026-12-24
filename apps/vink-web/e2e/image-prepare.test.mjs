// Browser contract of the image preparer (#1218), with injected faults. Run by hand:
//   node --test apps/vink-web/e2e/image-prepare.test.mjs
// VINK_IMAGE_BROWSER=firefox picks Firefox. VINK_CHROME and VINK_FIREFOX name the binaries.
// VINK_IMAGE_BROWSER=ios picks Safari on a booted iOS simulator (VINK_IOS_DEVICE names one of several).
// VINK_IMAGE_OUT=<dir> also writes every output, ready for `image::measure` of vink-media.

import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { crc32, deflateSync } from 'node:zlib';
import { LAYOUTS, corpus, openBrowser, startHost } from './image-prepare-host.mjs';

const kind = process.env.VINK_IMAGE_BROWSER ?? 'chrome';
const files = corpus();

function png(width, height, { colour = 0, data } = {}) {
  const chunk = (type, body) => {
    const head = Buffer.alloc(4);
    head.writeUInt32BE(body.length);
    const typed = Buffer.concat([Buffer.from(type, 'latin1'), body]);
    const sum = Buffer.alloc(4);
    sum.writeUInt32BE(crc32(typed));
    return Buffer.concat([head, typed, sum]);
  };
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width);
  header.writeUInt32BE(height, 4);
  header.set([1, colour, 0, 0, 0], 8);
  return Buffer.concat([Buffer.from('\x89PNG\r\n\x1a\n', 'latin1'), chunk('IHDR', header),
    chunk('IDAT', deflateSync(data ?? Buffer.alloc((Math.ceil(width / 8) + 1) * height))), chunk('IEND', Buffer.alloc(0))]);
}

const upright = files.get('upright.png');
const jpeg = files.get('exif6-gps.jpg');
const damaged = Buffer.from(upright);
damaged.fill(0x55, 200, 260);
for (const [name, bytes] of Object.entries({
  'cut.png': upright.subarray(0, upright.length - 40),
  'cut.jpg': jpeg.subarray(0, jpeg.length - 200),
  'cut.webp': files.get('exif6.webp').subarray(0, 700),
  'damaged.png': damaged,
  'zero.png': png(0, 4),
  'edge.png': png(8193, 8),
  'pixels.png': png(5001, 5000),
  'largest.png': png(5000, 5000),
  'heavy.jpg': Buffer.concat([jpeg, Buffer.alloc(12 * 1024 * 1024)]),
  'empty.jpg': Buffer.alloc(0),
  'drawing.svg': Buffer.from('<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"><rect width="9" height="9"/></svg>'),
  'page.html': Buffer.from('<!doctype html><p>không phải ảnh'),
  'photo.heic': Buffer.from('\0\0\0\x18ftypheic\0\0\0\0mif1heic', 'latin1'),
})) files.set(name, bytes);
// All eight orientations of one stored JPEG.
const entry = jpeg.indexOf(Buffer.from([0x01, 0x12, 0, 3, 0, 0, 0, 1, 0]));
for (let value = 1; value <= 8; value++) {
  const turned = Buffer.from(jpeg);
  turned[entry + 9] = value;
  files.set(`turn${value}.jpg`, turned);
}

let host;
let browser;
before(async () => {
  const tsc = spawnSync(process.execPath, ['node_modules/typescript/bin/tsc', '-p', '.'],
    { cwd: fileURLToPath(new URL('../editor', import.meta.url)), encoding: 'utf8' });
  assert.equal(tsc.status, 0, tsc.stdout);
  host = await startHost(files);
  browser = await openBrowser(kind, { host });
});
after(async () => {
  await browser?.close();
  host?.close();
});

/** Fresh page with helpers. Every page counts the object URLs it creates and revokes. */
async function open(dir = LAYOUTS.csr) {
  await browser.goto(host.url);
  await browser.call(async (path) => {
    const { createObjectURL, revokeObjectURL } = URL;
    window.urls = new Set();
    URL.createObjectURL = (blob) => { const url = createObjectURL.call(URL, blob); urls.add(url); return url; };
    URL.revokeObjectURL = (url) => { urls.delete(url); revokeObjectURL.call(URL, url); };
    window.createPreparer = (await import(path + 'image-prepare.js')).createImagePreparer;
    window.file = async (name) => {
      const response = await fetch('/files/' + encodeURIComponent(name));
      if (!response.ok) throw new Error('no fixture ' + name);
      return new File([await response.arrayBuffer()], name);
    };
    // Outcome as JSON, with bytes and the colours at the given fractions of the picture.
    window.describe = async (outcome, points = []) => {
      if (outcome.status !== 'ready') return outcome;
      const { blob, ...facts } = outcome;
      const bitmap = await createImageBitmap(blob);
      const context = new OffscreenCanvas(bitmap.width, bitmap.height).getContext('2d');
      context.drawImage(bitmap, 0, 0);
      const colours = points.map(([x, y]) => [...context.getImageData(
        Math.floor(x * bitmap.width), Math.floor(y * bitmap.height), 1, 1).data]);
      const bytes = new Uint8Array(await blob.arrayBuffer());
      let text = '';
      for (const byte of bytes) text += String.fromCharCode(byte);
      return { ...facts, type: blob.type, size: blob.size, decoded: [bitmap.width, bitmap.height], colours, data: btoa(text) };
    };
    window.probe = new BroadcastChannel('image-probe');
    probe.onmessage = ({ data }) => { window.counts = data; };
    window.until = async (test) => {
      for (const end = performance.now() + 5000; !test(); await new Promise((next) => setTimeout(next, 5))) {
        if (performance.now() > end) throw new Error('never happened: ' + test);
      }
    };
  }, dir);
}

const CORNERS = [[0.05, 0.05], [0.95, 0.05], [0.05, 0.95], [0.95, 0.95]];

/** Prepares fixtures in order with one preparer and disposes it. */
const run = (names, points = CORNERS) => browser.call(async (names, points) => {
  const preparer = createPreparer();
  const inputs = await Promise.all(names.map(file));
  const jobs = inputs.map((input) => preparer.prepare(input));
  const results = [];
  for (const job of jobs) results.push(await describe(await job.outcome, points));
  preparer.dispose();
  return results;
}, names, points);

const near = (actual, expected, tolerance = 40) =>
  assert.ok(expected.every((value, i) => Math.abs(value - actual[i]) <= tolerance), `${actual} is not near ${expected}`);
const RED = [220, 30, 30, 255], GREEN = [30, 160, 60, 255], BLUE = [30, 60, 210, 255], YELLOW = [240, 200, 40, 255];

function bytesOf(result, name) {
  const bytes = Buffer.from(result.data, 'base64');
  if (process.env.VINK_IMAGE_OUT) {
    writeFileSync(join(process.env.VINK_IMAGE_OUT, `${kind}-${name}.${result.mime.split('/')[1].replace('jpeg', 'jpg')}`), bytes);
  }
  return bytes;
}

/** Positive size, true type and no trace of the source's metadata. */
function sound(result, name) {
  assert.equal(result.status, 'ready', `${name}: ${result.code}`);
  assert.equal(result.type, result.mime);
  assert.ok(result.width > 0 && result.height > 0);
  assert.deepEqual(result.decoded, [result.width, result.height]);
  assert.ok(result.width * result.height <= 1920 * 1920);
  const bytes = bytesOf(result, name);
  const signature = { 'image/webp': 'RIFF', 'image/png': '\x89PNG', 'image/jpeg': '\xff\xd8\xff' }[result.mime];
  assert.equal(bytes.toString('latin1', 0, signature.length), signature);
  for (const secret of ['Exif', 'EXIF', 'eXIf', 'XMP ', 'VinkTestCamera', 'PRIVATE', '2026:12:22', 'xmpmeta']) {
    assert.ok(!bytes.includes(secret, 0, 'latin1'), `${name} still holds ${secret}`);
  }
}

test('AC-01: every accepted kind ends upright, bounded, truly typed and without metadata', async () => {
  await open();
  const names = ['upright.png', 'exif6-gps.jpg', 'exif6.webp', 'lossy-metadata.webp'];
  const results = await run(names);
  names.forEach((name, i) => {
    sound(results[i], name);
    // Safari draws WebP and cannot write it. A WebP that already fits needs no encoder.
    assert.equal(results[i].mime, kind !== 'ios' ? 'image/webp' : ['image/png', 'image/jpeg', 'image/jpeg', 'image/webp'][i], name);
    assert.ok(results[i].width < results[i].height, `${name} must stand upright`);
    [RED, GREEN, BLUE, YELLOW].forEach((colour, at) => near(results[i].colours[at], colour));
  });
  const others = ['progressive.jpg', 'gray.jpg', 'cmyk.jpg', 'chrome-opaque.webp', 'chrome-p3.webp', 'largest.png'];
  (await run(others)).forEach((result, i) => sound(result, others[i]));
});

test('AC-01: transparency survives', async () => {
  await open();
  const names = ['alpha.png', 'palette-trns.png', 'gray-alpha.png', 'lossless-alpha.webp', 'chrome-alpha.webp'];
  const results = await run(names, [[0.02, 0.02], [0.2, 0.5], [0.8, 0.6]]);
  names.forEach((name, i) => {
    sound(results[i], name);
    assert.equal(results[i].colours[0][3], 0, `${name} has a clear corner`);
  });
  near(results[0].colours[1], [200, 40, 40, 255]);
  near(results[0].colours[2], [20, 80, 200, 128]);
});

test('AC-01: all eight orientations put the corners where the standard says', async () => {
  await open();
  // Stored corners of the fixture, then which of them each orientation shows first.
  const stored = [GREEN, YELLOW, RED, BLUE];
  const order = { 1: [0, 1, 2, 3], 2: [1, 0, 3, 2], 3: [3, 2, 1, 0], 4: [2, 3, 0, 1], 5: [0, 2, 1, 3], 6: [2, 0, 3, 1], 7: [3, 1, 2, 0], 8: [1, 3, 0, 2] };
  const results = await run(Object.keys(order).map((value) => `turn${value}.jpg`));
  Object.values(order).forEach((from, i) => {
    sound(results[i], `turn${i + 1}`);
    assert.equal(results[i].width < results[i].height, i + 1 >= 5);
    from.forEach((at, corner) => near(results[i].colours[corner], stored[at]));
  });
});

test('AC-01: a WebP that already fits keeps its bitstream, a larger picture is scaled by area', async () => {
  await open();
  const [kept] = await run(['lossy-metadata.webp']);
  const frame = (bytes) => { const at = bytes.indexOf('VP8 '); return bytes.subarray(at, at + 8 + bytes.readUInt32LE(at + 4)); };
  assert.deepEqual(frame(bytesOf(kept, 'kept')), frame(files.get('lossy-metadata.webp')));
  const [tall, wide] = await browser.call(async () => {
    const make = async (width, height, type) => {
      const canvas = new OffscreenCanvas(width, height);
      const context = canvas.getContext('2d');
      context.fillStyle = '#fff';
      context.fillRect(0, 0, width, height);
      context.fillStyle = '#111';
      context.font = '28px serif';
      for (let y = 40; y < height; y += 44) context.fillText('Mưa vừa tạnh bên thềm, tôi đi qua con ngõ cũ. '.repeat(3), 40, y);
      return canvas.convertToBlob({ type });
    };
    const preparer = createPreparer();
    const jobs = [preparer.prepare(await make(1080, 6000, 'image/png')), preparer.prepare(await make(4032, 3024, 'image/jpeg'))];
    const results = [];
    for (const job of jobs) results.push(await describe(await job.outcome));
    preparer.dispose();
    return results;
  });
  sound(tall, 'tall-page');
  sound(wide, 'wide');
  assert.deepEqual([tall.width, tall.height], [814, 4525]);
  assert.deepEqual([wide.width, wide.height], [2217, 1662]);
});

test('AC-01, AC-02: refused files name their reason', async () => {
  await open();
  const expected = {
    'animated.gif': 'unsupported_type', 'still.gif': 'unsupported_type', 'drawing.svg': 'unsupported_type',
    'photo.heic': 'unsupported_type', 'page.html': 'unsupported_type',
    'animated.png': 'animated', 'animated.webp': 'animated',
    'cut.png': 'corrupt', 'cut.jpg': 'corrupt', 'cut.webp': 'corrupt', 'zero.png': 'corrupt', 'empty.jpg': 'corrupt',
    'damaged.png': 'corrupt',
    'edge.png': 'dimensions_too_large', 'pixels.png': 'dimensions_too_large', 'heavy.jpg': 'file_too_large',
  };
  const results = await run(Object.keys(expected));
  assert.deepEqual(Object.fromEntries(Object.keys(expected).map((name, i) => [name, results[i].code])), expected);
});

test('AC-02: a missing or failing browser part answers with a code and the next picture still runs', async () => {
  const expected = {
    'no-canvas': 'unsupported_browser', 'no-context': 'unsupported_browser', noise: 'unsupported_browser',
    'context-lost': 'out_of_memory', 'decode-memory': 'out_of_memory',
    'decode-fails': 'codec_failed', 'encode-fails': 'codec_failed', 'decode-hangs': 'timed_out',
    crash: 'worker_unavailable', missing: 'worker_unavailable',
  };
  for (const [fault, code] of Object.entries(expected)) {
    await open(`/fault/${fault}/pkg/`);
    const [codes, supported] = await browser.call(async () => {
      const real = window.setTimeout;
      window.setTimeout = (callback, ms, ...rest) => real(callback, ms === 30_000 ? 400 : ms, ...rest);
      const preparer = createPreparer();
      const input = await file('exif6-gps.jpg');
      const outcomes = await Promise.all([1, 2].map(() => preparer.prepare(input).outcome));
      preparer.dispose();
      window.Worker = undefined;
      const bare = createPreparer();
      return [outcomes, await bare.prepare(input).outcome];
    });
    assert.deepEqual(codes, Array(2).fill({ status: 'failed', code }), fault);
    assert.deepEqual(supported, { status: 'failed', code: 'unsupported_browser' });
  }
});

test('AC-02: without a WebP encoder the processed picture is PNG or JPEG, never the source', async () => {
  await open('/fault/no-webp/pkg/');
  const [alpha, page, photo] = await run(['alpha.png', 'upright.png', 'exif6-gps.jpg'], [[0.02, 0.02], [0.05, 0.05]]);
  sound(alpha, 'fallback-alpha');
  sound(page, 'fallback-page');
  sound(photo, 'fallback-photo');
  assert.deepEqual([alpha.mime, page.mime, photo.mime], ['image/png', 'image/png', 'image/jpeg']);
  assert.equal(alpha.colours[0][3], 0);
  near(photo.colours[1], RED);
});

test('AC-02: a file that changes after it was picked is reported', { skip: kind !== 'chrome' }, async () => {
  await open();
  const folder = mkdtempSync(join(tmpdir(), 'vink-picked-'));
  try {
    const path = join(folder, 'anh.jpg');
    writeFileSync(path, jpeg);
    const { root } = await browser.send('DOM.getDocument');
    const { nodeId } = await browser.send('DOM.querySelector', { nodeId: root.nodeId, selector: 'input' });
    await browser.send('DOM.setFileInputFiles', { nodeId, files: [path] });
    writeFileSync(path, Buffer.concat([jpeg, jpeg]));
    const outcome = await browser.call(async () => {
      const preparer = createPreparer();
      return preparer.prepare(document.querySelector('input').files[0]).outcome;
    });
    assert.deepEqual(outcome, { status: 'failed', code: 'file_unreadable' });
  } finally {
    rmSync(folder, { recursive: true });
  }
});

test('AC-03: cancelling one picture frees it and leaves the others running', async () => {
  await open('/fault/gated/pkg/');
  const seen = await browser.call(async () => {
    const preparer = createPreparer();
    const input = await file('exif6-gps.jpg');
    const [first, second, third] = [1, 2, 3].map(() => preparer.prepare(input));
    await until(() => window.counts?.decodes === 2 && counts.live === 1);
    first.release();
    third.release();
    const early = [await first.outcome, await third.outcome];
    const heldWhileCancelled = counts.live;
    probe.postMessage('open');
    // The cancelled decode closes, then the second one takes its place.
    await until(() => counts.decodes === 3 && counts.live === 1);
    probe.postMessage('open');
    const { status, width, height } = await second.outcome;
    await until(() => counts.live === 0);
    window.counts = undefined;
    probe.postMessage('ping');
    await until(() => window.counts);
    const { decodes, encodes, peak } = counts;
    first.release();
    preparer.dispose();
    return { early, heldWhileCancelled, second: { status, width, height }, decodes, encodes, peak };
  });
  assert.deepEqual(seen, {
    early: [{ status: 'cancelled' }, { status: 'cancelled' }], heldWhileCancelled: 1,
    // One decode and one encode belong to the capability probe. The cancelled picture is never encoded.
    second: { status: 'ready', width: 120, height: 176 }, decodes: 3, encodes: 2, peak: 1,
  });
});

test('AC-03: leaving releases the worker, the queue, bitmaps and object URLs', async () => {
  await open('/fault/gated/pkg/');
  const seen = await browser.call(async () => {
    const preparer = createPreparer();
    const input = await file('exif6-gps.jpg');
    const done = preparer.prepare(input);
    await until(() => window.counts?.decodes === 2);
    probe.postMessage('open');
    await done.outcome;
    const preview = done.previewUrl();
    const same = preview === done.previewUrl();
    const readable = (await fetch(preview)).ok;
    const running = preparer.prepare(input);
    const waiting = preparer.prepare(input);
    await until(() => counts.decodes === 3);
    preparer.dispose();
    const outcomes = [await running.outcome, await waiting.outcome, await preparer.prepare(input).outcome];
    window.counts = undefined;
    probe.postMessage('ping');
    await new Promise((next) => setTimeout(next, 300));
    return {
      same, readable, outcomes, workerAnswers: counts !== undefined, urls: urls.size,
      preview: done.previewUrl() ?? null, revoked: await fetch(preview).then(() => false, () => true),
    };
  });
  assert.deepEqual(seen, {
    same: true, readable: true, outcomes: Array(3).fill({ status: 'cancelled' }),
    workerAnswers: false, urls: 0, preview: null, revoked: true,
  });
});

test('AC-03: a burst decodes one picture at a time and keeps the order', async () => {
  await open('/fault/counted/pkg/');
  const seen = await browser.call(async () => {
    const preparer = createPreparer();
    const inputs = await Promise.all(['upright.png', 'exif6-gps.jpg', 'exif6.webp', 'alpha.png'].map(file));
    const order = [];
    await Promise.all(inputs.map((input, i) => preparer.prepare(input).outcome.then(({ status }) => order.push([i, status]))));
    await until(() => counts.live === 0);
    preparer.dispose();
    return { order, peak: counts.peak };
  });
  assert.deepEqual(seen, { order: [0, 1, 2, 3].map((i) => [i, 'ready']), peak: 1 });
});

test('AC-02, AC-04: the worker loads once, on demand, from both layouts under the Edge policy; nothing else leaves', async () => {
  for (const [layout, dir] of Object.entries(LAYOUTS)) {
    await open(dir);
    const mark = async (step) => {
      const from = host.requests.length;
      const value = await browser.call(step);
      return [value, host.requests.slice(from)];
    };
    await browser.call(async () => {
      window.input = await file('exif6-gps.jpg');
      window.preparer = createPreparer();
    });
    assert.deepEqual((await mark(async () => 'idle'))[1], [], `${layout}: creating a preparer loads nothing`);
    const [early, none] = await mark(async () => {
      const job = createPreparer().prepare(new File([new Uint8Array(13 * 1024 * 1024)], 'qua-lon.jpg'));
      return (await job.outcome).code;
    });
    assert.deepEqual([early, none], ['file_too_large', []], `${layout}: an oversized file never wakes the worker`);
    const [statuses, requests] = await mark(async () => {
      const jobs = [1, 2, 3].map(() => preparer.prepare(input));
      jobs[1].release();
      const outcomes = await Promise.all(jobs.map((job) => job.outcome));
      preparer.dispose();
      return outcomes.map(({ status }) => status);
    });
    assert.deepEqual(statuses, ['ready', 'cancelled', 'ready']);
    assert.deepEqual(requests, [`GET ${dir}vink-image-worker.js`], layout);
  }
  const blobWorker = await browser.call(() => new Promise((resolve) => {
    try {
      const worker = new Worker(URL.createObjectURL(new Blob(['postMessage(1)'])));
      worker.onmessage = () => resolve('runs');
      worker.onerror = () => resolve('refused');
    } catch {
      resolve('refused');
    }
  }));
  assert.equal(blobWorker, 'refused', 'the policy rules out an inlined worker');
});

test('AC-04: the editor bundle starts the worker by name and carries none of its codec', () => {
  const { inputs, code } = host.built.editor;
  assert.ok(inputs.includes('src/images/prepare.ts') && !inputs.includes('src/images/worker.ts'));
  assert.ok(code.includes('./vink-image-worker.js') && !code.includes('convertToBlob'));
});
