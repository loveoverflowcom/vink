import {
  closeSearchPanel, findNext, findPrevious, getSearchQuery, openSearchPanel,
  replaceAll, replaceNext, search, SearchQuery, setSearchQuery,
} from '@codemirror/search';
import { EditorState } from '@codemirror/state';
import { EditorView, keymap, type Panel } from '@codemirror/view';

function open(view: EditorView, replace = false) {
  if (view.composing || view.compositionStarted) return false;
  openSearchPanel(view);
  const toggle = view.dom.querySelector<HTMLButtonElement>('.vk-find-toggle');
  if (replace && toggle?.getAttribute('aria-expanded') === 'false') toggle.click();
  return true;
}

export const openFind = (view: EditorView) => open(view);

// Only the document preset installs these bindings. Leave browser Find alone elsewhere.
export const documentSearch = [
  EditorState.phrases.of({
    'current match': 'Kết quả hiện tại', 'on line': 'ở dòng',
    'replaced match on line $': 'Đã thay ở dòng $', 'replaced $ matches': 'Đã thay $ kết quả',
  }),
  search({top: true, literal: true, createPanel: findPanel,
    scrollToMatch: range => EditorView.scrollIntoView(range, {y: 'center'})}),
  keymap.of([
    {key: 'Mod-f', run: openFind},
    {key: 'Mod-h', run: view => open(view, true)},
    {key: 'Mod-Alt-f', run: view => open(view, true)},
    {key: 'Escape', run: closeSearchPanel, stopPropagation: true},
  ]),
];

// CM searches decomposed text. A bare "a" must not match part of "á", including
// when the accent is a separate code point pasted from a Vietnamese keyboard.
export function literalQuery(search: string, replace: string): SearchQuery {
  const needle = search.normalize('NFC').toLowerCase();
  return new SearchQuery({
    search, replace, literal: true,
    test: (match, state, _from, to) =>
      match.normalize('NFC').toLowerCase() === needle &&
      !/^\p{M}/u.test(match) && !/^\p{M}/u.test(state.sliceDoc(to, to + 1)),
  });
}

function findPanel(view: EditorView): Panel {
  const dom = document.createElement('div');
  dom.className = 'vk-find';
  dom.setAttribute('role', 'search');
  dom.setAttribute('aria-label', 'Tìm trong bài viết');
  const status = document.createElement('span');
  status.setAttribute('role', 'status');

  function field(label: string) {
    const input = document.createElement('input');
    input.placeholder = label;
    input.setAttribute('aria-label', label);
    // The host is the draft save form. Neither field belongs to that form.
    input.setAttribute('form', '');
    input.autocomplete = 'off';
    input.spellcheck = false;
    input.autocapitalize = 'off';
    input.oninput = commit;
    return input;
  }
  function button(text: string, label: string, action: () => void) {
    const el = document.createElement('button');
    el.type = 'button';
    el.textContent = text;
    el.setAttribute('aria-label', label);
    el.onclick = action;
    return el;
  }

  const term = field('Tìm trong bài');
  term.setAttribute('main-field', 'true');
  const replacement = field('Thay bằng');
  const row = document.createElement('div');
  row.hidden = true;
  const toggle = button('›', 'Thay thế', () => {
    row.hidden = !row.hidden;
    toggle.setAttribute('aria-expanded', String(!row.hidden));
    toggle.textContent = row.hidden ? '›' : '⌄';
    term.focus({preventScroll: true});
  });
  toggle.className = 'vk-find-toggle';
  toggle.setAttribute('aria-expanded', 'false');

  function sync(query: SearchQuery) {
    // A single-line input would silently concatenate a multiline selection.
    term.value = /[\r\n]/.test(query.search) ? '' : query.search;
    replacement.value = query.replace;
  }
  function commit() {
    status.textContent = '';
    const current = getSearchQuery(view.state);
    if (current.test && current.search === term.value && current.replace === replacement.value) return;
    view.dispatch({effects: setSearchQuery.of(literalQuery(term.value, replacement.value))});
  }
  function run(command: typeof findNext) {
    if (view.composing || view.compositionStarted) return;
    commit();
    if (!term.value) {
      term.focus({preventScroll: true});
      return;
    }
    if (!command(view)) status.textContent = 'Không tìm thấy';
    else if (command === replaceAll) status.textContent = 'Đã thay tất cả';
  }

  if (!view.state.readOnly) dom.append(toggle);
  dom.append(term, button('↑', 'Kết quả trước', () => run(findPrevious)),
    button('↓', 'Kết quả sau', () => run(findNext)),
    button('×', 'Đóng tìm kiếm', () => closeSearchPanel(view)));
  if (!view.state.readOnly) {
    row.append(replacement, button('Thay', 'Thay', () => run(replaceNext)),
      button('Thay tất cả', 'Thay tất cả', () => run(replaceAll)));
    dom.append(row);
  }
  dom.append(status);
  dom.onkeydown = event => {
    if (event.isComposing || event.keyCode === 229) return;
    const mod = event.ctrlKey || event.metaKey;
    const key = event.key.toLowerCase();
    if (key === 'escape') closeSearchPanel(view);
    else if (mod && (key === 'f' || key === 'h')) {
      if ((key === 'h' || event.altKey) && row.hidden && !view.state.readOnly) toggle.click();
      term.select();
    } else if (key === 'enter' && event.target === term) run(event.shiftKey ? findPrevious : findNext);
    else if (key === 'enter' && event.target === replacement) run(replaceNext);
    else return;
    event.preventDefault();
    event.stopPropagation();
  };
  sync(getSearchQuery(view.state));
  return {
    dom, top: true,
    mount() {
      term.focus({preventScroll: true});
      term.select();
    },
    update(update) {
      for (const tr of update.transactions) for (const effect of tr.effects) {
        if (effect.is(setSearchQuery) && effect.value.search !== term.value) sync(effect.value);
      }
    },
  };
}
