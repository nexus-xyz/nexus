export function footprintMB(text: string) {
  const match = /Footprint:\s*([\d.]+)\s*(KB|MB|GB)/i.exec(text)
  if (!match) return null
  const unit = match[2]!.toUpperCase()
  return Number(match[1]) * (unit === 'GB' ? 1024 : unit === 'KB' ? 1 / 1024 : 1)
}

export function overlap(start: number, end: number, from: number, to: number) {
  return Math.max(0, Math.min(end, to) - Math.max(start, from))
}

/** One answer of the engine: when it was asked for, when it came, and its bytes of the file. */
export interface Read {
  from: number
  to: number
  bytes: number
}

/** The longest chain of reads that waited for one another. */
export function depth(reads: readonly Read[]) {
  const sorted = [...reads].sort((a, b) => a.from - b.from)
  const chain: number[] = []
  sorted.forEach((read, n) => {
    let most = 0
    for (let k = 0; k < n; k++) if (sorted[k]!.to <= read.from) most = Math.max(most, chain[k]!)
    chain.push(most + 1)
  })
  return Math.max(0, ...chain)
}
