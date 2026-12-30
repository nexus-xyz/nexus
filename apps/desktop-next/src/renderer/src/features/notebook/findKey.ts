/** Leave other commands, including Enter on a button, to their usual handlers. */
export function findKey(key: string, mod: boolean, shift: boolean, open: boolean, inField: boolean) {
  const name = key.toLowerCase()
  if (mod && !shift && name === 'f') return 'open'
  if (!open) return
  if (name === 'escape') return 'close'
  if ((mod && name === 'g') || name === 'f3' || (name === 'enter' && inField)) return shift ? -1 : 1
}
