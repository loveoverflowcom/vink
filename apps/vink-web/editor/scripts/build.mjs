// Type-checks the runtime, runs the Markdown and image checks, and bundles two files: the editor as
// one ES module, and next to it the image worker as a classic script (`vink-image-worker.js`).
//
//   node scripts/build.mjs <outfile>
//
// Run by `cargo xtask build` after `npm ci`; the outputs are served from /pkg/.

import { writeFileSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const mode = process.argv[2];
const outfile = mode === '--bundle' ? process.argv[3] : mode;
if (!outfile) {
  console.error('usage: node scripts/build.mjs <outfile>');
  process.exit(2);
}

if (mode !== '--bundle') {
  const tsc = spawnSync(process.execPath, [join(root, 'node_modules/typescript/bin/tsc'), '-p', root], {
    stdio: 'inherit',
  });
  if (tsc.status !== 0) {
    console.error('vink-editor: type check failed');
    process.exit(1);
  }

  for (const [script, what] of [['test-markdown.mjs', 'markdown corpus'], ['test-images.mjs', 'image']]) {
    const test = spawnSync(process.execPath, [join(root, 'scripts', script)], { stdio: 'inherit' });
    if (test.status !== 0) {
      console.error(`vink-editor: ${what} checks failed`);
      process.exit(1);
    }
  }
}
if (mode === '--check') process.exit(0);

const bundle = (entry, format, file) =>
  build({
    absWorkingDir: root,
    entryPoints: [entry],
    bundle: true,
    format,
    minify: true,
    target: 'es2022',
    legalComments: 'eof',
    metafile: mode === '--bundle',
    outfile: resolve(file),
  });
const results = await Promise.all([
  bundle('src/editor.ts', 'esm', outfile),
  // prepare.ts starts it by this name from the folder that holds the editor.
  bundle('src/images/worker.ts', 'iife', join(dirname(outfile), 'vink-image-worker.js')),
]);
if (mode === '--bundle') {
  // Additional esbuild outputs (e.g. imported CSS) must be regenerated as a group.
  const known = results.every(({ metafile }) => Object.keys(metafile.outputs).length === 1);
  const inputs = known ? results.flatMap(({ metafile }) => Object.keys(metafile.inputs)) : [];
  writeFileSync(process.argv[4], JSON.stringify([...new Set(inputs)]));
}
