// The caller has completed the real email-code and profile flow on the scratch Reader.
import { holdAnswer } from './auth-browser-network.mjs';
import { SCHEMAS, requestBody } from './protobuf-request.mjs';
import { writeFileSync } from 'node:fs';
import { join, dirname } from 'node:path';

// #976: Aa and Gửi are clipped while the composer is idle (still focusable). A pointer user
// reaches them after focusing the field, as a reader does.
async function engage(page, selector) {
  const shown = await page.eval(`(document.querySelector(${JSON.stringify(selector + '-format')})?.closest('.vk-comment-format')?.getBoundingClientRect().width ?? 0) > 1`);
  if (!shown) await page.click(selector);
}

export async function richDiscussion(page,{args,check,rootId,workId,browserContextId}) {
  const endpoint='/api/v1/works/'+workId+'/discussion';
  const root='#root-composer', reply='#reply-composer-'+rootId;
  const source = async selector => page.eval('document.querySelector('+JSON.stringify(selector)+').value');
  const ready = selector => page.waitFor('document.querySelector('+JSON.stringify(selector+'-rich .cm-content')+') === document.activeElement','focused Comment view');
  const open = async selector => {await engage(page, selector); await page.click(selector+'-format'); await ready(selector);};
  const openReply = async () => {
    await page.click('#reply-to-'+rootId);
    // Reply schedules native focus for the next frame. Formatting deliberately
    // cancels the upgrade if focus moves while the editor loads.
    await page.waitFor(`document.activeElement === document.querySelector('${reply}')`, 'native reply focused before formatting');
    await open(reply);
  };
  const enter = text => page.send('Input.insertText',{text});
  const requests=[];
  const listener = event => {
    if(event.sessionId!==page.sessionId || event.method!=='Network.requestWillBeSent')return;
    const req=event.params.request;
    if(req.method==='POST' && new URL(req.url).pathname===endpoint+'/comments') requests.push(requestBody(req, SCHEMAS.submitComment));
  };
  page.cdp.listeners.push(listener);
  try {
    await page.goto(args.base+'/w/'+workId+'/mau-mua-tren-pho-cu');
    await page.waitFor("document.querySelector('#reader-auth')?.dataset.standing==='active' && document.querySelector('#root-composer-format')",'member Reader ready');
    await open(root);
    const toolbar='.vk-compact-field:has(#root-composer) [data-format-action=';
    for(const [kind,label] of [['bold','Đậm'],['italic','Nghiêng'],['link','Liên kết'],['quote','Trích dẫn'],['list','Danh sách']]){
      const button=toolbar+kind+'] button';
      if (!await page.eval("document.querySelector('.vk-compact-field:has(#root-composer) [role=group][aria-label=\"Định dạng nhận xét\"]')?.checkVisibility()")) await page.click(root+'-format');
      if (kind === 'quote' && !await page.eval("document.querySelector('[data-format-action=quote]')?.checkVisibility()")) await page.click('.vk-compact-field:has(#root-composer) button[aria-label="Thêm định dạng"]');
      check(await page.eval('document.querySelector('+JSON.stringify(button)+').getAttribute("aria-label")')===label,'compact action '+label);
      if (['bold', 'italic', 'link'].includes(kind)) {
        const [verb, key] = {bold:['In đậm','B'], italic:['In nghiêng','I'], link:['Chèn liên kết','K']}[kind];
        check(await page.eval(`document.getElementById(document.querySelector(${JSON.stringify(button)}).getAttribute('aria-describedby')).textContent`) ===
          verb + ' (' + (page.mac ? '⌘' : 'Ctrl') + '+' + key + ')', '#1251 editor shortcut ' + key);
      }
      await page.click(button);
      check((await source(root)).length>0,'command changes source '+kind);
      await page.key('z',page.mod);
      await page.waitFor("document.querySelector('#root-composer').value===''",'undo '+kind);
    }
    for (const [key, markers] of [['b', '****'], ['i', '**'], ['k', '[]()']]) {
      await page.key(key, page.mod);
      check(await source(root) === markers, 'keyboard shortcut ' + key);
      await page.key('z', page.mod);
      check(await source(root) === '', 'keyboard undo ' + key);
      await page.key('Z', page.mod | 8);
      check(await source(root) === markers, 'keyboard redo ' + key);
      await page.key('z', page.mod);
    }
    await page.send('Input.imeSetComposition',{text:'đ',selectionStart:1,selectionEnd:1});
    await page.waitFor("document.querySelector('#root-composer-rich .cm-content').textContent.includes('đ') && document.querySelector('#root-composer-send').dataset.state === 'enabled'",
      '#1168 the current syllable is visible and explicit Send can commit it');
    check(requests.length === 0, 'CDP composition alone never submits a comment');
    await enter('đêm');
    await page.key('Enter');
    await page.cdp.send('Browser.grantPermissions',{browserContextId,permissions:['clipboardReadWrite','clipboardSanitizedWrite'],origin:args.base});
    await page.eval("navigator.clipboard.writeText('**Mưa** 👩‍💻')");
    for(const type of ['rawKeyDown','keyUp']) await page.send('Input.dispatchKeyEvent',{type,key:'v',code:'KeyV',modifiers:page.mod,windowsVirtualKeyCode:86,nativeVirtualKeyCode:86,...(type==='rawKeyDown'?{commands:['Paste']}:{})});
    await page.waitFor("document.querySelector('#root-composer').value.includes('**Mưa**')",'real clipboard paste to Comment');
    await page.key('Enter');
    await page.waitFor("document.querySelector('#root-composer-rich .cm-writing-bold')",'caret-aware preview on previous line');
    check(requests.length===0,'Enter and editing generated no POST');
    const held=await holdAnswer(page,'POST',endpoint+'/comments');
    const beforeIme = await source(root);
    await page.send('Input.imeSetComposition',{text:'ơ',selectionStart:1,selectionEnd:1});
    check(requests.length === 0, 'the final syllable does not send before the press');
    await page.click(root+'-send');
    check(await held.held()===201,'real root commit');
    check(requests.length === 1 && requests[0].body.startsWith('đêm\n') && requests[0].body === beforeIme + 'ơ',
      'explicit Send posts the committed Vietnamese syllable exactly once');
    await page.click(root+'-rich .cm-content'); await enter('nháp mới');
    const newer=await source(root);
    await held.finish(true);
    const recovery='.vk-discussion-composer:has(#root-composer) .vk-discussion-delivery .vk-ui-button--filled';
    await page.waitFor("document.querySelector("+JSON.stringify(recovery)+")?.textContent.includes('Kiểm tra lần gửi')",'uncertain command');
    await page.click(recovery);
    await page.waitFor("document.querySelector('#own-comments .vk-comment-markdown strong')?.textContent==='Mưa'",'rendered own Markdown root');
    check(requests.length===2 && JSON.stringify(requests[0])===JSON.stringify(requests[1]) && requests[0].body_format==='markdown' && await source(root)===newer,'exact retry and late ACK preserve newer draft');
    await openReply();
    await enter('**Bình minh**');
    await page.click(reply+'-send');
    await page.waitFor("[...document.querySelectorAll('#own-comments strong')].some(x=>x.textContent==='Bình minh')",'formatted own reply');
    check(requests[2].target_id===rootId && requests[2].body_format==='markdown','flat reply snapshot');
    await page.reload();
    await page.waitFor("[...document.querySelectorAll('#own-comments strong')].some(x=>x.textContent==='Bình minh')",'reload real private overlay');
    check(await page.eval("performance.getEntriesByType('resource').every(r=>!r.name.endsWith('/vink-editor.js'))"),'reading submitted Markdown uses zero editor resources');
    const own=await page.eval("fetch("+JSON.stringify(endpoint+'/me')+").then(r=>r.json())");
    const publicPage=await page.eval("fetch("+JSON.stringify(endpoint+'/public')+").then(r=>r.json())");
    check(own.comments.some(c=>c.body_format==='markdown' && c.body==='**Bình minh**') && !JSON.stringify(publicPage).includes('**Bình minh**'),'moderation scope and stored source');
    await openReply();
    const before=await page.send('Memory.getDOMCounters');
    const heapBefore=await page.send('Runtime.getHeapUsage');
    await enter('Giữ nháp');
    for(let i=0;i<40;i++) {
      await page.click(reply+'-close');
      await page.click('#reopen-reply-'+rootId);
    }
    const viewCount=await page.eval("document.querySelectorAll('[data-vink-editor=comment]').length");
    check(viewCount===1 && await source(reply)==='Giữ nháp','40 reply collapse/reopen cycles keep one view and its draft');
    const ax=await page.send('Accessibility.getFullAXTree');
    const box=ax.nodes.find(n=>n.role.value==='textbox' && n.name?.value==='Viết phản hồi' && !n.ignored);
    check(box?.description?.value?.includes('Trả lời'),'active reply accessible name and description');
    for (const [width, height] of [[320, 700], [390, 844], [834, 1100], [1440, 900]]) {
      await page.viewport(width, height);
      for (const scale of [100, 200]) for (const theme of ['light', 'dark']) {
        await page.eval(`document.documentElement.style.fontSize = '${scale}%';
          document.documentElement.dataset.theme = '${theme}';
          document.documentElement.getBoundingClientRect(); document.fonts.ready`);
        // A desktop → phone resize also collapses the navigation rail. Wait for the
        // actual Reader column to finish moving before measuring or positioning the reply.
        await page.eval(`new Promise(resolve => {
          const field = document.querySelector(${JSON.stringify(reply+'-rich')});
          let prior = null, stableSince = performance.now(), started = stableSince;
          const observe = now => {
            const r = field.getBoundingClientRect();
            const geometry = [r.x, r.width, document.documentElement.scrollWidth].join(',');
            if (geometry !== prior) { prior = geometry; stableSince = now; }
            if ((now - started >= 650 && now - stableSince >= 250) || now - started >= 4000) resolve();
            else requestAnimationFrame(observe);
          };
          requestAnimationFrame(observe);
        })`);
        const target = JSON.stringify(reply + '-rich');
        await page.waitFor(`(async () => {
          const settled = () => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
          // The Reader applies its saved viewport anchor after the text-size change.
          await settled();
          const host = document.querySelector(${target});
          host.scrollIntoView({block:'center', behavior:'instant'});
          await settled();
          const field = host.getBoundingClientRect();
          return field.top >= 0 && field.bottom < innerHeight &&
            host.contains(document.elementFromPoint(field.x + field.width / 2, field.y + field.height / 2));
        })()`, 'reply editor inside screenshot viewport');
        const layout = await page.eval(`(() => {
          const root = document.documentElement;
          const overflow = root.scrollWidth > innerWidth;
          const outside = overflow ? [...document.querySelectorAll('main *')].filter(el => {
            const r = el.getBoundingClientRect();
            return r.width && r.right > innerWidth && !el.closest('[hidden]');
          }).slice(0, 12).map(el => [el.tagName, el.className, el.getBoundingClientRect().x, el.getBoundingClientRect().width, el.parentElement.className]) : [];
          return {overflow, pageWidth:root.scrollWidth, viewport:innerWidth, outside};
        })()`);
        check(!layout.overflow, 'horizontal geometry ' + width + '/' + scale + '/' + theme + ' ' + JSON.stringify(layout));
        let inFrame = false;
        for (let attempt = 0; attempt < 3 && !inFrame; attempt++) {
          await page.eval(`(async () => {
            const host = document.querySelector(${target});
            await new Promise(resolve => setTimeout(resolve, 250));
            host.scrollIntoView({block:'center', behavior:'instant'});
            await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
          })()`);
          const capture = await page.capture(`618-reply-${width}-${scale}-${theme}`,
            {target: reply+'-rich', textScaleLane:'dom-override-geometry-only'});
          const rect = capture.targets.required[0].rect;
          inFrame = rect.top >= 0 && rect.bottom <= height;
        }
        check(inFrame, 'captured reply is in frame');
      }
    }
    await page.eval("document.querySelector('a[href=\"/\"]').click()");
    await page.waitFor("!document.querySelector('[data-vink-editor=comment]') && !document.querySelector('#root-composer')",'SPA unmount releases all editor hosts');
    await page.send('HeapProfiler.collectGarbage');
    writeFileSync(join(dirname(args.state),'comment-lifecycle.json'),JSON.stringify({cycles:40,before,heapBefore,viewCount,after:await page.send('Memory.getDOMCounters'),heapAfter:await page.send('Runtime.getHeapUsage'),textbox:{name:box.name,description:box.description}},null,2));
  } finally {page.cdp.listeners=page.cdp.listeners.filter(fn=>fn!==listener);}
}

export async function delayedCommentImport(page,{args,check,workId}) {
  const editor='#root-composer';
  const path='/pkg/vink-editor.js';
  await page.send('Network.clearBrowserCache');
  await page.goto(args.base+'/w/'+workId+'/mau-mua-tren-pho-cu');
  await page.waitFor("document.documentElement.dataset.hydrated==='true' && document.querySelector('#root-composer-format')",'cold textarea hydrated');
  const pending=await holdAnswer(page,'GET',path);
  await engage(page, editor);
  await page.click(editor+'-format');
  check(await pending.held()===200,'held actual editor asset before import');
  await page.click(editor);
  await page.send('Input.imeSetComposition',{text:'ơ',selectionStart:1,selectionEnd:1});
  await pending.finish(false,true);
  await page.send('Input.insertText',{text:'mưa'});
  check(await page.eval("document.activeElement.id==='root-composer' && document.activeElement.value==='mưa' && !document.querySelector('[data-vink-editor=comment]')"),'late runtime preserves focused native IME and committed text');
  await page.goto('about:blank');
  await page.send('Network.clearBrowserCache');
  await page.goto(args.base+'/w/'+workId+'/mau-mua-tren-pho-cu');
  await page.waitFor("document.documentElement.dataset.hydrated==='true' && document.querySelector('#root-composer-format')",'fresh document after prior editing session');
  const failed=await holdAnswer(page,'GET',path);
  await engage(page, editor); await page.click(editor+'-format'); await failed.held(); await failed.finish(true);
  await page.waitFor("document.querySelector('.vk-compact-field [role=status]')?.textContent.includes('Chưa thể định dạng')",'import failure feedback');
  await page.typeAtEnd(editor,'Nháp khi tải lỗi');
  check(await page.eval("document.querySelector('#root-composer').value==='Nháp khi tải lỗi' && !document.querySelector('[data-vink-editor=comment]')"),'failed import leaves editable textarea');
}

// #722 focused state lane: real Reader and one editor owner at a time; no Undo oracle here.
export async function commentFormatState(page, {args, check}) {
  const root = '#root-composer';
  const group = '.vk-compact-field:has(#root-composer)';
  const bold = group + ' [data-format-action=bold] button';
  const italic = group + ' [data-format-action=italic] button';
  const link = group + ' [data-format-action=link] button';
  await page.viewport(390, 844);
  await page.goto(args.base + '/w/33333333-3333-4333-8333-333333333333/mau-mua-tren-pho-cu');
  await page.waitFor("document.documentElement.dataset.hydrated === 'true' && document.querySelector('#root-composer')", 'format state Reader');
  const nativeLayout = () => page.eval(`(() => {
    const field = document.querySelector('${root}'), aa = document.querySelector('${root}-format'),
      send = document.querySelector('${root}-send'), surface = field.closest('.vk-feedback-composer__compact');
    const f = field.getBoundingClientRect(), a = aa.closest('.vk-comment-format').getBoundingClientRect(), b = send.getBoundingClientRect(), s = surface.getBoundingClientRect();
    const style = getComputedStyle(field), label = send.querySelector('.vk-ui-button__label');
    const bar = getComputedStyle(surface);
    return { height:f.height, surfaceHeight:s.height, pointerRing:style.outlineStyle, bg:getComputedStyle(surface).backgroundColor,
      line:style.boxShadow, ring:bar.outlineStyle, ringWidth:bar.outlineWidth,
      fullWidth:Math.abs(f.left - s.left - (s.right - f.right)) < 1 && f.width >= s.width - 41,
      textInset:parseFloat(style.paddingTop) - parseFloat(style.paddingBottom), icon:!!surface.querySelector('.vk-compact-field .vk-ui-icon'), top:f.top + scrollY,
      hint:field.matches(':placeholder-shown') && field.placeholder === 'Chia sẻ cảm nhận của bạn…',
      clipped:a.width <= 1 && b.width <= 1, separated:f.bottom <= a.top + 1 && f.bottom <= b.top + 1 && a.right <= b.left + 1,
      name:field.labels[0]?.textContent.trim(), sendWidth:b.width, sendHeight:b.height,
      textVisible:getComputedStyle(label).position !== 'absolute',
      nativeOnly:!surface.querySelector('.cm-content'), focused:document.activeElement === field };
  })()`);
  const idle = await nativeLayout();
  check(Math.abs(idle.surfaceHeight - 64) <= 1 && Math.abs(idle.textInset) <= 1 && !idle.icon && idle.surfaceHeight <= idle.height + 1 && idle.fullWidth && idle.clipped && idle.name === 'Viết nhận xét' && idle.nativeOnly &&
    idle.bg !== 'rgba(0, 0, 0, 0)' && idle.line === 'none' && idle.hint,
    'idle composer is one named tonal field; Aa and Gửi stay clipped in the focus order ' + JSON.stringify(idle));
  await page.eval(`document.querySelector('${root}').scrollIntoView({block:'center'})`);
  await page.capture('849-idle-native-390', {target:root, boundary:'real-reader'});
  await page.click(root);
  await page.waitFor(`document.activeElement === document.querySelector('${root}')`, 'editor active');
  const pointer = await nativeLayout();
  check(pointer.focused && pointer.separated && pointer.height === idle.height && Math.abs(pointer.top - idle.top) <= 1 && pointer.hint && pointer.textVisible && pointer.nativeOnly &&
    pointer.bg === idle.bg && pointer.pointerRing === 'none' && pointer.ring === 'solid' && pointer.ringWidth === '2px' &&
    pointer.sendWidth >= 48 && Math.abs(pointer.sendHeight - 48) <= 1,
    'pointer reveals actions without expanding an empty field ' + JSON.stringify({idle, pointer}));
  await page.capture('849-pointer-native-390', {target:root, boundary:'real-reader'});
  await page.key('Tab', 0);
  await page.waitFor("document.querySelector('#root-composer-format-tooltip:not([hidden])')?.textContent === 'Hiện công cụ định dạng'", 'Tab reveals Aa hint');
  check(await page.eval(`document.activeElement.id === 'root-composer-format' &&
    document.activeElement.getAttribute('aria-label') === 'Hiện công cụ định dạng' &&
    !document.activeElement.closest('[title]') && !document.activeElement.hasAttribute('aria-describedby')`),
    '#1251 Aa uses one action name without duplicate description');
  await page.key('Tab', 8);
  await page.waitFor(`document.activeElement === document.querySelector('${root}')`, 'keyboard focus');
  const keyboard = await nativeLayout();
  check(keyboard.focused && keyboard.ring === 'solid' && keyboard.separated, 'Tab back to the editor shows the focus outline and the action row');
  await page.send('Emulation.setEmulatedMedia', {features:[{name:'forced-colors',value:'active'}]});
  await page.click(root);
  check((await nativeLayout()).pointerRing === 'solid', 'forced colors retains the focus outline under pointer input');
  await page.send('Emulation.setEmulatedMedia', {features:[]});
  await page.typeAtEnd(root, 'mưa');
  await page.eval("window.vkBeforeFold = document.querySelector('#root-composer')");
  await page.click(root + '-cancel');
  check((await nativeLayout()).clipped, 'Hủy folds the action row');
  await page.click(root);
  check(await page.eval("window.vkBeforeFold === document.activeElement && window.vkBeforeFold.value === 'mưa'"),
    'Hủy and reopen preserve the Vietnamese draft and editor node');
  await page.eval(`(() => { const e = document.querySelector('${root}'); window.vkFormatNative = e;
    e.setSelectionRange(0, 3); e.dispatchEvent(new MouseEvent('mouseup', {bubbles:true})); })()`);
  await page.waitFor(`document.querySelector('${bold}')?.checkVisibility()`, 'native selection toolbar');
  async function checkSendLayout(minFieldWidth) {
    const geometry = await page.eval(`(() => {
      const field = document.querySelector('${root}').closest('.vk-ui-field__control').getBoundingClientRect();
      const button = document.querySelector('${root}-send').getBoundingClientRect();
      return {width:field.width, separate:field.right <= button.left + 1 || field.bottom <= button.top + 1,
        buttonWidth:button.width, note:!!document.querySelector('${root}-send-note'), overflow:document.documentElement.scrollWidth > innerWidth + 1};
    })()`);
    check(geometry.width >= minFieldWidth && geometry.buttonWidth >= 48 && geometry.separate && !geometry.note && !geometry.overflow,
      'guest Send and field remain usable without a gate reminder ' + JSON.stringify(geometry));
  }
  await checkSendLayout(160);
  check(await page.eval(`document.querySelector('${bold}').getAttribute('aria-pressed') === 'false' &&
    document.querySelector('${italic}').getAttribute('aria-pressed') === 'false' &&
    !document.querySelector('${link}').hasAttribute('aria-pressed')`), 'native unformatted selection exposes toggle and action semantics');
  for (const width of [320, 390]) for (const theme of ['light', 'dark']) for (const scale of [100, 200]) {
    await page.viewport(width, 844);
    await page.eval(`document.documentElement.dataset.theme=${JSON.stringify(theme)}; document.documentElement.style.fontSize=${JSON.stringify(scale+'%')}`);
    await page.eval(`document.querySelector('${group} [role=group]').scrollIntoView({block:'center', inline:'nearest'})`);
    const layout = await page.eval(`(() => {
      const rect = s => document.querySelector(s).getBoundingClientRect();
      const h=rect('#feedback-heading'), t=rect('${group} [role=group]'), f=rect('${root}'), send=rect('${root}-send'), label=rect('${root}-label'), aa=rect('${root}-format');
      const overlap=(a,b)=>a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top;
      return {labelBox:label.toJSON(), aaBox:aa.toJSON(), heading:overlap(h,t), field:overlap(f,t),
        send:overlap(send,t), label:label.width > 1 || label.height > 1 || overlap(label,aa),
        overflow:document.documentElement.scrollWidth > innerWidth + 1, toolbarTop:t.top, headingBottom:h.bottom};
    })()`);
    check(!layout.heading && !layout.field && !layout.send && !layout.label && !layout.overflow,
      `#722 toolbar avoids heading, field and send ${width}/${theme}/${scale} (${JSON.stringify(layout)})`);
    await page.capture(`722-toolbar-${width}-${theme}-${scale}`, {target:root,boundary:'real-reader-toolbar-geometry'});
  }
  await page.eval("delete document.documentElement.dataset.theme; document.documentElement.style.fontSize=''");
  await page.viewport(390, 844);
  await page.eval(`document.querySelector('${bold}').scrollIntoView({block:'center',inline:'nearest'})`);
  await page.capture('722-native-format-before-390', {target:root, boundary:'real-reader-guest-before-touch-emulation'});
  await page.send('Emulation.setTouchEmulationEnabled', {enabled:true, maxTouchPoints:1});
  const point = await page.eval(`(() => { const r = document.querySelector('${bold}').getBoundingClientRect(); return {x:r.x+r.width/2,y:r.y+r.height/2}; })()`);
  await page.send('Input.dispatchTouchEvent', {type:'touchStart',touchPoints:[point]});
  await page.send('Input.dispatchTouchEvent', {type:'touchEnd',touchPoints:[]});
  await page.waitFor(`document.querySelector('${bold}').getAttribute('aria-pressed') === 'true'`, 'touch bold pressed');
  check(await page.eval(`(() => { const e = document.querySelector('${root}'); return e === window.vkFormatNative &&
    e.value === '**mưa**' && document.activeElement === e && e.selectionStart === 2 && e.selectionEnd === 5; })()`),
    'touch formatting retains native editor, focus and selected text');
  await page.capture('722-native-format-active-390', {target:root, boundary:'real-reader-guest-touch-emulation'});
  await page.eval(`(() => { const e = document.querySelector('${root}'); e.setSelectionRange(3,3); e.dispatchEvent(new Event('select',{bubbles:true})); })()`);
  check(await page.eval(`document.querySelector('${bold}').getAttribute('aria-pressed') === 'true'`), 'native caret inside bold remains pressed');
  await page.click(bold);
  check(await page.eval(`(() => { const e=document.querySelector('${root}'); return e.value==='mưa' && e.selectionStart===1 && e.selectionEnd===1 && document.querySelector('${bold}').getAttribute('aria-pressed')==='false'; })()`), 'native caret toggle unwraps the run and preserves caret');
  await page.eval(`(() => { const e=document.querySelector('${root}'); e.setSelectionRange(0,3); e.dispatchEvent(new Event('select',{bubbles:true})); })()`);
  await page.click(bold);
  await page.eval(`(() => { const e = document.querySelector('${root}'); e.setSelectionRange(e.value.length,e.value.length); e.dispatchEvent(new Event('select',{bubbles:true})); })()`);
  check(await page.eval(`document.querySelector('${bold}').getAttribute('aria-pressed') === 'false'`), 'native caret outside bold clears pressed');
  await page.eval(`(() => { const e = document.querySelector('${root}'); e.setSelectionRange(2,5); e.dispatchEvent(new Event('select',{bubbles:true})); })()`);
  await page.click(bold);
  check(await page.eval(`document.querySelector('${root}').value === 'mưa' && document.querySelector('${bold}').getAttribute('aria-pressed') === 'false'`), 'native bold toggle clears after unwrapping');
  await page.click(italic);
  check(await page.eval(`document.querySelector('${root}').value === '*mưa*' && document.querySelector('${italic}').getAttribute('aria-pressed') === 'true' && document.querySelector('${bold}').getAttribute('aria-pressed') === 'false'`), 'native italic updates its own pressed state');
  await page.click(italic);
  check(await page.eval(`document.querySelector('${root}').value === 'mưa' && document.querySelector('${italic}').getAttribute('aria-pressed') === 'false'`), 'native italic clears on toggle');
  await page.eval(`(() => { const e=document.querySelector('${root}'); e.focus(); e.select(); })()`);
  await page.send('Input.insertText', {text:'**abcd**'});
  await page.eval(`(() => { const e=document.querySelector('${root}'); e.setSelectionRange(3,5); e.dispatchEvent(new Event('select',{bubbles:true})); })()`);
  await page.click(bold);
  check(await page.eval(`(() => { const e=document.querySelector('${root}'); return e.value==='**a**bc**d**' && e.selectionStart===5 && e.selectionEnd===7 && document.querySelector('${bold}').getAttribute('aria-pressed')==='false'; })()`), 'native partial toggle keeps outer segments formatted and selection intact');
  check(await page.eval(`document.execCommand('undo') && document.querySelector('${root}').value === '**abcd**'`), 'native DOM Undo restores the prior partial-toggle source');
  await page.send('Emulation.setTouchEmulationEnabled', {enabled:false});
  await page.viewport(320, 800);
  await page.eval("document.documentElement.style.fontSize = '200%'");
  await checkSendLayout(100);
  await page.eval("document.documentElement.style.fontSize = ''");
  await page.viewport(390, 844);

  await page.reload();
  await page.waitFor("document.documentElement.dataset.hydrated === 'true' && document.querySelector('#root-composer-format')", 'fresh rich editor');
  await engage(page, root);
  await page.click(root + '-format');
  await page.waitFor("document.activeElement?.classList.contains('cm-content')", 'Comment editor focus');
  await page.send('Input.insertText', {text:'mưa'});
  await page.key('Home', 8);
  await page.waitFor(`document.querySelector('${bold}')?.checkVisibility()`, 'rich selection toolbar');
  check(await page.eval("document.querySelector('#root-composer-format').getAttribute('aria-label') === 'Ẩn công cụ định dạng'"),
    '#1251 Aa names the action for the expanded toolbar');
  await page.click(bold);
  check(await page.eval(`document.querySelector('${bold}').getAttribute('aria-pressed') === 'true' &&
    document.activeElement?.classList.contains('cm-content') && document.querySelector('${root}').value === '**mưa**'`),
    'rich bold reports pressed and keeps focus and source');
  await page.click(bold);
  check(await page.eval(`document.querySelector('${bold}').getAttribute('aria-pressed') === 'false' &&
    document.activeElement?.classList.contains('cm-content') && document.querySelector('${root}').value === 'mưa'`),
    'rich bold reports unpressed after toggle');
  await page.click(italic);
  check(await page.eval(`document.querySelector('${italic}').getAttribute('aria-pressed') === 'true' && document.querySelector('${bold}').getAttribute('aria-pressed') === 'false' && document.querySelector('${root}').value === '*mưa*'`), 'rich italic updates independently');
  await page.click(italic);
  check(await page.eval(`document.querySelector('${italic}').getAttribute('aria-pressed') === 'false' && document.querySelector('${root}').value === 'mưa'`), 'rich italic clears on toggle');
  await page.click(bold);
  await page.key('ArrowRight');
  await page.click(root + '-format');
  check(await page.eval(`document.querySelector('${bold}').getAttribute('aria-pressed') === 'true'`), 'rich caret inside bold remains pressed after reopening Aa');
  await page.click(bold);
  check(await page.eval(`document.querySelector('${root}').value === 'mưa' && document.querySelector('${bold}').getAttribute('aria-pressed') === 'false'`), 'rich caret toggle unwraps the run');
  await page.key('Home', 8);
  await page.click(bold);
  await page.key('End');
  await page.click(root + '-format');
  check(await page.eval(`document.querySelector('${bold}').getAttribute('aria-pressed') === 'false'`), 'rich caret outside bold clears pressed after reopening Aa');
  await page.eval("document.querySelector('a[href=\"/\"]').click()");
  await page.waitFor("!document.querySelector('#root-composer')", 'Reader unmount');
  check(await page.eval("document.querySelectorAll('[data-vink-editor=comment], .vk-discussion-reply-composer').length === 0"), 'Reader unmount releases the comment editor and owner');
  check(!page.errors.length, '#1251 leaving with Aa expanded does not read disposed labels');
}

// Focused lifecycle probe: real Reader, committed CDP input, no performance benchmark.
export async function commentLifecycle(page, {args, check}) {
  await page.goto(args.base + '/w/33333333-3333-4333-8333-333333333333/mau-mua-tren-pho-cu');
  await page.waitFor("document.documentElement.dataset.hydrated === 'true' && document.querySelector('[id^=reply-to-]')", 'fresh Reader reply');
  const rootId = await page.eval("document.querySelector('[id^=reply-to-]').id.slice('reply-to-'.length)");
  const reply = '#reply-composer-' + rootId;
  await page.click('#reply-to-' + rootId);
  await page.click(reply + '-format');
  await page.waitFor(`document.activeElement === document.querySelector('${reply}-rich .cm-content')`, 'focused reply editor');
  await page.send('Input.insertText', {text:'Giữ nháp qua nhiều lần mở'});
  await page.waitFor(`document.querySelector('${reply}').value === 'Giữ nháp qua nhiều lần mở'`, 'reply draft input');
  const snapshot = () => page.eval(`(() => {
    const composer=document.querySelector('${reply}'), wrapper=composer?.closest('.vk-discussion-reply-composer');
    const root=document.querySelector('#thread-${rootId}'), target=document.querySelector('#reply-to-${rootId}');
    return {active:document.activeElement?.id || document.activeElement?.className,
      draftLength:composer?.value.length, composerHidden:wrapper?.hidden,
      expanded:target?.getAttribute('aria-expanded'),
      kept:!!root?.querySelector('.vk-discussion-reply-kept'),
      reopen:!!root?.querySelector('#reopen-reply-${rootId}'),
      replyNodes:root?.querySelectorAll('.vk-discussion-reply-composer').length,
      editors:document.querySelectorAll('[data-vink-editor=comment]').length};
  })()`);
  console.log('lifecycle before close:', JSON.stringify(await snapshot()));
  for (let n=0; n<40; n++) {
    if (n===0) {
      const point = await page.eval(`(() => {const b=document.querySelector('${reply}-close'); b.scrollIntoView({block:'center',behavior:'instant'}); const r=b.getBoundingClientRect(); return {x:r.x+r.width/2,y:r.y+r.height/2,top:r.top};})()`);
      await page.send('Input.dispatchMouseEvent',{type:'mousePressed',x:point.x,y:point.y,button:'left',clickCount:1});
      const down = await page.eval(`(() => {const b=document.querySelector('${reply}-close'),r=b.getBoundingClientRect(); return {top:r.top,toolbarVisible:document.querySelector('${reply}-format')?.closest('.vk-compact-field')?.querySelector('.vk-comment-toolbar')?.checkVisibility(),active:document.activeElement?.id};})()`);
      await page.send('Input.dispatchMouseEvent',{type:'mouseReleased',x:point.x,y:point.y,button:'left',clickCount:1});
      console.log('first close pointer geometry:', JSON.stringify({before:point,afterDown:down}));
      console.log('lifecycle after first close:', JSON.stringify(await snapshot()));
    } else await page.click(reply+'-close');
    await page.waitFor(`document.querySelector('#reopen-reply-${rootId}')?.checkVisibility()`, 'collapsed reply retains draft');
    await page.click('#reopen-reply-'+rootId);
    await page.waitFor(`document.querySelector('${reply}-close')?.checkVisibility()`, 'reopened reply');
    check(await page.eval(`document.querySelector('${reply}').value === 'Giữ nháp qua nhiều lần mở'`), `reply draft survives cycle ${n+1}`);
  }
  check(await page.eval("document.querySelectorAll('[data-vink-editor=comment]').length === 1"), '40 cycles retain one Comment editor');
  await page.eval("document.querySelector('a[href=\"/\"]').click()");
  await page.waitFor("!document.querySelector('#root-composer')", 'Reader unmount');
  check(await page.eval("document.querySelectorAll('[data-vink-editor=comment], .vk-discussion-reply-composer').length === 0"), 'Reader unmount releases reply owner');
}

// Reduced viewport approximates available space with an on-screen keyboard; it is not an OS keyboard.
export async function commentKeyboardViewport(page, {args, check}) {
  await page.viewport(320, 440);
  await page.goto(args.base + '/w/33333333-3333-4333-8333-333333333333/mau-mua-tren-pho-cu');
  await page.waitFor("document.documentElement.dataset.hydrated === 'true' && document.querySelector('#root-composer-format')", 'Reader for reduced viewport');
  await page.eval("document.documentElement.style.fontSize='200%'");
  await engage(page, '#root-composer');
  await page.click('#root-composer-format');
  await page.waitFor("document.activeElement === document.querySelector('#root-composer-rich .cm-content')", 'focused Comment editor');
  await page.send('Input.insertText', {text:'Mưa trên phố'});
  await page.key('Home', 8);
  await page.waitFor("document.querySelector('.vk-comment-toolbar')?.checkVisibility()", 'selection toolbar');
  await page.eval("new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))");
  const measure = await page.eval(`(() => {
    const rect = s => document.querySelector(s)?.getBoundingClientRect();
    const t=rect('.vk-compact-field:has(#root-composer) .vk-comment-toolbar'),
      send=rect('#root-composer-send'), editor=rect('#root-composer-rich .cm-content'),
      selection=window.getSelection(), caret=selection?.rangeCount ? selection.getRangeAt(0).getBoundingClientRect() : null, nav=rect('#bottom-navigation');
    const overlap=(a,b)=>!!a && !!b && a.left<b.right && a.right>b.left && a.top<b.bottom && a.bottom>b.top;
    const box=r=>r && ({left:r.left,right:r.right,top:r.top,bottom:r.bottom});
    return {toolbar:box(t),send:box(send),editor:box(editor),selection:box(caret),viewport:{width:innerWidth,height:innerHeight,visualHeight:visualViewport?.height},
      usableBottom:Math.min(innerHeight,nav?.top ?? innerHeight),toolbarSend:overlap(t,send),toolbarSelection:overlap(t,caret),toolbarEditor:overlap(t,editor),overflow:document.documentElement.scrollWidth>innerWidth+1};
  })()`);
  console.log('320/text200 reduced-viewport:',JSON.stringify(measure));
  await page.capture('722-reduced-viewport-text200', {target:'#root-composer-rich .cm-content',boundary:'emulated-reduced-viewport-not-os-keyboard'});
  check(!measure.toolbarSend && !measure.toolbarSelection && !measure.toolbarEditor && !measure.overflow && measure.selection?.top >= 0 && measure.selection?.bottom <= measure.usableBottom && measure.send?.top >= 0 && measure.send?.bottom <= measure.usableBottom + 1, 'toolbar, selection and send remain usable above navigation in reduced viewport');
  await page.eval("window.vkSendClicks=0; document.querySelector('#root-composer-send').addEventListener('click',()=>window.vkSendClicks++)");
  await page.click('#root-composer-send');
  check(await page.eval("window.vkSendClicks === 1 && document.activeElement === document.querySelector('#root-composer-rich .cm-content')"), 'send pointer click reaches action without moving editor focus');
  await page.viewport(1440, 900);
}
