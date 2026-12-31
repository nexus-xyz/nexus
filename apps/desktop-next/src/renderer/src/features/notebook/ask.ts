import { QUOTE_MAX, quoteBlock } from '@/lib/quote'
import { plain } from '@/models/workbench/bytes'
import type { Cell } from './notebook'

function quote(text: string, limit: number) {
  const value = quoteBlock(text.slice(0, limit))
  return text.length > limit || value.length > limit ? value.slice(0, limit - 1) + '…' : value
}

/** Prefill the question. Only a person's next press sends it. */
export function askAbout(cell: Cell, path: string): string {
  // One number, the one on screen: the run number. A cell that never ran shows none, so its position names it.
  const name = cell.kind === 'code' && cell.count != null ? '[' + cell.count + ']' : cell.at
  const where = 'Cell ' + name + ' in ' + path.replace(/[\r\n]/g, ' ')
  const error = cell.kind === 'code' && cell.outputs.find((output) => output.kind === 'error')
  const detail = error && ([error.name, error.message].filter(Boolean).join(': ') || error.trace)
  const message = detail ? quote(plain(detail.slice(0, 2048)), 1200) : ''
  const source = cell.kind === 'broken' ? '' : quote(cell.source, QUOTE_MAX - message.length - 4)
  return [source, message, where].filter(Boolean).join('\n\n') + '\n\n'
}
