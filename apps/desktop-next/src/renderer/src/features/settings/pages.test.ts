import { beforeAll, describe, expect, it, vi } from 'vitest'
import type { Access } from '@/models/access'
import { type SettingsSection, settingsSections } from '@/models/registry'
import { addressesOf, ALSO } from './find'
import { isWide, layout, search } from './pages'
import { ROWS } from './rows'
import type { Schedule } from '@shared/nexus-kit/protocol/types'
import { useSchedules } from '@/models/schedules'
import { queryClient } from '@/services/query'

// As in the app: the register files load first, and the platform is there after them.
const app = vi.hoisted(() => ({ started: false }))
vi.mock('@/services/platform', async (real) => ({
  ...(await real<object>()),
  platform: () => {
    if (!app.started) throw new Error('The platform has not started')
    return { os: 'linux', has: { localEngine: true, desktop: true, glass: true } }
  },
}))

const can = ['org.billing', 'referrals.read', 'provider_keys.manage', 'policy.manage', 'chat_apps.manage', 'spend.read_all', 'artifacts.manage_external']
const access = (more: Partial<Access> = {}, permissions = can): Access => ({ signedIn: true, known: true, personal: false, role: 'owner', org: 'o', orgName: 'Acme', orgSlug: 'acme', userId: 'u', features: {}, teams: [], can: (one) => permissions.includes(one), ...more })
/** Each row of a list, with its tabs, `>` what opens from its page, and `↗` a page of the website. */
const list = (who: Access, scope: 'you' | 'org') =>
  layout(settingsSections.all(), who)
    .filter(({ row }) => row.scope === scope)
    .map(({ row, label, pages, under, web }) => [
      row.group ? `${row.group}: ${label}` : label,
      ...(pages.length > 1 ? pages.map((one) => one.label) : []),
      ...under.map((one) => `> ${one.label}`),
      ...web.filter((one) => one.listed !== false).map((one) => `↗ ${one.label}`),
    ])

/** Each page before the settings were made new on 24 December 2026, with the rows a link could name. */
const BEFORE: Record<string, string[]> = {
  account: ['organization', 'gateway', 'sign-in-methods'],
  agents: [],
  'api-keys': ['new-key', 'apps'],
  appearance: ['theme', 'transparency', 'text-size', 'width', 'replies', 'pin-prompt', 'motion', 'team', 'show-online'],
  assistant: [],
  audit: [],
  billing: ['buy', 'auto-top-up', 'after', 'receipts', 'code'],
  'bring-setup': [],
  catalog: [],
  'cloud-machines': [],
  computer: ['updates', 'update-channel', 'login', 'hidden', 'shortcut', 'keep-agents', 'follow-edits', 'servers', 'websites', 'links', 'files'],
  connections: [],
  'connector-rules': ['rules', 'slack'],
  'design-systems': [],
  // Its row `gateways` is the page's first card, and still marked so.
  gateways: [],
  general: ['sharing', 'pages', 'retention', 'personal-plans', 'review'],
  history: [],
  hooks: [],
  instructions: [],
  'keep-awake': ['awake', 'display', 'sleep', 'keeps', 'holds'],
  mcp: ['servers'],
  members: ['invite', 'domains'],
  'model-policy': ['rules', 'default-model', 'test'],
  models: [],
  notifications: ['matrix', 'computer', 'month-report', 'pause'],
  privacy: ['history', 'outside-access'],
  projects: ['worktrees', 'cleanup', 'branch-names'],
  providers: [],
  repositories: [],
  servers: [],
  shortcuts: [],
  'skill-library': [],
  'skill-requests': [],
  skills: [],
  teams: ['teams'],
  usage: [],
}

beforeAll(async () => {
  // Every feature that has a page of settings adds it by itself.
  await Promise.all(Object.values(import.meta.glob(['../*/register.ts', '../*/settingsPages.ts'])).map((load) => load()))
  app.started = true
}, 60_000)

describe("the settings' list", () => {
  it('is by what a person wants to do, theirs and the organization apart', () => {
    expect(list(access(), 'you')).toEqual([
      ['Account', '> Public profile', '> Referrals'],
      ['Appearance'],
      ['Notifications'],
      ['Voice'],
      ['Shortcuts'],
      ['Agents: Agents and plans', '> Subsessions'],
      ['Agents: Instructions'],
      ['Agents: Approvals and memory', 'Permissions', 'Memory', 'Personality', 'Shared memory'],
      ['Tools: Connectors'],
      ['Tools: MCP servers'],
      ['Tools: Skills', '> Browse', '> Import settings', '> Installed'],
      ['Environments: Projects'],
      ['Environments: Schedules'],
      ['Environments: This computer'],
      ['Environments: Remote control'],
      ['Environments: Cloud machines'],
      ['Privacy'],
      ['Advanced', '> Hooks', '> Nexus server', '> Servers', '> History', '> API keys', '> Developer apps'],
      ['About and updates'],
    ])
    expect(list(access(), 'org')).toEqual([
      ['Overview'],
      ['General', 'General', 'External shares'],
      ['People', 'Members', 'Teams'],
      ['Usage and billing', 'Usage', 'Calls', 'Coding agents', 'Cloud', 'Budgets', 'Billing'],
      ['Policies: Models', 'Model policy', 'Provider keys', 'Catalog', 'Provider prices'],
      ['Policies: Bots and meetings'],
      ['Policies: Connectors'],
      ['Policies: Cloud machines'],
      ['Resources: Skills', 'Library', 'Requests'],
      ['Resources: Repositories'],
      ['Resources: Design systems'],
      ['Audit log'],
    ])
  })
  it('leaves out what is not for this person', () => {
    const rows = (who: Access) => [...list(who, 'you'), ...list(who, 'org')].flat()
    expect(rows(access({ personal: true }))).not.toContain('People')
    // Alone, both lists are one: no two rows have one name.
    const alone = layout(settingsSections.all(), access({ personal: true })).map((one) => one.label)
    expect(new Set(alone).size).toBe(alone.length)
    const member = rows(access({}, []))
    for (const one of ['Overview', 'External shares', 'Policies: Connectors', 'Calls', 'Budgets', '> Referrals']) expect(member, one).not.toContain(one)
    // Their seat, the free period and whom to ask are there.
    expect(member).toContain('Billing')
    // Without an account nothing of the website is offered.
    expect(rows(access({ signedIn: false }, [])).filter((one) => one.startsWith('↗'))).toEqual([])
  })
  it('gives each section a row that exists', () => {
    const rows = new Set(ROWS.map((one) => one.id))
    for (const one of settingsSections.all()) expect(rows, one.id).toContain(one.row)
  })
  it('takes each address there was to its setting', () => {
    for (const [page, rows] of Object.entries(BEFORE)) {
      for (const row of [undefined, ...rows]) {
        const to = addressesOf(page, row)[0]!
        const section = settingsSections.get(to.section)
        expect(section, `${page} ${row}`).toBeDefined()
        if (row) expect(section!.rows?.map((one) => one.anchor), `${page} ${row}`).toContain(to.row)
      }
    }
    // An old name goes to a page there is, and never stands in the way of one.
    for (const [name, id] of Object.entries(ALSO)) {
      expect(settingsSections.get(addressesOf(name)[0]!.section), `${name} → ${id}`).toBeDefined()
      expect(settingsSections.get(name), name).toBeUndefined()
    }
  })
  it('keeps one width across the tabs of a page', () => {
    const section = (id: string, extra: Partial<SettingsSection> = {}) => ({ id, label: id, row: 'people', component: () => null, ...extra }) as SettingsSection
    const narrow = section('narrow')
    const wide = section('wide', { wide: true })
    const under = section('under', { under: 'More' })
    const wideUnder = section('wide-under', { under: 'More', wide: true })
    const place = { row: ROWS.find((one) => one.id === 'people')!, label: 'People', pages: [narrow, wide], under: [under, wideUnder], web: [] }
    for (const open of place.pages) expect(isWide(place, open)).toBe(true)
    expect(isWide({ ...place, pages: [narrow] }, narrow)).toBe(false)
    expect(isWide(place, under)).toBe(false)
    expect(isWide(place, wideUnder)).toBe(true)
    expect(isWide(undefined, wide)).toBe(false)
    for (const row of ['models', 'people', 'usage']) {
      const one = layout(settingsSections.all(), access()).find((place) => place.row.id === row)!
      for (const tab of one.pages) expect(isWide(one, tab), `${row}: ${tab.id}`).toBe(true)
    }
  })
  it('takes a page width only from the tabs this role sees', () => {
    const section = (id: string, extra: Partial<SettingsSection> = {}) => ({ id, label: id, row: 'people', component: () => null, ...extra }) as SettingsSection
    const narrow = section('narrow')
    const adminWide = section('admin-wide', { wide: true, visible: (who) => who.can('org.billing') })
    const member = access({}, [])
    const owner = access()
    const at = (who: Access) => layout([narrow, adminWide], who).find((place) => place.row.id === 'people')!
    expect(at(member).pages.map(({ id }) => id)).toEqual(['narrow'])
    expect(isWide(at(member), narrow)).toBe(false)
    expect(isWide(at(owner), narrow)).toBe(true)
    expect(isWide(at(owner), adminWide)).toBe(true)
  })
  it('keeps a page width when search opens one of its tabs', () => {
    const who = access()
    const places = layout(settingsSections.all(), who)
    for (const [query, section] of [['budget', 'usage-limits'], ['default model', 'model-policy'], ['groups department lead', 'teams']] as const) {
      const hit = search(places, who, query)[0]!
      expect(hit.to, query).toMatchObject({ section })
      const open = settingsSections.get(section)!
      expect('section' in hit.to && isWide(places.find((place) => place.row.id === open.row), open), `${query}: ${section}`).toBe(true)
    }
  })
  it('finds a page by the name it had', () => {
    const who = access()
    const places = layout(settingsSections.all(), who)
    const OLD = {
      Preferences: 'Appearance',
      Connection: 'Nexus server',
      App: 'This computer',
      'Keep awake': 'Keep this computer awake',
      Integrations: 'Connectors',
      Developer: 'Developer apps',
      'Model access': 'Models',
      Policy: 'Models',
      'Cloud policy': 'Cloud machines',
      Installed: 'Installed',
      Referrals: 'Referrals',
      Nexus: 'Approvals and memory',
      Design: 'Design systems',
      Devices: 'Trusted devices',
      Slack: 'Slack',
      'Global shortcut': 'Global shortcut',
      Budgets: 'Budgets',
    }
    for (const [name, now] of Object.entries(OLD)) expect(search(places, who, name).map((one) => one.label), name).toContain(now)
  })
})

/** What people type, and where it has to take them: the first line of the list. */
const WANTED: [string, string][] = [
  ['claude', 'agents:plan-claude'],
  ['connect claude', 'agents:plan-claude'],
  ['connect my claude account', 'agents:plan-claude'],
  ['sign in to claude', 'agents:plan-claude'],
  ['anthropic subscription', 'agents:plan-claude'],
  ['claud', 'agents:plan-claude'],
  ['cluade', 'agents:plan-claude'],
  ['chatgpt', 'agents:plan-codex'],
  ['codex login', 'agents:plan-codex'],
  ['openai plan', 'agents:plan-codex'],
  ['subscription', 'agents:plan-claude'],
  ['who pays', 'agents:plans'],
  ['dark mode', 'appearance:theme'],
  ['how do i turn on dark mode', 'appearance:theme'],
  ['theme', 'appearance:theme'],
  ['colours', 'appearance:theme'],
  ['font size', 'appearance:text-size'],
  ['bigger text', 'appearance:text-size'],
  ['zoom', 'appearance:text-size'],
  ['blur', 'appearance:transparency'],
  ['animations', 'appearance:motion'],
  ['channels sound', 'appearance:sounds'],
  ['notifications', 'notifications'],
  ['notfications', 'notifications'],
  ['mute', 'notifications:pause'],
  ['email', 'notifications:matrix'],
  ['do not disturb', 'notifications:pause'],
  ['microphone', 'voice'],
  ['hotkeys', 'shortcuts'],
  ['keyboard shortcuts', 'shortcuts'],
  ['log out', 'account'],
  ['sign out', 'account'],
  ['switch organization', 'account:organization'],
  ['google login', 'account:sign-in-methods'],
  ['claude.md', 'instructions'],
  ['system prompt', 'instructions'],
  ['memory', 'memory'],
  ['forget', 'memory:notes'],
  ['import from chatgpt', 'memory:import'],
  ['what nexus knows about me', 'memory:notes'],
  ['shared memory', 'shared-memory'],
  ['notes agents share', 'shared-memory:shared-notes'],
  ['export shared notes', 'shared-memory:exchange'],
  ['pause nexus', 'assistant:pause'],
  ['stop asking', 'assistant:learned'],
  ['purchase limit', 'assistant:spend'],
  ['1password', 'assistant:vault'],
  ['approvals', 'assistant:approvals'],
  ['permissions', 'assistant'],
  ['github', 'connections:github'],
  ['mcp', 'mcp'],
  ['add mcp server', 'mcp:servers'],
  ['branch prefix', 'projects:branch-names'],
  ['worktree folder', 'projects:worktrees'],
  ['delete old worktrees', 'projects:cleanup'],
  ['setup script', 'projects:projects'],
  ['review folder', 'projects:reviews'],
  ['where are worktrees', 'projects:worktrees'],
  ['subagents', 'subsessions'],
  ['subsessions', 'subsessions'],
  ['stop agents starting subagents', 'subsessions:allow'],
  ['hand off', 'subsessions:start'],
  ['location of subsessions', 'subsessions:location'],
  ['which agents may be started', 'subsessions:allowed-agents'],
  ['wake up', 'subsessions:wake-ups'],
  ['background commands', 'subsessions:wake-ups'],
  ['codex conversations', 'privacy:history'],
  ['crash reports', 'privacy:error-reports'],
  ['run a command after a turn', 'hooks'],
  ['update', 'about:updates'],
  ['software update', 'about:updates'],
  ['version', 'about:updates'],
  ['about', 'about'],
  ['beta', 'about:update-channel'],
  ['start at login', 'computer:login'],
  ['vim', 'computer:vim'],
  ['clear cookies', 'computer:websites'],
  ['keep awake', 'computer:awake'],
  ['cloud sleep', 'cloud-machines:sleep'],
  ['rename nexus', 'personality:name'],
  ['tone', 'personality:tone'],
  ['emoji', 'personality:emoji'],
  ['where nexus runs', 'assistant:runs-on'],
  ['meetings', 'assistant:meetings'],
  ['network rules', 'cloud-policy:network'],
  ['allowed hosts', 'cloud-policy:network'],
  ['firewall', 'cloud-policy:network'],
  ['where machines run', 'cloud-policy:placement'],
  ['sleep after the agent stops', 'cloud-policy:idle'],
  ['api key', 'api-keys'],
  ['create api key', 'api-keys:new-key'],
  ['ssh', 'servers'],
  ['hooks', 'hooks'],
  ['invite', 'members:invite'],
  ['add teammate', 'members:invite'],
  ['credit card', 'billing:payment'],
  ['buy credits', 'billing:buy'],
  ['invoice', 'billing:receipts'],
  ['promo code', 'billing:code'],
  ['budget', 'usage-limits'],
  ['spending', 'usage'],
  ['default model', 'model-policy:default-model'],
  ['block a model', 'model-policy:rules'],
  ['gemini key', 'providers'],
  ['provider prices', 'model-providers'],
  ['web search', 'general:web-search'],
  ['public links', 'general:sharing'],
  ['external shares', 'external-shares'],
  ['reported artifacts', 'external-shares'],
  ['logo', 'general:identity'],
  ['audit', 'audit'],
  ['notion', 'connections:notion'],
  ['connect gmail', 'connections:gmail'],
  ['new session shortcut', 'shortcuts:session.new'],
  ['referral', 'referrals'],
  ['schedule', 'schedules'],
  ['cron', 'schedules'],
  ['automation', 'schedules'],
  ['run every morning', 'schedules'],
  ['nightly checks', 'schedules:sch_checks'],
]

describe('the search', () => {
  const first = (query: string, who = access()) => search(layout(settingsSections.all(), who), who, query)
  it('finds both provider tabs by the shared search word', () => {
    expect(first('providers').map(({ key }) => key)).toEqual(expect.arrayContaining(['providers', 'model-providers']))
  })
  it('takes what people type to its setting', () => {
    queryClient.setQueryData(['connections', 'catalog'], ['GitHub', 'Notion', 'Gmail', 'Slack'].map((name) => ({ id: name.toLowerCase(), name, purpose: '' })))
    useSchedules.setState({ list: [{ id: 'sch_checks', title: 'Nightly checks' } as Schedule] })
    const wrong = WANTED.flatMap(([query, to]) => {
      const keys = first(query).map(({ key }) => key.split(':').slice(0, 2).join(':'))
      return keys[0] === to ? [] : [`${query}: ${to}, not ${keys.slice(0, 4).join(' | ')}`]
    })
    expect(wrong).toEqual([])
  })
  it('finds what agents may do in the app only on a Gateway that relays it', () => {
    const top = (who: Access) => first('what bots may do in the app', who).map(({ key }) => key.split(':').slice(0, 2).join(':'))[0]
    expect(top(access({ features: { actionRelay: true } }))).toBe('agent-actions:bots')
    expect(top(access())).not.toBe('agent-actions:bots')
  })
  it('finds the own cloud only for who may change it, on a Gateway that offers one', () => {
    const daytona = () => first('daytona').map(({ key }) => key.split(':').slice(0, 2).join(':'))[0]
    queryClient.setQueryData(['ownClouds', 'org', 'boat'], null)
    queryClient.setQueryData(['ownClouds', 'org', 'daytona'], { connected: false, image: '', region: '' })
    queryClient.setQueryData(['ownClouds', 'me', 'boat'], null)
    queryClient.setQueryData(['ownClouds', 'me', 'daytona'], null)
    queryClient.setQueryData(['me'], { permissions: ['org.settings'] })
    expect(daytona()).toBe('cloud-policy:own-cloud')
    queryClient.setQueryData(['me'], { permissions: [] })
    expect(daytona()).toBeUndefined()
    queryClient.setQueryData(['me'], { permissions: ['org.settings'] })
    queryClient.setQueryData(['ownClouds', 'org', 'daytona'], null)
    expect(daytona()).toBeUndefined()
    // The person's own cloud is on their own page, whatever they may change in the organization.
    queryClient.setQueryData(['me'], { permissions: [] })
    queryClient.setQueryData(['ownClouds', 'me', 'daytona'], { connected: false, image: '', region: '' })
    expect(daytona()).toBe('cloud-machines:own-cloud')
    queryClient.removeQueries({ queryKey: ['ownClouds'] })
    queryClient.removeQueries({ queryKey: ['me'] })
  })
  it('finds the hosted apps only where the organization has them', () => {
    const hosted = (apps: boolean) => first('hosted apps', access({ features: { apps } }))[0]?.key.split(':')[0]
    expect(hosted(true)).toBe('apps')
    expect(hosted(false)).not.toBe('apps')
  })
  it('narrows by the page, and says nothing for nonsense', () => {
    expect(first('claude billing')[0]?.where).toBe('You › Agents and plans')
    expect(first('xqzzy')).toEqual([])
  })
  it('stays out of the way in the search of the whole app', () => {
    const everywhere = (query: string) => search(layout(settingsSections.all(), access()), access(), query, true).map(({ label }) => label)
    for (const words of ['END-37.', 'END', 'ACME-12', 'where is the redirect decided', 'the header is right', 'bakery menu', 'make the images smaller for the footer']) expect(everywhere(words), words).toEqual([])
    // What names a setting is still found, also with a typo.
    expect(everywhere('dark theme')[0]).toBe(first('dark theme')[0]?.label)
    expect(everywhere('notificatons')[0]).toBe('Notifications')
  })
  it('names only rows that a page has', async () => {
    const pages = await Promise.all(Object.values(import.meta.glob<string>(['../*/*.tsx', '!../*/*.test.tsx'], { query: '?raw', import: 'default' })).map((load) => load()))
    const source = pages.join('\n')
    // These pages draw their rows from a list.
    const lists = ['assistant', 'billing']
    for (const one of settingsSections.all().filter(({ id }) => !lists.includes(id)))
      for (const { anchor } of one.rows ?? []) expect(source.includes(`anchor="${anchor}"`) || (anchor.startsWith('plan-') && source.includes('data-anchor={`plan-')), `${one.id}:${anchor}`).toBe(true)
  }, 60_000)
})
