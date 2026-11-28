// Brotli q11 variants for the Pages packager (#491). stdin: {"<sha256>": "<source path>"}; argv: output dir.
// Each variant is written as <sha256>.br only after it decodes back to bytes with that SHA-256 and
// is smaller than the source. stdout: {"<sha256>": {"bytes": n, "sha256": "<sha256 of .br>"}}.
import { createHash } from 'node:crypto';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { promisify } from 'node:util';
import { brotliCompress, brotliDecompressSync, constants } from 'node:zlib';

const compress = promisify(brotliCompress);
const digest = bytes => createHash('sha256').update(bytes).digest('hex');
const [out] = process.argv.slice(2);
if (!out) throw Error('usage: precompress.mjs <out dir> < jobs.json');
const jobs = JSON.parse(readFileSync(0, 'utf8'));
mkdirSync(out, { recursive: true });
const result = {};
// zlib runs each job on the libuv pool, so independent files compress in parallel.
await Promise.all(Object.entries(jobs).map(async ([sha, source]) => {
  if (!/^[0-9a-f]{64}$/.test(sha)) throw Error('invalid digest ' + sha);
  const data = readFileSync(source);
  if (digest(data) !== sha) throw Error('source does not match its digest: ' + source);
  const br = await compress(data, { params: {
    [constants.BROTLI_PARAM_QUALITY]: constants.BROTLI_MAX_QUALITY,
    [constants.BROTLI_PARAM_LGWIN]: constants.BROTLI_MAX_WINDOW_BITS,
    [constants.BROTLI_PARAM_SIZE_HINT]: data.length,
  } });
  if (digest(brotliDecompressSync(br)) !== sha) throw Error('Brotli round trip changed ' + source);
  if (br.length >= data.length) return;
  writeFileSync(join(out, sha + '.br'), br);
  result[sha] = { bytes: br.length, sha256: digest(br) };
}));
process.stdout.write(JSON.stringify(result) + '\n');
