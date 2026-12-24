// WR-08. Chrome blocks one real image URL until Retry. No generated API answers.
import { chooseAudience, openPanel } from './editor-panel.mjs';
import { readImages } from './reader-images-smoke.mjs';

export async function savePictures() {
  const request = async (path, method = 'GET', data) => {
    const raw = data instanceof Blob;
    const response = await fetch('/api/v1' + path, {
      method, headers: { 'Content-Type': raw ? data.type : 'application/json' },
      body: raw ? data : JSON.stringify(data),
    });
    const json = await response.json();
    if (!response.ok) throw new Error(method + ' ' + path + ' ' + response.status + ' ' + json.error?.code);
    return json;
  };
  const doc = source => ({ format: 'markdown', source });
  const draft = await request('/drafts', 'POST', { work_id: crypto.randomUUID(), document: doc('# Sương\n\nĐầu bài') });
  const work = draft.work_id;
  const path = '/drafts/' + work;
  const assets = [];
  for (const [width, height] of [[360, 180], [620, 930]]) {
    const canvas = new OffscreenCanvas(width, height);
    const pen = canvas.getContext('2d');
    if (width > height) {
      pen.fillStyle = '#335544';
      pen.fillRect(0, 0, width, height);
      pen.fillStyle = '#ffffff';
      pen.fillRect(70, 80, 180, 12);
    } else {
      // Dark ink on transparent paper exercises both theme mattes.
      pen.strokeStyle = '#241d2d';
      pen.lineWidth = 9;
      pen.beginPath();
      pen.moveTo(165, 780);
      pen.quadraticCurveTo(410, 380, 270, 160);
      pen.quadraticCurveTo(220, 240, 370, 325);
      pen.quadraticCurveTo(480, 340, 525, 220);
      pen.stroke();
    }
    const png = await canvas.convertToBlob({ type: 'image/png' });
    const hash = new Uint8Array(await crypto.subtle.digest('SHA-256', await png.arrayBuffer()));
    const reservation = await request(path + '/images', 'POST', {
      command_key: crypto.randomUUID(), mime: png.type, bytes: png.size,
      sha256: Array.from(hash, b => b.toString(16).padStart(2, '0')).join(''),
    });
    await request(path + '/images/' + reservation.asset_id + '/content', 'PUT', png);
    assets.push(reservation.asset_id);
  }
  const source = '# Sương\n\nĐầu bài\n\n![Bờ tre](vink-media:' + assets[0] +
    ')\n\nGiữa bài\nGiọt mưa rơi\nNghiêng nhành trúc\nTrắng lưng đồi\n\n![](vink-media:' + assets[1] + ')\n\nCuối bài\n\n![Nguồn ngoài](https://preview-network.invalid/test.png)\n\n'+
    '“Mưa trên phố cũ”\n\n\`![Ví dụ](vink-media:' + crypto.randomUUID() + ')\`';
  const saved = await request(path, 'PUT', { expected_version: draft.version, document: doc(source) });
  return { work, assets, version: saved.version };
}

export async function reviewImages(author, base, check, staff, browser) {
  await author.goto(base + '/desk');
  await author.waitFor("document.documentElement.dataset.hydrated === 'true'", 'desk ready for private snapshot');
  const { work, assets, version } = await author.eval('(' + savePictures.toString() + ')()');
  await author.goto(base + '/desk/' + work);
  await author.waitFor("document.querySelector('#publication')?.dataset.phase === 'ready' && document.querySelector('.cm-content')", 'editor loads the two stored images');
  await openPanel(author);
  await chooseAudience(author, 'public');
  await author.click('#publication-primary');
  await author.waitFor("location.pathname === '/desk'", 'the illustrated work returns to the desk after submission', 30000);
  const submitted = await author.eval("fetch('/api/v1/works/" + work + "/publication/state').then(r => r.json())");
  const revision = submitted.intent?.revision_id;
  const generation = submitted.generation;
  check(revision && submitted.revisions.length === 1 && !submitted.pointer &&
    submitted.revisions[0].moderation === 'pending', 'Editor submits one illustrated revision without publishing it');
  const changed = { expected_version: version, document: { format: 'markdown', source: '# Nháp mới\n\nChỉ còn chữ.' } };
  const saved = await author.eval("fetch('/api/v1/drafts/" + work + "', {method:'PUT', headers:{'Content-Type':'application/json'}, body:" + JSON.stringify(JSON.stringify(changed)) + "}).then(r => r.status)");
  check(saved === 200, 'the current draft no longer contains the submitted images');
  const target = staff ?? author;
  const previous = await target.eval('location.href');
  await target.send('Network.enable');
  await target.send('Network.setBlockedURLs', { urls: ['*/images/' + assets[1] + '/content'] });
  try {
    if (staff) {
      const id = await staff.eval(`fetch('/api/v1/staff/moderation/works/queue').then(r => r.json()).then(rows =>
        rows.find(row => row.revision_id === '${revision}' && row.work_id === '${work}')?.id)`);
      check(Boolean(id), 'the illustrated work has a human case');
      await staff.goto(process.env.VINK_STAFF_ORIGIN + '/moderation/cases/' + id);
      await staff.waitFor("document.querySelector('#image-readiness')?.textContent.includes('1/2') && document.querySelector('[aria-label=\"Thử lại ảnh 2\"]')", 'only the second Staff image fails');
    } else {
      await author.goto(base + '/desk/' + work + '/revisions/' + revision);
      await author.waitFor("document.querySelector('#submitted-content .vk-markdown__picture-problem')", 'one author image fails');
    }
  } finally {
    await target.send('Network.setBlockedURLs', { urls: [] });
  }
  if (staff) {
    await staff.viewport(320, 800);
    await staff.eval("document.documentElement.style.fontSize='200%'; document.documentElement.dataset.theme='dark'");
    await staff.waitFor("document.querySelector('.vk-review-image')?.clientWidth > 0", 'images fit at narrow width');
    const frames = await staff.eval("[...document.querySelectorAll('.vk-review-frame')].map(el => [el.clientWidth, el.clientHeight, el.getBoundingClientRect().right])");
    check(frames.length === 2 && frames.every(([w,h,right],i) => right <= 320 && h > 0 && Math.abs(w-(i ? 2/3 : 2)*h) <= 1),
      'Staff image slots keep landscape and portrait ratios at 320px and 200% text ' + JSON.stringify(frames));
    await staff.eval("document.documentElement.style.removeProperty('font-size'); delete document.documentElement.dataset.theme");
    await staff.viewport(1280, 900);
    await staff.eval(`document.querySelector('[aria-label="Thử lại ảnh 2"]').focus()`);
    await staff.key('Enter');
    await staff.waitFor("document.querySelector('#image-readiness')?.textContent.includes('2/2')", 'Staff retries exactly the failed image');
    check(await staff.eval(`document.querySelector('#work-snapshot-body').innerText.includes('Mô tả: Bờ tre') &&
      document.querySelector('#work-snapshot-body').innerText.includes('Tác giả chưa viết mô tả')`), 'Staff can inspect both descriptions');
    await staff.click('.vk-review-switch button:last-child');
    check(await staff.eval(`document.querySelector('#work-snapshot-body').innerText.includes('vink-media:${assets[0]}')`), 'source retained');
    await staff.click('.vk-review-switch button:first-child');
    await staff.click('[aria-label="Xem lớn ảnh 1"]');
    await staff.waitFor("document.querySelector('#review-viewer[open] img')?.naturalWidth", 'viewer opens');
    await staff.key('ArrowRight');
    await staff.waitFor(`document.querySelector('#review-viewer img')?.src.includes('${assets[1]}')`, 'arrows move to the next image');
    await staff.key('Escape');
    await staff.waitFor(`document.activeElement?.getAttribute('aria-label') === 'Xem lớn ảnh 1'`, 'viewer restores focus');
    await staff.click('#work-case-claim');
    await staff.waitFor("document.querySelector('#work-case-decision')", 'claim through Staff controls');
    await staff.waitFor("document.querySelector('#work-case-decision input[value=approve]')?.disabled === false && document.querySelector('#work-case-decision input[value=reject]')?.disabled === false", 'authorized Staff can approve after all images load');
  } else {
    await author.click('#submitted-content .vk-markdown__picture button');
    await author.waitFor("document.querySelectorAll('#submitted-content img').length === 2 && [...document.querySelectorAll('#submitted-content img')].every(img => img.naturalWidth)", 'submitted revision retries, without draft links');
  }
  const selector = staff ? '#work-snapshot-body img' : '#submitted-content img';
  const urls = await target.eval(`[...document.querySelectorAll('${selector}')].map(img => new URL(img.src).pathname)`);
  check(urls.length === 2 && urls.every((url, i) => url.endsWith('/images/' + assets[i] + '/content') && !url.includes('/drafts/')), 'snapshot image order survives draft changes');
  const withdraw = async () => {
    const status = await author.eval(`fetch('/api/v1/works/${work}/publication/set-private', {method:'POST',
      headers:{'Content-Type':'application/json'}, body:JSON.stringify({command_key:crypto.randomUUID(),expected_generation:${generation}})}).then(r => r.status)`);
    check(status === 200, 'the author withdraws the illustrated submission');
  };
  if (staff) {
    await staff.click('label:has(#work-case-decision-approve)');
    await staff.click('#work-case-conclude');
    await staff.waitFor("document.querySelector('#work-case-state')?.textContent.includes('Đã kết luận')", 'human decision publishes the exact illustrated revision');
    await readImages({base,work,revision,assets,author,check,withdraw,...browser});
  } else await withdraw();
  const result = await target.eval(`fetch('${urls[0]}').then(r => [r.status,r.headers.get('cache-control')])`);
  check(result[0] === (staff ? 404 : 200) && result[1].includes('no-store'), 'after withdrawal only the author keeps submitted access');
  if (staff) await staff.goto(previous);
}
