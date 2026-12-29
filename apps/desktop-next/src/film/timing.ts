// Keep the last sample of each phase for the performance timeline.
export function start(phase: string) {
  const name = 'film.' + phase
  const begin = performance.now()
  return () => {
    performance.clearMeasures(name)
    performance.measure(name, { start: begin })
  }
}
