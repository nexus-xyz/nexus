import { type Book, EMPTY, type Pages } from '@shared/nexus-agent/book'
import { list, obj } from '@shared/rest/read'
import { onOtherWindow, readJson, writeJson } from '../persist'

// The person's questions to Nexus that have no answer yet, and the messages that wait behind them, in this browser's
// storage: all their tabs share them, and a reload finds them (src/shared/nexus-agent/book.ts). One entry for each person
// and organization. A sign-out forgets it (services/forgetPerson.ts). Only the person's own unsent and unanswered words.

const pagesOf = (value: unknown): Pages => {
  const { sent, waiting } = obj(value)
  return { sent: list(sent) as unknown as Pages['sent'], waiting: obj(waiting) as Pages['waiting'] }
}

export function nexusBook(user: string, org: string): Book {
  const key = `nexus-asked|${user}|${org}`
  /** What the storage did not take: it is full or gone. Then it is here, for this tab alone. */
  let here: Pages | undefined
  const read = () => here ?? pagesOf(readJson<unknown>(key, EMPTY))
  const one = <T>(name: string, options: LockOptions, run: (lock: Lock | null) => T) => navigator.locks.request(`nexus.${name}|${key}`, options, run)
  const mine = new Map<string, () => void>()
  return {
    read,
    change: async (next) => {
      await one('book', {}, () => {
        const pages = next(read())
        here = writeJson(key, pages) ? undefined : pages
      })
    },
    // Held until it is let go or this page ends: a tab that sees the old line a moment longer sends nothing twice.
    claim: (question) =>
      mine.has(question)
        ? Promise.resolve(mine.get(question))
        : new Promise((done) => {
            void one(`asks/${question}`, { ifAvailable: true }, (lock) => {
              if (!lock) return done(undefined)
              return new Promise<void>((free) => {
                const letGo = () => (mine.delete(question), free())
                mine.set(question, letGo)
                done(letGo)
              })
            }).catch(() => done(() => {}))
          }),
    heard: (listener) => onOtherWindow((changed) => changed === key && listener()),
  }
}
