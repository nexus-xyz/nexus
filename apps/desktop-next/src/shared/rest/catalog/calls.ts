import { GatewayError } from '../../gateway'
import { serverName, shareable } from '../../mcp'
import type { McpServerInput } from '../../nexus-kit/protocol/types'
import { defineRest, type Rest } from '../api'
import { type Card, type CatalogTheme, type Install, type Kind, type MySkill, type Promotion, setupSummary } from '../catalog'
import { list, nullIfMissing, num, obj, query, seg, str, strings, type Obj } from '../read'

const mine = (o: Obj): MySkill => ({ id: str(o.id), name: str(o.name), description: str(o.description), version: num(o.latestVersion) ?? num(o.version) ?? 1, updatedAt: str(o.updatedAt) })
const skill = (id: string) => `/v1/skills/${seg(id)}`
const promotion = (o: Obj): Promotion => ({
  id: str(o.id),
  name: str(o.name),
  description: str(o.description),
  state: str(o.state),
  scope: str(o.scope),
  teamId: str(o.teamId),
  requestedBy: str(o.requestedBy),
  requestedAt: str(o.requestedAt),
  note: str(o.note),
  bytes: num(o.bytes) ?? 0,
  sha256: str(o.contentSha256),
  sourceVersion: num(o.sourceVersion) ?? 0,
  decidedBy: str(o.decidedBy),
  decisionReason: str(o.decisionReason),
  withdrawnBy: str(o.withdrawnBy),
  withdrawnReason: str(o.withdrawnReason),
  libraryVersion: num(o.libraryVersion) ?? null,
})

const card = (o: Obj): Card => ({
  handle: str(o.handle).trim(),
  slug: str(o.slug).trim(),
  kind: str(o.kind).trim(),
  title: str(o.title).trim(),
  summary: str(o.summary).trim(),
  trust: str(o.trust).trim(),
  installs: num(o.installs) ?? null,
  note: str(o.note).trim(),
})
const cards = (answer: unknown) => list(obj(answer).items).map(card).filter((c) => c.handle && c.slug && c.title)

const status = (error: unknown) => (error instanceof GatewayError ? error.status : -1)
const code = (error: unknown) => (error instanceof GatewayError ? error.code : null)

/** What went wrong reading the catalog, in the words the page shows. */
const browsing = (error: unknown) => {
  if (status(error) === 404) return new Error("The catalog isn't available on this Nexus server yet.")
  if (status(error) === 0) return new Error("Couldn't reach Nexus. Check your connection, then try again.")
  return error
}
const installing = (error: unknown) => {
  if (code(error) === 'person_required') return new Error('Sign in with your own account to add items.')
  if (status(error) === 403) return new Error("You don't have permission to install this item.")
  if (status(error) === 404) return new Error('Nexus has no item at this link. It may be private or removed.')
  return new Error("Nexus couldn't confirm this install. Open the link again to review it.")
}

const INVALID = "Couldn't check this item. Open the link again."
const files = (value: unknown) => list(value).map((o) => ({ name: str(o.name), content: str(o.content) }))
const itemPath = (handle: string, slug: string) => `/v1/catalog/${seg(handle)}/${seg(slug)}/install`

/** How long one image of a theme may take: about 1 MB. */
const ASSET_TIME = 20_000

const secure = (url: string) => url.startsWith('https://') && URL.canParse(url)

/** Gateway checked it, and it is checked again: this is a program that would run. */
function server(o: Obj): McpServerInput {
  const [name, command, url] = [serverName(str(o.name)), str(o.command).trim(), str(o.url)]
  const args = Array.isArray(o.args) ? o.args : []
  if (!name || !command === !url || (url && !secure(url)) || !args.every((one) => typeof one === 'string')) throw new Error(INVALID)
  return { name, runs: url ? { kind: 'url', url } : { kind: 'command', command, args: strings(args) }, secrets: [...new Set(strings(o.env))].map((one) => ({ name: one })) }
}

/** A preview whose parts don't fit each other is not shown: its consent would be for something else. */
function install(answer: Obj, handle: string, slug: string): Install {
  const kind = str(answer.kind) as Kind
  const manifest = obj(answer.manifest)
  const servers = (kind === 'mcp' ? [obj(manifest.server)] : list(manifest.mcpServers)).map(server)
  const approval = { theme: 'none', bot: 'bot', mcp: 'permissions', setup: servers.length ? 'permissions' : 'review' }[kind]
  const revision = str(answer.revision)
  if (str(answer.handle) !== handle || str(answer.slug) !== slug || !str(answer.title).trim() || !str(answer.trust).trim() || !str(answer.contentHash).trim() || !approval || str(answer.approval) !== approval || typeof answer.manifest !== 'object' || !/^r1:[0-9a-f]{64}$/.test(revision)) {
    throw new Error(INVALID)
  }
  const source = [manifest.repository, manifest.homepage].map(str).find(secure) ?? ''
  const theme = kind === 'theme' ? themeOf(manifest) : null
  return { handle, slug, kind, title: str(answer.title), trust: str(answer.trust), version: num(answer.version) ?? 0, revision, contentHash: str(answer.contentHash), skills: files(manifest.skills), rules: files(manifest.rules), servers, source, theme }
}

/** A mode of colours: names to strings, or nothing. */
function mode(value: unknown): Record<string, string> | undefined {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) return undefined
  const entries = Object.entries(value)
  return entries.every(([, colour]) => typeof colour === 'string') ? Object.fromEntries(entries) : undefined
}

/** A theme's parts as published. A mode of another shape is refused, so the preview never shows a part it would drop. */
function themeOf(manifest: Obj): CatalogTheme {
  const [light, dark] = [mode(manifest.light), mode(manifest.dark)]
  if ((manifest.light !== undefined && !light) || (manifest.dark !== undefined && !dark) || (!light && !dark)) throw new Error(INVALID)
  return { ...(light && { light }), ...(dark && { dark }), ...(manifest.layout !== undefined && { layout: manifest.layout }), ...(manifest.background !== undefined && { background: manifest.background }) }
}

/** The hint the desktop app adds to Gateway's refusal of a skill. */
const HINTS: Record<string, string> = {
  skill_version_conflict: ' Copy your draft, cancel to reload the latest version, then edit it again.',
  duplicate_name: ' Change the name in the front matter, or open your existing skill.',
  invalid_frontmatter: ' Start with --- on its own line, name: and description:, then another --- line.',
  missing_name: ' Start with --- on its own line, name: and description:, then another --- line.',
  missing_description: ' Start with --- on its own line, name: and description:, then another --- line.',
  invalid_name: ' Use 1–64 lowercase letters, digits and single hyphens for the name.',
  skill_limit: ' Delete a skill before creating another.',
  skill_version_limit: ' Save this text as a new skill.',
}
const hinted = (error: unknown) => new Error(`${(error as Error).message}${HINTS[code(error) ?? ''] ?? ''}`)

const published = async (rest: Rest) =>
  list(await rest.get('/v1/profile/items'), 'items')
    .filter((o) => o.kind === 'setup' && str(o.slug))
    .map((o) => ({ slug: str(o.slug), handle: str(o.handle), unlisted: o.visibility === 'unlisted' }))

/** Gateway takes one line of 1 to 200 characters (catalog/check.rs), so a longer description is cut. */
const summaryOf = (description: string, name: string) => [...description.replace(/\s+/g, ' ').trim()].slice(0, 200).join('').trim() || name

async function publish(rest: Rest, item: { slug: string; title: string; summary: string; manifest: object }) {
  try {
    const answer = obj(await rest.post('/v1/profile/items', { kind: 'setup', visibility: 'public', ...item }))
    return { handle: str(answer.handle), slug: str(answer.slug) }
  } catch (error) {
    if (status(error) === 409) throw new Error('You already published something with this name.', { cause: error })
    if (code(error) === 'person_required') throw new Error('Sign in with your own account to publish.', { cause: error })
    throw error
  }
}

export default defineRest<'catalog'>({
  'catalog.mine': async (_p, rest) => list(await rest.get('/v1/skills'), 'skills').map(mine),
  'catalog.library': async (_p, rest) => {
    try {
      return list(await rest.get('/v1/skill-library'), 'skills').map((o) => ({ ...mine(o), scope: str(o.scope), teamId: str(o.teamId), approvedAt: str(o.approvedAt) }))
    } catch (error) {
      if (status(error) === 404) return null
      throw error
    }
  },
  'catalog.skill': async ({ id }, rest) => {
    const detail = obj(await rest.get(skill(id)))
    const files = list(detail.versions)
      .map((v) => ({ version: num(v.version) ?? 0, createdAt: str(v.createdAt), bytes: num(v.bytes) ?? 0, sha256: str(v.contentSha256) }))
      .filter((v) => v.version > 0)
      .sort((a, b) => b.version - a.version)
    const versions = files.map((v) => v.version)
    return { ...mine(detail), version: versions[0] ?? mine(detail).version, versions, files }
  },
  'catalog.skillFile': async ({ id, version }, rest) => ({ content: str(obj(await rest.get(`${skill(id)}/versions/${version}`)).content) }),
  'catalog.save': async ({ content, id, base }, rest) => {
    try {
      await (id ? rest.post(`${skill(id)}/versions`, { content, baseVersion: base }) : rest.post('/v1/skills', { content }))
    } catch (error) {
      throw hinted(error)
    }
  },
  'catalog.remove': async ({ id }, rest) => {
    try {
      await rest.delete(skill(id))
    } catch (error) {
      throw new Error("Nexus didn't confirm that it was deleted. Refresh before you try again.", { cause: error })
    }
  },
  'catalog.requestPromotion': async ({ id, version, team, note }, rest) => {
    try {
      await rest.post(`${skill(id)}/versions/${version}/promotions`, { ...(team ? { scope: 'team', team } : { scope: 'org' }), ...(note && { note }) })
      return { existing: '' }
    } catch (error) {
      const existing = code(error) === 'promotion_exists' ? str(obj(obj(obj((error as GatewayError).body).error).details).promotionId || obj(obj((error as GatewayError).body).details).promotionId) : ''
      if (existing) return { existing }
      throw error
    }
  },
  'catalog.promotions': async ({ mine: own, state, cursor }, rest) => {
    const answer = obj(await rest.get(`/v1/skill-promotions${query({ limit: 50, mine: own || undefined, state: state === 'all' ? undefined : state, cursor })}`))
    return { promotions: list(answer.promotions).map(promotion), next: str(answer.nextCursor) }
  },
  'catalog.promotion': async ({ id }, rest) => {
    const answer = obj(await rest.get(`/v1/skill-promotions/${seg(id)}`))
    const previous = obj(answer.previous)
    return { ...promotion(answer), content: str(answer.content), previous: previous.content === undefined ? null : { libraryVersion: num(previous.libraryVersion) ?? 0, content: str(previous.content) } }
  },
  'catalog.published': async (_p, rest) => published(rest),
  'catalog.decide': async ({ id, action, reason }, rest) => {
    const path = `/v1/skill-promotions/${seg(id)}`
    const why = action === 'approve' ? undefined : reason?.trim() || undefined
    if (action === 'approve' || action === 'refuse') await rest.post(`${path}/decision`, { decision: action === 'approve' ? 'approved' : 'refused', ...(why && { reason: why }) })
    else await rest.post(`${path}/withdraw`, { ...(action === 'withdrawAll' && { allVersions: true }), ...(why && { reason: why }) })
  },
  'catalog.publish': async ({ id, name, description, version, details }, rest) => {
    const manifest = { skills: [{ id, version }] }
    if (!details) return publish(rest, { slug: name, title: name, summary: summaryOf(description, name), manifest })
    const { slug, title, summary, visibility, update } = details
    const body = { title, summary, visibility, manifest }
    const result = obj(update ? await rest.patch(`/v1/profile/items/${seg(slug)}`, body) : await rest.post('/v1/profile/items', { kind: 'setup', slug, ...body }))
    if (str(result.slug) !== slug) throw new Error('Refresh to check what was published.')
    return { handle: str(result.handle), slug }
  },
  'catalog.publishSetup': async ({ skills, servers }, rest) => {
    const mcpServers = servers.map((one) => {
      // The page left these out already. Nothing goes out on its word alone.
      const shared = shareable(one)
      if ('why' in shared) throw new Error(`${one.name} can't be published: ${shared.why}.`)
      const { name, runs, secrets = [] } = shared.server
      const env = secrets.map((secret) => secret.name)
      return { name, ...(runs.kind === 'url' ? { transport: 'http', url: runs.url } : { transport: 'stdio', command: runs.command, args: runs.args ?? [] }), env }
    })
    return publish(rest, { slug: 'my-setup', title: 'My setup', summary: setupSummary(skills.length, servers.length), manifest: { skills, mcpServers, rules: [] } })
  },
  'catalog.refusedKinds': async (_p, rest) =>
    rest.get('/v1/catalog?kind=mcp&limit=1').then(
      () => [],
      (error) => (status(error) === 400 ? ['mcp'] : []),
    ),
  // The showcase is dropped without a word when a Gateway has it off.
  'catalog.picks': async (_p, rest) => cards(await rest.get('/v1/showcase').catch(() => null)),
  'catalog.browse': async ({ sort, kind, q, cursor }, rest) => {
    try {
      const answer = await rest.get(`/v1/catalog${query({ sort, kind, q: q?.slice(0, 100), limit: 24, cursor })}`)
      return { items: cards(answer), next: str(obj(answer).nextCursor), refused: false }
    } catch (error) {
      if (kind && status(error) === 400) return { items: [], next: '', refused: true }
      throw browsing(error)
    }
  },
  'catalog.installed': async (_, rest) => {
    const data = obj(await rest.get('/v1/profile/installs').catch(nullIfMissing))
    if (!Array.isArray(data.items)) return null
    return list(data.items).flatMap((one) => {
      const handle = str(one.handle)
      const slug = str(one.slug)
      const version = num(one.version)
      const latest = num(one.latestVersion)
      if (![handle, slug].every((part) => /^[a-z0-9][a-z0-9-]*$/.test(part)) || !version) return []
      const update = one.updateAvailable === true && latest !== undefined && latest > version
      return [{ handle, slug, title: str(one.title) || slug, version, latest, update }]
    }).sort((a, b) => Number(b.update) - Number(a.update))
  },
  'catalog.uninstall': async ({ handle, slug }, rest) => { await rest.delete(itemPath(handle, slug)) },
  'catalog.preview': async ({ handle, slug }, rest) => {
    const answer = await rest.get(itemPath(handle, slug)).catch((error) => {
      throw installing(error)
    })
    return install(obj(answer), handle, slug)
  },
  'catalog.install': async ({ item, referrer }, rest) => {
    let receipt: Obj
    try {
      receipt = obj(await rest.post(itemPath(item.handle, item.slug), { revision: item.revision, ...(referrer && { ref: referrer }) }, { 'idempotency-key': crypto.randomUUID() }))
    } catch (error) {
      if ((status(error) === 409 && code(error) === 'catalog_revision_stale') || (status(error) === 428 && code(error) === 'catalog_revision_required')) return { renew: true }
      throw installing(error)
    }
    const same = typeof receipt.first === 'boolean' && receipt.handle === item.handle && receipt.slug === item.slug && receipt.version === item.version && receipt.contentHash === item.contentHash && receipt.revision === item.revision
    if (!same) throw new Error("What was installed doesn't match what you reviewed. Open the link again.")
    return { renew: false }
  },
  // Content-addressed and immutable: the caller keeps it by its hash. Anything but a PNG is no image of a theme.
  'catalog.asset': async ({ hash }, rest) => {
    if (!/^[0-9a-f]{64}$/.test(hash)) return null
    try {
      const { data, headers } = await rest.file(`/v1/catalog/assets/${hash}`, ASSET_TIME)
      return headers.get('content-type')?.split(';')[0]?.trim() === 'image/png' ? `data:image/png;base64,${data}` : null
    } catch (error) {
      if (status(error) === 404 || status(error) === 403) return null
      throw error
    }
  },
})
