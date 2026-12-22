// Exercise the browser's pointer hit test and computed paint in both themes.
// Preserve keyboard focus and return the original appearance to the calling scenario.
export async function checkHover(page, check, selectors, { disabled = false, press = false, root = 'html' } = {}) {
  const host = 'document.querySelector(' + JSON.stringify(root) + ')';
  const original = await page.eval(host + '.getAttribute("data-theme")');
  const move = (x, y) => page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y });
  try {
    for (const theme of ['light', 'dark']) {
      await page.eval(host + '.dataset.theme = ' + JSON.stringify(theme));
      for (const selector of selectors) {
        const target = 'document.querySelector(' + JSON.stringify(selector) + ')';
        const read = () => page.eval(`(async () => {
          await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
          const el = ${target};
          // A theme change transitions button text colour. Compare settled styles only.
          await Promise.all(el.getAnimations({ subtree: true })
            .filter(a => Number.isFinite(a.effect?.getComputedTiming().endTime))
            .map(a => a.finished.catch(() => {})));
          const r = el.getBoundingClientRect(), style = getComputedStyle(el);
          return { x: r.left + r.width/2, y: r.top + r.height/2,
            disabled: el.matches(':disabled, [aria-disabled=true]'), hover: el.matches(':hover'),
            active: el.matches(':active'), paint: [style.backgroundColor, style.backgroundImage, style.color,
              getComputedStyle(el, '::after').opacity].join('|') };
        })()`);
        await move(1, 1);
        await page.eval(target + '.scrollIntoView({ block:"center", behavior:"instant" })');
        const rest = await read();
        await move(rest.x, rest.y);
        const hover = await read();
        const valid = !rest.hover && hover.hover && rest.disabled === disabled && (rest.paint === hover.paint) === disabled;
        if (!valid) console.error('pointer feedback mismatch', { theme, selector, rest, hover });
        check(valid,
          `#1251 ${theme} ${selector} ${disabled ? 'locked, unchanged' : 'hover feedback'}`);
        if (press) {
          await page.send('Input.dispatchMouseEvent', { type:'mousePressed', x:rest.x, y:rest.y, button:'left', clickCount:1 });
          const down = await read();
          await page.send('Input.dispatchMouseEvent', { type:'mouseReleased', x:1, y:1, button:'left', clickCount:1 });
          check(down.active && new Set([rest.paint, hover.paint, down.paint]).size === 3,
            `#1251 ${theme} ${selector} distinct press`);
        }
      }
    }
  } finally {
    await move(1, 1);
    await page.eval(original == null ? host + '.removeAttribute("data-theme")' : host + '.dataset.theme = ' + JSON.stringify(original));
  }
}
