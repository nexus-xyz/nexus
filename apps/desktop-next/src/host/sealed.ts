import { closeSync, fsyncSync, mkdirSync, openSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { basename, dirname } from 'node:path'
import { log } from './log'

// A file whose text only this app can open, for this person. Main seals it (src/main/host.ts) with the key that also
// protects the cookies of the Browser: on a Mac that key is the app's one item in the keychain, and on Windows it is
// Windows's own for the person. So many secrets need one item, and a Mac asks about one at most.

/** Main's half. `open` answers null for bytes that are not ours to open. Both throw `SealOff` when there is no key. */
export interface Seal {
  seal(text: string): Promise<string>
  open(sealed: string): Promise<string | null>
}
/** No key in this run. On a Mac the person may have pressed Deny: nothing asks them again until the next start. */
export class SealOff extends Error {
  constructor() {
    super(process.platform === 'darwin' ? 'Your Mac did not let Nexus use its keychain. Open Nexus again and choose Always Allow.' : 'Windows cannot protect the sign-in right now.')
  }
}
let sealer: Seal | undefined
export const sealWith = (seal: Seal) => void (sealer = seal)

/** A second file, then a rename: a stop in the middle leaves the old one whole. */
export function writeWhole(path: string, text: string) {
  mkdirSync(dirname(path), { recursive: true, mode: 0o700 })
  const next = `${path}.${process.pid}.new`
  rmSync(next, { force: true })
  const file = openSync(next, 'wx', 0o600)
  try {
    writeFileSync(file, text)
    fsyncSync(file)
  } finally {
    closeSync(file)
  }
  renameSync(next, path)
}

/** A map of texts in one sealed file. */
export class SealedMap {
  /** One change after the other: each reads the file, and writes all of it. */
  #turn: Promise<unknown> = Promise.resolve()

  constructor(
    private readonly path: () => string,
    private readonly what: string,
  ) {}

  async #read(): Promise<Record<string, string>> {
    const path = this.path()
    let sealed: string
    try {
      sealed = readFileSync(path, 'utf8')
    } catch (error) {
      const code = (error as NodeJS.ErrnoException).code
      if (code === 'ENOENT') return {}
      throw new Error(`The saved ${this.what} cannot be read (${code ?? 'unknown'}): ${path}`, { cause: error })
    }
    const text = await sealer!.open(sealed)
    try {
      const map: unknown = JSON.parse(text ?? '')
      if (typeof map === 'object' && map !== null && !Array.isArray(map)) return map as Record<string, string>
    } catch {}
    renameSync(path, `${path}.broken`)
    log('warn', `the saved ${this.what} could not be opened, and is kept beside as ${basename(path)}.broken`)
    return {}
  }

  async get(name: string): Promise<string | undefined> {
    await this.#turn
    return (await this.#read())[name]
  }
  #edit(change: (map: Record<string, string>) => boolean): Promise<void> {
    const next = this.#turn.then(async () => {
      const map = await this.#read()
      if (change(map)) writeWhole(this.path(), await sealer!.seal(JSON.stringify(map)))
    })
    this.#turn = next.catch(() => {})
    return next
  }
  set = (name: string, text: string) => this.#edit((map) => ((map[name] = text), true))
  delete = (name: string) => this.#edit((map) => name in map && delete map[name])
  /** All of it, also what cannot be opened. */
  drop(): Promise<void> {
    const next = this.#turn.then(() => rmSync(this.path(), { force: true }))
    this.#turn = next.catch(() => {})
    return next
  }
}
