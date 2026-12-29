import assert from 'node:assert/strict';

// 64 + @ + 63.63.56.test = 254 ASCII bytes.
export const longEmail = 'a'.repeat(64) + '@' + 'b'.repeat(63) + '.' + 'c'.repeat(63) + '.' + 'd'.repeat(56) + '.test';
assert.equal(Buffer.byteLength(longEmail), 254);

export async function narrowIdentity(page, scene, target, check) {
  const [width, height, font] = await page.eval('[innerWidth, innerHeight, document.documentElement.style.fontSize]');
  try {
    for (const [w, scale, theme] of [[1280, 100, 'light'], [320, 200, 'light'], [320, 200, 'dark']]) {
      await page.viewport(w, 900);
      await page.eval(`document.documentElement.style.fontSize = '${scale}%'`);
      await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: theme }] });
      await page.eval('document.fonts.ready.then(() => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r))))');
      const geometry = await page.eval(`(() => {
        const root = document.documentElement;
        const target = document.querySelector('${target}');
        const anchor = target.closest('.vk-admin-profile-head, #fb-reporter') ?? target;
        const start = anchor.getBoundingClientRect().height > innerHeight * 0.65;
        anchor.scrollIntoView({block: start ? 'start' : 'center', behavior: 'instant'});
        const wide = [root, document.querySelector('#main'), target, ...document.querySelectorAll('.vk-admin-ref[open], .vk-admin-copy-row, .vk-admin-row__email')]
          .filter(el => el.clientWidth && el.scrollWidth > el.clientWidth)
          .map(el => [el.id || el.className, el.clientWidth, el.scrollWidth]);
        if (wide.length) {
          for (const el of document.querySelectorAll('#main *')) {
            if (el.clientWidth && el.scrollWidth > el.clientWidth) wide.push([el.id || el.className, el.clientWidth, el.scrollWidth]);
          }
        }
        const badButtons = [...document.querySelectorAll('.vk-admin-copy button')].filter(el => {
          const r = el.getBoundingClientRect();
          if (!r.width) return false;
          const label = el.querySelector('.vk-ui-button__label');
          const range = document.createRange();
          range.selectNodeContents(label);
          const lines = new Set([...range.getClientRects()].map(rect => Math.round(rect.top)));
          return r.width < 44 || r.height < 44 || r.left < 0 || r.right > root.clientWidth ||
            lines.size > label.textContent.trim().split(/\\s+/).length;
        }).map(el => el.id || el.getAttribute('aria-label'));
        return [innerWidth, getComputedStyle(root).fontSize, wide, badButtons];
      })()`);
      assert.deepEqual(geometry, [w, 16 * scale / 100 + 'px', [], []], '#1445 ' + scene + ' ' + theme + ' ' + JSON.stringify(geometry));
      await page.capture('admin-1445-' + scene + '-' + w + '-' + theme, {
        scenario: '#1445-admin-identity', state: scene, target,
        requestedScene: { width: w, height: 900, scale, theme: 'system' }, emulatedColorScheme: theme,
        boundary: 'Admin CSR · App + Identity + PostgreSQL scratch',
      });
    }
    check(true, '#1445 ' + scene + ' fits at 1280px/100% and 320px/200% (both themes) with 44px targets');
  } finally {
    await page.eval('document.documentElement.style.fontSize = ' + JSON.stringify(font));
    await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: 'light' }] });
    await page.viewport(width, height);
  }
}

export async function copyIdentity(page, scene, emailSelector, emailButton, reference, idButton, id, check) {
  const { targetInfo: { browserContextId } } = await page.send('Target.getTargetInfo');
  const origin = process.env.VINK_STAFF_ORIGIN;
  const status = selector => `document.querySelector('${selector}').closest('.vk-admin-copy').querySelector('[role=status]').textContent`;
  const verifyCopy = async (button, expected) => {
    await page.click(button);
    await page.waitFor(status(button) + " === 'Đã sao chép'", 'copy confirmation ' + button);
    assert.equal(await page.eval('navigator.clipboard.readText()'), expected);
    assert.equal(await page.eval(`document.activeElement.matches('${button}')`), true);
  };
  assert.equal(id.length, 36);
  assert.equal(await page.eval(`document.querySelector('${emailSelector}').textContent`), longEmail);
  assert.equal(await page.eval(`document.querySelector('${reference}').open || document.body.innerText.includes('${id}') || decodeURIComponent(location.href).includes('${longEmail}')`), false);
  await page.send('Page.bringToFront');
  await page.cdp.send('Browser.grantPermissions', { browserContextId, origin, permissions: ['clipboardReadWrite', 'clipboardSanitizedWrite'] });
  try {
    await page.viewport(320, 900);
    await page.eval("document.documentElement.style.fontSize = '200%'");
    await verifyCopy(emailButton, longEmail);
    await page.click(reference + ' summary');
    await verifyCopy(idButton, id);
    await narrowIdentity(page, scene + '-reference', reference, check);
    await page.cdp.send('Browser.grantPermissions', { browserContextId, origin, permissions: [] });
    await page.click(emailButton);
    await page.waitFor(status(emailButton) + " === 'Không thể tự động sao chép'", 'clipboard refusal');
    assert.equal(await page.eval(`document.activeElement.matches('${emailButton}')`), true);
    await narrowIdentity(page, scene, emailSelector, check);
    check(true, '#1445 ' + scene + ' copies the complete email and UUID once, announces refusal without stealing focus');
  } finally {
    await page.cdp.send('Browser.resetPermissions', { browserContextId });
    await page.eval("document.documentElement.style.removeProperty('font-size')");
    await page.viewport(1440, 900);
  }
}
