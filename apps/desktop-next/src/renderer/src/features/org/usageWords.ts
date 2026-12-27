// How the figures of Usage read, as GPUI says them (usage/format.rs).

/** "87%". A little is not nothing, and nearly all is not all. */
export function percent(part: number): string {
  if (part > 0 && part < 0.01) return '<1%'
  if (part > 0.99 && part < 1) return '>99%'
  return `${Math.round(part * 100)}%`
}

/** "~12 min": Gateway knows it within a factor of two. */
export function spell(ms: number): string {
  if (ms < 1_000) return '<1 s'
  const seconds = Math.round(ms / 1_000)
  if (seconds < 60) return `~${seconds} s`
  const minutes = Math.round(ms / 60_000)
  if (minutes < 60) return `~${minutes} min`
  return `~${Math.round(ms / 360_000) / 10} h`
}

export function hours(n: number): string {
  if (n > 0 && n < 0.1) return '<0.1 h'
  return `${new Intl.NumberFormat(undefined, { maximumFractionDigits: 1 }).format(n)} h`
}
