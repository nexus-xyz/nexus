import { closeSearchPanel, findNext, findPrevious, getSearchQuery, replaceAll, replaceNext, search, SearchQuery, setSearchQuery } from '@codemirror/search'
import type { EditorView, Panel, ViewUpdate } from '@codemirror/view'

// The editor's find and replace, drawn as the app's other find bars are. CodeMirror keeps what it looks for and marks
// the matches; this is only the bar. Its field has `main-field`, so Ctrl+F in the editor selects what is in it.

const FIELD = 'selectable h-7 w-44 min-w-0 @max-xs:w-full rounded-sm bg-field px-2.5 font-sans text-sm text-foreground ring-1 ring-ring-control ring-inset outline-none placeholder:text-faint focus:ring-ring-control-hover'
const BUTTON = 'focus-ring transition-state h-6 min-w-6 shrink-0 rounded-sm px-1.5 font-sans text-xs text-muted-foreground hover:bg-hover hover:text-foreground'

/** More matches than this are not counted. */
const COUNTED = 999

function panel(view: EditorView): Panel {
  const make = <K extends 'button' | 'input' | 'span' | 'div'>(tag: K, props: Partial<HTMLElementTagNameMap[K]>, ...children: Node[]) => {
    const node: HTMLElementTagNameMap[K] = document.createElement(tag)
    Object.assign(node, props)
    node.append(...children)
    return node
  }
  const button = (label: string, sign: string, run: () => void) => make('button', { type: 'button', className: BUTTON, textContent: sign, title: label, ariaLabel: label, onclick: run })
  const field = (label: string, value: string) => make('input', { className: FIELD, placeholder: label, ariaLabel: label, value, spellcheck: false, autocomplete: 'off' })

  const had = getSearchQuery(view.state)
  const find = field('Find in this file', had.search)
  find.setAttribute('main-field', 'true')
  find.onfocus = () => find.select()
  const replace = field('Replace with', had.replace)
  const count = make('span', { className: 'w-20 @max-xs:w-auto text-center font-sans text-xs text-faint' })
  count.setAttribute('role', 'status')

  const tell = () => {
    const query = new SearchQuery({ search: find.value, replace: replace.value })
    view.dispatch({ effects: setSearchQuery.of(query) })
  }
  // While the word is typed the first match from here is shown. `findNext` would select the field's text each time.
  find.oninput = () => {
    tell()
    const query = getSearchQuery(view.state)
    if (!query.search || !query.valid) return
    const { from } = view.state.selection.main
    let next = query.getCursor(view.state, from).next()
    if (next.done) next = query.getCursor(view.state).next()
    if (!next.done) view.dispatch({ selection: { anchor: next.value.from, head: next.value.to }, scrollIntoView: true })
  }
  replace.oninput = tell

  const counted = () => {
    const query = getSearchQuery(view.state)
    if (!query.search || !query.valid) return void (count.textContent = '')
    const matches = query.getCursor(view.state)
    const { from } = view.state.selection.main
    let all = 0
    let here = 0
    for (let next = matches.next(); !next.done && all < COUNTED; next = matches.next()) {
      all++
      if (next.value.from === from) here = all
    }
    count.textContent = !all ? 'No matches' : here ? `${here} of ${all}` : `${all} ${all === 1 ? 'match' : 'matches'}`
  }

  const keys = (run: () => void) => (event: KeyboardEvent) => {
    if (event.key === 'Escape') {
      closeSearchPanel(view)
      view.focus()
    } else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'f') find.select()
    else if (event.key === 'Enter') {
      if (event.shiftKey) findPrevious(view)
      else run()
    } else return
    event.preventDefault()
    event.stopPropagation()
  }
  find.onkeydown = keys(() => findNext(view))
  replace.onkeydown = keys(() => replaceNext(view))

  const row = 'flex items-center gap-1 @max-xs:flex-wrap'
  const rows = [make('div', { className: row }, find, count, button('Previous match', '↑', () => findPrevious(view)), button('Next match', '↓', () => findNext(view)), button('Close find', '✕', () => (closeSearchPanel(view), view.focus())))]
  if (!view.state.readOnly) rows.push(make('div', { className: row }, replace, button('Replace this match', 'Replace', () => replaceNext(view)), button('Replace every match', 'All', () => replaceAll(view))))
  // Let CodeMirror reserve the height of both rows, or just one for a read-only file.
  const bar = make('div', { className: 'flex min-w-0 flex-col gap-1 rounded-md bg-lid p-1 shadow-pop ring-1 ring-ring-menu' }, ...rows)
  const dom = make('div', { className: '@container flex justify-end px-3 py-1' }, bar)
  return {
    dom,
    top: true,
    mount() {
      find.select()
      find.focus()
      counted()
    },
    update(update: ViewUpdate) {
      if (update.docChanged || update.selectionSet || update.transactions.some((one) => one.effects.some((effect) => effect.is(setSearchQuery)))) counted()
    },
  }
}

export const editorFind = search({ top: true, createPanel: panel })
