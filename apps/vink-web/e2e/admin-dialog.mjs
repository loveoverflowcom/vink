// What an open Vink Admin dialog says, read from its accessible name, description and label, so
// the browser checks the same words a screen reader gets (#1353 AC-05). Also the return of focus.

/** `expected`: { title, consequence, label, max }; no `label` means the dialog has no field. */
export async function dialogSays(page, id, expected, check) {
  await page.waitFor(`Boolean(document.getElementById(${JSON.stringify(id)})?.open)`, `${id} opens: ${expected.title}`);
  await page.eval('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');
  const said = await page.eval(`(() => {
    const dialog = document.getElementById(${JSON.stringify(id)});
    const by = (attribute) => (dialog.getAttribute(attribute) ?? '').split(' ').filter(Boolean)
      .map((ref) => document.getElementById(ref)?.textContent.trim() ?? '').join(' ');
    const field = dialog.querySelector('textarea');
    return {
      title: by('aria-labelledby'),
      consequence: by('aria-describedby'),
      label: field ? (field.labels[0]?.textContent.trim() ?? '') : null,
      max: field ? Number(dialog.querySelector('.vk-admin-char-count')?.textContent.split('/')[1]) : null,
    };
  })()`);
  const matches = said.title === expected.title && said.consequence === (expected.consequence ?? '') &&
    (expected.label ? said.label?.startsWith(expected.label) && said.max === expected.max : said.label === null);
  check(matches, `#1353 AC-05: “${expected.title}” carries the agreed copy ${matches ? '' : JSON.stringify(said)}`);
}

/** Escape closes the dialog and the button that opened it has focus again. */
export async function escapeReturnsFocus(page, id, opener, check) {
  await page.key('Escape');
  await page.waitFor(`!document.getElementById(${JSON.stringify(id)})?.open`, `${id} closes on Escape`);
  await page.waitFor(`document.activeElement?.id === ${JSON.stringify(opener)}`, `focus returns to ${opener}`);
  check(true, `#1353 AC-09: closing ${id} returns focus to #${opener}`);
}

/** The open dialog stays inside the window at the three review widths, at 100% and 200% text. */
export async function dialogFits(page, id, check) {
  const before = await page.eval('({ width: innerWidth, height: innerHeight })');
  const failures = [];
  try {
    for (const width of [390, 834, 1280]) {
      await page.viewport(width, 900);
      for (const scale of [100, 200]) {
        await page.eval(scale === 200
          ? "document.documentElement.style.fontSize = '200%'"
          : "document.documentElement.style.removeProperty('font-size')");
        for (const theme of scale === 100 ? ['light', 'dark'] : ['light']) {
          await page.send('Emulation.setEmulatedMedia', { features: [
            { name: 'prefers-color-scheme', value: theme }, { name: 'prefers-reduced-motion', value: 'reduce' }] });
          await page.eval('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');
          const fits = await page.eval(`(() => {
            const dialog = document.getElementById(${JSON.stringify(id)}), box = dialog.getBoundingClientRect();
            // The code input is wider than its control on purpose; the control itself clips it.
            const clipped = (el) => el.matches('[data-otp] .vk-ui-field__control > input');
            const wide = [dialog, ...dialog.querySelectorAll('*')].filter(el => el.getClientRects().length && !clipped(el))
              .some(el => { const b = el.getBoundingClientRect(); return b.width > 1 && (b.left < box.left - 1 || b.right > box.right + 1); });
            return box.left >= 0 && box.right <= innerWidth && box.top >= 0 && box.bottom <= innerHeight && !wide;
          })()`);
          if (!fits) failures.push(`${width}px/${scale}%/${theme}`);
          await page.capture(`admin-1353-${id}-${width}x900-${scale}-${theme}`, { scenario: '#1353-admin-dialog',
            state: id, requestedScene: { width, height: 900, scale, theme: 'system' }, emulatedColorScheme: theme });
        }
      }
    }
  } finally {
    await page.eval("document.documentElement.style.removeProperty('font-size')");
    await page.send('Emulation.setEmulatedMedia', { features: [] });
    await page.viewport(before.width, before.height);
  }
  check(failures.length === 0, `#1353 AC-09: ${id} fits 390/834/1280 px at 100% and 200% text ${failures.join(', ')}`);
}
