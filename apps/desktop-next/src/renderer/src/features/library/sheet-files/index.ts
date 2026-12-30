import { serializeSheet } from '@shared/nexus-kit/sheet'
import { navigate } from '@/models/navigation'
import { call } from '@/services/platform'
import { queryClient } from '@/services/query'
import { readCsv } from './csv'
import { type Read, wordsOf } from './read'
import { readXlsx } from './xlsxRead'

export { writeCsv } from './csv'
export { writeXlsx } from './xlsxWrite'

/** The name without its folder and its end. */
export const titleOf = (name: string) => [...name.slice(Math.max(name.lastIndexOf('/'), name.lastIndexOf('\\')) + 1).replace(/\.[^.]*$/, '').trim()].slice(0, 120).join('') || 'Imported sheet'

export async function readTable(name: string, bytes: Uint8Array): Promise<Read> {
  if (/\.xlsx$/i.test(name)) return readXlsx(new Uint8Array(bytes))
  return readCsv(wordsOf(bytes), titleOf(name))
}

/** A new sheet of the person's own, which then opens. */
export async function makeSheet(name: string, { sheet }: Read): Promise<void> {
  const { id } = await call('pages.create', { title: titleOf(name), format: 'sheet', content: serializeSheet(sheet) })
  // With the new one in its list it opens as the person's own, with Edit and Share.
  await queryClient.refetchQueries({ queryKey: ['library'], exact: true }).catch(() => {})
  navigate('library', { tab: 'yours', open: `page:${id}` })
}
