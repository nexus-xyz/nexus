import { part, Refused, type Routes } from '../routes'
import { accounts, browser } from './connections'

const company = () => ({ public: false, shown: false, title: 'Tools for the team', links: [], showMembers: true, showActivity: true, membersCap: 'any' })

const settings = () => ({
  chatRetentionDays: 90,
  hiddenMobilePlaces: [] as string[],
  defaults: { chatRetentionDays: 365, cloudIdleMinutes: 5 },
  agentSubscriptions: true,
  multiplayerSessions: true,
  sessionContent: 'user',
  webSessionViewer: true,
  cloudHistory: true,
  cloudIdleMinutes: 5 as number | null,
  cloudEgress: null as unknown,
  requireDeviceApprovals: false,
  'webSearch.engine': 'borrowed',
  'webSearch.model': null,
  'webSearch.domains': { allow: [], deny: [] },
  'webSearch.requireZdr': false,
  'artifacts.external': 'public',
  'artifacts.external.who': 'everyone',
  'artifacts.external.code': false,
  'artifacts.external.continue': true,
  'artifacts.external.domains': { allow: [], deny: [] },
  'artifacts.external.expiry': { maxDays: 30, required: false },
  'artifacts.pages': true,
  'artifacts.pages.public': false,
  'artifacts.pages.queries': false,
})
const oneOf = (...words: string[]) => (value: unknown) => words.includes(value as string)
const flag = (value: unknown) => typeof value === 'boolean'
const days = (value: unknown) => Number.isInteger(value) && (value as number) >= 1 && (value as number) <= 3650
const domainRule = (value: unknown) =>
  Object.entries(value as object).every(([key, list]) => (key === 'allow' || key === 'deny') && Array.isArray(list) && list.every((domain) => /^(\*\.|@)?[a-z0-9-]+(\.[a-z0-9-]+)+$/i.test(domain as string)))
/** What Gateway takes for each setting; any other name or value is refused. `null` resets one. */
const SETTINGS: Record<string, (value: unknown) => boolean> = {
  chatRetentionDays: days,
  hiddenMobilePlaces: (value) => Array.isArray(value) && value.every((place) => ['assistant', 'artifacts', 'customize'].includes(place as string)),
  agentSubscriptions: flag,
  cloudIdleMinutes: (value) => Number.isInteger(value) && (value as number) >= 5 && (value as number) <= 240,
  cloudEgress: (value) => {
    const { mode, hosts } = value as { mode?: unknown; hosts?: unknown }
    return (mode === 'open' || mode === 'allow') && Array.isArray(hosts) && hosts.every((host) => /^(\*\.)?[a-z0-9-]+(\.[a-z0-9-]+)+$/i.test(host as string))
  },
  requireDeviceApprovals: flag,
  'webSearch.engine': oneOf('off', 'borrowed'),
  'webSearch.model': (value) => typeof value === 'string',
  'webSearch.domains': domainRule,
  'webSearch.requireZdr': flag,
  incognito: oneOf('allowed', 'required', 'off'),
  'artifacts.external': oneOf('off', 'named', 'public'),
  'artifacts.external.who': oneOf('everyone', 'admins'),
  'artifacts.external.code': flag,
  'artifacts.external.continue': flag,
  'artifacts.external.domains': domainRule,
  'artifacts.external.expiry': (value) => {
    const { maxDays, required, ...other } = value as { maxDays?: unknown; required?: unknown }
    return !Object.keys(other).length && (maxDays === null || maxDays === undefined || days(maxDays)) && typeof required === 'boolean'
  },
  'artifacts.pages': flag,
  'artifacts.pages.public': flag,
  'artifacts.pages.queries': flag,
  sessionContent: oneOf('never', 'user', 'user_and_org'),
  multiplayerSessions: flag,
  webSessionViewer: flag,
  cloudHistory: flag,
}
const placement = () => ({ placement: 'nexus_and_own', defaultProvider: 'nexus', personalRunners: false })
const providers = () => [{ id: 'rpv_acme', name: 'Acme GCP', features: [], createdAt: '2026-11-03T09:00:00Z' }]
/** `picked`: the app is on their GitHub account, with repositories. */
const github = () => ({ picked: true, connects: false, approve: false })
const review = () => ({ level: 'request_changes', default: true })
const systems = () => [
  { id: 'ds_nexus', name: 'Nexus', builtIn: true, isDefault: true, variableCount: 84, componentCount: 12 },
  { id: 'ds_acme', name: 'Acme site', builtIn: false, isDefault: false, variableCount: 13, componentCount: 4 },
]

function pickRepositories(world: Parameters<typeof part>[0]) {
  const now = part(world, 'github', github)
  now.picked = true
  if (now.connects) part(world, 'connections', accounts).push({ connector: 'github', ...part(world, 'browser', browser), scope: 'user', status: 'active' })
}

export default {
  'GET /v1/orgs/page': ({ world }) => part(world, 'company', company),
  'PATCH /v1/orgs/page': ({ world, body }) => {
    const page = Object.assign(part(world, 'company', company), body)
    return Object.assign(page, { shown: page.public })
  },
  'GET /v1/orgs/settings': ({ world }) => part(world, 'orgSettings', () => ({ ...settings(), ...(world.incognito && { incognito: 'allowed' }) })),
  'PUT /v1/orgs/settings': ({ world, body }) => {
    const input = body as Record<string, unknown>
    for (const [name, value] of Object.entries(input)) {
      const takes = SETTINGS[name]
      if (!takes) throw new Refused(400, 'invalid_request_error', `unknown setting: ${name}`)
      if (value !== null && !takes(value)) throw new Refused(400, 'invalid_request_error', `${name} does not take ${JSON.stringify(value)}`)
    }
    return Object.assign(part(world, 'orgSettings', settings), input)
  },
  'GET /v1/cloud/placement': ({ world }) => part(world, 'placement', placement),
  'PUT /v1/cloud/placement': ({ world, body }) => Object.assign(part(world, 'placement', placement), body),
  'GET /v1/cloud/providers': ({ world }) => ({ providers: part(world, 'providers', providers) }),
  'GET /v1/policies/review-events': ({ world }) => part(world, 'review', review),
  'PUT /v1/policies/review-events': ({ world, body }) => {
    const { level } = body as { level?: string }
    if (!['comment', 'request_changes', 'full'].includes(level ?? '')) throw new Refused(400, 'invalid_request', 'level is comment, request_changes or full.')
    return Object.assign(part(world, 'review', review), { level, default: false })
  },
  'GET /v1/github/app': () => ({ configured: true, installUrl: 'https://github.example/apps/nexus' }),
  // One trip that also brings the person's own account.
  'POST /v1/github/installations/start': ({ world, body }) => {
    if ((body as { return?: string }).return !== 'app') throw new Refused(400, 'invalid_request_error', 'return is web or app')
    const now = part(world, 'github', github)
    now.connects = true
    if (now.approve) setTimeout(() => pickRepositories(world), world.approves)
    return { installUrl: 'https://github.example/apps/nexus?state=one-trip', connectsAccount: true }
  },
  // Where a check says that the person picked them on GitHub.
  'POST /test/github': ({ world }) => pickRepositories(world),
  'GET /v1/github/repositories': ({ world }) => ({ repositories: !part(world, 'github', github).picked ? [] : [{ id: '77:9001', fullName: 'acme/website', defaultBranch: 'main', private: true, account: 'acme', url: 'https://github.example/acme/website', linkedAt: '2026-11-03T09:00:00Z' }, { id: '77:9002', fullName: 'acme/docs', defaultBranch: 'main', private: false, account: 'acme', url: 'https://github.example/acme/docs' }, { id: '77:9003', fullName: 'acme/api', defaultBranch: 'main', private: true, account: 'acme', url: 'https://github.example/acme/api' }, { id: '77:9004', fullName: 'acme/unlinked', defaultBranch: 'main', private: true, account: 'acme', url: 'https://github.example/acme/unlinked' }, ...(world.linked ?? []).map((fullName, at) => ({ id: `77:${9100 + at}`, fullName, defaultBranch: 'main', private: true, account: 'acme', url: `https://github.example/${fullName}` }))] }),
  'GET /v1/design-systems': ({ world }) => ({ designSystems: part(world, 'designSystems', systems) }),
  'GET /v1/design-systems/:id': ({ world, params }) => {
    const found = part(world, 'designSystems', systems).find((one) => one.id === params.id)
    if (!found) throw new Refused(404, 'not_found', 'No such design system.')
    const color = (name: string, light: string, dark: string) => [{ name, value: light, selector: ':root', kind: 'color' }, { name, value: dark, selector: '[data-theme="dark"]', kind: 'color' }]
    return {
      ...found,
      css: '',
      variables: [
        ...color('--acme-page', '#ffffff', '#101418'),
        ...color('--acme-ink', '#17212b', '#eef2f5'),
        ...color('--acme-brand', '#e4572e', '#ff7a52'),
        ...color('--acme-sea', '#1b7f79', '#41b3a9'),
        { name: '--acme-link', value: 'var(--acme-sea)', selector: ':root', kind: 'color' },
        { name: '--acme-gap', value: '12px', selector: ':root', kind: 'length' },
        { name: '--acme-radius', value: '8px', selector: ':root', kind: 'length' },
        { name: '--acme-font', value: 'Inter, sans-serif', selector: ':root', kind: 'font' },
        { name: '--acme-shadow', value: '0 1px 2px rgb(0 0 0 / 0.1)', selector: ':root', kind: 'other' },
      ],
      notes: '# Acme site\n\nOne orange button on each page. Everything else is quiet.',
      components: ['Button', 'Card', 'Field', 'Menu'],
    }
  },
  'POST /v1/design-systems/:id/default': ({ world, params }) => {
    for (const one of part(world, 'designSystems', systems)) one.isDefault = one.id === params.id
  },
} satisfies Routes
