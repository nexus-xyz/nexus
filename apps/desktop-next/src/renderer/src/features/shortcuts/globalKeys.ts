// The keys of a global shortcut as the system names them (`CommandOrControl+Shift+J`).

const NAMED: Record<string, string> = {
  Space: 'Space', Enter: 'Enter', ArrowUp: 'Up', ArrowDown: 'Down', ArrowLeft: 'Left', ArrowRight: 'Right', Home: 'Home', End: 'End', PageUp: 'PageUp', PageDown: 'PageDown',
  Backquote: '`', Minus: '-', Equal: '=', BracketLeft: '[', BracketRight: ']', Semicolon: ';', Quote: "'", Comma: ',', Period: '.', Slash: '/', Backslash: '\\',
}

/** Null: these keys cannot be one. Shift alone is typing, so it needs another modifier. */
export function globalKeys(event: Pick<KeyboardEvent, 'code' | 'ctrlKey' | 'metaKey' | 'altKey' | 'shiftKey'>, mac: boolean): string | null {
  const key = /^(?:Key([A-Z])|Digit(\d)|(F\d+))$/.exec(event.code)?.slice(1).find(Boolean) ?? NAMED[event.code]
  const { ctrlKey, metaKey, altKey, shiftKey } = event
  if (!key || !(ctrlKey || metaKey || altKey)) return null
  return [(mac ? metaKey : ctrlKey) && 'CommandOrControl', mac && ctrlKey && 'Control', !mac && metaKey && 'Super', altKey && 'Alt', shiftKey && 'Shift', key].filter(Boolean).join('+')
}
