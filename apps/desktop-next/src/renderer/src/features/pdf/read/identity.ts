import { stripes } from './xxh64'

export interface Identity {
  key: string
  id?: string
}

const WINDOW = 1100

export function trailer(bytes: Uint8Array) {
  for (let at = bytes.length - 3; at >= 0; at--) {
    if (bytes[at] !== 0x2f || bytes[at + 1] !== 0x49 || bytes[at + 2] !== 0x44) continue
    const [, hex] = /^\s*\[\s*<([0-9A-Fa-f\s]*)>/.exec(new TextDecoder('latin1').decode(bytes.subarray(at + 3, at + WINDOW))) ?? []
    const id = hex?.replace(/\s/g, '').toLowerCase()
    if (id === undefined) continue
    return { id: id.length < 16 || id.length % 2 || /^(..)\1*$/.test(id) ? undefined : id }
  }
}

export function identityStream(size: number) {
  const first = stripes(size, 0)
  const second = stripes(size, 0x9e3779b9 | 0)
  first.next()
  second.next()
  let tail = new Uint8Array()
  let last: { id?: string } | undefined
  return (bytes: Uint8Array): Identity | undefined => {
    const edge = new Uint8Array(tail.length + Math.min(WINDOW, bytes.length))
    edge.set(tail)
    edge.set(bytes.subarray(0, WINDOW), tail.length)
    last = trailer(bytes) ?? trailer(edge) ?? last
    tail = (bytes.length >= WINDOW ? bytes : edge).slice(-WINDOW)
    const a = first.next(bytes)
    const b = second.next(bytes)
    if (a.done && b.done) return { key: size.toString(16) + '-' + a.value + b.value, id: last?.id }
  }
}
