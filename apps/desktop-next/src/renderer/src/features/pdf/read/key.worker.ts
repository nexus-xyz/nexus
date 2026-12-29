import { identityStream } from './identity'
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

let feed: ReturnType<typeof identityStream> | undefined
self.onmessage = ({ data }: MessageEvent<Ask | { size: number; bytes: Uint8Array }>) => {
  if ('size' in data) {
    feed ??= identityStream(data.size)
    self.postMessage(feed(data.bytes))
    return
  }
  const { id, bytes, seeds } = data
  self.postMessage({ id, hashes: [xxh64(bytes, seeds[0]), xxh64(bytes, seeds[1])] } satisfies Answer)
}
