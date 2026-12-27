import { clipboard, Menu, type BrowserWindow, type ContextMenuParams, type MenuItemConstructorOptions } from 'electron'
import { openOutside } from './security'

// The right-click menu of a text field, a selection or a link, which Electron does not give by itself. A view with a
// menu of its own takes the click before it gets here.

interface Does {
  open(url: string): void
  copy(text: string): void
  replace(word: string): void
  learn(word: string): void
}

export function contextItems(params: Pick<ContextMenuParams, 'linkURL' | 'isEditable' | 'selectionText' | 'misspelledWord' | 'dictionarySuggestions' | 'editFlags'>, does: Does): MenuItemConstructorOptions[] {
  const groups: MenuItemConstructorOptions[][] = []
  const { linkURL, isEditable, selectionText, misspelledWord, editFlags } = params
  // A link into the app itself is not one to open or to hand on.
  if (/^(https?|mailto):/.test(linkURL))
    groups.push([
      { label: 'Open link', click: () => does.open(linkURL) },
      { label: 'Copy link', click: () => does.copy(linkURL) },
    ])
  if (isEditable && misspelledWord)
    groups.push([...params.dictionarySuggestions.slice(0, 5).map((word) => ({ label: word, click: () => does.replace(word) })), { label: 'Add to dictionary', click: () => does.learn(misspelledWord) }])
  if (isEditable)
    groups.push([
      { role: 'cut', enabled: editFlags.canCut },
      { role: 'copy', enabled: editFlags.canCopy },
      { role: 'paste', enabled: editFlags.canPaste },
      { role: 'selectAll' },
    ])
  else if (selectionText.trim()) groups.push([{ role: 'copy' }])
  return groups.flatMap((group, at) => (at ? [{ type: 'separator' as const }, ...group] : group))
}

export function contextMenu(win: BrowserWindow) {
  const { webContents } = win
  webContents.on('context-menu', (_event, params) => {
    const template = contextItems(params, {
      open: (url) => void openOutside(url),
      copy: (text) => clipboard.writeText(text),
      replace: (word) => webContents.replaceMisspelling(word),
      learn: (word) => webContents.session.addWordToSpellCheckerDictionary(word),
    })
    if (template.length) Menu.buildFromTemplate(template).popup({ window: win })
  })
}
