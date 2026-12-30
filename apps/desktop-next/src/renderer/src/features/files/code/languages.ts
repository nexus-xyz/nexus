import { css } from '@codemirror/lang-css'
import { html } from '@codemirror/lang-html'
import { javascript } from '@codemirror/lang-javascript'
import { json } from '@codemirror/lang-json'
import { markdown } from '@codemirror/lang-markdown'
import { python } from '@codemirror/lang-python'
import { rust } from '@codemirror/lang-rust'
import { yaml } from '@codemirror/lang-yaml'
import { StreamLanguage, type StreamParser } from '@codemirror/language'
import { c, cpp, csharp, java, kotlin } from '@codemirror/legacy-modes/mode/clike'
import { go } from '@codemirror/legacy-modes/mode/go'
import { ruby } from '@codemirror/legacy-modes/mode/ruby'
import { shell } from '@codemirror/legacy-modes/mode/shell'
import { standardSQL } from '@codemirror/legacy-modes/mode/sql'
import { stex } from '@codemirror/legacy-modes/mode/stex'
import { swift } from '@codemirror/legacy-modes/mode/swift'
import { toml } from '@codemirror/legacy-modes/mode/toml'
import { EditorView } from '@codemirror/view'
import type { Extension } from '@codemirror/state'

// The editor's languages, a file of their own: to read their tables takes as long as the rest of the editor, and one
// after the other neither of the two holds up the page (../index.ts).

// The rest of the languages the desktop app colours, by their older line-by-line modes.
const MODES: Record<string, StreamParser<unknown>> = {
  tex: stex, sty: stex, cls: stex, ltx: stex,
  toml, go, sh: shell, bash: shell, zsh: shell, sql: standardSQL, c, h: c, cc: cpp, cpp, hpp: cpp, java, cs: csharp, kt: kotlin, kts: kotlin, rb: ruby, swift,
}

/** `closes`: an opening tag writes its closing one too. */
export function language(path: string, { closes = true } = {}): Extension {
  const end = path.slice(path.lastIndexOf('.') + 1).toLowerCase()
  if (['ts', 'tsx', 'mts', 'cts'].includes(end)) return javascript({ typescript: true, jsx: end === 'tsx' })
  if (['js', 'jsx', 'mjs', 'cjs'].includes(end)) return javascript({ jsx: true })
  if (end === 'json') return json()
  if (['md', 'markdown', 'mdx'].includes(end)) return markdown()
  if (end === 'css') return css()
  if (['html', 'htm', 'svg', 'xml'].includes(end)) return html({ autoCloseTags: closes })
  if (end === 'py') return python()
  if (end === 'rs') return rust()
  if (['yml', 'yaml'].includes(end)) return yaml()
  const name = path.slice(path.lastIndexOf('/') + 1)
  const mode = name === 'Makefile' || end === 'mk' ? shell : MODES[end]
  if (mode === stex) return [StreamLanguage.define(mode), EditorView.lineWrapping]
  return mode ? StreamLanguage.define(mode) : []
}
