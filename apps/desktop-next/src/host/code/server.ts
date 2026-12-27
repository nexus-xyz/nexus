import { type ChildProcess, spawn } from 'node:child_process'
import { mkdtemp, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { basename, join } from 'node:path'
import { pathToFileURL } from 'node:url'
import type { CodeProblem, CodeRange } from '@shared/contract/code'
import { log } from '../log'
import { type ServerKind, SERVERS } from './languages'
import { frame, type Message, reader } from './wire'

// One language server for one project (GPUI language_server/protocol.rs). It ends with the last file that is open in it.

const START_MS = 15_000
const JAVA_START_MS = 45_000
const ASK_MS = 5_000
const PROBLEMS_ASK_MS = 20_000
const PROBLEMS_WAIT_MS = 400
const END_MS = 2_000

export class Rejected extends Error {}

export interface OpenDoc {
  id: string
  uri: string
  language: string
  version: number
  text: string
}

interface Can {
  /** 0: it is told of no change, 1: the whole text, 2: the part that changed. */
  sync: number
  opens: boolean
  saves?: { text: boolean }
  complete: boolean
  hover: boolean
  definition: boolean
  format: boolean
  problems?: { identifier?: string; others: boolean }
}

type Json = Record<string, never>
/** What a server says that it can do, read with care: it is another program's words. */
export function canOf(result: unknown): Can {
  const caps = ((result as { capabilities?: Json })?.capabilities ?? {}) as Record<string, unknown>
  const sync = caps.textDocumentSync as number | { openClose?: boolean; change?: number; save?: boolean | { includeText?: boolean } } | undefined
  const on = (value: unknown) => value !== undefined && value !== null && value !== false
  const pull = caps.diagnosticProvider as { identifier?: string; interFileDependencies?: boolean } | undefined
  return {
    ...(typeof sync === 'object' && sync ? { sync: sync.change ?? 0, opens: !!sync.openClose, saves: sync.save ? { text: typeof sync.save === 'object' && !!sync.save.includeText } : undefined } : { sync: sync ?? 0, opens: !!sync }),
    complete: on(caps.completionProvider),
    hover: on(caps.hoverProvider),
    definition: on(caps.definitionProvider),
    format: on(caps.documentFormattingProvider),
    problems: pull && typeof pull === 'object' ? { identifier: pull.identifier, others: !!pull.interFileDependencies } : undefined,
  }
}

function positionAt(text: string, offset: number) {
  let line = 0
  let from = 0
  for (let at = text.indexOf('\n'); at >= 0 && at < offset; at = text.indexOf('\n', from)) {
    line++
    from = at + 1
  }
  return { line, character: offset - from }
}

/** The one part that differs between two texts. */
export function changeBetween(was: string, now: string): { range: CodeRange; text: string } {
  const most = Math.min(was.length, now.length)
  let from = 0
  while (from < most && was[from] === now[from]) from++
  let end = 0
  while (end < most - from && was[was.length - 1 - end] === now[now.length - 1 - end]) end++
  // Not between the two halves of a character, nor of a line's end.
  const splits = (at: number) => /[\ud800-\udbff\r]/.test(was[at - 1] ?? '')
  while (from > 0 && splits(from)) from--
  while (end > 0 && (/[\udc00-\udfff\n]/.test(was[was.length - end] ?? '') && splits(was.length - end))) end--
  return { range: { start: positionAt(was, from), end: positionAt(was, was.length - end) }, text: now.slice(from, now.length - end) }
}

const SEVERITY = ['error', 'error', 'warning', 'info', 'hint'] as const
type Raw = { range?: CodeRange; severity?: number; message?: string | { value?: string }; source?: string }
const problemsOf = (items: unknown): CodeProblem[] =>
  (Array.isArray(items) ? (items as Raw[]) : []).flatMap(({ range, severity, message, source }) => {
    const words = typeof message === 'string' ? message : message?.value
    return range && words ? [{ range, severity: SEVERITY[severity ?? 1] ?? 'error', message: words, ...(typeof source === 'string' && { source }) }] : []
  })

interface Waiting {
  doc?: string
  version?: number
  timer: ReturnType<typeof setTimeout>
  done(message: Message): void
  fail(error: Error): void
}

export interface ServerEvents {
  problems(doc: string, version: number, problems: CodeProblem[]): void
  gone(docs: string[]): void
}

export class LanguageServer {
  readonly docs = new Map<string, OpenDoc>()
  can!: Can
  /** Resolves when it can be asked, with whether it can. */
  readonly ready: Promise<boolean>
  #child: ChildProcess | undefined
  #waiting = new Map<number, Waiting>()
  #next = 1
  #due = new Map<string, ReturnType<typeof setTimeout>>()
  #folder: { uri: string; name: string }
  #temporary: string | undefined
  #over = false

  constructor(
    readonly kind: ServerKind,
    readonly root: string,
    program: string,
    env: NodeJS.ProcessEnv,
    private readonly options: object,
    private readonly events: ServerEvents,
  ) {
    this.#folder = { uri: pathToFileURL(root).href, name: basename(root) || 'Project' }
    this.ready = this.#start(program, env).then(
      () => true,
      (error: Error) => {
        log('warn', `${SERVERS[kind].program}: ${error.message}`)
        this.#end()
        return false
      },
    )
  }

  get over() {
    return this.#over
  }

  async #start(program: string, env: NodeJS.ProcessEnv) {
    const args = [...SERVERS[this.kind].args]
    if (this.kind === 'java') {
      // Eclipse locks its data folder and writes settings of its own.
      this.#temporary = await mkdtemp(join(tmpdir(), 'nexus-jdtls-'))
      args.push('-data', join(this.#temporary, 'workspace'), '-configuration', join(this.#temporary, 'configuration'), '--jvm-arg=-Xms128m')
      env = { ...env, CLIENT_PORT: undefined, CLIENT_HOST: undefined }
    }
    if (this.kind === 'rust') env = { ...env, RUSTUP_AUTO_INSTALL: '0' }
    // On Windows a script needs the shell, which would cut a folder with a space in two.
    const shell = /\.(cmd|bat)$/i.test(program)
    const child = spawn(shell ? `"${program}"` : program, shell ? args.map((one) => `"${one}"`) : args, { cwd: this.root, env, shell, windowsHide: true, stdio: ['pipe', 'pipe', 'ignore'] })
    this.#child = child
    child.on('error', () => this.#end())
    child.on('close', () => this.#end())
    child.stdin!.on('error', () => {})
    const read = reader((message) => this.#take(message))
    child.stdout!.on('data', (part: Buffer) => {
      try {
        read(part)
      } catch (error) {
        log('warn', `${SERVERS[this.kind].program}: ${(error as Error).message}`)
        this.#end()
      }
    })
    const result = await this.#request('initialize', {
      processId: process.pid,
      clientInfo: { name: 'Nexus' },
      rootUri: this.#folder.uri,
      workspaceFolders: [this.#folder],
      initializationOptions: { ...SERVERS[this.kind].settings, ...this.options },
      capabilities: {
        general: { positionEncodings: ['utf-16'] },
        workspace: { workspaceFolders: true, configuration: true, diagnostics: { refreshSupport: true } },
        textDocument: {
          publishDiagnostics: { versionSupport: true },
          diagnostic: { dynamicRegistration: false },
          completion: { completionItem: { snippetSupport: true, documentationFormat: ['markdown', 'plaintext'] }, contextSupport: true },
          hover: { contentFormat: ['markdown', 'plaintext'] },
          definition: { linkSupport: true },
          formatting: { dynamicRegistration: false },
        },
      },
    }, { wait: this.kind === 'java' ? JAVA_START_MS : START_MS })
    const encoding = (result as { capabilities?: { positionEncoding?: string } })?.capabilities?.positionEncoding
    if (encoding && encoding !== 'utf-16') throw new Error('It counts characters in another way.')
    this.can = canOf(result)
    this.#tell('initialized', {})
  }

  #send(message: object) {
    if (!this.#over) this.#child?.stdin?.write(frame({ jsonrpc: '2.0', ...message }))
  }
  #tell(method: string, params: unknown) {
    this.#send({ method, params })
  }
  #request(method: string, params: unknown, { doc, wait = ASK_MS }: { doc?: OpenDoc; wait?: number } = {}): Promise<unknown> {
    if (this.#over) return Promise.reject(new Error('The language server ended.'))
    const id = this.#next++
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.#waiting.delete(id)
        this.#tell('$/cancelRequest', { id })
        reject(new Error('The language server timed out.'))
      }, wait)
      this.#waiting.set(id, {
        doc: doc?.id,
        version: doc?.version,
        timer,
        fail: reject,
        done: ({ result, error }) => (error ? reject(new Rejected((error.message ?? 'The language server returned an error.').split('\n')[0]!.slice(0, 240))) : resolve(result)),
      })
      this.#send({ id, method, params })
    })
  }

  #take(message: Message) {
    if (message.method) {
      if (message.method === 'textDocument/publishDiagnostics') {
        const { uri, version, diagnostics } = (message.params ?? {}) as { uri?: string; version?: number | null; diagnostics?: unknown }
        for (const doc of this.docs.values()) if (sameUri(doc.uri, uri) && (version == null || version === doc.version) && this.can?.sync) this.events.problems(doc.id, doc.version, problemsOf(diagnostics))
      }
      if (message.method === 'workspace/diagnostic/refresh') for (const id of this.docs.keys()) this.#problemsSoon(id)
      if (message.id !== undefined && message.id !== null) this.#send({ id: message.id, ...this.#answer(message) })
      return
    }
    const waiting = this.#waiting.get(Number(message.id))
    if (!waiting) return
    this.#waiting.delete(Number(message.id))
    clearTimeout(waiting.timer)
    if (waiting.doc !== undefined && this.docs.get(waiting.doc)?.version !== waiting.version) return waiting.fail(new Error('The text changed.'))
    waiting.done(message)
  }

  /** What a server may ask of an editor. It changes no file. */
  #answer({ method, params }: Message) {
    switch (method) {
      case 'workspace/workspaceFolders':
        return { result: [this.#folder] }
      case 'workspace/configuration': {
        const items = (params as { items?: { section?: string }[] })?.items ?? []
        return { result: items.map(({ section }) => (!section || section === 'rust-analyzer' ? (SERVERS[this.kind].settings ?? {}) : null)) }
      }
      case 'workspace/applyEdit':
        return { result: { applied: false } }
      case 'workspace/diagnostic/refresh':
        return { result: null }
      default:
        return { error: { code: -32601, message: 'Method not supported' } }
    }
  }

  open(doc: OpenDoc) {
    this.docs.set(doc.id, doc)
    if (this.can.opens) this.#tell('textDocument/didOpen', { textDocument: { uri: doc.uri, languageId: doc.language, version: doc.version, text: doc.text } })
    this.#changed(doc.id)
  }
  change(id: string, version: number, text: string) {
    const doc = this.docs.get(id)
    if (!doc || version <= doc.version) return
    const change = this.can.sync === 2 ? changeBetween(doc.text, text) : { text }
    doc.version = version
    doc.text = text
    if (this.can.sync) this.#tell('textDocument/didChange', { textDocument: { uri: doc.uri, version }, contentChanges: [change] })
    this.#changed(id)
  }
  saved(id: string, text: string) {
    const doc = this.docs.get(id)
    if (!doc) return
    if (this.can.saves) this.#tell('textDocument/didSave', { textDocument: { uri: doc.uri }, ...(this.can.saves.text && { text }) })
    this.#changed(id)
  }
  close(id: string) {
    const doc = this.docs.get(id)
    if (!doc) return
    this.docs.delete(id)
    clearTimeout(this.#due.get(id))
    this.#due.delete(id)
    if (this.can?.opens) this.#tell('textDocument/didClose', { textDocument: { uri: doc.uri } })
    if (this.docs.size === 0) void this.stop()
    else this.#changed(id)
  }

  /** Asks about a text as the page has it. A text that is not the one here has no answer. */
  ask(id: string, version: number, method: string, params: object): Promise<unknown> {
    const doc = this.docs.get(id)
    if (!doc || doc.version !== version) return Promise.reject(new Error('The text changed.'))
    return this.#request(method, { textDocument: { uri: doc.uri }, ...params }, { doc, wait: method === 'textDocument/formatting' ? 12_000 : ASK_MS })
  }

  #changed(id: string) {
    const { problems } = this.can
    if (!problems) return
    if (problems.others) for (const one of this.docs.keys()) this.#problemsSoon(one)
    else this.#problemsSoon(id)
  }
  #problemsSoon(id: string) {
    if (!this.can.problems || !this.docs.has(id)) return
    clearTimeout(this.#due.get(id))
    this.#due.set(id, setTimeout(() => {
      const doc = this.docs.get(id)
      if (!doc) return
      const { version, uri } = doc
      const { identifier } = this.can.problems!
      this.#request('textDocument/diagnostic', { textDocument: { uri }, ...(identifier && { identifier }) }, { doc, wait: PROBLEMS_ASK_MS }).then(
        (report) => (report as { kind?: string })?.kind === 'full' && this.events.problems(id, version, problemsOf((report as { items?: unknown }).items)),
        () => {},
      )
    }, PROBLEMS_WAIT_MS))
  }

  async stop() {
    if (this.#over) return
    await this.#request('shutdown', null, { wait: END_MS }).catch(() => {})
    this.#tell('exit', null)
    const child = this.#child
    setTimeout(() => child?.kill('SIGKILL'), END_MS).unref()
    this.#end(false)
  }

  #end(kill = true) {
    if (this.#over) return
    this.#over = true
    if (kill) this.#child?.kill('SIGKILL')
    for (const { timer, fail } of this.#waiting.values()) {
      clearTimeout(timer)
      fail(new Error('The language server ended.'))
    }
    this.#waiting.clear()
    for (const timer of this.#due.values()) clearTimeout(timer)
    const docs = [...this.docs.keys()]
    this.docs.clear()
    if (docs.length) this.events.gone(docs)
    if (this.#temporary) void rm(this.#temporary, { recursive: true, force: true }).catch(() => {})
  }
}

/** Servers write the same address in other ways, such as `%40` for `@`. */
function sameUri(one: string, other: string | undefined): boolean {
  if (one === other) return true
  try {
    return !!other && decodeURIComponent(one) === decodeURIComponent(other)
  } catch {
    return false
  }
}
