import type { NotePlace, NoteRepository } from '../../src/shared/nexus-kit/protocol/types'

// The engine's fake keeps the notes that agents share, but its computer has no folder: no repository is gone, none has
// a folder, and nothing is imported. This gives a world's repositories theirs.

type Args = Record<string, unknown>
interface Answer {
  ok?: unknown
  error?: unknown
}
type Ask = (call: string, args: Args) => Promise<Answer>

export type FakeRepositories = Record<string, Pick<NoteRepository, 'gone' | 'folders'> & { name: string }>
const REMEMBERED = ['Prices are kept in cents, never as a float.', 'Run the tests with `npm test -- --run`.']

export class Notes {
  #next = 0
  constructor(private readonly repositories: FakeRepositories) {}

  readonly #there = (folder: string): NotePlace | undefined => {
    const found = Object.entries(this.repositories).find(([, one]) => !one.gone && one.folders?.includes(folder))
    return found && { kind: 'repository', repository: found[0] }
  }

  /** Undefined: the engine's fake answers it by itself. */
  answer(call: string, args: Args, ask: Ask): Promise<Answer> | undefined {
    if (call === 'listNoteRepositories') return this.#list(ask)
    if (call === 'moveNotes') return this.#move(args, ask)
    if (call === 'importNotes') return this.#import(args, ask)
    const change = args.change as { place?: NotePlace } | undefined
    const to = args.to as { kind: string; folder?: string; place?: NotePlace } | undefined
    if (call === 'exportNotes' && to?.kind === 'agent' && to.folder) {
      const place = this.#there(to.folder)
      return place ? ask(call, { ...args, to: { kind: 'file', path: '/x.md', place } }) : NO_FOLDER
    }
    // A folder that the person picked is the repository it is in.
    const named = (args.place ?? change?.place ?? to?.place) as NotePlace | undefined
    if (named?.kind !== 'folder') return undefined
    const place = this.#there(named.folder)
    if (!place) return NO_FOLDER
    return ask(call, { ...args, ...(args.place ? { place } : change ? { change: { ...change, place } } : { to: { ...to, place } }) })
  }

  async #list(ask: Ask): Promise<Answer> {
    const answer = await ask('listNoteRepositories', {})
    if (answer.error) return answer
    const has = (answer.ok as { repositories: NoteRepository[] }).repositories
    const known = Object.entries(this.repositories).map(([repository, one]) => ({ repository, notes: has.find((other) => other.repository === repository)?.notes ?? 0, ...one }))
    return { ok: { repositories: [...known.filter(({ gone, notes }) => !gone || notes), ...has.filter(({ repository }) => !this.repositories[repository])] } }
  }

  async #move(args: Args, ask: Ask): Promise<Answer> {
    const place = this.#there(String(args.folder))
    if (!place) return NO_FOLDER
    const listed = await ask('listNotes', { place: { kind: 'repository', repository: args.repository } })
    const { notes } = listed.ok as { notes: { id: string; version: string }[] }
    for (const { id, version } of notes) await ask('changeNote', { note: id, version, change: { kind: 'move', place }, idempotencyKey: `moved:${++this.#next}` })
    return { ok: { notes: notes.length } }
  }

  /** The second time there is nothing new, as with a real agent. */
  async #import({ folder }: Args, ask: Ask): Promise<Answer> {
    const place = folder ? this.#there(String(folder)) : ({ kind: 'everywhere' } as const)
    if (!place) return NO_FOLDER
    let notes = 0
    for (const text of REMEMBERED) {
      const { ok } = await ask('listNotes', { place, query: text })
      if ((ok as { total: number }).total) continue
      await ask('addNote', { text, place, idempotencyKey: `imported:${++this.#next}` })
      notes++
    }
    return { ok: { notes } }
  }
}
const NO_FOLDER = Promise.resolve({ error: { type: 'invalid_request_error', code: 'invalid_request', message: 'Choose a folder in a Git repository.', param: 'folder' } })
