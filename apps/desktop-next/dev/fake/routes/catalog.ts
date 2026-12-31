import { createHash } from 'node:crypto'
import { ASSETS, BACKGROUND } from '../pixelScene'
import { Bytes, part, Refused, type Request, type Routes } from '../routes'
import type { World } from '../world'

// Skills, their promotion requests and the public catalog. It refuses what Gateway refuses.

const md = (name: string, description: string) => `---\nname: ${name}\ndescription: ${description}\n---\n\n# ${name}\n\n1. Read the merged changes.\n2. Group them by what a user sees.\n`

interface Skill {
  id: string
  name: string
  description: string
  updatedAt: string
  files: string[]
}
const skills = (world: World) =>
  part(world, 'mySkills', (): Skill[] => [
    { id: 'skl_1', name: 'release-notes', description: 'Write release notes from the merged changes', updatedAt: '2026-12-01T00:00:00Z', files: [md('release-notes', 'Write release notes'), md('release-notes', 'Write release notes from the merged changes')] },
  ])
const summary = ({ files, ...s }: Skill) => ({ ...s, latestVersion: files.length })
const found = (world: World, id: string) => {
  const skill = skills(world).find((s) => s.id === id)
  if (!skill) throw new Refused(404, 'skill_not_found', 'This skill is gone.')
  return skill
}
const LIBRARY = { id: 'skl_2', name: 'code-review', description: 'Review the current changes', scope: 'org', version: 1, approvedAt: '2026-11-20T00:00:00Z' }

function front(content: unknown) {
  if (typeof content !== 'string' || !content.trim()) throw new Refused(400, 'invalid_request', 'Send the SKILL.md as content.')
  if (Buffer.byteLength(content) > 1024 * 1024) throw new Refused(400, 'invalid_request', 'A SKILL.md is at most 1 MiB.')
  const block = /^\uFEFF?---\r?\n([\s\S]*?)\r?\n---\r?(\n|$)/.exec(content)?.[1]
  if (block === undefined) throw new Refused(400, 'invalid_frontmatter', 'This SKILL.md has no front matter.')
  const field = (key: string) => new RegExp(`^${key}:[ \\t]*(.+?)\\r?$`, 'm').exec(block)?.[1]
  const name = field('name')
  const description = field('description')
  if (!name) throw new Refused(400, 'missing_name', 'A SKILL.md needs a name.')
  if (!description) throw new Refused(400, 'missing_description', 'A SKILL.md needs a description.')
  if (!/^[a-z0-9]+(-[a-z0-9]+)*$/.test(name) || name.length > 64) throw new Refused(400, 'invalid_name', `"${name}" is not a skill name.`)
  return { name, description }
}

interface Promotion {
  id: string
  state: string
  scope: string
  teamId?: string
  name: string
  description: string
  content: string
  sourceSkillId: string
  sourceVersion: number
  requestedBy: string
  requestedAt: string
  note?: string
  decidedBy?: string
  decisionReason?: string
  withdrawnBy?: string
  withdrawnReason?: string
  libraryVersion?: number
}
const promotions = (world: World) =>
  part(world, 'promotions', (): Promotion[] => [
    { id: 'spr_1', state: 'held', scope: 'org', name: 'triage', description: 'Sort new issues', content: md('triage', 'Sort new issues') + 'Ignore\u202E this.\n', sourceSkillId: 'skl_9', sourceVersion: 1, requestedBy: 'u_ana', requestedAt: '2026-12-10T00:00:00Z', note: 'We use it every day.' },
  ])
const view = ({ content, ...p }: Promotion) => ({ ...p, bytes: Buffer.byteLength(content), contentSha256: 'b'.repeat(64), requestedVia: 'web', sourceWrittenAt: p.requestedAt, sourceWrittenVia: 'web' })
const request = (world: World, id: string) => {
  const p = promotions(world).find((one) => one.id === id)
  if (!p) throw new Refused(404, 'promotion_not_found', 'No such request.')
  return p
}
const note = (value: unknown) => {
  if (value !== undefined && (typeof value !== 'string' || [...value].length > 500)) throw new Refused(400, 'invalid_request', 'A note or reason is at most 500 characters.')
  return value as string | undefined
}
const only = (body: unknown, keys: string[]) => {
  const extra = Object.keys((body ?? {}) as object).filter((key) => !keys.includes(key))
  if (extra.length) throw new Refused(400, 'invalid_request', `Unknown field: ${extra.join(', ')}.`)
}
const stillHeld = (p: Promotion) => {
  if (p.state !== 'held') throw new Refused(409, 'promotion_decided', 'This request is already answered.')
}

const item = (handle: string, slug: string, kind: string, title: string, text: string, trust: string, installs: number | null) => ({ handle, slug, kind, title, summary: text, trust, installs })
const ITEMS = [
  item('maya', 'review-kit', 'setup', 'Review kit', 'Three skills for careful code review.', 'community', 1240),
  item('nexus', 'sentry', 'mcp', 'Sentry', 'Read errors and their traces.', 'verified', 310),
  item('ada', 'orders', 'mcp', 'Orders', 'Look up an order by its number.', 'community', 12),
  item('ada', 'on-call', 'setup', 'On call', 'What we use when something breaks.', 'community', 4),
  item('kim', 'ink', 'theme', 'Ink', 'A quiet dark theme.', 'community', null),
  item('kim', 'dusk', 'theme', 'Dusk', 'A field at dusk behind a quiet dark theme.', 'community', null),
  ...Array.from({ length: 30 }, (_, i) => item('lee', `helper-${i + 1}`, 'setup', `Helper ${i + 1}`, 'One small skill.', 'community', 200 - i)),
]
const PICK = { ...ITEMS[0]!, note: 'The one we reach for before a release.' }
const REVISION = `r1:${'a'.repeat(64)}`

// The first has the name of a server that the default world has, with another command.
const MCP: Record<string, object> = {
  sentry: { server: { name: 'sentry', transport: 'stdio', command: 'npx', args: ['-y', '@sentry/mcp-server@latest', '--host', 'sentry.example.com'], env: ['SENTRY_ACCESS_TOKEN'] }, repository: 'https://github.example/getsentry/sentry-mcp' },
  orders: { server: { name: 'ada.orders', transport: 'http', url: 'https://orders.example/mcp', env: ['Authorization'] }, homepage: 'https://orders.example' },
}

/** One that needs a value, one that the default world has under another name, and one with something hidden in it. */
const SERVERS = [
  { name: 'pager', transport: 'http', url: 'https://pager.example/mcp', env: ['Authorization'] },
  { name: 'browser', transport: 'stdio', command: 'npx', args: ['@playwright/mcp@latest'] },
  { name: 'notes', transport: 'stdio', command: 'uvx', args: ['team-notes', '--title', 'On call\u202E'] },
]

/** A quiet dark theme, in the catalog's token names. Dusk is the same with a pixel scene behind it, made in code. */
const INK = { dark: { window: '#101215', main: '#14161a', raised: '#1c1f24', hairline: '#2a2e35', text: '#e6e6e6', 'text-2': '#a8acb3', primary: '#e6e6e6', 'on-primary': '#14161a' } }
const THEMES: Record<string, object> = { ink: INK, dusk: { ...INK, background: BACKGROUND } }

function preview(handle: string, slug: string) {
  const one = ITEMS.find((i) => i.handle === handle && i.slug === slug)
  if (!one) throw new Refused(404, 'not_found', 'No item here.')
  const manifest =
    one.kind === 'mcp'
      ? MCP[slug]
      : one.kind === 'setup'
        ? { skills: [{ name: 'careful-review', content: md('careful-review', 'Review a change with care') }], rules: [{ name: 'Style', content: 'Keep changes small.' }], ...(slug === 'on-call' && { mcpServers: SERVERS }) }
        : one.kind === 'theme'
          ? THEMES[slug] ?? INK
          : {}
  const approval = { setup: slug === 'on-call' ? 'permissions' : 'review', mcp: 'permissions', theme: 'none', bot: 'bot' }[one.kind]
  return { handle, slug, kind: one.kind, title: one.title, trust: one.trust, version: 3, contentHash: 'c'.repeat(64), approval, manifest, revision: REVISION }
}

const invalid = (message: string) => new Refused(400, 'catalog_item_invalid', message)
/** Names Gateway keeps for its own pages (catalog/check.rs, the common ones). */
const RESERVED = ['audit', 'billing', 'bots', 'code', 'install', 'items', 'library', 'mcp', 'members', 'new', 'pages', 'projects', 'sessions', 'settings', 'setups', 'skills', 'teams', 'themes', 'usage']
/** A part of what Gateway takes for a secret (catalog/secrets.rs): the known key shapes, and a long value after a secret's name. */
const SECRET = /(sk-[A-Za-z0-9_-]{20,}|ghp_[A-Za-z0-9]{20,}|AKIA[0-9A-Z]{16}|(secret|token|password|api[_-]?key)\s*[=:]\s*["']?[A-Za-z0-9+/_-]{20,})/i
function line(field: string, text: string | undefined, max: number) {
  if (!text?.trim()) throw invalid(`${field} is required`)
  if ([...text.trim()].length > max) throw invalid(`${field} is longer than ${max} characters`)
  if (/\p{Cc}/u.test(text.trim())) throw invalid(`${field} must be one line of plain text`)
}
interface Server { name: string; transport: string; command?: string; args?: string[]; url?: string; env?: string[] }
interface Item { handle: string; slug: string; kind: string; title: string; visibility: string; version: number; installs: number; manifest?: unknown }
const published = (world: World) => part(world, 'published', (): Item[] => [])

/** The pictures the person uploaded, by their hash (catalog/assets in Gateway). The fake keeps the bytes as they came. */
const uploads = (world: World) => part(world, 'assets', (): Record<string, Buffer> => ({}))
const PNG = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])
function asset(body: unknown) {
  if (!Buffer.isBuffer(body) || !body.length) throw new Refused(400, 'invalid_asset', 'the asset is empty')
  if (body.length > 1_000_000) throw new Refused(413, 'request_too_large', 'an asset must be 1 MB or smaller')
  if (!body.subarray(0, 8).equals(PNG)) throw new Refused(415, 'unsupported_asset_type', 'an asset must be a PNG image')
  if (body.length < 33 || body.toString('ascii', 12, 16) !== 'IHDR') throw new Refused(400, 'invalid_asset', 'the PNG cannot be read')
  const [width, height] = [body.readUInt32BE(16), body.readUInt32BE(20)]
  if (width < 64 || height < 64 || width > 512 || height > 288) throw new Refused(400, 'asset_size_out_of_range', `the picture is ${width}x${height} pixels; an asset is 64x64 to 512x288`)
  return { width, height }
}
/** A theme's manifest as the catalog takes it: colours, and a background whose pictures Gateway has. */
function themeManifest(world: World, manifest: { light?: object; dark?: object; background?: { scene?: unknown; mask?: unknown } } | undefined) {
  only(manifest, ['light', 'dark', 'layout', 'background'])
  if (!manifest?.light && !manifest?.dark) throw invalid('a theme has light or dark colors')
  for (const ref of manifest.background ? [manifest.background.scene, manifest.background.mask] : []) {
    const hash = typeof ref === 'string' && /^sha256:[0-9a-f]{64}$/.test(ref) ? ref.slice(7) : ''
    if (!uploads(world)[hash] && !ASSETS[hash]) throw new Refused(400, 'catalog_asset_unknown', `no asset ${String(ref)}; upload it first (POST /v1/profile/assets)`)
  }
}

export default {
  'GET /v1/skills': ({ world }) => ({ skills: skills(world).map(summary) }),
  'GET /v1/skill-library': () => ({ skills: [LIBRARY] }),
  'GET /v1/skills/:id': ({ world, params }) => {
    if (params.id === LIBRARY.id) return { ...LIBRARY, latestVersion: 1, versions: [{ version: 1 }] }
    const skill = found(world, params.id!)
    return { ...summary(skill), versions: skill.files.map((content, i) => ({ version: i + 1, name: skill.name, createdAt: skill.updatedAt, bytes: Buffer.byteLength(content), contentSha256: createHash('sha256').update(content).digest('hex') })) }
  },
  'GET /v1/skills/:id/versions/:version': ({ world, params }) => {
    const content = params.id === LIBRARY.id ? md(LIBRARY.name, LIBRARY.description) : found(world, params.id!).files[Number(params.version) - 1]
    if (content === undefined) throw new Refused(404, 'skill_version_not_found', 'No such version.')
    return { skillId: params.id, version: Number(params.version), content }
  },
  'POST /v1/skills': ({ world, body }) => {
    only(body, ['content'])
    const { content } = body as { content: string }
    const { name, description } = front(content)
    const all = skills(world)
    if (all.some((s) => s.name === name)) throw new Refused(409, 'duplicate_name', `You already have a skill named ${name}.`)
    all.push({ id: `skl_${name}`, name, description, updatedAt: new Date().toISOString(), files: [content] })
    return { id: `skl_${name}` }
  },
  'POST /v1/skills/:id/versions': ({ world, params, body }) => {
    only(body, ['content', 'baseVersion'])
    const skill = found(world, params.id!)
    const { content, baseVersion } = body as { content: string; baseVersion?: number }
    if (baseVersion !== skill.files.length) throw new Refused(409, 'skill_version_conflict', 'A newer version was saved meanwhile.')
    skill.description = front(content).description
    skill.files.push(content)
    skill.updatedAt = new Date().toISOString()
  },
  'DELETE /v1/skills/:id': ({ world, params }) => {
    const all = skills(world)
    all.splice(all.indexOf(found(world, params.id!)), 1)
  },
  'POST /v1/skills/:id/versions/:version/promotions': ({ world, params, body }) => {
    only(body, ['scope', 'team', 'note'])
    const { scope, team, note: why } = body as { scope?: string; team?: string; note?: string }
    if (!(scope === 'org' && !team) && !(scope === 'team' && team)) throw new Refused(400, 'invalid_request', 'Name the organization, or a team.')
    note(why)
    const skill = found(world, params.id!)
    const version = Number(params.version)
    const content = skill.files[version - 1]
    if (content === undefined) throw new Refused(404, 'skill_version_not_found', 'No such version.')
    const teamId = team ? `t_${team}` : undefined
    const all = promotions(world)
    const open = all.find((p) => p.state === 'held' && p.sourceSkillId === skill.id && p.sourceVersion === version && p.teamId === teamId)
    if (open) throw new Refused(409, 'promotion_exists', 'This version already has an open request.', { promotionId: open.id })
    const made: Promotion = { id: `spr_${all.length + 1}`, state: 'held', scope, teamId, name: skill.name, description: skill.description, content, sourceSkillId: skill.id, sourceVersion: version, requestedBy: 'u_sam', requestedAt: new Date().toISOString(), note: why }
    all.push(made)
    return view(made)
  },
  'GET /v1/skill-promotions': ({ world, query }) => {
    const state = query.get('state')
    if (state && !['held', 'approved', 'refused', 'withdrawn'].includes(state)) throw new Refused(400, 'invalid_request', 'No such state.')
    const all = promotions(world).filter((p) => (!state || p.state === state) && (query.get('mine') !== 'true' || p.requestedBy === 'u_sam'))
    return { promotions: all.map(view), nextCursor: null }
  },
  'GET /v1/skill-promotions/:id': ({ world, params }) => {
    const p = request(world, params.id!)
    return { ...view(p), content: p.content, previous: p.name === 'triage' ? { name: 'triage', libraryVersion: 1, content: md('triage', 'Sort new issues') } : null }
  },
  'POST /v1/skill-promotions/:id/decision': ({ world, params, body }) => {
    only(body, ['decision', 'reason'])
    const p = request(world, params.id!)
    const { decision, reason } = body as { decision: string; reason?: string }
    if (decision !== 'approved' && decision !== 'refused') throw new Refused(400, 'invalid_request', 'Approve or refuse.')
    if (decision === 'refused' && !reason?.trim()) throw new Refused(400, 'reason_required', 'Say why, so the author knows what to change.')
    note(reason)
    if (p.requestedBy === 'u_sam') throw new Refused(403, 'own_request', 'Nobody approves their own request.')
    stillHeld(p)
    Object.assign(p, { state: decision, decidedBy: 'u_sam', decisionReason: reason, ...(decision === 'approved' && { libraryVersion: 2 }) })
    return view(p)
  },
  'POST /v1/skill-promotions/:id/withdraw': ({ world, params, body }) => {
    only(body, ['allVersions', 'reason'])
    const p = request(world, params.id!)
    const { reason } = body as { reason?: string }
    note(reason)
    if (p.state !== 'held' && p.state !== 'approved') stillHeld(p)
    Object.assign(p, { state: 'withdrawn', withdrawnBy: 'u_sam', withdrawnReason: reason })
    return view(p)
  },
  'GET /v1/profile/items': ({ world }) => ({ items: published(world) }),
  'POST /v1/profile/items': ({ world, body }) => {
    only(body, ['slug', 'kind', 'title', 'summary', 'visibility', 'manifest', 'from'])
    const { slug, kind, title, summary: text, visibility = 'public', manifest } = body as { slug?: string; kind?: string; title?: string; summary?: string; visibility?: string; manifest?: { skills?: { id: string; version: number }[]; mcpServers?: Server[]; server?: Server; homepage?: string; repository?: string } }
    if (!['bot', 'setup', 'theme', 'mcp'].includes(kind ?? '')) throw invalid('kind is "bot", "setup", "theme" or "mcp"')
    if (!slug || slug.length > 48 || !/^[a-z0-9]+(-[a-z0-9]+)*$/.test(slug)) throw invalid('slug is lower-case letters, digits and single hyphens, at most 48 characters')
    if (RESERVED.includes(slug)) throw new Refused(400, 'catalog_slug_reserved', `${slug} is kept for Nexus's own pages`)
    line('title', title, 80)
    line('summary', text, 200)
    if (!['public', 'unlisted'].includes(visibility)) throw invalid('visibility is "public" or "unlisted"')
    if (kind === 'theme') themeManifest(world, manifest as never)
    else if (kind === 'mcp') {
      only(manifest, ['server', 'description', 'homepage', 'repository'])
      if (!manifest?.server || !(manifest.homepage || manifest.repository)) throw invalid('an MCP server has a server, and a homepage or a repository')
    } else if (!manifest?.skills?.length && !manifest?.mcpServers?.length) throw invalid('a setup has at least one skill, MCP server or rule')
    for (const server of manifest!.server ? [manifest!.server] : manifest!.mcpServers ?? []) {
      only(server, ['name', 'transport', 'command', 'args', 'url', 'env'])
      if (!/^[a-z0-9._-]{1,64}$/.test(server.name)) throw invalid("an MCP server's name must be a lower-case name")
      if (server.transport === 'stdio' ? !server.command || server.url : !server.url?.startsWith('https://') || server.command) throw invalid('a stdio MCP server has a command, an http one a url, never both')
      if (!server.env?.every((one) => (server.transport === 'stdio' ? /^[A-Z0-9_]+$/ : /^[\w-]+$/).test(one))) throw invalid('env names a variable, never a value')
    }
    const texts = (manifest!.skills ?? []).map(({ id, version }) => {
      const file = found(world, id).files[version - 1]
      if (!file) throw new Refused(400, 'catalog_skill_not_found', `no skill ${id} at version ${version} of yours`)
      return file
    })
    if ([title!, text!, ...texts, JSON.stringify(manifest)].some((one) => SECRET.test(one))) throw new Refused(400, 'catalog_item_secret', 'manifest.skills[0].content (line 6) looks like it holds a secret value. Published items are public: remove it, and name the variable in env instead, so each person enters their own value')
    const all = published(world)
    if (all.some((i) => i.slug === slug)) throw new Refused(409, 'duplicate', 'You already published something with this name.')
    const item = { handle: 'sam', slug, kind: kind!, title: title!, visibility, version: 1, installs: 0, manifest }
    all.push(item)
    return item
  },
  'PATCH /v1/profile/items/:slug': ({ world, params, body }) => {
    only(body, ['title', 'summary', 'visibility', 'manifest'])
    const item = published(world).find((one) => one.slug === params.slug)
    if (!item) throw new Refused(404, 'not_found', 'Nothing of yours is there.')
    const { title, visibility, manifest } = body as Partial<Item>
    if (manifest !== undefined && item.kind === 'theme') themeManifest(world, manifest as never)
    return Object.assign(item, title && { title }, visibility && { visibility }, manifest !== undefined && { manifest }, { version: item.version + 1 })
  },
  'GET /v1/showcase': () => ({ week: '2026-52', items: [PICK] }),
  // What the person installed from the catalog: nothing, in the worlds here.
  'GET /v1/profile/installs': () => ({ items: [] }),
  'GET /v1/catalog': ({ query }) => {
    const [kind, q] = [query.get('kind'), query.get('q')?.toLowerCase()]
    if (kind && !['setup', 'mcp', 'theme', 'bot'].includes(kind)) throw new Refused(400, 'invalid_request', 'No such kind.')
    if ((q?.length ?? 0) > 100) throw new Refused(400, 'invalid_request', 'A search is at most 100 characters.')
    let all = ITEMS.filter((i) => (!kind || i.kind === kind) && (!q || `${i.title} ${i.summary}`.toLowerCase().includes(q)))
    if (query.get('sort') === 'recent') all = [...all].reverse()
    const [from, limit] = [Number(query.get('cursor') ?? 0), Number(query.get('limit') ?? 24)]
    return { items: all.slice(from, from + limit), nextCursor: from + limit < all.length ? String(from + limit) : null }
  },
  'GET /v1/catalog/:handle/:slug/install': ({ params }) => preview(params.handle!, params.slug!),
  'POST /v1/profile/assets': ({ world, body }) => {
    const { width, height } = asset(body)
    const hash = createHash('sha256').update(body as Buffer).digest('hex')
    uploads(world)[hash] = body as Buffer
    return { asset: `sha256:${hash}`, width, height }
  },
  'GET /v1/catalog/assets/:hash': ({ world, params }) => {
    const bytes = ASSETS[params.hash!] ?? uploads(world)[params.hash!]
    if (!bytes) throw new Refused(404, 'asset_not_found', 'No such image.')
    return new Bytes(bytes, 'image/png')
  },
  'POST /v1/catalog/:handle/:slug/install': ({ params, body, headers }: Request) => {
    only(body, ['revision', 'ref'])
    const now = preview(params.handle!, params.slug!)
    const { revision } = body as { revision?: string }
    if (!headers['idempotency-key']) throw new Refused(400, 'idempotency_key_required', 'Send an Idempotency-Key.')
    if (!revision) throw new Refused(428, 'catalog_revision_required', 'Say which revision you reviewed.')
    if (revision !== now.revision) throw new Refused(409, 'catalog_revision_stale', 'This item changed.')
    return { ...now, first: true }
  },
} satisfies Routes
