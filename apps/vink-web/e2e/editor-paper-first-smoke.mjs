import { overlayContrast } from './overlay-contrast.mjs';
import { saveDraft } from './editor-panel.mjs';
// #218 & #254: real App/PG/Chrome. Scale and theme overrides keep the editor mounted.
// The /toi tests exercise the actual app preference.
export async function editorPaperFirst(page, { args, check, editorTarget, fitsEditorAction, holdEditorDebounce, setEditorScene, shift }) {
  const summary = '#editor-work-actions-toggle';
  const ready = `document.querySelector('.cm-content[contenteditable=true]')`;
  const view = `document.querySelector('.cm-content').cmTile.root.view`;
  const title = 'Mưa ở khuỷu đường cũ — tiếng Việt còn nguyên dấu';
  const poem = '  Tiếng Việt — e\u0302\u0301\n\n    Khổ hai vẫn đợi,\n  người về qua mưa.\n';
  await page.viewport(1440);
  await page.goto(`${args.base}/desk`);
  await page.waitFor(`document.querySelector('#create-draft')`, 'Paper First desk');
  await page.click('#create-draft'); await page.waitFor(ready, 'Paper First editor');
  await page.typeInBody('Bản thử');
  await page.waitFor("location.pathname !== '/desk/new'", 'persisted work for the subsequent GET probes');
  const workId = await page.eval(`location.pathname.split('/').pop()`);
  const context = `document.querySelectorAll('.vk-desk--editor h1').length===1 && document.querySelector('#editor-heading').textContent==='Chỉnh sửa bài viết' && document.title==='Chỉnh sửa bài viết — Bàn viết — Vink' && document.querySelector('.vk-editor-heading__back').getAttribute('href').split('?')[0]==='/desk'`;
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
    await page.goto(`${args.base}/desk/${workId}`);
    check(await page.eval(`${context} && document.documentElement.dataset.hydrated!=='true' && !document.querySelector('.cm-editor') && document.body.textContent.includes('Bàn viết cần JavaScript')`),'no-JS SSR retains back/H1 and explains how private drafts open');
    await page.capture('paper-no-js',{scenario:'page scripts disabled'});
  } finally {
    await page.send('Emulation.setScriptExecutionDisabled',{value:false});
    await page.send('Network.setBlockedURLs',{urls:[]});
  }
  const missing = `${args.base}/desk/11111111-2222-4333-8444-555555555555`;
  await page.goto(missing);
  await page.waitFor(`document.querySelector('main [data-panel="error:not-found"]') && document.title === 'Không tìm thấy — Vink'`,
    'opening a missing draft reaches general NotFound');
  check(await page.eval(`document.querySelectorAll('main h1').length === 1 && !document.querySelector('.cm-editor')`),
    '#575 opening a missing draft never mounts the editor');
  await page.goto(`${args.base}/desk/${workId}`);
  await page.waitFor(ready,'editor after load/no-JS probes');
  await page.eval(`${view}.dispatch({changes:{from:0,to:${view}.state.doc.length}})`);
  await writingFocus(page, { check, setEditorScene, shift, format: 'markdown' });
  await page.typeInBody('# ' + title + '\n\n' + poem);
  await saveDraft(page); await page.waitStatus('saved');
  check(await page.eval(context), '#894 save acknowledgment keeps the WorkId heading and browser title');
  await page.eval(`window.__paperView=${view}; void 0`);
  await writingFocus(page, { check, setEditorScene, shift, format: 'markdown', filled: true });
  const same = `__paperView===${view} && document.querySelectorAll('.cm-editor').length===1`;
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
          // Back persists across theme changes while the responsive tools trigger remounts.
          // Compare settled colors, not a frame in the middle of the theme transition.
          await page.eval(`Promise.all(['.vk-editor-heading__back', '${summary}'].flatMap(selector =>
            document.querySelector(selector).getAnimations()
              .filter(animation => animation.transitionProperty === 'background-color')
              .map(animation => animation.finished))).then(() => true)`);
          const geometry=await page.eval(`(() => {
            const toolbar=document.querySelector('#editor-toolbar'), paper=document.querySelector('.vk-editor-paper'), back=document.querySelector('.vk-editor-heading__back');
            const t=toolbar.getBoundingClientRect(), p=paper.getBoundingClientRect(), b=back.getBoundingClientRect(), s=getComputedStyle(toolbar), bs=getComputedStyle(back);
            const probe=document.createElement('div');
            probe.style.cssText='position:absolute;visibility:hidden;inline-size:var(--vk-measure)';
            document.body.append(probe);
            const measure=probe.getBoundingClientRect().width;
            probe.remove();
            return {toolbar:t.toJSON(),paper:p.toJSON(),paperWidth:paper.clientWidth,back:b.toJSON(),width:document.querySelector('.cm-content').getBoundingClientRect().width,
              title:document.querySelector('.cm-content').getBoundingClientRect().width,measure,padInline:parseFloat(getComputedStyle(paper).paddingLeft),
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
          const expectMobileSheet = width < 760;
          await page.waitFor(expectMobileSheet
            ? `document.querySelector('#editor-work-actions')?.open === true`
            : `document.querySelector('#editor-work-actions')?.matches(':popover-open')`,
            'work actions overlay opens');
          const toolsTarget = await editorTarget(page, expectMobileSheet ? '#editor-work-actions-title' : summary);
          check(toolsTarget.focused && !await page.eval(`Boolean(document.querySelector('#editor-save-details button'))`), `${stem}: opened tools keep server details without download action`);
          check(await page.eval(`document.querySelector('#editor-save-details').checkVisibility() && !document.querySelector('#draft-preview, #preview')`), `${stem}: menu exposes save details`);
          check(await page.eval(expectMobileSheet
            ? `!document.querySelector('#editor-shortcuts-details')`
            : `Boolean(document.querySelector('#editor-shortcuts-details')) && !document.querySelector('#editor-shortcuts-details').open`),
            `${stem}: shortcuts absent on mobile and collapsed on desktop`);
          await page.capture(stem+'-tools',{scenario:'Editor native tools',textScaleLane:'dom-override-geometry-only',action:toolsTarget});
          if (scale===100 && (width===390 || width===1280)) {
            // The shortcuts are part of the desktop menu; open them for the measurement only.
            const shortcuts = open => page.eval(`document.querySelector('#editor-shortcuts-details')?.toggleAttribute('open', ${open}); void 0`);
            const row = '.vk-editor-work-actions__';
            const noted = await page.eval(`Boolean(document.querySelector('${row}note'))`);
            await shortcuts(true);
            await overlayContrast(page, { check, label: `menu ⋮ ${stem}`, root: '#editor-work-actions',
              text: [`${row}label-text`, `${row}value`, '#editor-delete-work', ...(noted ? [`${row}note`] : []),
                ...(expectMobileSheet ? ['#editor-work-actions-title'] : [`${row}shortcuts-toggle`, `${row}shortcut-item dt`, `${row}shortcut-item kbd`])],
              icons: [`${row}row-icon`, '#editor-delete-work .vk-ui-icon', expectMobileSheet ? '#editor-work-actions-close .vk-ui-icon' : `${row}chevron`] });
            await shortcuts(false);
          }
          await page.key('Escape');
          await page.waitFor(expectMobileSheet
            ? `!document.querySelector('#editor-work-actions')?.open && document.activeElement?.matches('${summary}')`
            : `!document.querySelector('#editor-work-actions')?.matches(':popover-open') && document.activeElement?.matches('${summary}')`,
            `${stem}: Escape closes menu and restores trigger focus`);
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
    await page.waitFor(`document.querySelector('#editor-work-actions')?.open === true`,'touch opens mobile sheet in short 320/text200 viewport');
    check(await page.eval(`document.querySelector('#editor-work-actions-title') && !document.querySelector('#editor-shortcuts-details') && document.documentElement.scrollWidth <= innerWidth`),
      'mobile sheet fits 320/text200 without shortcuts or horizontal overflow');
    await page.send('Emulation.setTouchEmulationEnabled',{enabled:false});
    await page.key('Escape');
    await page.waitFor(`!document.querySelector('#editor-work-actions')?.open && document.activeElement?.matches('${summary}')`,'Escape closes mobile sheet and restores trigger focus');
    await page.typeInBody(' Lấy chữ mới khi công cụ đóng lại.');
    check(await page.eval(`!document.querySelector('#preview, #draft-preview') && ${same} && ${view}.state.doc.toString().endsWith(' Lấy chữ mới khi công cụ đóng lại.')`),
      'mobile sheet close preserves unsaved text and the only EditorView while standalone preview is absent');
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
  await saveDraft(page); await page.waitStatus('saved');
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
  const fields = ['.cm-content'];
  const tablet = [[834, 100, 'light'], [834, 100, 'dark']];
  const scenes = filled
    ? [[390, 150, 'light'], [390, 200, 'light'], [320, 200, 'dark'], ...tablet]
    : [[1440, 100, 'dark'], [1440, 100, 'light'], ...tablet];
  const previous = await page.eval("({theme: document.documentElement.dataset.theme, size: document.documentElement.style.fontSize})");
  const { nodes } = await page.send('Accessibility.getFullAXTree');
  for (const label of ['Nội dung bài viết']) {
    check(nodes.some(n => n.role?.value === 'textbox' && n.name?.value === label), format + ': textbox named ' + label);
  }
  try {
    for (const [width, scale, theme] of scenes) {
      await setEditorScene(page, { width, height: width === 834 ? 1112 : 900, scale, theme });
      for (const selector of fields) {
        const host = '.vk-editor-paper .vk-editor-body';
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
          const label = document.querySelector('${'#editor-body-label'}');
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
            paper: getComputedStyle(host.closest('.vk-editor-paper')).backgroundColor,
            caret: style.caretColor,
          };
        })()`);
        await page.eval('document.activeElement.blur()');
        const idle = await measure();
        await page.click(selector);
        const active = await measure();
        const name = `writing-${format}-body-${filled ? 'filled' : 'empty'}-${width}-${scale}-${theme}`;
        // The caret is the body's only focus cue: no margin mark beside the first line.
        const caretOnly = async sight => {
          const mark = await focusMarkerRect(page, host);
          return { mark, aligned: !mark && !sight.mark && !sight.underline };
        };
        const pointer = await caretOnly(active);
        check(active.focused && !idle.mark && !idle.underline && pointer.aligned && active.borderless &&
          JSON.stringify(active.fills) === JSON.stringify(idle.fills) &&
          active.geometry.flat().every((n, i) => Math.abs(n - idle.geometry.flat()[i]) <= 1),
        name + ': focus shows only the caret, without a margin mark or moving the text ' + JSON.stringify({idle, active, pointer}));
        const luminance = css => css.match(/[\d.]+/g).slice(0, 3).map(Number)
          .map(n => n / 255).map(v => v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)
          .reduce((sum, v, i) => sum + v * [0.2126, 0.7152, 0.0722][i], 0);
        {
          const [high, low] = [luminance(active.caret), luminance(active.paper)].sort((a, b) => b - a);
          check((high + 0.05) / (low + 0.05) >= 3, name + ': caret contrast with paper');
        }
        await page.key('Tab');
        const blurred = await measure();
        check(!blurred.focused && !blurred.mark, name + ': Tab leaves the writing surface');
        // On mobile the body is the last tabbable item. A native Tab may
        // leave the document, so test re-entry from the preceding control.
        if (width < 768) {
          await page.eval(`document.querySelector('#md-find').focus()`);
          await page.key('Tab');
        } else {
          await page.key('Tab', shift);
        }
        await page.eval('new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
        const keyboard = await measure();
        const keyboardCue = await caretOnly(keyboard);
        check(keyboard.focused && keyboardCue.aligned && keyboard.borderless,
          name + ': keyboard re-entry focuses the body with only the caret ' + JSON.stringify(keyboardCue));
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
