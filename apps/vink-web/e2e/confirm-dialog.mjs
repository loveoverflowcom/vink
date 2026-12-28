// Use the real call site's modal and controls. Both activations run before the
// browser yields, so a guard which only changes the DOM on the next frame fails.
export async function confirmTwice(page, id, check) {
  const modal = `document.getElementById(${JSON.stringify(id)})`;
  await page.waitFor(`${modal}?.matches('dialog[role=alertdialog]:modal') &&
    ${modal}.querySelector('.vk-ui-dialog__actions button') === document.activeElement`,
    id + ' focuses the safe action');
  check(await page.eval(`(() => {
    const buttons = ${modal}.querySelectorAll('.vk-ui-dialog__actions button');
    if (buttons.length !== 2 || buttons[1].ariaDisabled === 'true') return false;
    buttons[1].click();
    buttons[1].click();
    return true;
  })()`), id + ' receives two consecutive confirmations');
}

// The caller holds a real response, counts writes and checks the settled outcome.
export async function checkPending(page, id, check) {
  const locked = `(() => {
    const modal = document.getElementById(${JSON.stringify(id)});
    if (!modal?.matches(':modal')) return false;
    const buttons = [...modal.querySelectorAll('.vk-ui-dialog__actions button')];
    return buttons.length === 2 && buttons.every(b => b.ariaDisabled === 'true')
      && buttons[1].ariaBusy === 'true';
  })()`;
  check(await page.eval(locked), id + ' locks both actions until the answer arrives');
  await page.key('Escape');
  check(await page.eval(locked), id + ' stays open on Escape');
  const point = await page.eval(`(() => {
    const r = document.getElementById(${JSON.stringify(id)}).getBoundingClientRect();
    return [[2,2],[innerWidth-2,innerHeight-2]].find(([x,y]) =>
      x < r.left || x > r.right || y < r.top || y > r.bottom);
  })()`);
  check(!!point, id + ' has a backdrop outside the dialog');
  for (const type of ['mousePressed', 'mouseReleased']) {
    await page.send('Input.dispatchMouseEvent', { type, button: 'left', clickCount: 1, x: point[0], y: point[1] });
  }
  check(await page.eval(locked), id + ' stays open on a backdrop click');
}
