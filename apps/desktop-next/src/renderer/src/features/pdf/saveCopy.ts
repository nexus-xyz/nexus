import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import type { Notebook } from './notebook'

/** Saves a copy of the file with the notes in it, where the person says. The file itself stays as it is. */
export async function saveCopy(notebook: Notebook, path: string): Promise<void> {
  const { marks, left } = await notebook.written()
  if (!marks.length) return notify('There are no notes on the pages to save')
  const { withMarks } = await import('./copy')
  const bytes = await withMarks(notebook.bytes instanceof Uint8Array ? notebook.bytes : await notebook.bytes.whole(), marks)
  const name = path.slice(path.lastIndexOf('/') + 1).replace(/\.pdf$/i, '')
  if (!(await call('app.saveFile', { name: `${name} (with notes).pdf`, data: base64(bytes) }))) return
  notify(left ? `Saved. ${left === 1 ? "1 note isn't on a page, so it isn't" : `${left} notes aren't on a page, so they aren't`} in the copy` : 'Saved')
}

function base64(bytes: Uint8Array): string {
  let text = ''
  for (let at = 0; at < bytes.length; at += 32_768) text += String.fromCharCode(...bytes.subarray(at, at + 32_768))
  return btoa(text)
}
