// The frames of a language server: a header with the length, then JSON.

const MOST = 16 << 20
const HEADER = 8 << 10

export type Message = { id?: number | string | null; method?: string; params?: unknown; result?: unknown; error?: { message?: string } }

export const frame = (message: object) => {
  const body = Buffer.from(JSON.stringify(message))
  return Buffer.concat([Buffer.from(`Content-Length: ${body.length}\r\n\r\n`), body])
}

/** Takes what comes as it comes, and gives whole messages. Throws at what is no frame. */
export function reader(onMessage: (message: Message) => void): (part: Buffer) => void {
  let parts: Buffer[] = []
  let held = 0
  let wanted = 0
  return (part) => {
    parts.push(part)
    held += part.length
    // A long message comes in many parts: they are put together once.
    while (held > 0 && held >= wanted) {
      let all = parts.length === 1 ? parts[0]! : Buffer.concat(parts)
      parts = [all]
      if (!wanted) {
        const end = all.indexOf('\r\n\r\n')
        if (end > HEADER || (end < 0 && all.length > HEADER)) throw new Error('A header that is too long.')
        if (end < 0) return
        const lengths = [...all.toString('latin1', 0, end).matchAll(/^content-length:\s*(\d+)\s*$/gim)]
        const length = Number(lengths[0]?.[1])
        if (lengths.length !== 1 || !(length > 0) || length > MOST) throw new Error('A message with no length, or one that is too long.')
        all = all.subarray(end + 4)
        parts = [all]
        held = all.length
        wanted = length
        if (held < wanted) return
      }
      const body = all.subarray(0, wanted)
      const rest = all.subarray(wanted)
      parts = rest.length ? [rest] : []
      held = rest.length
      wanted = 0
      onMessage(JSON.parse(body.toString()) as Message)
    }
  }
}
