// #1154 AC-05: measure an open overlay as painted. Text needs 4.5:1, a functional icon and the
// focus ring need 3:1 against the surface they sit on.
const measure = `(() => {
  const canvas = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
  canvas.canvas.width = canvas.canvas.height = 1;
  // Paint over an opaque base, so any color syntax and alpha resolve to what the screen shows.
  const paint = colors => {
    canvas.clearRect(0, 0, 1, 1);
    for (const color of colors) { canvas.fillStyle = color; canvas.fillRect(0, 0, 1, 1); }
    return [...canvas.getImageData(0, 0, 1, 1).data];
  };
  const layers = el => {
    const found = [];
    for (; el; el = el.parentElement) {
      const style = getComputedStyle(el), color = style.backgroundColor;
      if (style.backgroundImage !== 'none') throw new Error('contrast needs a plain background: ' + el.className);
      if (parseFloat(style.opacity) !== 1) throw new Error('contrast needs opaque layers: ' + el.className);
      found.unshift(color);
      if (paint([color])[3] === 255) return found;
    }
    throw new Error('missing opaque background');
  };
  const luminance = rgb => rgb.slice(0, 3).map(v => v / 255).map(v => v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)
    .reduce((sum, v, i) => sum + v * [0.2126, 0.7152, 0.0722][i], 0);
  const ratio = (color, el) => {
    const base = layers(el), [a, b] = [luminance(paint([...base, color])), luminance(paint(base))].sort((x, y) => y - x);
    return Math.round((a + 0.05) / (b + 0.05) * 100) / 100;
  };
  return { ratio };
})()`;

const frames = 'new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))';

/** Every selector must match a visible element: a missing target is a failure, not a skip. */
export async function overlayContrast(page, { check, label, root, text, icons }) {
  const at = JSON.stringify(root);
  await page.eval(frames);
  await page.eval(`Promise.all(document.querySelector(${at}).getAnimations({ subtree: true })
    .filter(a => Number.isFinite(a.effect.getComputedTiming().endTime)).map(a => a.finished.catch(() => {}))).then(() => true)`);
  const colors = await page.eval(`(() => {
    const { ratio } = ${measure}, root = document.querySelector(${at});
    const visible = selector => {
      const found = [...root.querySelectorAll(selector)].filter(el => el.checkVisibility());
      if (!found.length) throw new Error('missing contrast target: ' + selector);
      return found;
    };
    const within = el => [el, ...el.querySelectorAll('*')].filter(node => node.checkVisibility());
    // The color of the element that owns the glyphs, not of a wrapper it may override.
    const words = el => within(el).filter(node => !node.closest('.sr-only, .vk-ui-visually-hidden') &&
      [...node.childNodes].some(child => child.nodeType === Node.TEXT_NODE && child.data.trim())).map(node => [getComputedStyle(node).color, node]);
    const shapes = el => within(el).filter(node => node instanceof SVGGeometryElement).flatMap(node => {
      const { fill, stroke } = getComputedStyle(node);
      return [fill, stroke].filter(color => color !== 'none' && !color.startsWith('url')).map(color => [color, node]);
    });
    return [...${JSON.stringify(text)}.map(s => [s, 4.5]), ...${JSON.stringify(icons)}.map(s => [s, 3])]
      .flatMap(([selector, least]) => {
        const found = visible(selector).flatMap(el => (least === 3 ? shapes : words)(el));
        if (!found.length) throw new Error('nothing painted for contrast target: ' + selector);
        return found.map(([color, el]) => ({ selector, least, ratio: ratio(color, el) }));
      });
  })()`);
  const least = value => Math.min(...colors.filter(c => c.least === value).map(c => c.ratio));
  const low = colors.filter(c => !(c.ratio >= c.least));
  check(low.length === 0, `#1154 AC-05 ${label}: text at least 4.5:1 (lowest ${least(4.5)}), icons at least 3:1 (lowest ${least(3)}) ${JSON.stringify(low)}`);

  // Walk every control with Tab, so each ring is the one a keyboard user gets.
  const total = await page.eval(`(() => {
    const root = document.querySelector(${at});
    window.__overlay = { focus: document.activeElement, scroll: [root, ...root.querySelectorAll('*')].map(el => [el, el.scrollTop]).filter(([, y]) => y),
      controls: [...root.querySelectorAll('a[href], button, summary, input, textarea')].filter(el => !el.disabled && el.checkVisibility()) };
    return window.__overlay.controls.length;
  })()`);
  const rings = new Map();
  for (let step = 0; step < total + 6 && rings.size < total; step++) {
    await page.key('Tab');
    const ring = await page.eval(`(() => {
      const el = document.activeElement, index = window.__overlay.controls.indexOf(el);
      if (index < 0) return null;
      const s = getComputedStyle(el), { ratio } = ${measure};
      return { index, control: el.id || el.className, visible: el.matches(':focus-visible') && s.outlineStyle === 'solid' && parseFloat(s.outlineWidth) >= 2,
        // An outset ring sits on the surface around the control, an inset one on the control.
        ratio: ratio(s.outlineColor, parseFloat(s.outlineOffset) < 0 ? el : el.parentElement) };
    })()`);
    if (ring) rings.set(ring.index, ring);
  }
  const weak = [...rings.values()].filter(r => !r.visible || !(r.ratio >= 3));
  check(total > 0 && rings.size === total && weak.length === 0,
    `#1154 AC-05 ${label}: Tab reaches ${rings.size}/${total} controls, focus ring at least 3:1 (lowest ${Math.min(...[...rings.values()].map(r => r.ratio))}) ${JSON.stringify(weak)}`);
  // Leave focus and scrolling as the surrounding journey had them.
  await page.eval(`(() => {
    const { focus, scroll } = window.__overlay;
    focus?.focus({ preventScroll: true });
    document.querySelector(${at}).querySelectorAll('*').forEach(el => { if (el.scrollTop) el.scrollTop = 0; });
    scroll.forEach(([el, y]) => { el.scrollTop = y; });
    delete window.__overlay;
  })()`);
}

/** Cửa sổ Kiểm duyệt: the parts every decision shows, plus what this state adds. */
export function reviewContrast(page, { check, label, text = [], icons = [] }) {
  return overlayContrast(page, { check, label, root: '#desk-review',
    text: ['#desk-review-title', '.vk-review-status__label', '#review-publication > span', '#review-work-title', ...text],
    icons: ['#desk-review-close .vk-ui-icon', '.vk-review-head__icon .vk-ui-icon', '#review-publication .vk-ui-icon', ...icons] });
}
