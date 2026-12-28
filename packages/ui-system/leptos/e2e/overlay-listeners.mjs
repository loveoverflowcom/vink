// Count the actual registrations, including capture listeners, without patching EventTarget.
export async function windowListeners(page) {
  const { result } = await page.send('Runtime.evaluate', { expression: 'window' });
  const objectId = result.objectId;
  try {
    const { listeners } = await page.send('DOMDebugger.getEventListeners', { objectId });
    const count = type => listeners.filter(listener => listener.type === type).length;
    return { pointerdown: count('pointerdown'), resize: count('resize'), scroll: count('scroll'), keydown: count('keydown') };
  } finally {
    await page.send('Runtime.releaseObject', { objectId });
  }
}

export async function checkWindowListeners(page, check, idle, layer, label) {
  const open = layer === 'menu' || layer === 'tooltip';
  const actual = await windowListeners(page);
  const matches = Object.keys(idle).every(type =>
    actual[type] === idle[type] + Number(type === 'keydown' ? layer === 'tooltip' : open));
  check(matches, `${label}: window ${JSON.stringify(idle)} → ${JSON.stringify(actual)}`);
}
