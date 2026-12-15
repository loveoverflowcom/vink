// #218 & #254: real App/PG/Chrome. Scale and theme overrides keep the editor mounted.
// The /toi tests exercise the actual app preference.
export async function editorPaperFirst(page, { args, check, editorTarget, fitsEditorAction, holdEditorDebounce, setEditorScene, shift }) {
  const summary = '#editor-work-actions-toggle';
  const ready = `document.querySelector('.cm-content[contenteditable=true]')`;
  const view = `document.querySelector('.cm-content').cmTile.root.view`;
  const title = 'Mưa ở khuỷu đường cũ — tiếng Việt còn nguyên dấu';
  const poem = '  Tiếng Việt — e\u0302\u0301\n\n    Khổ hai vẫn đợi,\n  người về qua mưa.\n';
  await page.viewport(1440);
  await page.goto(`${args.base}/ban-viet`);
  await page.waitFor(`document.querySelector('#create-draft')`, 'Paper First desk');
  await page.click('#create-draft'); await page.waitFor(ready, 'Paper First editor');
  const workId = await page.eval(`location.pathname.split('/').pop()`);
  const context = `document.querySelectorAll('.vk-desk--editor h1').length===1 && document.querySelector('#editor-heading').textContent==='Chỉnh sửa bài viết' && document.title==='Chỉnh sửa bài viết — Bàn viết — Vink' && document.querySelector('.vk-editor-heading__back').getAttribute('href')==='/ban-viet'`;
  check(await page.eval(context), '#894 WorkId has its functional heading immediately after creation');
  let heldRead;
  const hold = event => {
    if (event.sessionId===page.sessionId && event.method==='Fetch.requestPaused') heldRead=event.params.requestId;
  };
  page.cdp.listeners.push(hold);
  await page.send('Fetch.enable',{patterns:[{urlPattern:`*/api/v1/drafts/${workId}`,requestStage:'Request'}]});
  await page.reload();
  const deadline=Date.now()+10000;
  while (!heldRead && Date.now()<deadline) await new Promise(r=>setTimeout(r,20));
  check(heldRead && await page.eval(`${context} && !document.querySelector('.cm-editor') && document.body.textContent.includes('Đang mở bài viết…')`),'loading retains a real back link and one document heading');
  await page.capture('paper-loading',{scenario:'held draft GET'});
  await page.send('Fetch.fulfillRequest',{requestId:heldRead,responseCode:503,responseHeaders:[{name:'content-type',value:'application/json'}],body:Buffer.from(JSON.stringify({error:{code:'dependency_unavailable',message:'fixture'}})).toString('base64')});
  await page.waitFor(`document.querySelector('[data-testid=desk-error]')`,'draft read error');
  check(await page.eval(context),'failed load retains back/context independently of the editor form');
  await page.capture('paper-load-error',{scenario:'draft GET 503'});
  await page.send('Fetch.disable'); page.cdp.listeners=page.cdp.listeners.filter(x=>x!==hold);
  await page.send('Network.setBlockedURLs',{urls:[`${args.base}/pkg/vink.js*`,`${args.base}/pkg/vink_bg.wasm*`]});
  await page.send('Emulation.setScriptExecutionDisabled',{value:true});
  try {
    await page.goto(`${args.base}/ban-viet/${workId}`);
    check(await page.eval(`${context} && document.documentElement.dataset.hydrated!=='true' && !document.querySelector('.cm-editor') && document.body.textContent.includes('Bàn viết cần JavaScript')`),'no-JS SSR retains back/H1 and explains how private drafts open');
    await page.capture('paper-no-js',{scenario:'page scripts disabled'});
  } finally {
    await page.send('Emulation.setScriptExecutionDisabled',{value:false});
    await page.send('Network.setBlockedURLs',{urls:[]});
  }
  const missing = `${args.base}/ban-viet/11111111-2222-4333-8444-555555555555`;
  await page.goto(missing);
  await page.waitFor(`document.querySelector('main [data-panel="error:not-found"]') && document.title === 'Không tìm thấy — Vink'`,
    'opening a missing draft reaches general NotFound');
  check(await page.eval(`document.querySelectorAll('main h1').length === 1 && !document.querySelector('.cm-editor')`),
    '#575 opening a missing draft never mounts the editor');
  await page.goto(`${args.base}/ban-viet/${workId}`);
  await page.waitFor(ready,'editor after load/no-JS probes');
  await writingFocus(page, { check, setEditorScene, shift, format: 'default' });
  await page.typeAtEnd('#draft-title', title); await page.typeInBody(poem);
  await page.click('#save'); await page.waitStatus('saved');
  check(await page.eval(context), '#894 save acknowledgment keeps the WorkId heading and browser title');
  await page.eval(`window.__paperView=${view}; window.__paperTitle=document.querySelector('#draft-title')`);
  await writingFocus(page, { check, setEditorScene, shift, format: 'default', filled: true });
  const same = `__paperView===${view} && __paperTitle===document.querySelector('#draft-title') && document.querySelectorAll('.cm-editor').length===1`;
  let writes = 0;
  const listener = event => {
    if (event.sessionId===page.sessionId && event.method==='Network.requestWillBeSent' && ['PUT','POST'].includes(event.params.request.method)) writes++;
  };
  page.cdp.listeners.push(listener);
  try {
    for (const state of ['clean','dirty']) {
      if (state==='dirty') {
        await holdEditorDebounce(page);
        await page.typeInBody('Chữ mới chưa lưu.');
      }
      const raw = await page.eval(`${view}.state.doc.toString()`);
      const selection = await page.eval(`${view}.state.selection.toJSON()`);
      for (const scale of [100,150,200]) for (const theme of ['light','dark']) {
        // The live editor cannot reach Giao diện without leaving. Override the DOM for geometry
        // only; accountAppearance exercises the real radio and persistence on /toi.
        await page.viewport(1440);
        await page.eval('document.documentElement.style.fontSize="' + scale + '%"; document.documentElement.dataset.theme="' + theme + '"');
        await page.waitFor('getComputedStyle(document.documentElement).fontSize==="' + (16 * scale / 100) + 'px"', 'editor root font-size fixture');
        for (const width of [320,390,834,1024,1280,1440]) {
          await page.viewport(width,900);
          await page.eval(`document.activeElement?.blur(); scrollTo(0,0); document.fonts.ready.then(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r))))`);
          const stem=`paper-${state}-${width}-${scale}-${theme}`;
          await page.send('Input.dispatchMouseEvent', {type: 'mouseMoved', x: 0, y: 0});
          const geometry=await page.eval(`(() => {
            const toolbar=document.querySelector('#editor-toolbar'), paper=document.querySelector('.vk-editor-paper'), back=document.querySelector('.vk-editor-heading__back');
            const t=toolbar.getBoundingClientRect(), p=paper.getBoundingClientRect(), b=back.getBoundingClientRect(), s=getComputedStyle(toolbar), bs=getComputedStyle(back);
            const probe=document.createElement('div');
            probe.style.cssText='position:absolute;visibility:hidden;inline-size:var(--vk-measure)';
            document.body.append(probe);
            const measure=probe.getBoundingClientRect().width;
            probe.remove();
            return {toolbar:t.toJSON(),paper:p.toJSON(),paperWidth:paper.clientWidth,back:b.toJSON(),width:document.querySelector('.cm-content').getBoundingClientRect().width,
              title:document.querySelector('#draft-title').getBoundingClientRect().width,measure,padInline:parseFloat(getComputedStyle(paper).paddingLeft),
              transparent:s.backgroundColor==='rgba(0, 0, 0, 0)',inFlow:s.position==='static',
              paperSurface:getComputedStyle(paper).backgroundColor,canvas:getComputedStyle(document.querySelector('.vk-ui-scaffold')).backgroundColor,
              backQuiet:bs.backgroundColor!=='rgba(0, 0, 0, 0)' && getComputedStyle(document.querySelector('${summary}')).backgroundColor===bs.backgroundColor && b.height>=48 && b.left>=t.left && b.right<=t.right && Boolean(back.querySelector('svg')),
              overflow:document.documentElement.scrollWidth>document.documentElement.clientWidth+1,
              h1:document.querySelectorAll('.vk-desk--editor h1').length,
              oneStatus:document.querySelectorAll('#editor-toolbar [role=status]').length===1,
              summaryVisible:document.querySelector('${summary}').checkVisibility(),
              noBannerOrHelpOrExport:!document.querySelector('#build-info, .vk-editor-help, #export, #export-failed, #export-conflict, #export-tags')};
          })()`);
          check(geometry.transparent && geometry.inFlow && geometry.paperSurface!==geometry.canvas && geometry.backQuiet && !geometry.overflow && geometry.h1===1 && geometry.oneStatus && geometry.summaryVisible && geometry.noBannerOrHelpOrExport,
            `${stem}: quiet editor keeps chromeless tools, tonal Back inside top bar, separate paper, one H1/readout, visible native trigger and removes banner/help/export ${JSON.stringify(geometry)}`);
          // #1013 CHOICE-04 A: the title and body share one line no longer than the Reader's
          // --vk-measure. A paper with room reaches it exactly; exclude the paper's vertical scrollbar from its usable width.
          const inset=geometry.padInline;
          const roomy=geometry.paperWidth-2*inset>=geometry.measure;
          check(geometry.width<=geometry.measure+1 && Math.abs(geometry.title-geometry.width)<=1 &&
            inset > 0 && Math.abs(geometry.width-Math.min(geometry.measure, geometry.paperWidth-2*inset))<=1,
            `${stem}: #1013 writing line ${roomy ? 'equals' : 'stays within'} the Reader measure with the paper inset ${JSON.stringify({width:geometry.width,title:geometry.title,measure:geometry.measure,paper:geometry.paperWidth,padInline:geometry.padInline,inset})}`);
          check(await page.eval(same) && await page.eval(`${view}.state.doc.toString()`)===raw && JSON.stringify(await page.eval(`${view}.state.selection.toJSON()`))===JSON.stringify(selection), `${stem}: root-scale override and resize retain raw NFD, stanzas, selection and EditorView`);
          await page.capture(stem,{scenario:'Editor Paper First',textScaleLane:'dom-override-geometry-only',fixture:{title,raw},geometry});
          // Start at the skip-link destination, then let Chrome perform native tab navigation.
          await page.eval("document.querySelector('#noi-dung').focus({ preventScroll: true })");
          await page.key('Tab');
          const backTarget=await editorTarget(page,'.vk-editor-heading__back');
          const backOutline=await page.eval(`(() => {
            const { outlineStyle, outlineWidth } = getComputedStyle(document.querySelector('.vk-editor-heading__back'));
            return { outlineStyle, outlineWidth };
          })()`);
          check(fitsEditorAction(backTarget) && backTarget.focused && backTarget.focusRing &&
            backTarget.rect.width>=48 && backTarget.rect.height>=48 &&
            backOutline.outlineStyle==='solid' && parseFloat(backOutline.outlineWidth)>=2,
            `${stem}: Tab reaches the tonal Back control with a visible focus outline ${JSON.stringify({backTarget, backOutline})}`);

          const summaryFocused = `document.activeElement?.matches(${JSON.stringify(summary)})`;
          for (let step = 0; step < 8 && !await page.eval(summaryFocused); step++) await page.key('Tab');
          const closedToolsTarget=await editorTarget(page,summary);
          check(fitsEditorAction(closedToolsTarget) && closedToolsTarget.focused && closedToolsTarget.focusRing &&
            closedToolsTarget.rect.width>=48 && closedToolsTarget.rect.height>=48,
            `${stem}: Tab reaches the closed tools trigger with visible focus ${JSON.stringify(closedToolsTarget)}`);
          await page.key('Enter');
          await page.waitFor(`document.querySelector('#editor-work-actions').matches(':popover-open')`, 'native tools open');
          const toolsTarget=await editorTarget(page,summary);
          check(fitsEditorAction(toolsTarget) && toolsTarget.focused && toolsTarget.focusRing && toolsTarget.rect.width>=48 && toolsTarget.rect.height>=48 && !await page.eval(`Boolean(document.querySelector('#editor-save-details button'))`), `${stem}: opened tools keep server details without download action`);
          check(await page.eval(`document.querySelector('#editor-save-details').checkVisibility() && !document.querySelector('#draft-preview, #preview')`), `${stem}: menu exposes save details`);
          await page.capture(stem+'-tools',{scenario:'Editor native tools',textScaleLane:'dom-override-geometry-only',action:toolsTarget});
          await page.key('Escape');
          check(await page.eval(`!document.querySelector('#editor-work-actions').matches(':popover-open') && document.activeElement.matches('${summary}')`), `${stem}: Escape closes menu and restores trigger focus`);
        }
      }
    }
    // Negative control for #217's focus seam: a summary nested in closed overflow is
    // present in the DOM but cannot receive visible focus. The oracle must reject it.
    check(await page.eval(`document.querySelector('${summary}').checkVisibility()`), 'save handoff starts with a visible destination');
    await page.eval(`window.__hiddenTools=document.createElement('details'); const tools=document.querySelector('${summary}'); tools.before(__hiddenTools); __hiddenTools.append(tools)`);
    check(!await page.eval(`document.querySelector('${summary}').checkVisibility()`), 'focus oracle rejects a summary inside closed overflow');
    await page.eval(`__hiddenTools.replaceWith(document.querySelector('${summary}'))`);

    await page.viewport(320,420);
    await page.eval("document.documentElement.style.fontSize='200%'");
    await page.eval(`document.querySelector('${summary}').scrollIntoView({block:'center'})`);
    const point=await page.eval(`(() => {const r=document.querySelector('${summary}').getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2}})()`);
    await page.send('Emulation.setTouchEmulationEnabled',{enabled:true});
    await page.send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[{...point,id:1}]});
    await page.send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});
    await page.waitFor(`document.querySelector('#editor-work-actions').matches(':popover-open')`,'touch opens tools in short 320/text200 viewport');
    await page.send('Emulation.setTouchEmulationEnabled',{enabled:false});
    await page.typeInBody(' Lấy chữ mới khi công cụ còn mở.');
    check(await page.eval(`document.querySelector('#editor-work-actions').matches(':popover-open')`),'typing leaves the native tools open');
    check(await page.eval(`!document.querySelector('#preview, #draft-preview') && ${same} && ${view}.state.doc.toString().endsWith(' Lấy chữ mới khi công cụ còn mở.')`),
      'tools retain unsaved text and the only EditorView while standalone preview is absent');
    const {nodes}=await page.send('Accessibility.getFullAXTree');
    check(nodes.some(n=>n.name?.value==='Tùy chọn bài viết' && n.role?.value==='button')
      && !nodes.some(n=>/^Xem trước(?: bản nháp)?$/.test(n.name?.value ?? ''))
      && nodes.some(n=>n.name?.value==='Bàn viết' && n.role?.value==='link'),
    'AX exposes the save disclosure and Back link without a standalone preview action');
    check(writes===0 && await page.status()==='unsaved','tools, resize and typing perform no mutation');
  } finally {
    page.cdp.listeners=page.cdp.listeners.filter(x=>x!==listener);
    await page.eval('window.__restoreEditorClock?.()');
    await page.viewport(1440);
    await page.eval("document.documentElement.style.fontSize=''; delete document.documentElement.dataset.theme");
  }
  await page.click('#save'); await page.waitStatus('saved');
  check((await page.draft(workId)).title===title,'subsequent explicit save still persists the same draft');
}

// Read Chrome's rendered pseudo-element box. Computed height alone misses alignment and clipping.
export async function focusMarkerRect(page, selector) {
  const { root } = await page.send('DOM.getDocument');
  const { nodeId } = await page.send('DOM.querySelector', { nodeId: root.nodeId, selector });
  const { node } = await page.send('DOM.describeNode', { nodeId, depth: 1 });
  const mark = node.pseudoElements?.find(item => item.pseudoType === 'before');
  if (!mark) return null;
  const { model } = await page.send('DOM.getBoxModel', { backendNodeId: mark.backendNodeId });
  const [left, top, right, , , bottom] = model.border;
  return { left, top, right, bottom };
}

// #526/#613/#842: measure focus and geometry on the same mounted editor.
export async function writingFocus(page, { check, setEditorScene, shift, format, filled = false }) {
  const fields = format === 'markdown' ? ['.cm-content'] : ['#draft-title', '.cm-content'];
  const tablet = [[834, 100, 'light'], [834, 100, 'dark']];
  const scenes = filled
    ? [[390, 150, 'light'], [390, 200, 'light'], [320, 200, 'dark'], ...tablet]
    : [[1440, 100, 'dark'], [1440, 100, 'light'], ...tablet];
  const previous = await page.eval("({theme: document.documentElement.dataset.theme, size: document.documentElement.style.fontSize})");
  const { nodes } = await page.send('Accessibility.getFullAXTree');
  for (const label of format === 'markdown' ? ['Nội dung bài viết'] : ['Tiêu đề', 'Nội dung bài viết']) {
    check(nodes.some(n => n.role?.value === 'textbox' && n.name?.value === label), format + ': textbox named ' + label);
  }
  try {
    for (const [width, scale, theme] of scenes) {
      await setEditorScene(page, { width, height: width === 834 ? 1112 : 900, scale, theme });
      for (const selector of fields) {
        const title = selector === '#draft-title';
        const host = title ? '.vk-editor-title .vk-ui-field__control' : '.vk-editor-paper .vk-editor-body';
        const measure = () => page.eval(`(() => {
          const field = document.querySelector('${selector}'), host = field.closest('${host}');
          const rect = el => {
            const r = el.getBoundingClientRect();
            return [r.left + scrollX, r.top + scrollY, r.width, r.height];
          };
          const mark = getComputedStyle(host, '::before');
          const nodes = [host, field, field.closest('.cm-editor')].filter(Boolean);
          const styles = nodes.map(n => getComputedStyle(n));
          const style = styles[1];
          const label = document.querySelector('${title ? '#draft-title-label' : '#editor-body-label'}');
          return {
            focused: document.activeElement === field,
            geometry: [field, label].map(rect),
            borderless: styles.every(s => (s.outlineStyle === 'none' || s.outlineWidth === '0px') &&
              s.borderTopWidth === '0px'),
            fills: styles.map(s => s.backgroundColor),
            mark: mark.content !== 'none',
            line: {
              left: field.getBoundingClientRect().left + parseFloat(style.paddingLeft),
              top: field.getBoundingClientRect().top + parseFloat(style.borderTopWidth) + parseFloat(style.paddingTop),
              height: parseFloat(style.lineHeight),
              inset: parseFloat(style.paddingTop),
            },
            hostBottom: host.getBoundingClientRect().bottom,
            viewport: { width: innerWidth, height: innerHeight },
            underline: style.backgroundImage.startsWith('linear-gradient'),
            ink: mark.backgroundColor,
            paper: getComputedStyle(host.closest('.vk-editor-paper')).backgroundColor,
            caret: style.caretColor,
            metrics: ${title} && {
              font: style.fontFamily,
              size: parseFloat(style.fontSize),
              weight: Number(style.fontWeight),
              lineHeight: parseFloat(style.lineHeight),
              contentHeight: field.clientHeight - parseFloat(style.paddingTop) - parseFloat(style.paddingBottom),
              nativeLabel: field.labels[0] === label && getComputedStyle(label).clipPath !== 'none',
            },
          };
        })()`);
        await page.eval('document.activeElement.blur()');
        const idle = await measure();
        await page.click(selector);
        const active = await measure();
        const name = `writing-${format}-${title ? 'title' : 'body'}-${filled ? 'filled' : 'empty'}-${width}-${scale}-${theme}`;
        const alignFieldStart = async sight => {
          const mark = await focusMarkerRect(page, host);
          const { line, hostBottom, viewport } = sight;
          return { mark, aligned: Boolean(mark && !sight.underline &&
            mark.right - mark.left >= 2 && mark.left >= 0 && mark.right < line.left &&
            Math.abs(mark.top - Math.max(line.top, line.inset)) <= 1 &&
            Math.abs(mark.bottom - mark.top - line.height) <= 1 &&
            mark.top >= 0 && mark.bottom <= Math.min(viewport.height, hostBottom) + 1) };
        };
        const pointer = await alignFieldStart(active);
        check(active.focused && !idle.mark && !idle.underline && pointer.aligned && active.borderless &&
          JSON.stringify(active.fills) === JSON.stringify(idle.fills) &&
          active.geometry.flat().every((n, i) => Math.abs(n - idle.geometry.flat()[i]) <= 1),
        name + ': pointer cue matches the writing line box without moving the text ' + JSON.stringify({idle, active, pointer}));
        if (title) {
          const { metrics } = active;
          check(metrics.nativeLabel && metrics.font.includes('Literata') && metrics.size === 28 * scale / 100 &&
            metrics.weight === 600 && Math.abs(metrics.lineHeight / metrics.size - 1.3) < 0.01 &&
            metrics.contentHeight + 1 >= metrics.lineHeight,
          name + ': native title label and room for the heading line box ' + JSON.stringify(metrics));
        }
        const luminance = css => css.match(/[\d.]+/g).slice(0, 3).map(Number)
          .map(n => n / 255).map(v => v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)
          .reduce((sum, v, i) => sum + v * [0.2126, 0.7152, 0.0722][i], 0);
        for (const ink of [active.ink, active.caret]) {
          const [high, low] = [luminance(ink), luminance(active.paper)].sort((a, b) => b - a);
          check((high + 0.05) / (low + 0.05) >= 3, name + ': mark/caret contrast with paper');
        }
        await page.key('Tab');
        const blurred = await measure();
        check(!blurred.focused && !blurred.mark, name + ': Tab leaves writing surface and removes its cue');
        // On mobile the body is the last tabbable item. A native Tab may
        // leave the document, so test re-entry from the preceding control.
        if (!title && width < 768) {
          await page.eval(`document.querySelector('${format === 'markdown' ? '#md-link' : '#draft-title'}').focus()`);
          await page.key('Tab');
        } else {
          await page.key('Tab', shift);
        }
        if (!title) await page.eval('new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
        const keyboard = await measure();
        const keyboardCue = await alignFieldStart(keyboard);
        check(keyboard.focused && keyboardCue.aligned && keyboard.borderless,
          name + ': keyboard re-entry restores an aligned focus cue ' + JSON.stringify(keyboardCue));
        if (title && filled) {
          await page.key('ArrowLeft');
          check(await page.eval("document.activeElement.id === 'draft-title' && document.activeElement.selectionStart === document.activeElement.selectionEnd"),
            name + ': ArrowLeft leaves a collapsed native caret');
        }
        await page.capture(name, {scenario: 'Writing canvas keyboard focus', target: selector,
          textScaleLane:'dom-override-geometry-only', geometry: {...keyboard, markerRect: keyboardCue.mark}});
      }
    }
  } finally {
    await page.viewport(1440, 900);
    await page.eval(`document.documentElement.style.fontSize = ${JSON.stringify(previous.size)};
      ${previous.theme ? 'document.documentElement.dataset.theme = ' + JSON.stringify(previous.theme) : 'delete document.documentElement.dataset.theme'}`);
  }
}
