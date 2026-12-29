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
