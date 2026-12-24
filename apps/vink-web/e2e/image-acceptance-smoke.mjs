// #1223: pictures across the whole Web, on one App with its real PostgreSQL and file store.
// editor-images-smoke.mjs checks each rule of the Editor. This file checks what only a journey shows.
// Input is synthetic (CDP): no OS input method, no finger, no screen reader.
import { mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { CM, PICTURES, READY, Traffic, cards, chooseFiles, ids, insert, landed, newDraft, openDesk, place, press, sleep, until } from './editor-images-smoke.mjs';
import { savePictures } from './review-images-smoke.mjs';

const TITLE = '# Mưa qua ngõ';
const FIRST = 'Mưa vừa tạnh bên thềm\n  lá còn run khe khẽ';
const SECOND = 'Tôi đi qua con ngõ cũ\n  tay chạm bờ tường rêu';
const frames = (page) => page.eval('new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))');

/** What a Telex method shows while it composes: marked text that changes until the commit. */
async function telex(page, states) {
  for (const text of states) {
    await page.send('Input.dispatchKeyEvent', { type: 'rawKeyDown', windowsVirtualKeyCode: 229, key: 'Process' });
    await page.send('Input.imeSetComposition', { text, selectionStart: text.length, selectionEnd: text.length });
  }
  await insert(page, states.at(-1));
}

/** UniKey and its relatives compose nothing: they erase the plain letters and type the marked ones. */
async function vni(page, steps) {
  for (const [erase, text] of steps) {
    for (let i = 0; i < erase; i++) await page.key('Backspace');
    await insert(page, text);
  }
}

/** The caret is on screen and nothing (toolbar, action bar, panel) lies over it. */
const caretClear = (page) => page.eval(`(() => { const view = ${CM}, at = view.coordsAtPos(view.state.selection.main.head);
  const top = document.elementFromPoint(Math.max(1, at.left - 1), (at.top + at.bottom) / 2);
  return { clear: at.top >= 0 && at.bottom <= innerHeight && view.contentDOM.contains(top), at: [Math.round(at.top), Math.round(at.bottom)],
    height: innerHeight, over: top?.className ?? null }; })()`);

/**
 * AC-01, one author from an empty /desk/new to the private view. Three pictures between two stanzas,
 * a slow network, the second refused by it, the third late.
 */
export async function pictureJourney(page, { args, check, setEditorScene, openPage }, { name, width, height, phone }) {
  console.log(`pictures from /desk/new to the private view, ${name} (#1223):`);
  const files = resolve(dirname(args.state), 'files');
  mkdirSync(files, { recursive: true });
  await page.send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: phone ? 2 : 1, mobile: phone });
  if (phone) await page.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
  const traffic = new Traffic(page);
  await openDesk(page, args);
  await page.click('#create-draft');
  await page.waitFor(READY, 'an empty draft');
  await page.eval(PICTURES);
  await page.typeInBody(`${TITLE}\n\n${FIRST}\n\n${SECOND}`);
  await place(page, SECOND.split('\n')[0]);

  const commands = () => [...new Set(traffic.keys())];
  let broken = true;
  await traffic.watch((call) => {
    if (call.method === 'POST' && broken && call.key === commands()[1]) return 'lost';
    return call.method === 'PUT' && call.asset === traffic.assets.get(commands()[2]) && 'hold';
  });
  await page.send('Network.emulateNetworkConditions', { offline: false, latency: 250, downloadThroughput: 200_000, uploadThroughput: 60_000 });
  if (phone) {
    const paths = [];
    for (const n of [1, 2, 3]) {
      const data = await page.eval(`__picture(${n}).then((f) => f.arrayBuffer()).then((b) => btoa(String.fromCharCode(...new Uint8Array(b))))`);
      paths.push(join(files, `ten-rieng-${n}.png`));
      writeFileSync(paths.at(-1), Buffer.from(data, 'base64'));
    }
    await chooseFiles(page, () => page.click('#image-entry'), paths);
  } else await page.eval('__paste({ pictures: [1, 2, 3] })');
  await page.waitFor('__cards().length === 3 && __cards().every(({ drawn }) => drawn)', 'three previews');
  check(await page.eval(`location.pathname === '/desk/new' || !${CM}.state.doc.toString().includes('vink-media')`), 'the pictures stand in place before anything is stored');

  // Writing goes on below and above, in both ways a Vietnamese keyboard reaches a browser.
  await insert(page, 'Bỗng ');
  await telex(page, ['d', 'đ', 'đu', 'đư', 'đưo', 'đươ', 'đươn', 'đương', 'đường']);
  await insert(page, ' mưa\n');
  await vni(page, [[0, 'g'], [0, 'i'], [0, 'o'], [1, 'ó'], [0, ' ']]);
  await place(page, 'bên thềm', 'bên thềm'.length);
  await vni(page, [[0, ' '], [0, 'c'], [0, 'u'], [1, 'ũ']]);
  const expected = `${TITLE}\n\n${FIRST.replace('thềm', 'thềm cũ')}\n\nBỗng đường mưa\ngió ${SECOND}`;
  const plain = (source) => source.replace(/!\[(?:\\.|[^\]\\])*\]\(vink-media:[0-9a-f-]{36}\)\n\n/g, '');
  check(plain(await page.body()) === expected, 'every typed letter stands once ' + JSON.stringify(await page.body()));

  await page.waitFor(`location.pathname !== '/desk/new'`, 'version 1 by autosave');
  const draft = await page.eval(`location.pathname.split('/').pop()`);
  await landed(page, 1, 'the first picture');
  await page.waitFor(`__cards().some(({ state }) => state === 'network') && __cards().length === 2`, 'the second picture fails, the third is on its way');
  const [failed, late] = await cards(page);
  check(failed.words === 'Chưa tải được ảnh này.' && late.words === 'Đang tải ảnh 3/3…', 'each picture tells its own state ' + JSON.stringify([failed, late]));
  await until(async () => ids((await page.draft(draft)).document.source).length === 1, 'the words and the first picture save without the other two');

  // Undo takes back the last words, not a picture that arrived or one that waits.
  await place(page, 'rêu', 'rêu'.length);
  await sleep(700);
  const before = await page.body();
  await insert(page, ' ướt đẫm');
  await page.key('z', page.mod);
  check(await page.body() === before && (await cards(page)).length === 2, 'Undo takes back the last words and leaves the pictures');
  await page.key('Z', page.mod | 8);
  check(await page.body() === `${before} ướt đẫm`, 'Redo writes them again');

  // The third answer arrives inside a word typed without a composition, as Gboard does in Chrome on
  // Android. Text that changes under it there costs the word its tone (seen with a real Gboard).
  await traffic.waitHeld(1, 'the late third answer');
  await vni(page, [[0, ' '], [0, 'm'], [0, 'u'], [1, 'ư']]);
  const word = await page.body();
  await traffic.release(traffic.held[0]);
  await sleep(700);
  check(await page.body() === word, 'an answer inside a word waits for its end');
  await vni(page, [[1, 'ừ'], [0, 'n'], [0, 'g'], [0, ' ']]);
  await landed(page, 2, 'the third picture after the word');
  await vni(page, [[1, ''], [0, ' v'], [0, 'u'], [0, 'i']]);
  check((await page.body()).endsWith('ướt đẫm mừng vui'), 'and the word is whole');

  // The description is written while the picture is still missing, then the retry finds its command.
  await press(page, failed.slot, 'Thêm mô tả ảnh 2');
  await insert(page, 'Bến sông [lúc sớm]');
  await page.key('Enter');
  broken = false;
  await traffic.watch(({ method }) => method === 'POST' && 'hold');
  await press(page, failed.slot, 'Thử lại ảnh 2');
  await traffic.waitHeld(1, 'the retried second picture');
  // Another tab takes the front while its answer arrives.
  await place(page, 'mừng vui', 'mừng vui'.length);
  const other = await openPage();
  await other.goto(`${args.base}/desk`);
  await traffic.release(traffic.held[0]);
  await landed(page, 3, 'the second picture, in a tab behind another');
  await other.send('Page.close').catch(() => {});
  await page.send('Page.bringToFront');
  check(await page.eval(`${CM}.hasFocus && ${CM}.state.sliceDoc(${CM}.state.selection.main.head - 8) === 'mừng vui'`), 'coming back, the caret stands behind the last word');
  const order = commands().map((key) => traffic.assets.get(key));
  await page.eval(`document.querySelector('[data-asset="${order[0]}"]').scrollIntoView({ block: 'center' })`);
  await page.eval(`[...document.querySelectorAll('[data-asset="${order[0]}"] button')].find((b) => b.textContent === 'Thêm mô tả ảnh').click()`);
  await insert(page, 'Hiên nhà sau mưa');
  await page.key('Enter');

  const source = await page.body();
  check(source === expected.replace('\n\nBỗng', `\n\n![Hiên nhà sau mưa](vink-media:${order[0]})\n\n![Bến sông \\[lúc sớm\\]](vink-media:${order[1]})\n\n![](vink-media:${order[2]})\n\nBỗng`) + ' ướt đẫm mừng vui',
    'the text is the poem with pictures 1, 2, 3 between its stanzas ' + JSON.stringify(source));
  const sent = traffic.images('PUT').map(({ path }) => path.split('/').at(-2));
  check(commands().length === 3 && sent.length === 3 && new Set(sent).size === 3, 'three commands and three uploads, however often the network failed ' + JSON.stringify({ posts: traffic.keys().length, sent }));
  await page.key('s', page.mod);
  await page.waitStatus('saved');
  await until(async () => (await page.draft(draft)).document.source === source, 'the App holds this text');
  check(JSON.stringify((await page.draft(draft)).images.map(({ asset_id }) => asset_id).sort()) === JSON.stringify([...order].sort()), 'linked to exactly these pictures');
  await page.capture(`image-journey-editor-${name}`, { requiredTargets: ['.vk-image-slot[data-asset]'] });

  // Nothing of this session is left: the database and the store bring everything back.
  await page.send('Network.emulateNetworkConditions', { offline: false, latency: 0, downloadThroughput: -1, uploadThroughput: -1 });
  await traffic.watch(() => null);
  const calls = traffic.requests.filter(({ method, path }) => method !== 'GET' && path.startsWith('/api/v1/drafts')).length;
  await page.reload();
  await page.waitFor(READY, 'the draft after a reload');
  await page.eval(PICTURES);
  check(await page.body() === source, 'a reload opens the same text');
  await place(page, 'lá còn');
  await page.waitFor(`[...document.querySelectorAll('.vk-image-slot[data-asset] img')].some((img) => img.naturalWidth > 0)`, 'stored pictures');
  await page.goto(`${args.base}/desk/${draft}/read`);
  await page.waitFor(`document.querySelectorAll('#draft-read-content img').length === 3`, 'the private view');
  await page.eval(`(async () => { for (const img of document.querySelectorAll('#draft-read-content img')) { img.scrollIntoView(); await img.decode(); } })()`);
  const view = await page.eval(`(() => { const root = document.querySelector('#draft-read-content');
    const at = (text) => { const walk = document.createTreeWalker(root, NodeFilter.SHOW_TEXT); while (walk.nextNode()) if (walk.currentNode.data.includes(text)) return walk.currentNode; };
    const top = (text) => { const node = at(text), range = document.createRange(), from = node.data.indexOf(text); range.setStart(node, from); range.setEnd(node, from + text.length); return Math.round(range.getBoundingClientRect().top); };
    const images = [...root.querySelectorAll('img')];
    return { images: images.map((img) => [new URL(img.src).pathname.split('/').at(-2), img.alt]),
      lines: ['Mưa vừa', 'lá còn', 'Bỗng', 'gió', 'tay chạm'].map(top),
      between: images.every((img) => at('lá còn').compareDocumentPosition(img) & 4 && img.compareDocumentPosition(at('Bỗng')) & 4),
      page: document.documentElement.scrollWidth <= innerWidth + 1 }; })()`);
  check(JSON.stringify(view.images) === JSON.stringify([[order[0], 'Hiên nhà sau mưa'], [order[1], 'Bến sông [lúc sớm]'], [order[2], 'Ảnh']]) && view.between && view.page
    && view.lines.every((top, i) => i === 0 || top > view.lines[i - 1]), 'the view shows them in order between the stanzas, every verse on its own line ' + JSON.stringify(view));
  check(traffic.requests.filter(({ method, path }) => method !== 'GET' && path.startsWith('/api/v1/drafts')).length === calls, 'opening and reading write nothing');
  await page.capture(`image-journey-read-${name}`, { requiredTargets: ['#draft-read-content img'] });

  // AC-03: the last verse under the pictures stays visible where little of the page is left, as above
  // an on-screen keyboard.
  await page.goto(`${args.base}/desk/${draft}`);
  await page.waitFor(READY, 'writing again');
  if (phone) {
    for (const [scale, visible] of [[100, 420], [200, 420]]) {
      await setEditorScene(page, { width: 320, height: visible, scale, theme: 'light' });
      await place(page, 'mừng vui', 'mừng vui'.length);
      await insert(page, ' a');
      await page.key('Backspace');
      await page.key('Backspace');
      await frames(page);
      const caret = await caretClear(page);
      check(caret.clear, `the caret is in view and uncovered at 320×${visible}, text ${scale}% ` + JSON.stringify(caret));
    }
    await setEditorScene(page, { width, height, scale: 100, theme: 'light' });
    await page.send('Emulation.setTouchEmulationEnabled', { enabled: false });
  } else await keyboardOnly(page, check);
  await page.waitStatus('saved');
  check(await page.body() === source, 'and the text is still the one that was saved');
  await traffic.close();
}

/** AC-03: Tab enters the pictures, reaches every action by its name and leaves again. */
async function keyboardOnly(page, check) {
  await page.eval(`${CM}.dispatch({ selection: { anchor: ${CM}.state.doc.toString().indexOf('![') }, scrollIntoView: true })`);
  await page.waitFor(`document.querySelectorAll('.vk-image-slot[data-asset] img').length === 3`, 'three pictures near the caret');
  await page.eval(`${CM}.focus()`);
  const seen = [];
  let left = false;
  for (let i = 0; i < 24 && !left; i++) {
    await page.key('Tab');
    const at = await page.eval(`(() => { const el = document.activeElement, card = el.closest('.vk-image-slot');
      const ring = getComputedStyle(el);
      return { card: card?.dataset.asset ?? null, group: card?.getAttribute('aria-label'), name: el.getAttribute('aria-label') ?? el.textContent,
        ring: ring.outlineStyle !== 'none' && parseFloat(ring.outlineWidth) > 0 || ring.boxShadow !== 'none',
        shown: el.getBoundingClientRect().top >= 0 && el.getBoundingClientRect().bottom <= innerHeight }; })()`);
    if (at.card) seen.push(at);
    else left = seen.length > 0;
  }
  const groups = [...new Set(seen.map(({ group }) => group))];
  check(left && seen.length === 6 && seen.every(({ ring, shown }) => ring && shown) &&
    JSON.stringify(groups) === JSON.stringify(['Ảnh: Hiên nhà sau mưa', 'Ảnh: Bến sông [lúc sớm]', 'Ảnh']),
    'Tab passes remove and describe of each picture, visibly, and goes on to the page ' + JSON.stringify(seen.map(({ group, name, ring, shown }) => [group, name, ring, shown])));
  const { nodes } = await page.send('Accessibility.getFullAXTree');
  const named = (role) => nodes.filter((node) => node.role?.value === role).map((node) => node.name?.value);
  check(['Hiên nhà sau mưa', 'Bến sông [lúc sớm]', 'Ảnh'].every((alt) => named('image').includes(alt)) && groups.every((group) => named('group').includes(group)),
    'the accessibility tree names each picture and its group ' + JSON.stringify(named('image')));
}

/**
 * AC-02 without a replaced answer: the App's volume is gone, then the work is full. `media` is the
 * store of the running App.
 */
export async function pictureFaults(page, { args, check }) {
  console.log('a missing volume and a full work, answered by the App itself (#1223):');
  const media = resolve(dirname(args.state), 'media'), away = `${media}-away`;
  await page.viewport(1440);
  const traffic = new Traffic(page);
  const draft = await newDraft(page, args, `${TITLE}\n\n${FIRST}\n\n${SECOND}`);
  await page.eval('__paste({ pictures: [1] })');
  await landed(page, 1, 'a picture while the volume is there');
  await page.waitStatus('saved');
  renameSync(media, away);
  try {
    await page.eval('__paste({ pictures: [2] })');
    await page.waitFor(`__cards()[0]?.state === 'network'`, 'the App cannot store');
    const answers = traffic.images('PUT').slice(1).map(({ status }) => status);
    check(answers.length === 3 && answers.every((status) => status === 503), 'the App answered 503 to each automatic attempt ' + JSON.stringify(answers));
    await insert(page, ' Vẫn viết.');
    await until(async () => (await page.draft(draft)).document.source.includes('Vẫn viết.'), 'words save without the volume');
    check((await page.draft(draft)).images.length === 1, 'and the stored picture stays linked');
    await page.click('#back-to-desk');
    await page.waitFor(`document.querySelector('[data-testid="leave-editor"]')?.open`, 'the leave question');
    await page.click('#leave-discard');
    await page.waitFor(`location.pathname === '/desk' && !document.querySelector('.cm-editor')`, 'the desk');

    // Reopened without the volume: the reference and its description are there, the bytes are not.
    await page.goto(`${args.base}/desk/${draft}`);
    await page.waitFor(READY, 'the draft without its volume');
    await page.eval(PICTURES);
    await place(page, 'lá còn');
    await page.waitFor(`document.querySelector('.vk-image-slot[data-asset]')?.dataset.state === 'unshown'`, 'the picture cannot be shown');
    const told = await page.eval(`document.querySelector('.vk-image-slot[data-asset] .vk-image-slot__state').textContent`);
    check(told === 'Chưa xem được ảnh. Ảnh vẫn còn trong bản nháp.', 'the card does not call it lost ' + told);
    await place(page, 'Vẫn viết.', 'Vẫn viết.'.length);
    await insert(page, ' Và sửa.');
    await until(async () => (await page.draft(draft)).document.source.includes('Và sửa.'), 'the reopened draft saves');
    check((await page.draft(draft)).images.length === 1, 'editing without the volume does not unlink the picture');
    await page.capture('image-faults-volume', { requiredTargets: ['.vk-image-slot[data-state="unshown"]'] });
  } finally {
    renameSync(away, media);
  }
  await page.eval(`document.querySelector('.vk-image-slot[data-asset] button').focus()`);
  await page.key('Enter');
  await page.waitFor(`document.querySelector('.vk-image-slot[data-asset] img')?.naturalWidth > 0`, 'the same card shows it once the volume is back');

  // The trial limit of one work, reached through the same API.
  const filled = await page.eval(`(async () => {
    const png = await (await __picture(3, { width: 8, height: 8 })).arrayBuffer();
    const sha256 = [...new Uint8Array(await crypto.subtle.digest('SHA-256', png))].map((b) => b.toString(16).padStart(2, '0')).join('');
    for (let stored = 0; stored < 80; stored++) {
      const reserve = await fetch('/api/v1/drafts/${draft}/images', { method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ command_key: crypto.randomUUID(), mime: 'image/png', bytes: png.byteLength, sha256 }) });
      const answer = await reserve.json();
      if (!reserve.ok) return { stored, status: reserve.status, code: answer.error.code };
      const put = await fetch('/api/v1/drafts/${draft}/images/' + answer.asset_id + '/content', { method: 'PUT', headers: { 'content-type': 'image/png' }, body: png });
      if (!put.ok) return { stored, status: put.status };
    }
  })()`);
  check(filled.code === 'image_quota_exceeded' && filled.stored > 50, 'the App itself closes a full work ' + JSON.stringify(filled));
  await place(page, 'Và sửa.', 'Và sửa.'.length);
  await page.eval('__paste({ pictures: [4] })');
  await page.waitFor(`__cards()[0]?.state === 'quota'`, 'a picture over the limit');
  await insert(page, ' Còn chỗ cho chữ.');
  await until(async () => (await page.draft(draft)).document.source.includes('Còn chỗ cho chữ.'), 'a full work still takes words');
  const [full] = await cards(page);
  check(full.words === 'Đã hết chỗ cho ảnh mới.', 'the card names the limit ' + JSON.stringify(full));
  await press(page, full.slot, 'Bỏ ảnh');
  await page.waitStatus('saved');
  const kept = await page.draft(draft);
  writeFileSync(args.state, JSON.stringify({ draft, source: kept.document.source, assets: kept.images.map(({ asset_id }) => asset_id) }));
  await traffic.close();
}

/**
 * AC-05: the way back. The same database and store behind an App that takes no new picture: what was
 * stored is read and edited, nothing is offered, nothing is lost by saving.
 */
export async function picturesReadOnly(page, { args, check }) {
  console.log('intake switched off, stored pictures still open (#1223):');
  const { draft, source, assets } = JSON.parse(readFileSync(args.state, 'utf8'));
  await page.viewport(1440);
  const traffic = new Traffic(page);
  await page.goto(`${args.base}/desk/${draft}`);
  await page.waitFor(READY, 'the draft under the reading App');
  await page.eval(PICTURES);
  await place(page, 'lá còn');
  await page.waitFor(`document.querySelector('.vk-image-slot[data-asset="${assets[0]}"] img')?.naturalWidth > 0`, 'the stored picture');
  check(await page.eval(`!document.querySelector('meta[name="vink-work-images"], #image-entry, [data-vink-editor] input[type=file]')`) && await page.body() === source,
    'the draft opens as it was, without a way to add a picture');
  await place(page, 'Vẫn viết.', 'Vẫn viết.'.length);
  await page.eval(`__paste({ pictures: [5], text: ' Chữ dán.' })`);
  await until(async () => (await page.draft(draft)).document.source.includes('Chữ dán.'), 'words are saved');
  const kept = await page.draft(draft);
  check(kept.document.source === source.replace('Vẫn viết.', 'Vẫn viết. Chữ dán.') && JSON.stringify(kept.images.map(({ asset_id }) => asset_id)) === JSON.stringify(assets)
    && (await cards(page)).length === 0, 'a mixed paste keeps its words, and saving keeps the link');
  const refused = await page.eval(`fetch('/api/v1/drafts/${draft}/images', { method: 'POST', headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ command_key: crypto.randomUUID(), mime: 'image/png', bytes: 10, sha256: 'a'.repeat(64) }) }).then((r) => r.status)`);
  check(refused === 404, 'the endpoint takes nothing either ' + refused);
  await page.goto(`${args.base}/desk/${draft}/read`);
  await page.waitFor(`document.querySelector('#draft-read-content img')?.naturalWidth > 0`, 'and the private view shows it');
  await traffic.close();
}

/**
 * AC-02: readers of an illustrated work while its author replaces the pictures. `api` holds the
 * calls the publication scenario already makes as the author and as the moderator.
 */
export async function replacedPictures(author, mod, base, check, { post, stateOf, openCase, conclude }) {
  console.log('readers while an illustrated work changes its pictures (#1223):');
  await author.goto(`${base}/desk`);
  await author.waitFor(`document.documentElement.dataset.hydrated === 'true'`, 'desk before the second version');
  const { work, assets: [kept, dropped], version } = await author.eval(`(${savePictures})()`);
  const submit = async (draft) => {
    const taken = await post(author, `/api/v1/works/${work}/snapshots`, { command_key: crypto.randomUUID(), expected_draft_version: draft, expected_metadata_version: 1 });
    if (taken.status !== 201) throw new Error(`snapshot ${taken.status} ${JSON.stringify(taken.body)}`);
    const { generation } = await stateOf(author, work);
    const asked = await post(author, `/api/v1/works/${work}/publication/request-public`, { command_key: crypto.randomUUID(), expected_generation: generation, revision_id: taken.body.revision_id });
    if (asked.status !== 200) throw new Error(`request-public ${asked.status} ${JSON.stringify(asked.body)}`);
    return taken.body.revision_id;
  };
  const url = (revision, asset) => `${base}/api/v1/works/${work}/reader/${revision}/images/${asset}/content`;
  // A guest in Node: no cookie, no cache, and the validator an old tab would send.
  const guest = async (revision, asset, tag) => {
    const answers = [];
    for (const method of ['GET', 'HEAD']) for (const headers of tag ? [{}, { 'if-none-match': tag }] : [{}]) answers.push((await fetch(url(revision, asset), { method, headers })).status);
    return [...new Set(answers)].join();
  };
  const shown = async () => { const read = await (await fetch(`${base}/api/v1/works/${work}/reader`)).json(); return [read.revision_id, (read.images ?? []).map(({ asset_id }) => asset_id).sort().join()]; };

  const a = await submit(version);
  check(await guest(a, kept) === '404', 'a submitted picture has no public address yet');
  await conclude(mod, await openCase(mod, work, a), 'approved', 'Phù hợp chính sách (verify web)');
  const tags = Object.fromEntries(await Promise.all([kept, dropped].map(async (asset) => [asset, (await fetch(url(a, asset))).headers.get('etag')])));
  check(await guest(a, kept) === '200' && await guest(a, dropped) === '200', 'version A shows both pictures');

  // B keeps the first picture and drops the second.
  const written = await author.eval(`fetch('/api/v1/drafts/${work}', { method: 'PUT', headers: { 'content-type': 'application/json' },
    body: ${JSON.stringify(JSON.stringify({ expected_version: version, document: { format: 'markdown', source: `# Sương\n\nBản hai\n\n![Bờ tre mới](vink-media:${kept})` } }))} }).then((r) => r.json())`);
  const b = await submit(written.version);
  check(JSON.stringify(await shown()) === JSON.stringify([a, [kept, dropped].sort().join()]) && await guest(a, dropped) === '200' && await guest(b, kept) === '404',
    'while B waits, readers keep A with its pictures and cannot reach B');
  await conclude(mod, await openCase(mod, work, b), 'approved', 'Phù hợp chính sách (verify web)');
  check(JSON.stringify(await shown()) === JSON.stringify([b, kept]) && await guest(b, kept) === '200', 'B replaces A with its one picture');
  check(await guest(a, dropped, tags[dropped]) === '404' && await guest(a, kept, tags[kept]) === '404' && await guest(b, dropped) === '404',
    'the addresses of A stop, also with their old validator and for the picture both versions use');

  const { generation } = await stateOf(author, work);
  const tag = (await fetch(url(b, kept))).headers.get('etag');
  const gone = await post(author, `/api/v1/works/${work}/publication/set-private`, { command_key: crypto.randomUUID(), expected_generation: generation });
  check(gone.status === 200 && await guest(b, kept, tag) === '404' && await guest(a, kept, tags[kept]) === '404', 'after the withdrawal no address of either version answers');
  const own = await author.eval(`fetch('/api/v1/drafts/${work}/images/${kept}/content').then((r) => r.status)`);
  check(own === 200, 'the author still reads the picture of the draft');
}
