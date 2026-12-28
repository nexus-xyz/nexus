import { realpath, stat } from 'node:fs/promises'
import { dirname, join, relative, sep } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import type { CodeApi, CodeCompletion, CodeEdit, CodePosition, CodeRange, CodeTarget } from '@shared/contract/code'
import { languageOf, projectOf, SERVERS, type ServerKind } from './languages'
import { type Engine, fileIn, folderOf, isInside } from './place'
import { personPath, programPath } from './programs'
import { LanguageServer, type ServerEvents } from './server'

// The files that windows have open for the language servers. A server runs only in a folder that the person trusts: most
// of them run a project's own code to learn about it, such as its build.

const MOST_SERVERS = 8
const MOST_TEXT = 1 << 20
/** Longer than the longest that a hidden window waits between two words of life. */
const LEASE_MS = 150_000

type Of<M extends keyof CodeApi> = CodeApi[M]['params']
type Opened = CodeApi['code.open']['result']

interface Doc {
  server: LanguageServer
  folder: string
  seen: number
}

export class Documents {
  #docs = new Map<string, Doc>()
  #servers = new Set<LanguageServer>()
  /** Closed while they were still opening. */
  #opening = new Map<string, boolean>()
  #sweep: ReturnType<typeof setInterval> | undefined

  constructor(
    private readonly engine: Engine,
    private readonly events: ServerEvents,
  ) {}

  async open({ doc, place, path, text }: Of<'code.open'>): Promise<Opened> {
    if (typeof doc !== 'string' || typeof text !== 'string' || text.length > MOST_TEXT || this.#docs.has(doc)) return null
    const about = languageOf(path)
    if (!about) return null
    this.#opening.set(doc, true)
    try {
      const folder = await folderOf(this.engine, place)
      const file = await fileIn(folder, path)
      const root = await projectOf(about.kind, folder, file)
      const env = { ...process.env, PATH: await personPath() }
      const program = root && (await programPath(SERVERS[about.kind].program))
      if (!root || !program) return null
      if ((await this.engine.trusted(place)) !== true) return { off: 'trust', server: SERVERS[about.kind].program }
      const uri = pathToFileURL(file).href
      const server = await this.#serverFor(about.kind, root, program, env, uri)
      if (!server || !(await server.ready) || server.over) return null
      if (!this.#opening.get(doc)) {
        if (server.docs.size === 0) void server.stop()
        return null
      }
      server.open({ id: doc, uri, language: about.language, version: 1, text })
      this.#docs.set(doc, { server, folder, seen: Date.now() })
      this.#sweep ??= setInterval(() => this.#drop(), 30_000)
      return { server: SERVERS[about.kind].program, formats: server.can.format }
    } finally {
      this.#opening.delete(doc)
    }
  }

  /** One for a project. The same file in two windows has two texts, so the second one gets a server of its own. */
  async #serverFor(kind: ServerKind, root: string, program: string, env: NodeJS.ProcessEnv, uri: string): Promise<LanguageServer | undefined> {
    const options = kind === 'typescript' ? await typescriptOf(program) : {}
    for (const one of this.#servers) if (one.over) this.#servers.delete(one)
    for (const one of this.#servers) if (one.kind === kind && one.root === root && ![...one.docs.values()].some((doc) => doc.uri === uri)) return one
    if (this.#servers.size >= MOST_SERVERS) return undefined
    const server = new LanguageServer(kind, root, program, env, options, {
      ...this.events,
      gone: (docs) => {
        for (const doc of docs) this.#docs.delete(doc)
        this.events.gone(docs)
      },
    })
    this.#servers.add(server)
    return server
  }

  change({ doc, version, text }: Of<'code.change'>) {
    const found = this.#docs.get(doc)
    if (found && typeof text === 'string' && text.length <= MOST_TEXT) found.server.change(doc, version, text)
  }
  saved({ doc, text }: Of<'code.saved'>) {
    this.#docs.get(doc)?.server.saved(doc, text)
  }
  close({ doc }: Of<'code.close'>) {
    if (this.#opening.has(doc)) this.#opening.set(doc, false)
    const found = this.#docs.get(doc)
    this.#docs.delete(doc)
    found?.server.close(doc)
    if (this.#docs.size === 0) {
      clearInterval(this.#sweep)
      this.#sweep = undefined
    }
  }
  keep({ docs }: Of<'code.keep'>): string[] {
    return docs.filter((doc) => {
      const found = this.#docs.get(doc)
      if (found) found.seen = Date.now()
      return !found && !this.#opening.has(doc)
    })
  }
  #drop() {
    for (const [doc, { seen }] of [...this.#docs]) if (Date.now() - seen > LEASE_MS) this.close({ doc })
  }
  /** Ends every server: the app quits. */
  stop() {
    for (const doc of [...this.#docs.keys()]) this.close({ doc })
  }

  async hover({ doc, version, at }: Of<'code.hover'>): Promise<CodeApi['code.hover']['result']> {
    const found = this.#docs.get(doc)
    if (!found?.server.can.hover) return null
    const answer = (await found.server.ask(doc, version, 'textDocument/hover', { position: position(at) }).catch(() => null)) as { contents?: unknown; range?: CodeRange } | null
    const text = markdownOf(answer?.contents).trim()
    return text ? { text, ...(answer!.range && { range: answer!.range }) } : null
  }

  async definition({ doc, version, at }: Of<'code.definition'>): Promise<CodeTarget | null> {
    const found = this.#docs.get(doc)
    if (!found?.server.can.definition) return null
    const answer = await found.server.ask(doc, version, 'textDocument/definition', { position: position(at) }).catch(() => null)
    const first = (Array.isArray(answer) ? answer[0] : answer) as { uri?: string; range?: CodeRange; targetUri?: string; targetSelectionRange?: CodeRange } | null
    const uri = first?.targetUri ?? first?.uri
    if (!uri?.startsWith('file:')) return null
    const file = await realpath(fileURLToPath(uri)).catch(() => undefined)
    if (!file) return null
    const line = ((first!.targetSelectionRange ?? first!.range)?.start.line ?? 0) + 1
    return { path: isInside(found.folder, file) ? relative(found.folder, file).split(sep).join('/') : file, line }
  }

  async complete({ doc, version, at, typed }: Of<'code.complete'>): Promise<CodeCompletion[]> {
    const found = this.#docs.get(doc)
    if (!found?.server.can.complete) return []
    const sign = typed && /^[.:>]$/.test(typed) ? { triggerKind: 2, triggerCharacter: typed } : { triggerKind: 1 }
    const answer = await found.server.ask(doc, version, 'textDocument/completion', { position: position(at), context: sign }).catch(() => null)
    return completionsOf(answer)
  }

  async format({ doc, version, tab }: Of<'code.format'>): Promise<CodeEdit[]> {
    const found = this.#docs.get(doc)
    if (!found) throw new Error('Formatting requires a connected language server.')
    if (!found.server.can.format) throw new Error('This language server does not support document formatting.')
    const answer = await found.server.ask(doc, version, 'textDocument/formatting', { options: { tabSize: tab, insertSpaces: true } })
    if (answer === null) return []
    const edits = answer as { range?: CodeRange; newText?: string }[]
    if (!Array.isArray(edits) || edits.some(({ range, newText }) => !range || typeof newText !== 'string')) throw new Error('The language server returned invalid formatting edits.')
    return edits.map(({ range, newText }) => ({ range: range!, text: newText! }))
  }
}

const position = ({ line, character }: CodePosition) => ({ line: Math.max(0, Math.floor(Number(line) || 0)), character: Math.max(0, Math.floor(Number(character) || 0)) })

/** The TypeScript that came with the server, so that a project's own copy is not what runs. */
async function typescriptOf(program: string): Promise<object> {
  const real = await realpath(program).catch(() => program)
  for (let at = dirname(real), up = 0; up < 5; at = dirname(at), up++) {
    const path = join(at, 'node_modules', 'typescript', 'lib', 'tsserver.js')
    if (await stat(path).then((found) => found.isFile(), () => false)) return { tsserver: { path } }
    const beside = join(at, 'typescript', 'lib', 'tsserver.js')
    if (await stat(beside).then((found) => found.isFile(), () => false)) return { tsserver: { path: beside } }
  }
  return {}
}

export function markdownOf(contents: unknown): string {
  if (typeof contents === 'string') return contents
  if (Array.isArray(contents)) return contents.map(markdownOf).filter(Boolean).join('\n\n')
  const { language, value } = (contents ?? {}) as { language?: string; value?: string }
  if (typeof value !== 'string') return ''
  return language ? `\`\`\`${language}\n${value}\n\`\`\`` : value
}

const KINDS = ['', 'text', 'method', 'function', 'function', 'property', 'variable', 'class', 'interface', 'namespace', 'property', 'constant', 'constant', 'enum', 'keyword', 'text', 'constant', 'text', 'text', 'namespace', 'constant', 'constant', 'class', 'property', 'keyword', 'type']
const MOST_COMPLETIONS = 500

/** What the editor can insert by itself: one that also changes another place, such as an import, would leave wrong code. */
export function completionsOf(answer: unknown): CodeCompletion[] {
  const list = answer as { items?: unknown[]; itemDefaults?: { editRange?: CodeRange | { insert?: CodeRange }; insertTextFormat?: number } } | unknown[] | null
  const items = Array.isArray(list) ? list : (list?.items ?? [])
  const usual = Array.isArray(list) ? undefined : list?.itemDefaults
  const usualRange = usual?.editRange && ('start' in usual.editRange ? usual.editRange : usual.editRange.insert)
  return (items as Record<string, unknown>[]).flatMap((item): CodeCompletion[] => {
    if (typeof item?.label !== 'string' || (Array.isArray(item.additionalTextEdits) && item.additionalTextEdits.length)) return []
    const edit = item.textEdit as { range?: CodeRange; insert?: CodeRange; newText?: string } | undefined
    const range = edit ? (edit.range ?? edit.insert) : usualRange
    if (edit && !range) return []
    const words = (value: unknown) => (typeof value === 'string' && value ? value : undefined)
    return [
      {
        label: item.label.trim(),
        detail: words(item.detail),
        info: markdownOf(item.documentation) || undefined,
        kind: KINDS[Number(item.kind)] || undefined,
        sort: words(item.sortText),
        filter: words(item.filterText),
        insert: edit?.newText ?? words(item.textEditText) ?? words(item.insertText) ?? item.label,
        snippet: (item.insertTextFormat ?? usual?.insertTextFormat) === 2,
        ...(range && { range }),
      },
    ]
  }).slice(0, MOST_COMPLETIONS)
}
