// What is typed into a terminal goes out one write at a time, in order, and each no larger than the server takes. What
// is typed meanwhile goes with the next.

export interface TypingOptions {
  /** One write. It is asked again with the same words when the server is still busy with the last one. */
  write(data: string, key: string): Promise<unknown>
  /** The most characters of one write. */
  most(): number
  busy(error: unknown): boolean
  newKey(): string
  /** A write did not get through, and what waited behind it was dropped. */
  dropped(): void
  wait?(): Promise<void>
}

export function typing({ write, most, busy, newKey, dropped, wait = () => new Promise((done) => setTimeout(done, 100)) }: TypingOptions) {
  let waiting = ''
  let sending = false
  const send = async () => {
    if (sending || !waiting) return
    sending = true
    const data = waiting.slice(0, most())
    waiting = waiting.slice(data.length)
    const key = newKey()
    for (let tries = 0; ; tries++) {
      try {
        await write(data, key)
        break
      } catch (error) {
        // Nothing may go after a part that is lost: a command without its middle does something else. The person sees
        // where the program stopped and types again.
        if (!busy(error) || tries === 4) {
          waiting = ''
          dropped()
          break
        }
        await wait()
      }
    }
    sending = false
    await send()
  }
  return (data: string) => {
    waiting += data
    return send()
  }
}
