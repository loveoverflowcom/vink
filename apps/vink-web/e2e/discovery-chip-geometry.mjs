// #260: exercise the actual GET links of the sheet (one form plus one theme since #738), not preview FilterChip.
export async function discoveryChipGeometry(page, { args, check }) {
  const settle = async () => {
    await page.eval(`document.fonts.ready`);
    await page.eval(`new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))`);
    await page.eval(`Promise.all(document.getAnimations().filter(a=>Number.isFinite(a.effect.getComputedTiming().endTime)).map(a=>a.finished.catch(()=>{})))`);
  };
  const inspect = selector => page.eval(`(() => {
    const form=document.querySelector(${JSON.stringify(selector)}), rect=e=>{
      const r=e.getBoundingClientRect(); return {x:r.x,y:r.y,width:r.width,height:r.height};
    };
    const origin=rect(form), local=r=>({...r,x:r.x-origin.x,y:r.y-origin.y});
    const chips=[...form.querySelectorAll('.vk-discovery-option')].map(option=>{
      const target=option, label=target.querySelector('span');
      const t=rect(target), l=rect(label), range=document.createRange(); range.selectNodeContents(label);
      const text=range.getBoundingClientRect(), s=getComputedStyle(target), mark=getComputedStyle(target,'::before');
      const reserved=parseFloat(s.paddingLeft)+parseFloat(s.borderLeftWidth)+parseFloat(mark.width);
      return {target:local(t),label:local(l),text:label.textContent,checked:target.getAttribute('aria-current')==='true',
        radius:s.borderTopLeftRadius, bg:s.backgroundColor, color:s.color,
        centerError:Math.abs(l.x+l.width/2-t.x-t.width/2),
        textCenterError:Math.abs((text.left+text.right)/2-t.x-t.width/2),
        textFits:text.left>=l.x-1 && text.right<=l.x+l.width+1 && text.top>=l.y-1 && text.bottom<=l.y+l.height+1,
        // #738: the check is generated only on a chosen chip (no reserved empty slot).
        markClear:!['none','normal'].includes(mark.content) ? text.left>=t.x+reserved-1 : true,
        markVisible:!['none','normal'].includes(mark.content) && mark.visibility==='visible',
        // #738: a root keeps the chosen form, so a link may carry the form plus one theme.
        native:target.matches('a[href]') && [1,2].includes(new URL(target.href).searchParams.getAll('tag').length) && !target.hasAttribute('role'),
        inside:l.x>=t.x && l.x+l.width<=t.x+t.width+1};
    });
    const probe=document.createElement('span');
    probe.style.background='var(--vk-primary)'; probe.style.color='var(--vk-on-primary)';
    document.body.append(probe);
    const primary={bg:getComputedStyle(probe).backgroundColor, color:getComputedStyle(probe).color};
    probe.remove();
    const dialog=form.closest('dialog'), dr=dialog.getBoundingClientRect();
    const actions=[...form.querySelectorAll('button, input')].map(b=>{
      const r=b.getBoundingClientRect();
      return {id:b.id, fits:r.width>=48 && r.height>=48 && r.left>=dr.left-1 && r.right<=dr.right+1};
    });
    const overlap=chips.some((a,i)=>chips.slice(i+1).some(b=>
      Math.min(a.target.x+a.target.width,b.target.x+b.target.width)-Math.max(a.target.x,b.target.x)>1 &&
      Math.min(a.target.y+a.target.height,b.target.y+b.target.height)-Math.max(a.target.y,b.target.y)>1));
    return {chips,primary,actions,overlap,viewport:{width:innerWidth,height:innerHeight,clientWidth:document.documentElement.clientWidth,dpr:devicePixelRatio},
      font:getComputedStyle(form.querySelector('.vk-discovery-option span')).font,theme:document.documentElement.dataset.theme,
      overflow:document.documentElement.scrollWidth-document.documentElement.clientWidth,
      formOverflow:form.scrollWidth-form.clientWidth,selected:chips.filter(c=>c.checked).length};
  })()`);
  const geometry = (m,scene) => {
    console.log('  ..  #260/#406 measurements '+scene+' '+JSON.stringify(m));
    // #738 r1 proposal: pill chips; an unchosen label is centred, a chosen one moves aside for its check.
    check(m.chips.length>=6 && m.chips.every(c=>parseFloat(c.radius)>=c.target.height/2 && (!c.checked || (c.bg===m.primary.bg && c.color===m.primary.color)) &&
      (c.checked || (c.centerError<=1 && c.textCenterError<=1)) && c.target.width>=48 && c.target.height>=48 &&
      c.textFits && c.markClear && c.inside && c.native && c.markVisible===c.checked) &&
      m.actions.length===0 &&
      !m.overlap && m.overflow<=1 && m.formOverflow<=1, '#260/#406/#738 text-width pill primary chips, no extra submit actions, >=48px nonoverlapping targets and reflow '+scene);
  };
  for (const [width,height] of [[1440,900],[320,900],[390,844],[800,1112]]) {
    for (const theme of ['light','dark']) for (const scale of [100,200]) {
      const scene=[width,height,theme,scale].join('-');
      await page.viewport(width,height);
      await page.goto(args.base+'/');
      await page.waitFor(`document.documentElement.dataset.hydrated==='true' && document.querySelector('#open-tag-filters')`, 'chip hydration/catalog');
      await page.eval(`document.documentElement.dataset.theme=${JSON.stringify(theme)}; document.documentElement.style.fontSize='${scale}%'; scrollTo(0,0)`);
      await settle();
      const form='#modal-tag-form';
      await page.click('#open-tag-filters');
      await page.waitFor(`document.querySelector('#tag-picker').open && document.querySelector('#modal-tag-form a.vk-discovery-option')`, 'chip dialog');
      check(await page.eval(`(() => {
        const dialog=document.querySelector('#tag-picker'), r=dialog.getBoundingClientRect();
        const title=document.querySelector('#tag-picker-title'), ts=getComputedStyle(title);
        const probe=document.createElement('span'); probe.style.background='var(--vk-bg-content)'; document.body.append(probe);
        const bgContent=getComputedStyle(probe).backgroundColor; probe.remove();
        const viewportWidth=document.documentElement.clientWidth;
        const centered=Math.abs((r.left+r.right-viewportWidth)/2)<=1 && Math.abs((r.top+r.bottom-innerHeight)/2)<=1;
        const sheet=r.left===0 && Math.abs(r.right-viewportWidth)<=1 && Math.abs(r.bottom-innerHeight)<=1;
        const noPointerRing=ts.outlineStyle==='none' || parseFloat(ts.outlineWidth)===0;
        return getComputedStyle(dialog).borderTopWidth==='0px' && getComputedStyle(dialog).backgroundColor===bgContent &&
          dialog.scrollTop===0 && document.activeElement?.id==='tag-picker-title' && noPointerRing &&
          (innerWidth<760 ? sheet : centered);
      })()`), '#308/#406 bg-content dialog/sheet opens at title without pointer outline '+scene);
      await settle();
      const initial=await inspect(form), url=await page.eval('location.href');
      if (width === 1440 && scale === 100) {
        const widths = new Set(initial.chips.map(c => Math.round(c.target.width)));
        check(widths.size >= 2, '#406 DQ-07 chips size to their text width instead of fixed equal columns ' + JSON.stringify([...widths]));
      }
      await page.capture('chip260-'+scene+'-0',{boundary:'real-FilterForm-native-link',scenario:'discovery-chip-geometry'});
      geometry(initial,scene+'/0');
      check(initial.selected===0, '#260 initial selection is empty '+scene);
      const first = await page.eval("document.querySelector('#modal-tag-form a').href");
      await page.click(form+' a');
      await page.waitFor(`location.href===${JSON.stringify(first)} && !document.querySelector('#tag-picker')?.open && document.querySelector('#applied-filters a')`, 'pointer commits the first tag');
      await page.click('#open-tag-filters');
      await page.waitFor("document.querySelector('#tag-picker[open] #modal-tag-form a[aria-current=true]')", 'reopened chip catalog is ready');
      await settle();
      const one=await inspect(form); geometry(one,scene+'/1');
      // #738: a chosen chip grows by its check (wider, or a wrapped label at narrow/200%);
      // every other chip keeps its size.
      const sized = one.chips.every((chip,i)=>{
        const before=initial.chips[i].target, after=chip.target;
        return chip.checked
          ? (after.width>before.width+1 || after.height>before.height+1) && after.width>=before.width-1 && after.height>=before.height-1
          : Math.abs(after.width-before.width)<=1 && Math.abs(after.height-before.height)<=1;
      });
      check(one.selected===1 && one.chips[0].checked && sized && first!==url,
        '#603/#738 selected tag only grows by its check after navigation '+scene);
      await page.capture('chip603-'+scene+'-1',{boundary:'real-FilterForm-native-link',scenario:'discovery-chip-geometry'});
      // Synthetic long Vietnamese strings exercise the same rendered label element/CSS.
      for (const normalization of ['NFC','NFD']) {
        await page.eval(`document.querySelectorAll('${form} .vk-discovery-option span').forEach((e,i)=>{e.textContent=('Ký ức mùa thu — gia đình ở đô thị '+i).normalize('${normalization}')})`);
        await settle();
        geometry(await inspect(form),scene+'/long-'+normalization+'-DOM-label-fixture');
        if (normalization==='NFD') await page.capture('chip260-'+scene+'-long',{boundary:'real-FilterForm-with-synthetic-DOM-label-text',scenario:'discovery-chip-geometry'});
      }
      await page.key('Escape');
      await page.waitFor(`!document.querySelector('#tag-picker').open && document.activeElement?.id==='open-tag-filters'`, 'chip Escape focus return');
    }
  }
  await page.viewport(390,844);
  await page.goto(args.base+'/');
  await page.waitFor(`document.documentElement.dataset.hydrated==='true' && document.querySelector('#open-tag-filters')`, 'keyboard chip catalog');
  // #406 AC-03: keyboard opening shows a >=3:1 focus ring on #tag-picker-title and Escape returns focus.
  for (const theme of ['light', 'dark']) {
    await page.eval(`document.documentElement.dataset.theme=${JSON.stringify(theme)}`);
    await settle();
    await page.eval(`document.querySelector('.vk-explore-modes a:last-of-type').focus()`);
    await page.key('Tab');
    await page.waitFor(`document.activeElement?.id==='open-tag-filters'`, 'Tab reaches Lọc thẻ');
    await page.key('Enter');
    await page.waitFor(`document.querySelector('#tag-picker')?.open && document.activeElement?.id==='tag-picker-title'`, 'keyboard opens sheet at title');
    const kb = await page.eval(`(() => {
      const dialog=document.querySelector('#tag-picker'), title=document.querySelector('#tag-picker-title');
      const s=getComputedStyle(title), bg=getComputedStyle(dialog).backgroundColor;
      const lum=c=>c.match(/[\\d.]+/g).slice(0,3).map(v=>v/255).map(v=>v<=0.04045?v/12.92:((v+0.055)/1.055)**2.4).reduce((a,v,i)=>a+v*[0.2126,0.7152,0.0722][i],0);
      const [hi,lo]=[lum(s.outlineColor),lum(bg)].sort((a,b)=>b-a);
      return {modality:dialog.dataset.openModality, style:s.outlineStyle, width:parseFloat(s.outlineWidth), ratio:(hi+0.05)/(lo+0.05)};
    })()`);
    check(kb.modality==='keyboard' && kb.style==='solid' && kb.width>=2 && kb.ratio>=3,
      `#406 AC-03 keyboard-opened sheet title shows visible >=3:1 focus ring (${theme}: ${JSON.stringify(kb)})`);
    await page.key('Escape');
    await page.waitFor(`!document.querySelector('#tag-picker').open && document.activeElement?.id==='open-tag-filters'`, '#406 AC-03 Escape returns focus to Lọc thẻ');
  }
  await page.eval(`document.documentElement.dataset.theme='light'`);
  await page.click('#open-tag-filters');
  await page.waitFor(`document.querySelector('#modal-tag-form a.vk-discovery-option')`, 'keyboard chips');
  const form='#modal-tag-form';
  const touch = await page.eval(`(() => {
    const r=document.querySelector('#modal-tag-form a').getBoundingClientRect();
    return {x:r.left+r.width/2,y:r.top+r.height/2};
  })()`);
  await page.send('Emulation.setTouchEmulationEnabled',{enabled:true,maxTouchPoints:1});
  await page.send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[touch]});
  await page.send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});
  await page.waitFor(`new URL(location.href).searchParams.getAll('tag').length===1 && !document.querySelector('#tag-picker')?.open && document.querySelector('#applied-filters a')`, '#603 touch commits one tag');
  await page.click('#open-tag-filters');
  await page.send('Emulation.setTouchEmulationEnabled',{enabled:false});
  await page.waitFor("document.querySelector('#tag-picker[open] #modal-tag-form a[aria-current=true]')", 'reopened touch choice is ready for keyboard focus');
  for (const forced of [false,true]) {
    await page.send('Emulation.setEmulatedMedia',{features:[{name:'forced-colors',value:forced?'active':'none'},{name:'prefers-reduced-motion',value:'reduce'}]});
    await page.eval(`document.querySelector('${form} a.vk-discovery-option').focus()`);
    await page.key('Tab'); await settle();
    // #738: the ✓ is generated only on a chosen chip.
    check(await page.eval(`(() => {const mark=x=>{const m=getComputedStyle(x,'::before');return !['none','normal'].includes(m.content) && m.visibility==='visible';};const e=document.activeElement,s=getComputedStyle(e),selected=document.querySelector('${form} a[aria-current]');return e.matches('a.vk-discovery-option:focus-visible') && parseFloat(s.outlineWidth)>=2 && s.outlineStyle!=='none' && mark(selected) && mark(e)===e.hasAttribute('aria-current');})()`),
      '#260 Tab/Space/focus and non-color selection cue under reduced motion / forced-colors='+forced);
    const ax=await page.send('Accessibility.getFullAXTree');
    const names=ax.nodes.filter(n=>!n.ignored && n.role?.value==='link').map(n=>n.name?.value);
    // #738: besides chips the form may hold its one clear control (“Xóa lọc” / “Bỏ lọc <cha>”).
    const labels=await page.eval(`[...document.querySelectorAll('${form} .vk-discovery-option span')].map(e=>e.textContent)
      .concat([...document.querySelectorAll('${form} a:not(.vk-discovery-option)')].map(e=>e.textContent.trim()))`);
    // Same >=6 fixture floor as geometry; the page-wide AX names must equal this form's labels
    // exactly, so a missing, duplicated (e.g. hidden dock exposed) or "✓"-prefixed name fails.
    check(labels.length>=6 && names.length===labels.length && JSON.stringify(names.sort())===JSON.stringify(labels.sort()),
      '#260 single-tag link accessible names contain each label once, no decorative mark '+forced+' '+JSON.stringify(names));
    await page.capture('chip260-keyboard-forced-'+forced,{boundary:'Chrome-CDP-accessibility-tree-and-emulated-media',scenario:'discovery-chip-keyboard'});
  }
  await page.send('Emulation.setEmulatedMedia',{features:[]});
  await page.key('Escape');
  await page.viewport(1440,900);
  await page.goto(args.base+'/');
}
