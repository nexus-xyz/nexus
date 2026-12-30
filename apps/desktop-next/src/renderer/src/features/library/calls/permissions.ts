import { useSyncExternalStore } from 'react'
import { kept } from '@/models/kept'
import type { Permission } from './answers'

/** The pages that the person said yes to. A no counts while the page is open: they can change their mind. */
const allowed = kept<true>('page-allows')
const nameOf = (page: string, what: Permission) => `${what}:${page}`

interface Question {
  what: Permission
  answer: Promise<boolean>
  decide(yes: boolean): void
}

/** What one open page asks its reader. Calls that come while a question is open wait for the same answer. */
export class Permissions {
  readonly #open: Question[] = []
  readonly #refused = new Set<Permission>()
  readonly #hears = new Set<() => void>()

  constructor(private readonly page: string) {}

  subscribe = (hear: () => void) => (this.#hears.add(hear), () => void this.#hears.delete(hear))
  /** The question on the screen: one at a time. */
  now = (): Permission | undefined => this.#open[0]?.what

  may = (what: Permission): Promise<boolean> => {
    if (allowed.getState()[nameOf(this.page, what)]) return Promise.resolve(true)
    if (this.#refused.has(what)) return Promise.resolve(false)
    const same = this.#open.find((one) => one.what === what)
    if (same) return same.answer
    let decide!: (yes: boolean) => void
    const answer = new Promise<boolean>((done) => (decide = done))
    this.#open.push({ what, answer, decide })
    this.#tell()
    return answer
  }
  answer(yes: boolean) {
    const one = this.#open.shift()
    if (!one) return
    if (yes) allowed.put(nameOf(this.page, one.what), true)
    else this.#refused.add(one.what)
    one.decide(yes)
    this.#tell()
  }
  /** The page is gone. That is no answer, so it asks again next time. */
  end() {
    for (const { decide } of this.#open.splice(0)) decide(false)
  }
  #tell() {
    for (const hear of this.#hears) hear()
  }
}

export const useQuestion = (permissions: Permissions) => useSyncExternalStore(permissions.subscribe, permissions.now)
