import { focusMarkerRect } from './editor-paper-first-smoke.mjs';

// #709/#842: one native wrapping title control. Real App/PostgreSQL, synthetic input via CDP.
export async function editorWriting(page, { args, check, setEditorScene, captureEditorScene, editorTarget, fitsEditorAction }) {
  const titleSelector = '#draft-title';
  const ready = `document.querySelector('.cm-content[contenteditable=true]')`;
  const view = `document.querySelector('.cm-content').cmTile.root.view`;
  const raw = `${view}.state.doc.toString()`;
  const selection = `JSON.stringify([__writingTitle.selectionStart,__writingTitle.selectionEnd,__writingTitle.selectionDirection])`;
  const title = 'Những ngày mưa ở khuỷu đường cũ — '.repeat(6).slice(0, 200);
  const body = '  Thơ nghiêng — tiếng Việt\n\n\n    Khổ hai\n  dòng thụt vào\n\n' + 'Đoạn văn dài vẫn giữ dấu, khoảng trắng và dấu chấm. '.repeat(20);
  await page.viewport(1440);
  await page.goto(`${args.base}/ban-viet`);
  await page.waitFor(`document.querySelector('#create-draft') && document.documentElement.dataset.hydrated === 'true'`, 'writing desk');
  await page.click('#create-draft'); await page.waitFor(ready, 'writing editor');
  const workId = await page.eval(`location.pathname.split('/').pop()`);
  await page.typeAtEnd(titleSelector, title);
  await page.typeInBody(body);
  await page.click('#save'); await page.waitStatus('saved');
  const saved = await page.draft(workId);
  await page.eval(`window.__writingTitle=document.querySelector('#draft-title'); window.__writingView=${view}; __writingTitle.focus(); __writingTitle.setSelectionRange(10,24,'backward')`);
  const selected = await page.eval(selection);
  const beforeRaw = await page.eval(raw);
  const bodySelection = await page.eval(`${view}.state.selection.toJSON()`);
  check(beforeRaw === body, 'raw poem retains multiple blank lines, indent and prose after ACK');
  let writes = 0;
  const listener = event => {
    if (event.sessionId === page.sessionId && event.method === 'Network.requestWillBeSent' && event.params.request.method === 'PUT' && event.params.request.url.endsWith(`/drafts/${workId}`)) writes++;
  };
  page.cdp.listeners.push(listener);
  const same = `__writingTitle===document.querySelector('#draft-title') && __writingView===${view} && document.querySelectorAll('.cm-editor').length===1`;
  try {
    check(await page.eval(`!document.querySelector('#draft-title-details, #draft-title-full, #edit-full-title')`), 'no disclosure or duplicate title');
    for (const width of [320,390,834,1440]) for (const scale of [100,200]) for (const theme of ['light','dark']) {
      const scene = {width,height:900,scale,theme};
      await setEditorScene(page,scene);
      const geometry = await page.eval(`(() => { const e=__writingTitle, r=e.getBoundingClientRect(); return {clientWidth:e.clientWidth,scrollWidth:e.scrollWidth,clientHeight:e.clientHeight,scrollHeight:e.scrollHeight,rect:r.toJSON(),overflow:document.documentElement.scrollWidth>document.documentElement.clientWidth+1}; })()`);
      check(await page.eval(`__writingTitle.value === ${JSON.stringify(title)}`) && geometry.scrollWidth<=geometry.clientWidth+1 && geometry.scrollHeight<=geometry.clientHeight+1 && !geometry.overflow, `${width}/${scale}/${theme}: title fits without internal or page overflow ${JSON.stringify(geometry)}`);
      check(await page.eval(same) && await page.eval(selection) === selected && await page.eval(raw) === beforeRaw && JSON.stringify(await page.eval(`${view}.state.selection.toJSON()`)) === JSON.stringify(bodySelection), 'reflow preserves node, title selection and body');
      await page.eval(`__writingTitle.scrollIntoView({block:'start',behavior:'instant'})`);
      await captureEditorScene(page,'writing-title-wrap',scene,{fixture:{title,body},geometry,anchor:titleSelector});
    }
    await setEditorScene(page,{width:320,height:900,scale:100,theme:'light'});
    await page.eval(`(async () => {
      const paper=__writingTitle.closest('.vk-editor-paper');
      const fallback=getComputedStyle(__writingTitle).fontFamily;
      paper.style.setProperty('--vk-font-reading','"Vink Wide Title Test", '+fallback);
      window.__wideTitleFace=await new FontFace('Vink Wide Title Test','url(/pkg/fonts/literata-variable.woff2)',{sizeAdjust:'240%',weight:'200 900'}).load();
      document.fonts.add(__wideTitleFace);
      await new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)));
    })()`);
    const fontGeometry=await page.eval(`({scrollHeight:__writingTitle.scrollHeight,clientHeight:__writingTitle.clientHeight,scrollWidth:__writingTitle.scrollWidth,clientWidth:__writingTitle.clientWidth,same:${same},selection:${selection},raw:${raw}})`);
    const fontFits=fontGeometry.scrollHeight<=fontGeometry.clientHeight+1 && fontGeometry.scrollWidth<=fontGeometry.clientWidth+1 && fontGeometry.same && fontGeometry.selection===selected && fontGeometry.raw===beforeRaw;
    await page.eval(`document.fonts.delete(__wideTitleFace); __writingTitle.closest('.vk-editor-paper').style.removeProperty('--vk-font-reading')`);
    const after = await page.draft(workId);
    check(writes===0 && after.version===saved.version && JSON.stringify(after.document)===JSON.stringify(saved.document) && await page.status()==='saved', 'layout changes do not mark dirty or write');
    // Native title history and caret in the middle of an NFD string, mirrored verbatim.
    await setEditorScene(page,{width:390,height:420,scale:200,theme:'dark'});
    const replace = async text => {
      await page.eval(`__writingTitle.focus(); __writingTitle.select()`);
      await page.send('Input.insertText',{text});
    };
    const nfd='Tiếng Việt — ở khuỷu đường'.normalize('NFD');
    await replace(nfd);
    await page.eval(`__writingTitle.setSelectionRange(5,5)`);
    await page.send('Input.insertText',{text:'X'});
    const edited=nfd.slice(0,5)+'X'+nfd.slice(5);
    check(await page.eval(`__writingTitle.value===${JSON.stringify(edited)} && __writingTitle.selectionStart===6`), 'middle insertion preserves NFD and caret');
    for (const [command,expected] of [['undo',nfd],['redo',edited]]) {
      await page.send('Input.dispatchKeyEvent',{type:'keyDown',key:'z',code:'KeyZ',modifiers:page.mod,commands:[command]});
      await page.send('Input.dispatchKeyEvent',{type:'keyUp',key:'z',code:'KeyZ',modifiers:page.mod});
      check(await page.eval(`__writingTitle.value===${JSON.stringify(expected)}`), `native ${command} updates the same title state`);
    }
    await page.key('ArrowLeft',8);
    check(await page.eval(`__writingTitle.selectionDirection==='backward' && __writingTitle.selectionEnd>__writingTitle.selectionStart`), 'Shift+Left retains a directional native selection');
    await page.click('.vk-editor-heading__back'); await page.waitFor(`document.querySelector('#leave-editor').open`,'title leave guard');
    const held=await page.eval(selection); await page.key('Escape');
    await page.waitFor(`document.activeElement===__writingTitle`,'cancel returns title focus');
    check(await page.eval(selection)===held && await page.eval(same), 'cancel preserves title selection and editor identity');

    // Compare committed insertion with an unbound native input, including its real UTF-16
    // maxlength behavior. This is not clipboard/Word/Docs or OS IME evidence.
    await page.eval(`window.__nativeTitle=document.createElement('input'); __nativeTitle.maxLength=200; document.body.append(__nativeTitle)`);
    for (const sample of ['ắ'.repeat(199),'ắ'.repeat(200),'ắ'.repeat(201),'a'.repeat(198)+'😀','a'.repeat(199)+'😀',nfd,'a'.repeat(200),'  Tiếng  Việt  ','a\nb','a\r\nb','a\tb','a\u2028b','a\u2029b']) {
      await page.eval(`__nativeTitle.focus(); __nativeTitle.select()`); await page.send('Input.insertText',{text:sample});
      const native=await page.eval(`__nativeTitle.value`);
      await replace(sample);
      const actual=await page.eval(`__writingTitle.value`);
      check(await page.eval(`__writingTitle.value===${JSON.stringify(native)} && __writingTitle.maxLength===200 && __writingTitle.name==='title' && __writingTitle.placeholder==='Chưa đặt tên' && __writingTitle.autocomplete==='off' && __writingTitle.labels[0].textContent==='Tiêu đề' && ${same}`), 'title retains native insertion/limit/label/name/identity for '+JSON.stringify(sample.slice(0,24))+' expected='+JSON.stringify(native)+' actual='+JSON.stringify(actual));
    }
    await page.eval(`__nativeTitle.remove()`);
    // API boundary is deliberately independent of HTML's UTF-16 restriction.
    for (const [sample,accepted] of [['ắ'.repeat(199),true],['ắ'.repeat(200),true],['ắ'.repeat(201),false],['ắ'.repeat(200).normalize('NFD'),true],['😀'.repeat(200),true],['  Tiếng Việt  ',true],['a\nb',false],['a\r\nb',false],['a\tb',false],['a\u2028b',false],['a\u2029b',false]]) {
      const result=await page.eval(`(async()=>{ const created=await fetch('/api/v1/drafts',{method:'POST'}).then(r=>r.json()); const r=await fetch('/api/v1/drafts/'+created.work_id,{method:'PUT',headers:{'content-type':'application/json'},body:JSON.stringify({expected_version:created.version,title:${JSON.stringify(sample)},document:${JSON.stringify(saved.document)}})}); return {ok:r.ok,status:r.status,body:await r.json(),stored:await fetch('/api/v1/drafts/'+created.work_id).then(r=>r.json())}; })()`);
      check(result.ok===accepted && (accepted ? result.stored.title===sample.trim().normalize('NFC') && result.stored.version===2 : result.status===422 && result.stored.version===1), `real API title trim/NFC/scalar boundary ${sample.length}/${[...sample].length} accepted=${accepted} ${result.ok===accepted ? '' : JSON.stringify(result)}`);
    }
    await replace(title);
    await replace('m');
    check(await page.eval(`document.activeElement===__writingTitle && __writingTitle.selectionStart===1 && __writingTitle.selectionEnd===1`), 'shortening the title leaves the caret in the title');
    const priorWrites=writes;
    await page.send('Input.imeSetComposition',{text:'ư',selectionStart:1,selectionEnd:1});
    check(await page.eval(`document.activeElement===__writingTitle && __writingTitle.value==='mư' && ${same}`), 'composition keeps focus and preedit text in the same title input');
    await page.key('Enter'); await page.key('s',page.mod);
    check(writes===priorWrites,'title composition Enter/shortcut never saves partial syllables');
    await page.send('Input.insertText',{text:'ưa'});
    await page.key('Enter'); await page.waitStatus('saved');
    check(writes===priorWrites+1 && (await page.draft(workId)).title===await page.eval(`__writingTitle.value`),'title Enter after composition sends exactly one acknowledged save');
    await replace(nfd);
    await page.key('s',page.mod); await page.waitStatus('saved');
    check((await page.draft(workId)).title===nfd.normalize('NFC') && await page.eval(`__writingTitle.value`)===nfd,'shortcut saves NFC at server without overwriting the live NFD title');
    check(await page.eval(`!document.querySelector('#preview, #draft-preview') && __writingTitle.value === ${JSON.stringify(nfd)}`),
      'the live title retains its exact source without a standalone preview action');
    check(!await page.eval(`Boolean(document.querySelector('#export, #export-failed, #export-conflict, #export-tags'))`), 'no draft export button remains in quiet editor');

    check(await page.eval(raw)===beforeRaw && await page.eval(same),'title corpus and save do not change raw body or view');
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
    for (const forced of [false,true]) {
      await page.send('Emulation.setEmulatedMedia',{features:[{name:'forced-colors',value:forced?'active':'none'},{name:'prefers-reduced-motion',value:'reduce'}]});
      await page.eval(`__writingTitle.focus()`);
      const g=await editorTarget(page,titleSelector);
      check(g.focused && g.focusRing, 'title focus is visible '+(forced?'in forced colors':'in dark theme'));
      await captureEditorScene(page,'writing-focus-'+(forced?'forced':'normal'),{width:390,height:420,scale:200,theme:'dark'},{target:g});
    }
    await page.send('Emulation.setEmulatedMedia',{features:[]});
    await setEditorScene(page,{width:320,height:420,scale:200,theme:'dark'});
    await replace(title);
    const focusSamples=[];
    for (const forced of [false,true]) for (const fraction of [0,0.5,1]) {
      await page.send('Emulation.setEmulatedMedia',{features:[{name:'forced-colors',value:forced?'active':'none'}]});
      await page.eval(`(() => {const e=__writingTitle,r=e.getBoundingClientRect(); e.focus({preventScroll:true}); const n=Math.round(e.value.length*${fraction}); e.setSelectionRange(n,n); window.scrollTo(0,scrollY+r.top+(r.height-innerHeight)*${fraction});})()`);
      await page.eval('new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)))');
      const sample=await page.eval(`(() => {
        const field = getComputedStyle(__writingTitle);
        const host = __writingTitle.closest('.vk-ui-field__control').getBoundingClientRect();
        return {forced:${forced}, focused:document.activeElement===__writingTitle, host:host.toJSON(),
          lineHeight:parseFloat(field.lineHeight), lineTop:host.top+parseFloat(field.paddingTop),
          inset:parseFloat(field.paddingTop), outline:field.outlineStyle,
          outlineWidth:parseFloat(field.outlineWidth), viewport:innerHeight};
      })()`);
      sample.marker = await focusMarkerRect(page, '.vk-editor-title .vk-ui-field__control');
      focusSamples.push(sample);
      await page.capture('writing-long-title-focus-'+(forced?'forced-':'normal-')+fraction,{scenario:'long title focus 320x420 text 200',allowIncomplete:true,geometry:sample});
    }
    await page.send('Emulation.setEmulatedMedia',{features:[]});
    const focusVisible = focusSamples.every(s => s.focused && (s.forced
      ? !s.marker && s.outline === 'solid' && s.outlineWidth >= 2 &&
        s.host.left >= 0 && s.host.left < 320 && s.host.top < s.viewport && s.host.bottom > 0
      : s.marker && s.marker.left >= 0 && s.marker.right < s.host.left &&
        Math.abs(s.marker.bottom - s.marker.top - s.lineHeight) <= 1 &&
        Math.abs(s.marker.top - Math.max(s.lineTop, s.inset)) <= 1 &&
        s.marker.top >= 0 && s.marker.bottom <= Math.min(s.viewport, s.host.bottom) + 1));
    check(fontFits && focusVisible, 'changed font metrics and long title focus '+JSON.stringify({font:{...fontGeometry,raw:undefined},focusSamples}));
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
    // The long-focus fixture edits the title; acknowledge it before navigating away.
    await page.key('s',page.mod); await page.waitStatus('saved');
    const {nodes}=await page.send('Accessibility.getFullAXTree');
    check(nodes.some(n=>n.role?.value==='textbox' && n.name?.value==='Tiêu đề') && !nodes.some(n=>n.name?.value==='Xem trọn tiêu đề'),'accessibility tree exposes one title without disclosure');
  } catch(error) {
    await page.capture('writing-failure');
    throw error;
  } finally {
    page.cdp.listeners=page.cdp.listeners.filter(x=>x!==listener);
    await page.send('Emulation.setEmulatedMedia',{features:[]});
    await setEditorScene(page,{width:1440,height:900,scale:100,theme:'light'});
  }
}
