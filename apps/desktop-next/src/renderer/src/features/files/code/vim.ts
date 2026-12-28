import type { Extension } from '@codemirror/state'
import { ViewPlugin } from '@codemirror/view'
import { getCM, Vim, vim } from '@replit/codemirror-vim'

// Vim's keys in the editor. The app's own shortcuts stay the app's: of the keys with Control, vim gets the few that
// nothing else here has.

let ready = false
function leaveTheApp() {
  if (ready) return
  ready = true
  for (const key of 'abcfghiklnopqstvwxz') for (const mode of ['normal', 'visual', 'insert', undefined]) (Vim as unknown as { unmap(key: string, mode?: string): boolean }).unmap(`<C-${key}>`, mode)
}

const NAMES: Record<string, string> = { normal: 'NORMAL', insert: 'INSERT', visual: 'VISUAL', replace: 'REPLACE' }

export function vimKeys(tell: (words: string) => void): Extension {
  leaveTheApp()
  return [
    vim(),
    ViewPlugin.define((view) => {
      const cm = getCM(view)!
      let mode = 'NORMAL'
      let keys = ''
      const say = () => tell(keys ? `${mode}  ${keys}` : mode)
      const changed = ({ mode: name, subMode }: { mode: string; subMode?: string }) => {
        mode = subMode === 'linewise' ? 'VISUAL LINE' : subMode === 'blockwise' ? 'VISUAL BLOCK' : (NAMES[name] ?? name.toUpperCase())
        keys = ''
        say()
      }
      const pressed = (key: string) => ((keys += key), say())
      const done = () => ((keys = ''), say())
      cm.on('vim-mode-change', changed)
      cm.on('vim-keypress', pressed)
      cm.on('vim-command-done', done)
      say()
      return {
        destroy() {
          cm.off('vim-mode-change', changed)
          cm.off('vim-keypress', pressed)
          cm.off('vim-command-done', done)
        },
      }
    }),
  ]
}
