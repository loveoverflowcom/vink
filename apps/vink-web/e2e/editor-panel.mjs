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

/** A press of the one button at the top (#1435) sends what is on the page to review. */
export const SENDS = "document.querySelector('#save:not([aria-disabled=true]) [data-action=submit]')";

/** On a phone or a tablet the options are a sheet over the page: × first, then the button. */
export async function closeSheet(page) {
  if (!await page.eval("Boolean(document.querySelector('#editor-panel-content:modal'))")) return;
  await page.click('#work-options-toggle');
  await page.waitFor("!document.querySelector('#editor-panel-content').open", '× closes the sheet');
}

export async function sendToReview(page, what = 'the page can be sent to review') {
  await closeSheet(page);
  await page.waitFor(SENDS, what);
  await page.click('#save');
}

/** Saves the draft and nothing else, whatever the audience: ⌘S or Ctrl+S in the editor. */
export async function saveDraft(page) {
  if (!await page.eval("Boolean(document.activeElement?.closest('.vk-editor'))")) await page.eval("document.querySelector('#save').focus()");
  await page.key('s', page.mod);
}

/** Sets the scene for a draft only its author reads, without opening or folding the panel.
 * chooseAudience exercises the control itself. */
export async function onlyForMe(page) {
  await page.waitFor("document.querySelector('#audience-visibility-private:enabled')", 'the audience can be chosen');
  await page.eval("document.querySelector('#audience-visibility-private').click()");
  await page.waitFor("document.querySelector('#audience-visibility-private').checked && !document.querySelector('#save [data-action=submit]')", 'only for me');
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

/** Types a topic and takes the marked match with Enter (#1435). Returns the time of the choice. */
export async function pickTopic(page, name) {
  await page.click('#work-tags-query');
  await page.waitFor("document.activeElement.id === 'work-tags-query'", 'focus in the topic field');
  await page.send('Input.insertText', {text: name});
  await page.waitFor(`document.querySelector('#work-tags-options [role=option][aria-selected=true] .vk-tag-option__label > span')?.textContent === ${JSON.stringify(name)}`, 'the match is ready for Enter');
  const chosen = Date.now();
  await page.key('Enter');
  return chosen;
}
