import { shareable } from './mcp'

/** An MCP server as a person writes it down for the catalog. Names of values, never the values. */
export interface ServerForm {
  title: string
  slug: string
  summary: string
  unlisted: boolean
  runs: 'command' | 'url'
  /** The whole command line, or the https address. */
  line: string
  /** Names of variables, or of headers. */
  names: string
  repository: string
  homepage: string
  about: string
}

export const EMPTY_SERVER: ServerForm = { title: '', slug: '', summary: '', unlisted: false, runs: 'command', line: '', names: '', repository: '', homepage: '', about: '' }

/** "Weather MCP" is at weather-mcp. */
export const slugOf = (title: string) =>
  title.normalize('NFKD').replace(/\p{M}/gu, '').toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+/, '').slice(0, 48).replace(/-+$/, '')

/** A command line in its words: spaces split it, quotes keep together. Nothing else of a shell is read. */
export const words = (line: string) => [...line.matchAll(/"([^"]*)"|'([^']*)'|(\S+)/g)].map((one) => one[1] ?? one[2] ?? one[3]!)

const listed = (text: string) => [...new Set(text.split(/[\s,]+/).filter(Boolean))]
const secure = (text: string) => {
  const url = URL.canParse(text) ? new URL(text) : undefined
  return url?.protocol === 'https:' && !url.username && !url.password && text.length <= 300
}
/** What Gateway takes as a program or an address: it is pasted into a shell. */
const PLAIN = /^[A-Za-z0-9@%+=:,./_\-?&#~]+$/

export type Problems = Partial<Record<keyof ServerForm, string>>

/** What is wrong, by field, or what Gateway takes as the manifest. */
export function serverItem(form: ServerForm): { problems: Problems } | { manifest: object } {
  const problems: Problems = {}
  if (!form.title.trim()) problems.title = 'Enter a name.'
  if (!/^[a-z0-9]+(-[a-z0-9]+)*$/.test(form.slug) || form.slug.length > 48) problems.slug = 'Use lowercase letters, numbers and single hyphens.'
  if (!form.summary.trim()) problems.summary = 'Enter a description.'
  const command = form.runs === 'command'
  const line = command ? words(form.line) : [form.line.trim()]
  if (!line[0]) problems.line = command ? 'Enter the command that starts it.' : 'Enter its address.'
  else if (!PLAIN.test(line[0]) || line.length > 33 || line.some((one) => one.length > 300)) problems.line = command ? 'Start with one program, such as npx, uvx or docker.' : 'Enter an https address without spaces or quotes.'
  else if (!command && !secure(line[0])) problems.line = 'Enter an https address.'
  const names = listed(form.names)
  if (names.length > 32 || !names.every((one) => (command ? /^[A-Z0-9_]{1,64}$/ : /^[\w-]{1,64}$/).test(one))) problems.names = `Enter names only, such as ${command ? 'ACME_API_KEY' : 'Authorization'}. Never a value.`
  for (const link of ['repository', 'homepage'] as const) if (form[link].trim() && !secure(form[link].trim())) problems[link] = 'Enter an https address.'
  if (!form.repository.trim() && !form.homepage.trim()) problems.repository = 'Enter a repository or a website, so people can check it.'
  if (Object.keys(problems).length) return { problems }

  // `weather-mcp` runs as `weather`.
  const name = form.slug.replace(/-mcp$/, '') || form.slug
  const [program, ...args] = line
  const shared = shareable({ name, runs: command ? { kind: 'command', command: program!, args } : { kind: 'url', url: program! }, secrets: names.map((one) => ({ name: one })) })
  if ('why' in shared) return { problems: { line: `Can't be published: ${shared.why}.` } }
  const said = { description: form.about.trim(), homepage: form.homepage.trim(), repository: form.repository.trim() }
  return {
    manifest: {
      server: { name, ...(command ? { transport: 'stdio', command: program, ...(args.length && { args }) } : { transport: 'http', url: program }), ...(names.length && { env: names }) },
      ...Object.fromEntries(Object.entries(said).filter(([, text]) => text)),
    },
  }
}
