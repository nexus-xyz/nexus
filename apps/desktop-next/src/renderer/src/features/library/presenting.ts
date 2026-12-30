/** Time as a speaker reads it: 04:07, and 1:02:03 after an hour. */
export function elapsed(ms: number): string {
  const all = Math.max(0, Math.floor(ms / 1000))
  const two = (n: number) => String(n).padStart(2, '0')
  const [hours, rest] = [Math.floor(all / 3600), `${two(Math.floor(all / 60) % 60)}:${two(all % 60)}`]
  return hours ? `${hours}:${rest}` : rest
}

/** The address of one slide alone, from 0: the pages host then draws nothing around it. */
export const slideUrl = (url: string, at: number) => `${url.split('#')[0]}#nx-slide=${at + 1}&nx-bare`

/** The slide that a key goes to. Undefined: it is not a key for this. */
export function slideFor(key: string, shift: boolean, at: number, count: number): number | undefined {
  const to = { ArrowRight: at + 1, ArrowDown: at + 1, PageDown: at + 1, ArrowLeft: at - 1, ArrowUp: at - 1, PageUp: at - 1, Home: 0, End: count - 1, ' ': at + (shift ? -1 : 1) }[key]
  return to === undefined ? undefined : Math.max(0, Math.min(count - 1, to))
}
