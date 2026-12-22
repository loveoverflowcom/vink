// Container walk for the still images an author may add. Pure byte work, no pixels: it names the
// real type, refuses animation and oversized pictures, and lists the bytes worth keeping.
//
// The rules mirror services/vink-media/src/image. The server stays the authority: it checks
// whatever arrives, whoever sent it.

export type ImageMime = 'image/jpeg' | 'image/png' | 'image/webp';

/** Every way a preparation can fail. editor/README.md says what the author can do about each. */
export type PrepareFailure =
  | 'unsupported_type'
  | 'animated'
  | 'corrupt'
  | 'file_too_large'
  | 'dimensions_too_large'
  | 'output_too_large'
  | 'file_unreadable'
  | 'codec_failed'
  | 'out_of_memory'
  | 'timed_out'
  | 'worker_unavailable'
  | 'unsupported_browser';

export class Refusal extends Error {
  constructor(readonly code: PrepareFailure) {
    super(code);
  }
}

// Trial parameters of #1212, equal to `ImageLimits::default()` on the server.
export const MAX_BYTES = 12 * 1024 * 1024;
const MAX_EDGE = 8_192;
const MAX_PIXELS = 25_000_000;
/** An area, not an edge: a long page of text keeps a readable width. */
export const MAX_OUTPUT_PIXELS = 1_920 * 1_920;

export interface StillImage {
  mime: ImageMime;
  /** Stored size, before `orientation` is applied. */
  width: number;
  height: number;
  /** EXIF orientation 1–8. */
  orientation: number;
  /** The file has an alpha channel or a transparent colour. */
  alpha: boolean;
  lossless: boolean;
  /**
   * The picture without EXIF, XMP, comments or anything after its end. No decoder can turn it
   * a second time, and no location travels with it.
   */
  picture: Uint8Array<ArrayBuffer>[];
}

type Bytes = Uint8Array<ArrayBuffer>;

export function readStill(bytes: Bytes): StillImage {
  const still = starts(bytes, 0, '\xff\xd8\xff')
    ? jpeg(bytes)
    : starts(bytes, 0, '\x89PNG\r\n\x1a\n')
      ? png(bytes)
      : starts(bytes, 0, 'RIFF') && starts(bytes, 8, 'WEBP')
        ? webp(bytes)
        : refuse('unsupported_type');
  const { width, height } = still;
  if (!width || !height) refuse('corrupt');
  if (width > MAX_EDGE || height > MAX_EDGE || width * height > MAX_PIXELS) refuse('dimensions_too_large');
  return still;
}

function refuse(code: PrepareFailure): never {
  throw new Refusal(code);
}

function starts(bytes: Bytes, at: number, text: string): boolean {
  for (let i = 0; i < text.length; i++) if (bytes[at + i] !== text.charCodeAt(i)) return false;
  return true;
}

const be16 = (bytes: Bytes, at: number) => (bytes[at] << 8) | bytes[at + 1];
const be32 = (bytes: Bytes, at: number) => be16(bytes, at) * 0x10000 + be16(bytes, at + 2);
const le24 = (bytes: Bytes, at: number) => bytes[at] | (bytes[at + 1] << 8) | (bytes[at + 2] << 16);
const le32 = (bytes: Bytes, at: number) => le24(bytes, at) + bytes[at + 3] * 0x1000000;

/** Kept ranges, joined while they touch: a PNG may hold thousands of neighbouring chunks. */
class Kept {
  readonly parts: Bytes[] = [];
  private from = 0;
  private to = 0;
  constructor(private readonly bytes: Bytes) {}
  add(from: number, to: number) {
    if (from !== this.to) {
      this.flush();
      this.from = from;
    }
    this.to = to;
  }
  flush(): Bytes[] {
    if (this.to > this.from) this.parts.push(this.bytes.subarray(this.from, this.to));
    this.from = this.to;
    return this.parts;
  }
}

function jpeg(bytes: Bytes): StillImage {
  const kept = new Kept(bytes);
  kept.add(0, 2);
  let at = 2;
  let size: { width: number; height: number } | undefined;
  let orientation: number | undefined;
  for (;;) {
    const start = at;
    if (bytes[at] !== 0xff) refuse('corrupt');
    while (bytes[at] === 0xff) at++;
    const marker = bytes[at++];
    if (marker === 0xd9) {
      kept.add(start, at);
      break;
    }
    if (marker === 0x01 || (marker >= 0xd0 && marker <= 0xd7)) continue;
    const end = at + be16(bytes, at);
    // Bytes past the end read as 0, so a cut header fails the same comparison.
    if (!marker || marker === 0xd8 || !(end >= at + 2 && end <= bytes.length)) refuse('corrupt');
    const data = at + 2;
    at = end;
    if (marker >= 0xc0 && marker <= 0xc2) {
      if (size || end - data < 6) refuse('corrupt');
      if (bytes[data] !== 8) refuse('unsupported_type');
      size = { height: be16(bytes, data + 1), width: be16(bytes, data + 3) };
    } else if (marker >= 0xc3 && marker <= 0xcf && marker !== 0xc4 && marker !== 0xc8 && marker !== 0xcc) {
      // Lossless, hierarchical and arithmetic frames. Browsers do not show them either.
      refuse('unsupported_type');
    } else if (marker === 0xe1 && orientation === undefined && starts(bytes, data, 'Exif\0\0')) {
      orientation = readOrientation(bytes.subarray(data + 6, end));
    }
    // Of the application segments, only JFIF, the colour profile and Adobe's transform matter.
    const application = marker >= 0xe0 && marker <= 0xef;
    const keeps = application
      ? marker === 0xe0 || marker === 0xee || (marker === 0xe2 && starts(bytes, data, 'ICC_PROFILE\0'))
      : marker !== 0xfe;
    if (keeps) kept.add(start, end);
    if (marker === 0xda) {
      if (!size) refuse('corrupt');
      at = afterScan(bytes, end);
      kept.add(end, at);
    }
  }
  if (!size) refuse('corrupt');
  return {
    mime: 'image/jpeg', ...size, orientation: orientation ?? 1, alpha: false, lossless: false,
    picture: kept.flush(),
  };
}

/** Next real marker after entropy-coded data. A file cut short has none. */
function afterScan(bytes: Bytes, from: number): number {
  for (let at = bytes.indexOf(0xff, from); at >= 0 && at + 1 < bytes.length; at = bytes.indexOf(0xff, at)) {
    const next = bytes[at + 1];
    if (next === 0xff) at += 1;
    else if (next === 0 || (next >= 0xd0 && next <= 0xd7)) at += 2;
    else return at;
  }
  return refuse('corrupt');
}

const CRC_TABLE = new Uint32Array(256).map((_, value) => {
  for (let bit = 0; bit < 8; bit++) value = value & 1 ? 0xedb88320 ^ (value >>> 1) : value >>> 1;
  return value;
});

function crc32(bytes: Bytes, from: number, to: number): number {
  let sum = 0xffffffff;
  for (let at = from; at < to; at++) sum = CRC_TABLE[(sum ^ bytes[at]) & 0xff] ^ (sum >>> 8);
  return (sum ^ 0xffffffff) >>> 0;
}

const PNG_KEPT = new Set([
  'IHDR', 'PLTE', 'tRNS', 'IDAT', 'IEND', 'iCCP', 'sRGB', 'gAMA', 'cHRM', 'cICP', 'mDCV', 'cLLI', 'sBIT',
]);

function png(bytes: Bytes): StillImage {
  const kept = new Kept(bytes);
  kept.add(0, 8);
  let size: { width: number; height: number } | undefined;
  let orientation = 1;
  let alpha = false;
  let hasData = false;
  for (let at = 8; ; ) {
    const length = be32(bytes, at);
    const type = String.fromCharCode(...bytes.subarray(at + 4, at + 8));
    const data = at + 8;
    const end = data + length + 4;
    if (!(end <= bytes.length) || (type === 'IHDR') !== !size) refuse('corrupt');
    if (type === 'IHDR') {
      if (length !== 13) refuse('corrupt');
      size = { width: be32(bytes, data), height: be32(bytes, data + 4) };
      alpha = (bytes[data + 9] & 4) !== 0;
    }
    if (type === 'acTL' || type === 'fcTL' || type === 'fdAT') refuse('animated');
    if (type === 'eXIf') orientation = readOrientation(bytes.subarray(data, end - 4));
    if (type === 'tRNS') alpha = true;
    if (type === 'IDAT') hasData = true;
    if (PNG_KEPT.has(type)) {
      // Firefox draws a damaged PNG as far as it gets, and the new encoding would hide the damage.
      if (crc32(bytes, at + 4, end - 4) !== be32(bytes, end - 4)) refuse('corrupt');
      kept.add(at, end);
    }
    at = end;
    if (type === 'IEND') break;
  }
  if (!size || !hasData) refuse('corrupt');
  return { mime: 'image/png', ...size, orientation, alpha, lossless: true, picture: kept.flush() };
}

const WEBP_ICC = 0x20;
const WEBP_ALPHA = 0x10;
const WEBP_ANIMATION = 0x02;

function webp(bytes: Bytes): StillImage {
  const end = 8 + le32(bytes, 4);
  if (!(end <= bytes.length)) refuse('corrupt');
  let canvas: { width: number; height: number } | undefined;
  let frame: { width: number; height: number; alpha: boolean; lossless: boolean; chunk: Bytes } | undefined;
  let icc: Bytes | undefined;
  let alpha: Bytes | undefined;
  let orientation = 1;
  let first = true;
  for (let at = 12; at < end; first = false) {
    const type = String.fromCharCode(...bytes.subarray(at, at + 4));
    const length = le32(bytes, at + 4);
    const data = at + 8;
    const next = data + length + (length % 2);
    if (!(next <= end)) refuse('corrupt');
    const chunk = bytes.subarray(at, next);
    if (type === 'VP8X') {
      if (!first || length !== 10) refuse('corrupt');
      if (bytes[data] & WEBP_ANIMATION) refuse('animated');
      canvas = { width: 1 + le24(bytes, data + 4), height: 1 + le24(bytes, data + 7) };
    } else if (type === 'ANIM' || type === 'ANMF') {
      refuse('animated');
    } else if (type === 'ALPH') {
      if (!canvas || alpha || frame) refuse('corrupt');
      alpha = chunk;
    } else if (type === 'VP8 ' || type === 'VP8L') {
      if (frame) refuse('corrupt');
      if (type === 'VP8 ') {
        // A shown key frame, then its start code and two 14-bit edges.
        if (length < 10 || (bytes[data] & 0x11) !== 0x10 || !starts(bytes, data + 3, '\x9d\x01\x2a')) refuse('corrupt');
        const edge = (from: number) => (bytes[from] | (bytes[from + 1] << 8)) & 0x3fff;
        frame = { width: edge(data + 6), height: edge(data + 8), alpha: Boolean(alpha), lossless: false, chunk };
      } else {
        if (alpha || length < 5 || bytes[data] !== 0x2f) refuse('corrupt');
        const bits = le32(bytes, data + 1);
        frame = {
          width: 1 + (bits & 0x3fff), height: 1 + ((bits >>> 14) & 0x3fff),
          alpha: Boolean(bits & 0x10000000), lossless: true, chunk,
        };
      }
    } else if (type === 'ICCP') {
      icc ??= chunk;
    } else if (type === 'EXIF') {
      const from = starts(bytes, data, 'Exif\0\0') ? data + 6 : data;
      orientation = readOrientation(bytes.subarray(from, data + length));
    }
    at = next;
  }
  if (!frame) refuse('corrupt');
  const { width, height } = frame;
  if (canvas && (canvas.width !== width || canvas.height !== height)) refuse('corrupt');

  // Same bitstream in a new container that holds only the frame, its alpha and its colours.
  const chunks = [icc, alpha, frame.chunk].filter((chunk) => chunk !== undefined);
  if (icc || alpha) {
    const header = new Uint8Array(18);
    header.set([0x56, 0x50, 0x38, 0x58, 10, 0, 0, 0]);
    header[8] = (icc ? WEBP_ICC : 0) | (frame.alpha ? WEBP_ALPHA : 0);
    header.set([width - 1, (width - 1) >> 8, (width - 1) >> 16, height - 1, (height - 1) >> 8, (height - 1) >> 16], 12);
    chunks.unshift(header);
  }
  const riff = new Uint8Array(12);
  riff.set([0x52, 0x49, 0x46, 0x46, 0, 0, 0, 0, 0x57, 0x45, 0x42, 0x50]);
  new DataView(riff.buffer).setUint32(4, chunks.reduce((sum, chunk) => sum + chunk.length, 4), true);
  return {
    mime: 'image/webp', width, height, orientation, alpha: frame.alpha, lossless: frame.lossless,
    picture: [riff, ...chunks],
  };
}

/** Orientation of a TIFF block's first directory. Anything unreadable counts as upright. */
function readOrientation(tiff: Bytes): number {
  const little = starts(tiff, 0, 'II*\0');
  if (!little && !starts(tiff, 0, 'MM\0*')) return 1;
  const view = new DataView(tiff.buffer, tiff.byteOffset, tiff.byteLength);
  try {
    const directory = view.getUint32(4, little);
    const entries = view.getUint16(directory, little);
    for (let i = 0; i < entries; i++) {
      const entry = directory + 2 + i * 12;
      if (view.getUint16(entry, little) !== 0x0112 || view.getUint16(entry + 2, little) !== 3) continue;
      const value = view.getUint16(entry + 8, little);
      if (value >= 1 && value <= 8) return value;
    }
  } catch {
    // The directory points outside the block.
  }
  return 1;
}
