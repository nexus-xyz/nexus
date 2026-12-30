import { type Row, sourcesOf } from '@/models/sessions'
import { serviceCall, toolKind } from '@/lib/toolWords'

// What a call came to, in a few words at the end of its row. All of it is read from what the call
// answered. What that does not say is left out.

type ToolRow = Extract<Row, { kind: 'tool' }>

const many = (count: number, one: string, more = `${one}s`) => `${count.toLocaleString('en-US')} ${count === 1 ? one : more}`

/** Longer answers are not read for a count: it would hold up the row. */
const READS = 200_000
/** Names of a list that say nothing about what is in it. */
const PLAIN = /^(results?|items|nodes|edges|data|values|list|content|entries|hits)$/i

/** The list in a service's answer, when there is one and no other: "4 issues". */
function listed(output: string): string | undefined {
  if (output.length > READS || !/^\s*[[{]/.test(output)) return undefined
  try {
    const answer = JSON.parse(output) as unknown
    if (Array.isArray(answer)) return many(answer.length, 'result')
    const lists = Object.entries(answer as object).filter((one): one is [string, unknown[]] => Array.isArray(one[1]))
    if (lists.length !== 1) return undefined
    const [name, { length }] = lists[0]!
    return PLAIN.test(name) || !/^[a-z]+[^s]s$/.test(name) ? many(length, 'result') : many(length, name.endsWith('ies') ? `${name.slice(0, -3)}y` : name.slice(0, -1), name)
  } catch {
    return undefined
  }
}

/** How much a call found: "12 files", "4 results". */
export function foundOf({ name, input, state, output = '', truncated }: ToolRow): string | undefined {
  if (state !== 'done' || truncated) return undefined
  const kind = toolKind(name)
  if (kind === 'search' || kind === 'find') {
    if (/^No (files|matches) found/.test(output)) return 'Nothing found'
    const [, count, thing] = /^Found (\d+) (file|line|match)/.exec(output) ?? []
    if (count) return many(Number(count), thing!, thing === 'match' ? 'matches' : `${thing}s`)
    const lines = name === 'Glob' ? output.trim().split('\n').filter(Boolean) : []
    return lines.length && lines.every((line) => /^[\w./~\\:@()[\] -]+$/.test(line) && !/\s\s|[.]$/.test(line)) ? many(lines.length, 'file') : undefined
  }
  if (name === 'WebSearch') {
    const sources = sourcesOf(output).length
    return sources ? many(sources, 'result') : undefined
  }
  return serviceCall(name, input) ? listed(output) : undefined
}

const REASON = 160
/** Why a call failed, in one line: "Connection timed out after 5 s". */
export function reasonOf(output = ''): string | undefined {
  let said = output.replace(/<\/?tool_use_error>/g, '').trim()
  if (/^\{/.test(said) && said.length < READS)
    try {
      const answer = JSON.parse(said) as { error?: unknown; message?: unknown }
      const error = answer.error && typeof answer.error === 'object' ? (answer.error as { message?: unknown }).message : answer.error
      said = [error, answer.message].find((one): one is string => typeof one === 'string') ?? ''
    } catch {
      // Its first line has to do.
    }
  const line = said.split('\n').map((one) => one.trim()).find((one) => /\w/.test(one) && !/^Exit code \d+$/.test(one))?.replace(/^(\w*Error|error): */, '')
  if (!line) return undefined
  return line.length > REASON ? `${line.slice(0, line.lastIndexOf(' ', REASON)).trimEnd()}…` : line.replace(/\.$/, '')
}

/** The code that a command ended with. */
export const exitOf = (output = '') => /^Exit code (\d+)/.exec(output)?.[1]
