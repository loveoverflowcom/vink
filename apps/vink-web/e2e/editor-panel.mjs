import { strict as assert } from 'node:assert';
import { collectElementAccessibility } from './visual-evidence.mjs';

async function named(page, selector, role, name) {
  const { ax } = await collectElementAccessibility(page, selector);
  return !ax.ignored && ax.role === role && ax.name === name;
}

export async function openPanel(page, tab = 'options') {
  await page.waitFor("document.querySelector('.vk-editor')?.dataset.viewport === (innerWidth >= 1024 ? 'desktop' : innerWidth >= 768 ? 'tablet' : 'mobile')", 'viewport tier');
  const trigger = await page.eval(`['#editor-mobile-panel-toggle', '#editor-rail-expand'].find(s =>
    document.querySelector(s)?.checkVisibility())`);
  if (!await page.eval("document.querySelector('#editor-panel-content').open")) {
    assert.ok(trigger, 'visible sheet or rail trigger');
    await page.click(trigger);
  }
  await page.waitFor("document.querySelector('#editor-panel-content[open]')?.checkVisibility()", 'drawer opens');
  const target = '#editor-tab-' + tab;
  const panel = '#editor-panel-' + tab;
  assert.ok(await named(page, target, 'tab', tab === 'outline' ? 'Mục lục' : 'Tùy chọn'));
  if (!await page.eval(`document.querySelector('${target}').getAttribute('aria-selected') === 'true'`)) {
    await page.eval("document.querySelector('[role=tab][aria-selected=true]').focus()");
    await page.key(tab === 'outline' ? 'ArrowRight' : 'ArrowLeft');
    assert.ok(await page.eval(`document.activeElement.matches('${target}')`), 'arrow transfers tab focus');
  }
  await page.waitFor(`document.querySelector('${target}[aria-selected=true][aria-controls="${panel.slice(1)}"][tabindex="0"]') &&
    document.querySelector('${panel}[role=tabpanel][aria-labelledby="${target.slice(1)}"]')?.checkVisibility() &&
    !document.querySelector('#editor-panel-content [role=tabpanel][hidden]')?.checkVisibility()`, 'one linked tab panel');
}

async function chooseRadio(page, group, legend, name) {
  await openPanel(page);
  assert.ok(await named(page, group, 'radiogroup', legend), 'named group ' + legend);
  const controls = await page.eval(`[...document.querySelectorAll('${group} input[type=radio]')].map(el => '#' + el.id)`);
  const matches = [];
  for (const id of controls) {
    if (await named(page, id, 'radio', name)) matches.push(id);
  }
  assert.equal(matches.length, 1, 'one radio named ' + name);
  const selector = matches[0];
  await page.waitFor(`!document.querySelector('${selector}').disabled`, 'choice enabled');
  if (!await page.eval(`document.querySelector('${selector}').checked`)) {
    await page.click(group + ' label:has(' + selector + ')');
  }
  return selector;
}

export async function chooseAudience(page, value) {
  const id = await chooseRadio(page, '#audience-visibility', 'Quyền hiển thị', value === 'public' ? 'Công khai' : 'Chỉ mình tôi');
  await page.waitFor(`document.querySelector('${id}').checked`, 'audience intent selected');
}

export async function previewFormat(page, name) {
  const id = await chooseRadio(page, '#editor-format-group', 'Định dạng', name);
  await page.waitFor(`document.querySelector('#format-convert-dialog:modal') &&
    !document.querySelector('${id}').checked &&
    document.querySelector('#editor-format-group :checked')?.value === document.querySelector('.vk-editor').dataset.format`,
    'confirmation precedes any format change');
}
