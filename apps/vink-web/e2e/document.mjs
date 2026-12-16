// The canonical document (#255): { format, source } with the author's exact source text.
// `paragraphs` mirrors vink-web `document::paragraphs`, the Reader's projection of a default
// document: blank or whitespace-only lines separate blocks; CR, LF and CRLF delimit lines.
export const defaultDocument = (source) => ({ format: 'default', source });

export function paragraphs(document) {
  const blocks = [];
  let lines = [];
  for (const line of document.source.split(/\r\n|\r|\n/)) {
    if (line.trim() === '') {
      if (lines.length) blocks.push({ lines });
      lines = [];
    } else {
      lines.push(line);
    }
  }
  if (lines.length) blocks.push({ lines });
  return blocks;
}

export function withHeading(document, title) {
  if (document.format !== 'markdown' || !document.source.startsWith('# ')) throw new Error('Expected an opening ATX heading');
  return { ...document, source: document.source.replace(/^# [^\n]*/, () => '# ' + title) };
}

// These fixtures use a single opening ATX title. Edit the real buffer as one undoable change.
export async function replaceHeading(page, title) {
  await page.eval(`(() => {
    const view = document.querySelector('.cm-content').cmTile.root.view;
    const line = view.state.doc.line(1);
    view.dispatch({changes: {from: 0, to: line.text.startsWith('# ') ? line.to : 0,
      insert: '# ' + ${JSON.stringify(title)} + (line.text.startsWith('# ') ? '' : '\\n\\n')}});
  })()`);
}
