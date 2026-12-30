/** One frame of an event stream. */
export function parseFrame(block: string): { id?: string; event: string; data: string } {
  const data: string[] = []
  let id: string | undefined
  let event = ''
  for (const line of block.split(/\r?\n/)) {
    const colon = line.indexOf(':')
    const field = colon < 0 ? line : line.slice(0, colon)
    const value = colon < 0 ? '' : line.slice(colon + 1).replace(/^ /, '')
    if (field === 'data') data.push(value)
    else if (field === 'event') event = value
    else if (field === 'id') id = value
  }
  return { id, event, data: data.join('\n') }
}
