const MAX_PARKED_MB = 15
const MAX_WAKE_MS = 150
const MAX_CHANGED_FRACTION = 0.01

export interface Sample {
  pid: number
  type: string
  mb: number | null
}

export function footprint(samples: Sample[]) {
  const reader = samples.filter(p => p.type === 'Tab' || p.type === 'GPU')
  const sum = (list: Sample[]) => list.some(p => p.mb === null) ? null : list.reduce((total, p) => total + p.mb!, 0)
  const complete = reader.some(p => p.type === 'Tab') && reader.some(p => p.type === 'GPU')
  return { samples, allMB: sum(samples), readerMB: complete ? sum(reader) : null }
}

export function delta(before: number | null, after: number | null) {
  return before === null || after === null ? null : after - before
}

export function changedFraction(a: Uint8Array, b: Uint8Array) {
  if (!a.length || a.length !== b.length || a.length % 4) throw new Error('Invalid pane captures')
  let changed = 0
  for (let i = 0; i < a.length; i += 4) {
    if (a[i] !== b[i] || a[i + 1] !== b[i + 1] || a[i + 2] !== b[i + 2] || a[i + 3] !== b[i + 3]) changed++
  }
  return changed / (a.length / 4)
}

export function passes(parkedMB: number | null, wakeMs: number, changed: number, exited: boolean) {
  return exited && parkedMB !== null && parkedMB <= MAX_PARKED_MB && wakeMs <= MAX_WAKE_MS && changed < MAX_CHANGED_FRACTION
}

export function targetSpot(value: unknown) {
  if (!value || typeof value !== 'object' || !('page' in value) || value.page !== 30 ||
      !('down' in value) || typeof value.down !== 'number' || !(value.down >= 0 && value.down <= 1)) {
    throw new Error('Reader did not reach the target page')
  }
  return { page: value.page, down: value.down }
}
