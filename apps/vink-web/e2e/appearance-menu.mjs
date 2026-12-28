/** Cài đặt keeps one row per preference; its menu button carries the current value. */
const trigger = preference => `#page-${preference}-trigger`;

/** Page expression: the current value of theme, text or rail. */
export const appearanceValue = preference => `document.querySelector('${trigger(preference)}')?.dataset.value`;

/** Opens the row, checks that focus starts on the current value, then picks another one. */
export async function chooseAppearance(page, preference, value) {
  if (await page.eval(`${appearanceValue(preference)} !== '${value}'`)) {
    await page.click(trigger(preference));
    await page.waitFor(`document.querySelector('#page-${preference}[data-placed]') &&
      document.activeElement?.matches('#page-${preference} [role=menuitemradio][aria-checked=true]')`,
    `${preference} menu opens on its current value`);
    await page.click(`#page-${preference} [data-key="${value}"]`);
  }
  await page.waitFor(`${appearanceValue(preference)} === '${value}' && document.querySelector('#page-${preference}').hidden`,
    `Appearance ${preference} applies ${value}`);
}

/** Every visible row is one target of at least 52 px that shows a whole label and its value. */
export function appearanceRows(page) {
  return page.eval(`(() => {
    const labels = {
      theme: ['Chế độ màu', { system: 'Hệ thống', light: 'Sáng', dark: 'Tối' }],
      text: ['Cỡ chữ', { 100: 'Mặc định', 125: 'Lớn' }],
      rail: ['Thanh điều hướng', { auto: 'Tự động', expanded: 'Mở rộng', compact: 'Thu gọn' }],
    };
    const rows = [...document.querySelectorAll('#page-appearance .vk-appearance-row')];
    const shown = rows.filter(row => row.checkVisibility());
    return rows.length === 3 && shown.length === (innerWidth < 760 ? 2 : 3) && shown.every(row => {
      const [name, values] = labels[row.dataset.preference];
      const button = row.querySelector('button[aria-haspopup=menu]');
      const text = row.querySelector('.vk-account-setting-label'), value = button.querySelector('.vk-ui-menu__value');
      const box = row.getBoundingClientRect(), face = getComputedStyle(button, '::after');
      const inside = node => { const r = node.getBoundingClientRect(); return r.left >= box.left - 1 && r.right <= box.right + 1; };
      const whole = node => [...node.textContent.matchAll(/\\S+/g)].every(word => {
        const walker = document.createTreeWalker(node, NodeFilter.SHOW_TEXT), range = document.createRange();
        const leaf = walker.nextNode();
        range.setStart(leaf, word.index);
        range.setEnd(leaf, word.index + word[0].length);
        return range.getClientRects().length === 1;
      });
      return box.height >= 52 && row.scrollWidth <= row.clientWidth + 1 &&
        text.textContent === name && value.textContent === values[button.dataset.value] &&
        button.getAttribute('aria-label') === name + ': ' + value.textContent &&
        Math.abs(parseFloat(face.width) - box.width) <= 1 && Math.abs(parseFloat(face.height) - box.height) <= 1 &&
        [text, value].every(node => inside(node) && whole(node));
    });
  })()`);
}
