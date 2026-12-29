import { xxh64 } from './xxh64'

export interface Ask {
  id: number
  bytes: Uint8Array
  seeds: readonly [number, number]
}
export interface Answer {
  id: number
  hashes: [string, string]
}

self.onmessage = ({ data }: MessageEvent<Ask>) => {
  const { id, bytes, seeds } = data
  self.postMessage({ id, hashes: [xxh64(bytes, seeds[0]), xxh64(bytes, seeds[1])] } satisfies Answer)
}
