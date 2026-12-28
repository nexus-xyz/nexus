import { writeFile } from 'node:fs/promises'
import { basename, join } from 'node:path'

// "Download": the one way a page of the app puts a file on this computer. The session cancels every download
// (security.ts), so text goes through here: the person picks the place in a save dialog, and only text is written.

const MOST = 20 * 1024 * 1024
const KINDS: Record<string, string> = { md: 'Markdown', txt: 'Text' }

// No folders, no hidden name, and nothing a file system or a right-to-left trick could turn into another name.
const plainName = (name: unknown) =>
  basename(typeof name === 'string' ? name.replaceAll('\\', '/') : '')
    // eslint-disable-next-line no-control-regex
    .replace(/[\x00-\x1f<>:"|?*\u200e\u200f\u202a-\u202e\u2066-\u2069]/g, '')
    .replace(/^\.+/, '')
    .slice(-120)

/** The name to offer: a plain file name of text, whatever the page sent. */
export function saveName(name: unknown): string {
  const plain = plainName(name)
  if (!plain) return 'nexus.txt'
  return Object.keys(KINDS).some((kind) => plain.toLowerCase().endsWith(`.${kind}`)) ? plain : `${plain}.txt`
}

export type AskWhere = (options: { defaultPath: string; filters: { name: string; extensions: string[] }[]; properties?: 'showOverwriteConfirmation'[] }) => Promise<{ canceled: boolean; filePath?: string }>

const PICTURES: Record<string, string> = { png: 'PNG image', jpg: 'JPEG image', jpeg: 'JPEG image', gif: 'GIF image', webp: 'WebP image' }

/** A file someone posted in a channel, under its own name, only where the person says. It is never opened here. */
export async function saveFile(params: { name?: unknown; data?: unknown }, folder: string, ask: AskWhere): Promise<boolean> {
  const { data } = params
  if (typeof data !== 'string' || data.length > MOST * 2 || !/^[A-Za-z0-9+/]*=*$/.test(data)) throw new Error("This file can't be saved.")
  const { canceled, filePath } = await ask({ defaultPath: join(folder, plainName(params.name) || 'file'), filters: [] })
  if (canceled || !filePath) return false
  await writeFile(filePath, Buffer.from(data, 'base64'))
  return true
}

/** A picture of a message, as `saveText`: only picture names, only where the person says. */
export async function saveImage(params: { name?: unknown; data?: unknown }, folder: string, ask: AskWhere): Promise<boolean> {
  const { data } = params
  if (typeof data !== 'string' || data.length > MOST * 2 || !/^[A-Za-z0-9+/]+=*$/.test(data)) throw new Error("This image can't be saved.")
  const asked = saveName(params.name).replace(/\.txt$/, '')
  const has = asked.slice(asked.lastIndexOf('.') + 1).toLowerCase()
  const name = Object.hasOwn(PICTURES, has) ? asked : `${asked}.png`
  const kind = name.slice(name.lastIndexOf('.') + 1).toLowerCase()
  const { canceled, filePath } = await ask({ defaultPath: join(folder, name), filters: [{ name: PICTURES[kind]!, extensions: [kind] }] })
  if (canceled || !filePath) return false
  await writeFile(filePath, Buffer.from(data, 'base64'))
  return true
}

/** Where the background service writes a text file of its own, such as an export. Nothing is written here. */
export async function pickSave(params: { name?: unknown }, folder: string, ask: AskWhere): Promise<string | null> {
  const name = saveName(params.name)
  const kind = name.slice(name.lastIndexOf('.') + 1).toLowerCase()
  const { canceled, filePath } = await ask({ defaultPath: join(folder, name), filters: [{ name: KINDS[kind]!, extensions: [kind] }], properties: ['showOverwriteConfirmation'] })
  return canceled || !filePath ? null : filePath
}

/** False: the person closed the dialog. */
export async function saveText(params: { name?: unknown; text?: unknown }, folder: string, ask: AskWhere): Promise<boolean> {
  const { text } = params
  if (typeof text !== 'string' || text.length > MOST) throw new Error('This is too large to save.')
  const name = saveName(params.name)
  const kind = name.slice(name.lastIndexOf('.') + 1).toLowerCase()
  const { canceled, filePath } = await ask({ defaultPath: join(folder, name), filters: [{ name: KINDS[kind]!, extensions: [kind] }] })
  if (canceled || !filePath) return false
  await writeFile(filePath, text, 'utf8')
  return true
}
