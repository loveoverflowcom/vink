import { focusMarkerRect } from './editor-paper-first-smoke.mjs';

// #1141: one editor for the H1 and body. Real App/PostgreSQL, synthetic input via CDP.
export async function editorWriting(page, { args, check, setEditorScene, captureEditorScene }) {
  const titleSelector = '.cm-line';
  const ready = `document.querySelector('.cm-content[contenteditable=true]')`;
  const view = `document.querySelector('.cm-content').cmTile.root.view`;
  const raw = `${view}.state.doc.toString()`;
  const selection = `JSON.stringify(__writingView.state.selection.toJSON())`;
  const title = 'Những ngày mưa ở khuỷu đường cũ — '.repeat(6).slice(0, 200);
  const body = '  Thơ nghiêng — tiếng Việt\n\n\n    Khổ hai\n  dòng thụt vào\n\n' + 'Đoạn văn dài vẫn giữ dấu, khoảng trắng và dấu chấm. '.repeat(20);
  await page.viewport(1440);
  await page.goto(`${args.base}/desk`);
  await page.waitFor(`document.querySelector('#create-draft') && document.documentElement.dataset.hydrated === 'true'`, 'writing desk');
  await page.click('#create-draft'); await page.waitFor(ready, 'writing editor');
  const workId = await page.eval(`location.pathname.split('/').pop()`);
  const source = '# ' + title + '\n\n' + body;
  await page.typeInBody(source);
  await page.click('#save'); await page.waitStatus('saved');
  const saved = await page.draft(workId);
  await page.eval(`window.__writingView=${view}; __writingView.focus(); __writingView.dispatch({selection:{anchor:24,head:10},scrollIntoView:true})`);
  const selected = await page.eval(selection);
  const beforeRaw = await page.eval(raw);
  check(beforeRaw === source && saved.document.source === source && saved.title === title.trim(), 'raw poem retains multiple blank lines, indent and prose after ACK');
  let writes = 0;
  const listener = event => {
    if (event.sessionId === page.sessionId && event.method === 'Network.requestWillBeSent' && event.params.request.method === 'PUT' && event.params.request.url.endsWith(`/drafts/${workId}`)) writes++;
  };
  page.cdp.listeners.push(listener);
  const same = `!document.querySelector('#draft-title') && __writingView===${view} && document.querySelectorAll('.cm-editor').length===1`;
  try {
    check(await page.eval(`!document.querySelector('#draft-title-details, #draft-title-full, #edit-full-title')`), 'no disclosure or duplicate title');
    for (const width of [320,390,834,1440]) for (const scale of [100,200]) for (const theme of ['light','dark']) {
      const scene = {width,height:900,scale,theme};
      await setEditorScene(page,scene);
      const geometry = await page.eval(`(() => {
        const field = document.querySelector('.cm-content');
        return {width:field.clientWidth, scroll:field.scrollWidth, overflow:document.documentElement.scrollWidth>innerWidth+1};
      })()`);
      check(!geometry.overflow && geometry.scroll <= geometry.width + 1, 'long H1 wraps with the poem ' + JSON.stringify({scene, geometry}));
      check(await page.eval(same) && await page.eval(selection) === selected && await page.eval(raw) === beforeRaw, 'reflow preserves editor, selection and source');
      await captureEditorScene(page,'writing-title-wrap',scene,{fixture:{title,body},geometry,anchor:titleSelector});
    }
    const after = await page.draft(workId);
    check(writes===0 && after.version===saved.version && after.document.source===source && await page.status()==='saved', 'layout changes do not mark dirty or write');
    await setEditorScene(page,{width:320,height:420,scale:200,theme:'dark'});
    await page.eval(`__writingView.focus(); __writingView.dispatch({selection:{anchor:__writingView.state.doc.length},scrollIntoView:true})`);
    const beforeEnter=writes;
    const tail='\n  Dòng cuối thụt vào';
    await page.typeInBody(tail);
    // Separate the two real history groups; Enter itself must not copy the indent.
    await new Promise(resolve=>setTimeout(resolve,700));
    await page.key('Enter');
    check(await page.eval(raw)===beforeRaw+tail+'\n' && writes===beforeEnter,'body Enter adds only a newline, never submits or copies indent');
    await page.key('z',page.mod);
    check(await page.eval(raw)===beforeRaw+tail,'body undo reverses Enter after title and layout interactions');
    await page.key('Z',page.mod|8);
    check(await page.eval(raw)===beforeRaw+tail+'\n','body redo retains the same history');
    await page.key('z',page.mod); await page.key('z',page.mod);
    check(await page.eval(raw)===beforeRaw && await page.eval(same),'body undo restores the exact original raw buffer');
    await page.key('s',page.mod); await page.waitStatus('saved');
    await page.eval(`document.querySelector('.cm-content').focus({preventScroll:true})`);
    await page.eval('new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)))');
    const bodyBefore = await page.eval(`${view}.state.selection.toJSON()`);
    const bodyAtScroll = await page.eval(`(async () => {
      const field = document.querySelector('.cm-content');
      const host = field.closest('.vk-editor-body');
      window.scrollBy(0, host.getBoundingClientRect().top + 64);
      await new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)));
      const style = getComputedStyle(field);
      return {focused: document.activeElement === field, host: host.getBoundingClientRect().toJSON(),
        inset: parseFloat(style.paddingTop), lineHeight: parseFloat(style.lineHeight), viewport: innerHeight};
    })()`);
    const bodyMarker = await focusMarkerRect(page, '.vk-editor-paper .vk-editor-body');
    check(bodyAtScroll.focused && bodyAtScroll.host.top < 0 && bodyMarker &&
      Math.abs(bodyMarker.top - bodyAtScroll.inset) <= 1 &&
      Math.abs(bodyMarker.bottom - bodyMarker.top - bodyAtScroll.lineHeight) <= 1 &&
      bodyMarker.bottom <= Math.min(bodyAtScroll.viewport, bodyAtScroll.host.bottom) + 1 &&
      await page.eval(`${same} && JSON.stringify(${view}.state.selection.toJSON()) === ${JSON.stringify(JSON.stringify(bodyBefore))}`),
      '#842 short viewport keeps the body focus cue visible while scrolling with the same selection ' +
        JSON.stringify({bodyAtScroll, bodyMarker}));
    await page.capture('writing-long-body-focus-320-200-dark', {
      scenario: 'long body focus 320x420 text 200', geometry: {...bodyAtScroll, marker: bodyMarker},
    });
    const {nodes}=await page.send('Accessibility.getFullAXTree');
    check(nodes.filter(n=>n.role?.value==='textbox' && n.name?.value==='Nội dung bài viết').length===1 &&
      !nodes.some(n=>n.name?.value==='Tiêu đề' || n.name?.value==='Định dạng bản thảo'),'one accessible writing surface');
  } catch(error) {
    await page.capture('writing-failure');
    throw error;
  } finally {
    page.cdp.listeners=page.cdp.listeners.filter(x=>x!==listener);
    await page.send('Emulation.setEmulatedMedia',{features:[]});
    await setEditorScene(page,{width:1440,height:900,scale:100,theme:'light'});
  }
}
