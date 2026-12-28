// The MCP servers in the files of Claude Code, Cursor and Codex, as Nexus would add them. These files hold keys: in
// variables and headers, and often in an argument or an address too. What leaves here is the command or the address
// without them, and the names of the values that the person fills in.
import { parse } from 'smol-toml'
import { holdsKey, NAMED, refers, serverName } from '../shared/mcp'
import type { McpServerInput } from '../shared/nexus-kit/protocol/types'

export interface Read {
  /** The name in the file. */
  key: string
  server?: McpServerInput
  why?: string
  /** Something was left out of its command or address. */
  cut?: boolean
  notes: string[]
}

type Obj = Record<string, unknown>
const obj = (value: unknown): Obj => (typeof value === 'object' && value !== null && !Array.isArray(value) ? (value as Obj) : {})
const str = (value: unknown) => (typeof value === 'string' ? value.trim() : '')

/** The arguments without the ones that hold a key. `docker -e NAME=value` becomes `-e NAME`, and NAME asks for its value. */
function cleaned(args: string[]) {
  const kept: string[] = []
  const names: string[] = []
  let left = 0
  for (const arg of args) {
    const flag = kept.at(-1) ?? ''
    const variable = /^(-e|--env)$/.test(flag) && /^(\w+)=/.exec(arg)?.[1]
    const header = /^(-H|--header)$/.test(flag) && /^([^:]*):?(.*)$/s.exec(arg)
    if (variable) {
      kept.push(variable)
      names.push(variable)
    } else if (/^-/.test(flag) && !flag.includes('=') && !/^-/.test(arg) && NAMED.test(flag) && !refers(arg)) {
      kept.pop()
      left++
    } else if (holdsKey(arg) || (header && NAMED.test(header[1]!) && !refers(header[2]!))) {
      if (header) kept.pop()
      left++
    } else kept.push(arg)
  }
  return { kept, names, left }
}

/** The address without what could be a key. Undefined: its path is one, and without it the address is another. */
function address(text: string): { url: string; cut: boolean } | undefined {
  if (!/^https?:\/\//i.test(text) || !URL.canParse(text)) return undefined
  const url = new URL(text)
  if (holdsKey(url.pathname)) return undefined
  const cut = !!(url.username || url.password || url.hash) || [...url.searchParams].some(([name, value]) => (NAMED.test(name) && !refers(value)) || holdsKey(value))
  return cut ? { url: `${url.origin}${url.pathname}`, cut } : { url: text, cut }
}

const KNOWN = ['type', 'command', 'args', 'url', 'env', 'headers', 'http_headers', 'env_http_headers', 'bearer_token_env_var', 'enabled', 'disabled']

function read(key: string, value: unknown): Read {
  const entry = obj(value)
  const notes: string[] = []
  const no = (why: string): Read => ({ key, why, notes: [] })
  const name = serverName(key)
  const [command, url, type] = [str(entry.command), str(entry.url), str(entry.type)]
  if (!name) return no("Its name can't be used in Nexus")
  if (type === 'sse') return no("It uses an older kind of connection that Nexus doesn't have")
  if (!command === !url) return no('It has no command or address that Nexus can read')
  const others = Object.keys(entry).filter((one) => !KNOWN.includes(one))
  if (others.length) notes.push(`Leaves out its ${others.join(', ')} settings.`)
  if (entry.args !== undefined && !(Array.isArray(entry.args) && entry.args.every((one) => typeof one === 'string'))) return no('It has no command or address that Nexus can read')
  const secrets = (names: string[]) => [...new Map(names.filter(Boolean).map((one) => [one.toLowerCase(), one])).values()].map((one) => ({ name: one }))
  if (command) {
    if (holdsKey(command)) return no('Its command holds a key or a password. Add it by hand in MCP servers')
    const { kept, names, left } = cleaned((entry.args as string[] | undefined) ?? [])
    if (left) notes.push(`Leaves out ${left} ${left === 1 ? 'argument' : 'arguments'} that looked like a key. Add it back in MCP servers.`)
    return { key, server: { name, runs: { kind: 'command', command, args: kept }, secrets: secrets([...Object.keys(obj(entry.env)), ...names]) }, ...(left && { cut: true }), notes }
  }
  const to = address(url)
  if (!to) return no(/^https?:/i.test(url) ? 'Its address holds a key. Add it by hand in MCP servers' : 'It has no command or address that Nexus can read')
  if (to.cut) notes.push('Leaves out the part of its address that looked like a key.')
  const bearer = str(entry.bearer_token_env_var)
  if (bearer) notes.push('Give Authorization the value “Bearer”, a space and the token.')
  return { key, server: { name, runs: { kind: 'url', url: to.url }, secrets: secrets([...Object.keys(obj(entry.headers)), ...Object.keys(obj(entry.http_headers)), ...Object.keys(obj(entry.env_http_headers)), ...(bearer ? ['Authorization'] : [])]) }, ...(to.cut && { cut: true }), notes }
}

const all = (servers: unknown) => Object.entries(obj(servers)).map(([key, value]) => read(key, value))

export function jsonServers(source: string, pick: (json: Obj) => unknown = (json) => json.mcpServers): Read[] {
  try {
    return all(pick(obj(JSON.parse(source))))
  } catch {
    return []
  }
}

export function tomlServers(source: string): Read[] {
  try {
    return all(parse(source).mcp_servers)
  } catch {
    return []
  }
}
