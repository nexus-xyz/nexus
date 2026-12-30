import { QUOTE_MAX, quoteBlock } from '@/lib/quote'
import { plain } from '@/models/workbench/bytes'
import type { Cell } from './notebook'

function quote(text: string, limit: number) {
  const value = quoteBlock(text.slice(0, limit))
  return text.length > limit || value.length > limit ? value.slice(0, limit - 1) + '…' : value
}

/** Prefill the question. Only a person's next press sends it. */
export function askAbout(cell: Cell, path: string): string {
  const run = cell.kind === 'code' && cell.count != null ? ', run [' + cell.count + '],' : ''
  const where = 'Cell ' + cell.at + run + ' in ' + path.replace(/[\r\n]/g, ' ')
  const error = cell.kind === 'code' && cell.outputs.find((output) => output.kind === 'error')
  const detail = error && ([error.name, error.message].filter(Boolean).join(': ') || error.trace)
  const message = detail ? quote(plain(detail.slice(0, 2048)), 1200) : ''
  const source = cell.kind === 'broken' ? '' : quote(cell.source, QUOTE_MAX - message.length - 4)
  return [source, message, where].filter(Boolean).join('\n\n') + '\n\n'
}
