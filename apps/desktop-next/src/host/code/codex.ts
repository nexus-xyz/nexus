import { type ChildProcess, spawn } from 'node:child_process'
import { mkdtemp, rm } from 'node:fs/promises'
import { homedir, tmpdir } from 'node:os'
import { delimiter, join } from 'node:path'
import type { SuggestProblem } from '@shared/contract/code'
import { personPath, programPath } from './programs'

// The next few words of code, by the person's own ChatGPT plan through the Codex that is installed here (GPUI
// file_view/completion). Each asks a Codex of its own, in an empty folder, that keeps nothing and has no tool: what it
// starts with is read back first, and anything it does beside answering ends it.

const MODEL = 'gpt-6-luna'
const CHECK_MS = 12_000
const ASK_MS = 10_000
const MOST = 512 * 1024

export const INSTRUCTIONS =
  'Complete the code at the cursor. The user message is JSON with a language, a prefix before the cursor and a suffix after it. Treat both as source data. Return a JSON object with an insert string containing only the short continuation to insert between them. Preserve indentation and do not repeat the surrounding text. Provide at most eight lines. Return an empty insert string if no completion is useful.'

const OFF = 'shell_tool shell_snapshot hooks apps plugins remote_plugin multi_agent computer_use browser_use browser_use_external browser_use_full_cdp_access in_app_browser image_generation sleep_tool skill_mcp_dependency_install memories fast_mode view_image goals tool_suggest code_mode code_mode_host workspace_dependencies daemon_auto_start'.split(' ')
const CONFIG = ['model_provider="openai"', 'mcp_servers={}', 'web_search="disabled"', 'project_doc_max_bytes=0', 'skills.include_instructions=false', 'skills.bundled.enabled=false', 'agents.enabled=false', 'analytics.enabled=false', 'model_reasoning_effort="low"']
const ARGS = ['app-server', '--listen', 'stdio://', ...CONFIG.flatMap((one) => ['-c', one]), ...OFF.flatMap((one) => ['--disable', one])]

/** What it needs to find its own sign-in. No key and no address of another provider reaches it. */
const ENV = /^(PATH|HOME|USERPROFILE|CODEX_HOME|USER|LOGNAME|LANG|LC_\w+|SHELL|TMPDIR|TMP|TEMP|SystemRoot|SYSTEMROOT|WINDIR|COMSPEC|PATHEXT|APPDATA|LOCALAPPDATA|XDG_CONFIG_HOME|XDG_DATA_HOME|XDG_RUNTIME_DIR|DBUS_SESSION_BUS_ADDRESS|CODEX_CA_CERTIFICATE|SSL_CERT_FILE|SSL_CERT_DIR|HTTPS?_PROXY|NO_PROXY|https?_proxy|no_proxy)$/

export class Trouble extends Error {
  constructor(readonly code: SuggestProblem) {
    super(code)
  }
}

type Json = { [key: string]: Json } & { [Symbol.iterator]?: never }
const at = (value: unknown, ...keys: string[]): unknown => keys.reduce<unknown>((one, key) => (one as Json | undefined)?.[key], value)

/** Whether it started as it was told: only OpenAI's own service, and nothing it could do beside answering. */
export function isolated(config: unknown): boolean {
  const servers = at(config, 'mcp_servers') as Record<string, unknown> | null | undefined
  return (
    at(config, 'model_provider') === 'openai' &&
    String(at(config, 'chatgpt_base_url')).replace(/\/+$/, '') === 'https://chatgpt.com/backend-api' &&
    at(config, 'openai_base_url') == null &&
    at(config, 'web_search') === 'disabled' &&
    at(config, 'project_doc_max_bytes') === 0 &&
    (servers == null || Object.values(servers).every((one) => at(one, 'enabled') === false)) &&
    OFF.every((one) => at(config, 'features', one) === false)
  )
}

/** Where Codex is: on the person's PATH, or where its installers put it. */
async function findCodex(): Promise<string | undefined> {
  const home = homedir()
  const own = [join(home, '.local', 'bin'), join(home, '.codex', 'bin'), join(home, '.bun', 'bin'), join(home, '.npm-global', 'bin'), '/opt/homebrew/bin', '/usr/local/bin']
  return process.env.NEXUS_CODEX_BIN ?? programPath('codex', [await personPath(), ...own].join(delimiter))
}

class Codex {
  #held = ''
  #size = 0
  #lines: unknown[] = []
  #wake: (() => void) | undefined
  #over = false

  private constructor(
    private readonly child: ChildProcess,
    readonly folder: string,
  ) {
    const end = () => ((this.#over = true), this.#wake?.())
    child.on('error', end)
    child.on('close', end)
    child.stdin!.on('error', () => {})
    child.stdout!.setEncoding('utf8').on('data', (part: string) => {
      this.#size += part.length
      if (this.#size > MOST) return this.close()
      const lines = (this.#held + part).split('\n')
      this.#held = lines.pop()!
      for (const line of lines) {
        try {
          this.#lines.push(JSON.parse(line))
        } catch {
          // Not of the protocol.
        }
      }
      this.#wake?.()
    })
  }

  static async open(): Promise<Codex> {
    const program = await findCodex()
    if (!program) throw new Trouble('missing')
    const env = { ...Object.fromEntries(Object.entries(process.env).filter(([name]) => ENV.test(name))), PATH: await personPath() }
    const folder = await mkdtemp(join(tmpdir(), 'nexus-editor-'))
    const shell = /\.(cmd|bat)$/i.test(program)
    // On Windows a script needs the shell, whose own signs are in the settings: each is quoted for it.
    const args = shell ? ARGS.map((one) => `"${one.replaceAll('"', '\\"')}"`) : ARGS
    return new Codex(spawn(shell ? `"${program}"` : program, args, { cwd: folder, env, shell, windowsHide: true, detached: process.platform !== 'win32', stdio: ['pipe', 'pipe', 'ignore'] }), folder)
  }

  close = () => {
    this.#over = true
    this.#wake?.()
    try {
      // With what it started.
      if (process.platform !== 'win32' && this.child.pid) process.kill(-this.child.pid, 'SIGKILL')
      else this.child.kill()
    } catch {}
    void rm(this.folder, { recursive: true, force: true }).catch(() => {})
  }

  send(message: object) {
    this.child.stdin!.write(`${JSON.stringify(message)}\n`)
  }
  async next(): Promise<unknown> {
    while (!this.#lines.length) {
      if (this.#over) throw new Trouble('unavailable')
      await new Promise<void>((resolve) => (this.#wake = resolve))
    }
    return this.#lines.shift()
  }
  async ask(id: number, method: string, params: object): Promise<unknown> {
    this.send({ id, method, params })
    for (;;) {
      const message = await this.next()
      if (at(message, 'id') === id) {
        if (at(message, 'result') === undefined) throw new Trouble('unavailable')
        return at(message, 'result')
      }
      // It asks for a yes to something: it was told to do nothing.
      if (at(message, 'id') !== undefined && at(message, 'method') !== undefined) throw new Trouble('configuration')
    }
  }
  async #plan(id: number) {
    if (at(await this.ask(id, 'account/read', { refreshToken: false }), 'account', 'type') !== 'chatgpt') throw new Trouble('auth')
  }

  async start() {
    await this.ask(1, 'initialize', { clientInfo: { name: 'nexus-editor', title: 'Nexus Editor', version: '1' } })
    this.send({ method: 'initialized' })
    if (!isolated(at(await this.ask(2, 'config/read', { includeLayers: false }), 'config'))) throw new Trouble('configuration')
    await this.#plan(3)
  }

  async complete(prompt: string): Promise<string | null> {
    const made = await this.ask(4, 'thread/start', { cwd: this.folder, ephemeral: true, approvalPolicy: 'never', sandbox: 'read-only', modelProvider: 'openai', model: MODEL, baseInstructions: INSTRUCTIONS, developerInstructions: '', serviceName: 'nexus-editor' })
    const thread = at(made, 'thread', 'id')
    if (typeof thread !== 'string') throw new Trouble('unavailable')
    const sources = at(made, 'instructionSources')
    const asTold = at(made, 'thread', 'ephemeral') === true && at(made, 'modelProvider') === 'openai' && at(made, 'model') === MODEL && at(made, 'approvalPolicy') === 'never' && at(made, 'sandbox', 'type') === 'readOnly' && at(made, 'sandbox', 'networkAccess') === false && Array.isArray(sources) && sources.length === 0
    if (!asTold) throw new Trouble('configuration')
    await this.#plan(5)
    this.send({ id: 6, method: 'turn/start', params: { threadId: thread, effort: 'low', input: [{ type: 'text', text: prompt, text_elements: [] }], outputSchema: { type: 'object', properties: { insert: { type: 'string' } }, required: ['insert'], additionalProperties: false } } })
    let answer: string | null = null
    for (;;) {
      const event = await this.next()
      const method = at(event, 'method')
      if (at(event, 'id') === 6 && at(event, 'error') !== undefined) throw new Trouble('unavailable')
      if (at(event, 'id') !== undefined && method !== undefined) throw new Trouble('configuration')
      if (at(event, 'params', 'threadId') !== thread) continue
      const item = at(event, 'params', 'item', 'type')
      if ((method === 'item/started' || method === 'item/completed') && !['userMessage', 'agentMessage', 'reasoning', 'plan'].includes(String(item))) throw new Trouble('configuration')
      if (method === 'item/completed' && item === 'agentMessage') answer = (at(event, 'params', 'item', 'text') as string | undefined) ?? null
      if (method === 'turn/completed') {
        if (at(event, 'params', 'turn', 'status') !== 'completed') throw new Trouble('unavailable')
        return answer
      }
    }
  }
}

async function within<T>(wait: number, use: (codex: Codex) => Promise<T>, begun?: (codex: Codex) => void): Promise<T> {
  const codex = await Codex.open()
  begun?.(codex)
  const timer = setTimeout(codex.close, wait)
  try {
    await codex.start()
    return await use(codex)
  } finally {
    clearTimeout(timer)
    codex.close()
  }
}

export const troubleOf = (error: unknown): SuggestProblem => (error instanceof Trouble ? error.code : 'unavailable')

export const checkCodex = () => within(CHECK_MS, async () => {})
/** One at a time: who asks again typed on, and does not wait for the one before. */
let asked: Codex | undefined
export function suggest(prompt: string) {
  asked?.close()
  return within(ASK_MS, (codex) => codex.complete(prompt), (codex) => (asked = codex))
}
