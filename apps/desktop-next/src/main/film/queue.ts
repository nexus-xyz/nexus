interface Job {
  owner: object
  urgent: boolean
  run(): Promise<void>
  cancel(): void
}

/** One draw at a time. A look goes before thumbnails, and the newest strip goes first. */
export class Queue {
  #pending: Job[] = []
  #active?: Job
  #closed = false

  add<T>(owner: object, urgent: boolean, work: (signal: AbortSignal) => Promise<T>): Promise<T | null> {
    if (this.#closed) return Promise.resolve(null)
    return new Promise((resolve) => {
      const stop = new AbortController()
      const job: Job = {
        owner, urgent,
        cancel() {
          stop.abort()
          resolve(null)
        },
        async run() {
          try {
            resolve(await work(stop.signal))
          } catch {
            resolve(null)
          }
        },
      }
      const first = this.#pending.findIndex((one) => !one.urgent)
      this.#pending.splice(first < 0 ? this.#pending.length : first, 0, job)
      if (this.#pending.length > 256) this.#pending.pop()?.cancel()
      this.#next()
    })
  }

  #next() {
    if (this.#active) return
    const job = this.#pending.shift()
    if (!job) return
    this.#active = job
    void job.run().finally(() => {
      this.#active = undefined
      this.#next()
    })
  }

  cancel(owner?: object) {
    this.#pending = this.#pending.filter((job) => {
      if (owner && job.owner !== owner) return true
      job.cancel()
      return false
    })
    if (!owner || this.#active?.owner === owner) this.#active?.cancel()
  }

  close() {
    this.#closed = true
    this.cancel()
  }
}
