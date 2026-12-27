import { cpus, loadavg } from 'node:os'

// What `npm run perf` compares with: the numbers of an earlier run on the same computer. Times differ from one computer
// to the next, and on a busy one from minute to minute, so they are never part of `npm run check`.

/** One number of a run: its name, and how much is noise even on a quiet computer. */
export interface Measure {
  name: string
  value: number
  /** Below this much more, a difference says nothing. */
  noise: number
  unit: string
}
export interface Baseline {
  at: string
  computer: string
  values: Record<string, number>
}

/** Half as much again, and more than the noise. */
const MARGIN = 1.5

/** The computer, as far as times are concerned. A screen drawn by the processor is another computer. */
export const computer = () => `${cpus()[0]?.model.trim() ?? process.arch}, ${cpus().length} cores, ${process.platform}${process.env.DISPLAY?.startsWith(':9') ? ', virtual screen' : ''}`

/** Why times of now say nothing, or undefined on a quiet computer. Asked before the run, which is work of its own. */
export function tooBusy(load = loadavg()[0]!, cores = cpus().length): string | undefined {
  return load > cores / 2 ? `The load is ${load.toFixed(1)} on ${cores} cores. Above ${cores / 2} other work decides the times.` : undefined
}

/** What got slower than the margin allows, a line each. */
export function slower(base: Baseline, now: readonly Measure[]): string[] {
  return now.flatMap(({ name, value, noise, unit }) => {
    const was = base.values[name]
    if (was === undefined || value <= was * MARGIN || value <= was + noise) return []
    return [`${name}: ${value} ${unit}, and it was ${was} ${unit}`]
  })
}
