// Terminal bytes and files travel as base64.

const fromBase64 = (Uint8Array as { fromBase64?: (data: string) => Uint8Array<ArrayBuffer> }).fromBase64
const toBase64 = (Uint8Array.prototype as { toBase64?: () => string }).toBase64

// The runtime's own decoder where it has one (Electron's does: about 3.5 ms for 3 MB). Either way far faster than
// `Uint8Array.from(atob(data), callback)`, which calls a function per byte: about 210 ms for 3 MB.
export function decode(data: string): Uint8Array<ArrayBuffer> {
  if (fromBase64) return fromBase64(data)
  const text = atob(data)
  const bytes = new Uint8Array(text.length)
  for (let i = 0; i < text.length; i++) bytes[i] = text.charCodeAt(i)
  return bytes
}

// The runtime's own encoder where it has one (Electron's does: about 0.14 ms for 512 KiB, 3 ms for 20 MB). Elsewhere
// apply, not a spread: a spread walks the typed array through its iterator, about 7 times slower.
export function encode(bytes: Uint8Array): string {
  if (toBase64) return toBase64.call(bytes)
  let text = ''
  for (let i = 0; i < bytes.length; i += 0x8000) text += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000) as unknown as number[])
  return btoa(text)
}

export const encodeText = (text: string) => encode(new TextEncoder().encode(text))

/** A terminal's output without its colour and cursor codes. */
// eslint-disable-next-line no-control-regex
export const plain = (output: string) => output.replace(/\x1b\[[0-?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(\x07|\x1b\\)|\x1b[@-_]|\r/g, '')
