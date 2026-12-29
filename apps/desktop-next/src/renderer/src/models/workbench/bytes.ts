// Terminal bytes and files travel as base64.

const fromBase64 = (Uint8Array as { fromBase64?: (data: string) => Uint8Array }).fromBase64
const toBase64 = (Uint8Array.prototype as { toBase64?: () => string }).toBase64

export function decode(data: string): Uint8Array {
  if (fromBase64) return fromBase64(data)
  const text = atob(data)
  const bytes = new Uint8Array(text.length)
  for (let i = 0; i < text.length; i++) bytes[i] = text.charCodeAt(i)
  return bytes
}

export function encode(bytes: Uint8Array): string {
  if (toBase64) return toBase64.call(bytes)
  let text = ''
  for (let i = 0; i < bytes.length; i += 0x8000) text += String.fromCharCode(...bytes.subarray(i, i + 0x8000))
  return btoa(text)
}

export const encodeText = (text: string) => encode(new TextEncoder().encode(text))

/** A terminal's output without its colour and cursor codes. */
// eslint-disable-next-line no-control-regex
export const plain = (output: string) => output.replace(/\x1b\[[0-?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(\x07|\x1b\\)|\x1b[@-_]|\r/g, '')
