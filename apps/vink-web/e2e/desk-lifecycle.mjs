import { requestBody, SCHEMAS } from './protobuf-request.mjs';

export function draftCreateFormat(request) {
  return requestBody(request, SCHEMAS.createDraft)?.format;
}

// Advance only this document's monotonic clock past the Desk freshness deadline.
// The real visibility listener still decides whether this scope can issue a GET.
export async function wakeDesk(page) {
  await page.send('Page.bringToFront');
  await page.eval(`(() => {
    const now = performance.now.bind(performance);
    performance.now = () => now() + 121_000;
    document.dispatchEvent(new Event('visibilitychange'));
  })()`);
}

// #1010 CHOICE-02 A: a visible “Định dạng” precedes the create format Select in the same group,
// apart from the sort tools. The native label keeps the accessible name and the choice copy stays.
export const DESK_FORMAT_LABEL = `(() => {
  const label = document.querySelector('[data-testid=create-draft-format-label]');
  const select = document.querySelector('#create-draft-format');
  if (!label || !select) return false;
  const l = label.getBoundingClientRect(), s = select.getBoundingClientRect();
  const centerY = box => (box.top + box.bottom) / 2;
  const placed = l.bottom <= s.top + 1 || (Math.abs(centerY(l) - centerY(s)) <= 1 && l.right <= s.left + 1);
  const group = label.closest('.vk-desk-create__format');
  return label.textContent === 'Định dạng' && label.getAttribute('aria-hidden') === 'true' &&
    label.checkVisibility() && l.width > 1 && l.height > 1 && l.left >= 0 && l.right <= innerWidth && placed &&
    !!(label.compareDocumentPosition(select) & Node.DOCUMENT_POSITION_FOLLOWING) &&
    !!group && group === select.closest('.vk-desk-create__format') && !group.querySelector('#draft-sort') &&
    !label.closest('#draft-tools') && (select.labels[0]?.textContent.trim() ?? '').startsWith('Định dạng bản thảo') &&
    [...select.options].filter(option => !option.disabled).map(option => option.textContent).join() === 'Mặc định,Markdown';
})()`;
