// Image preparation inside a dedicated worker, built as its own classic script. It takes one file at
// a time from prepare.ts, answers every request exactly once and never touches the network.

import { MAX_BYTES, MAX_OUTPUT_PIXELS, Refusal, readStill, type PrepareFailure, type StillImage } from './container';
import type { Prepared, WorkerReply, WorkerRequest } from './prepare';

const scope = self as unknown as {
  onmessage: ((event: MessageEvent<WorkerRequest>) => void) | null;
  postMessage(reply: WorkerReply): void;
};

/** Quality of the one lossy pass, equal to the server's. */
const WEBP_QUALITY = 0.82;
/** Without a WebP encoder the server compresses once more, so this pass stays close to the source. */
const JPEG_QUALITY = 0.92;

class Cancelled extends Error {}

const cancelled = new Set<number>();
let encoder: Promise<{ webp: boolean }> | undefined;

scope.onmessage = async ({ data }) => {
  if (!('file' in data)) {
    cancelled.add(data.cancel);
    return;
  }
  const { id, file } = data;
  let reply: WorkerReply;
  try {
    const image = await prepare(file, () => {
      if (cancelled.has(id)) throw new Cancelled();
    });
    reply = { id, status: 'ready', ...image };
  } catch (error) {
    reply = error instanceof Cancelled ? { id, status: 'cancelled' } : { id, status: 'failed', code: reason(error) };
  }
  cancelled.delete(id);
  scope.postMessage(reply);
};

function reason(error: unknown): PrepareFailure {
  if (error instanceof Refusal) return error.code;
  // Browsers report a failed buffer allocation as a RangeError.
  return error instanceof RangeError ? 'out_of_memory' : 'codec_failed';
}

async function prepare(file: Blob, live: () => void): Promise<Prepared> {
  const { webp } = await (encoder ??= probeEncoder().catch((error) => {
    // A passing shortage of memory must not disable the feature until the page reloads.
    encoder = undefined;
    throw error;
  }));
  live();
  const source = readStill(await read(file));
  live();
  const bitmap = await decode(source);
  let canvas: OffscreenCanvas;
  try {
    live();
    const [width, height] = fitOutput(source);
    // A second lossy pass would only cost detail. Decoding above proved the bitstream is whole.
    if (source.mime === 'image/webp' && source.orientation === 1 && width === source.width) return clean(source);
    canvas = draw(bitmap, source, width, height);
  } finally {
    bitmap.close();
  }
  try {
    const { width, height } = canvas;
    const encoded = await encode(canvas, source, webp);
    live();
    // The bytes name the type: a canvas asked for an encoder it lacks silently answers with PNG.
    const output = readStill(await read(encoded));
    if (output.width !== width || output.height !== height) throw new Refusal('codec_failed');
    live();
    return clean(output);
  } finally {
    // Frees the pixels now instead of at the next collection.
    canvas.width = canvas.height = 0;
  }
}

async function read(file: Blob): Promise<Uint8Array<ArrayBuffer>> {
  try {
    return new Uint8Array(await file.arrayBuffer());
  } catch (error) {
    // The file moved, changed or lost its permission after it was picked.
    if (error instanceof RangeError) throw error;
    throw new Refusal('file_unreadable');
  }
}

async function decode(source: StillImage): Promise<ImageBitmap> {
  const bitmap = await createImageBitmap(new Blob(source.picture, { type: source.mime }));
  // Read before close(): a closed bitmap reports 0 × 0.
  if (bitmap.width === source.width && bitmap.height === source.height) return bitmap;
  bitmap.close();
  throw new Refusal('codec_failed');
}

/** Upright size within the output area, never above the source. Same arithmetic as the server. */
function fitOutput({ width, height, orientation }: StillImage): [number, number] {
  const scale = Math.min(1, Math.sqrt(MAX_OUTPUT_PIXELS / (width * height)));
  const edge = (source: number) => Math.max(1, Math.floor(source * scale));
  return orientation >= 5 ? [edge(height), edge(width)] : [edge(width), edge(height)];
}

function draw(bitmap: ImageBitmap, source: StillImage, width: number, height: number): OffscreenCanvas {
  const canvas = new OffscreenCanvas(width, height);
  const context = canvas.getContext('2d', { alpha: source.alpha });
  if (!context) throw new Refusal('out_of_memory');
  context.imageSmoothingQuality = 'high';
  // Maps the stored picture onto the upright canvas for EXIF orientations 2–8.
  const turns: Record<number, [number, number, number, number, number, number]> = {
    2: [-1, 0, 0, 1, width, 0],
    3: [-1, 0, 0, -1, width, height],
    4: [1, 0, 0, -1, 0, height],
    5: [0, 1, 1, 0, 0, 0],
    6: [0, 1, -1, 0, width, 0],
    7: [0, -1, -1, 0, width, height],
    8: [0, -1, 1, 0, 0, height],
  };
  const turn = turns[source.orientation];
  if (turn) context.setTransform(...turn);
  if (source.orientation >= 5) context.drawImage(bitmap, 0, 0, height, width);
  else context.drawImage(bitmap, 0, 0, width, height);
  if (context.isContextLost?.()) throw new Refusal('out_of_memory');
  return canvas;
}

async function encode(canvas: OffscreenCanvas, source: StillImage, webp: boolean): Promise<Blob> {
  if (webp) return canvas.convertToBlob({ type: 'image/webp', quality: WEBP_QUALITY });
  const jpeg = () => canvas.convertToBlob({ type: 'image/jpeg', quality: JPEG_QUALITY });
  if (!source.alpha && !source.lossless) return jpeg();
  const png = await canvas.convertToBlob({ type: 'image/png' });
  // JPEG has no transparency, so only an opaque picture may fall back to it.
  return png.size > MAX_BYTES && !source.alpha ? jpeg() : png;
}

function clean(image: StillImage): Prepared {
  const blob = new Blob(image.picture, { type: image.mime });
  if (blob.size > MAX_BYTES) throw new Refusal('output_too_large');
  return { blob, mime: image.mime, width: image.width, height: image.height };
}

/**
 * Round trip of a known pattern. It tells whether this browser encodes WebP, and refuses one whose
 * privacy mode answers canvas reads with noise: that noise would replace the author's picture.
 */
async function probeEncoder(): Promise<{ webp: boolean }> {
  if (typeof OffscreenCanvas === 'undefined' || typeof createImageBitmap === 'undefined') {
    throw new Refusal('unsupported_browser');
  }
  const canvas = new OffscreenCanvas(16, 16);
  const context = canvas.getContext('2d');
  if (!context || typeof canvas.convertToBlob !== 'function') throw new Refusal('unsupported_browser');
  context.fillStyle = 'rgb(200, 40, 40)';
  context.fillRect(0, 0, 8, 16);
  const encoded = readStill(await read(await canvas.convertToBlob({ type: 'image/webp', quality: WEBP_QUALITY })));
  const bitmap = await decode(encoded);
  context.clearRect(0, 0, 16, 16);
  context.drawImage(bitmap, 0, 0);
  bitmap.close();
  const near = (x: number, expected: number[]) =>
    context.getImageData(x, 8, 1, 1).data.every((value, i) => Math.abs(value - expected[i]) <= 24);
  if (!near(3, [200, 40, 40, 255]) || !near(12, [0, 0, 0, 0])) throw new Refusal('unsupported_browser');
  return { webp: encoded.mime === 'image/webp' };
}
