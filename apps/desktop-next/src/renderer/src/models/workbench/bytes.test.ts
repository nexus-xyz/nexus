import { expect, test, vi } from 'vitest'

test.each(['native', 'fallback'])('round trips random bytes with the %s codec', async (mode) => {
  const from = Object.getOwnPropertyDescriptor(Uint8Array, 'fromBase64')
  const to = Object.getOwnPropertyDescriptor(Uint8Array.prototype, 'toBase64')
  const fromBase64 = vi.fn((data: string) => Uint8Array.from(atob(data), (char) => char.charCodeAt(0)))
  const toBase64 = vi.fn(function (this: Uint8Array) {
    return btoa(Array.from(this, (byte) => String.fromCharCode(byte)).join(''))
  })
  try {
    Object.defineProperty(Uint8Array, 'fromBase64', { configurable: true, value: mode === 'native' ? fromBase64 : undefined })
    Object.defineProperty(Uint8Array.prototype, 'toBase64', { configurable: true, value: mode === 'native' ? toBase64 : undefined })
    vi.resetModules()
    const { decode, encode } = await import('./bytes')
    for (const size of [0, 1, 2, 3, 100_000]) {
      const bytes = new Uint8Array(size)
      crypto.getRandomValues(bytes.subarray(0, 50_000))
      crypto.getRandomValues(bytes.subarray(50_000))
      const encoded = encode(bytes)
      const decoded = decode(encoded)
      expect(decoded.length).toBe(size)
      expect(decoded.every((byte, i) => byte === bytes[i])).toBe(true)
    }
    if (mode === 'native') {
      expect(fromBase64).toHaveBeenCalledTimes(5)
      expect(toBase64).toHaveBeenCalledTimes(5)
    }
  } finally {
    if (from) Object.defineProperty(Uint8Array, 'fromBase64', from)
    else Reflect.deleteProperty(Uint8Array, 'fromBase64')
    if (to) Object.defineProperty(Uint8Array.prototype, 'toBase64', to)
    else Reflect.deleteProperty(Uint8Array.prototype, 'toBase64')
    vi.resetModules()
  }
})
