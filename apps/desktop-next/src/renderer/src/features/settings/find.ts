// How a setting is found: by words with or without accents, and by the names and addresses it had before.

/** Without case or accents, so that `revision` finds `Revisión`. */
export const fold = (text: string) => text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase()

/** Names that pages had, here and in the desktop app. */
export const ALSO: Record<string, string> = {
  preferences: 'appearance',
  'this-computer': 'computer',
  app: 'computer',
  updates: 'about',
  'software-update': 'about',
  worktrees: 'projects',
  cloud: 'cloud-machines',
  'plan-usage': 'agents',
  keys: 'api-keys',
  budgets: 'usage-limits',
  github: 'repositories',
  'settings/github': 'repositories',
  'settings/mcp': 'mcp',
  'mcp-servers': 'mcp',
  connection: 'gateways',
  'local-sessions': 'history',
  devices: 'privacy',
  subscriptions: 'agents',
  integrations: 'connections',
  nexus: 'assistant',
  approvals: 'assistant',
  people: 'members',
  design: 'design-systems',
  slack: 'connector-rules',
  'org-integrations': 'connector-rules',
  'model-access': 'model-policy',
  'settings/connectors': 'connections',
  'settings/provider-keys': 'providers',
  'provider-keys': 'providers',
  connectors: 'connections',
}

export interface Address {
  section: string
  row?: string
}

/** Rows that went to another page, as `page:row`, and a page that was split. The first that is for this person counts. */
const MOVED: Record<string, readonly Address[]> = {
  // The organization's machine rules, as the website names their parts, on its page and on General before that.
  ...Object.fromEntries(
    ['cloud-policy', 'general'].flatMap((page) =>
      Object.entries({ 'cloud-machines': 'placement', 'machine-placement': 'placement', 'machine-default': 'starts', 'cloud-idle': 'idle', 'cloud-idle-minutes': 'idle', 'cloud-egress': 'network', 'cloud-egress-mode': 'network', 'cloud-egress-hosts': 'network' }).map(([old, row]) => [`${page}:${old}`, [{ section: 'cloud-policy', row }]]),
    ),
  ),
  'assistant:memory': [{ section: 'memory' }],
  // The website's Personality part and its ids, on its page of Nexus.
  'assistant:personality': [{ section: 'personality' }],
  'assistant:assistant-identity': [{ section: 'personality' }],
  'assistant:assistant-name': [{ section: 'personality', row: 'name' }],
  'assistant:name': [{ section: 'personality', row: 'name' }],
  'assistant:tone': [{ section: 'personality', row: 'tone' }],
  'assistant:emoji': [{ section: 'personality', row: 'emoji' }],
  'assistant:texts': [{ section: 'personality', row: 'texts' }],
  'assistant:assistant-runs-on': [{ section: 'assistant', row: 'runs-on' }],
  'assistant:assistant-meetings': [{ section: 'assistant', row: 'meetings' }],
  'keep-awake': [{ section: 'computer', row: 'awake' }, { section: 'cloud-machines', row: 'sleep' }],
  'keep-awake:sleep': [{ section: 'cloud-machines', row: 'sleep' }],
  'keep-awake:keeps': [{ section: 'cloud-machines', row: 'keeps' }],
  'keep-awake:holds': [{ section: 'cloud-machines', row: 'holds' }],
  // Sleep was a page of its own beside the machines.
  'cloud-sleep': [{ section: 'cloud-machines', row: 'sleep' }],
  ...Object.fromEntries(['sleep', 'keeps', 'holds'].map((row) => [`cloud-sleep:${row}`, [{ section: 'cloud-machines', row }]])),
  'keep-awake:display': [{ section: 'computer', row: 'display' }],
  'computer:updates': [{ section: 'about', row: 'updates' }],
  'computer:update-channel': [{ section: 'about', row: 'update-channel' }],
  'computer:voice-notes': [{ section: 'voice', row: 'voice-notes' }],
  'computer:voice-cards': [{ section: 'voice', row: 'voice-cards' }],
  'computer:shortcut': [{ section: 'shortcuts', row: 'shortcut' }],
  'appearance:show-online': [{ section: 'privacy', row: 'show-online' }],
  // The website has Notifications on its page of preferences, so a row there is at that address.
  ...Object.fromEntries(['web-push', 'matrix', 'month-report', 'pause', 'computer', 'muted'].map((row) => [`appearance:${row}`, [{ section: 'notifications', row }]])),
  // What the website calls a part of a page.
  'appearance:error-reports': [{ section: 'privacy', row: 'error-reports' }],
  'appearance:reduce-motion': [{ section: 'appearance', row: 'motion' }],
  data: [{ section: 'general', row: 'sharing' }],
  'data:sharing-settings': [{ section: 'general', row: 'sharing' }],
  'data:retention-days': [{ section: 'general', row: 'retention' }],
  'general:review-events': [{ section: 'general', row: 'review' }],
  'general:org-name': [{ section: 'general', row: 'identity' }],
  'general:org-logo': [{ section: 'general', row: 'identity' }],
  'general:org-address': [{ section: 'general', row: 'identity' }],
  'model-policy:default-model-chat': [{ section: 'model-policy', row: 'default-model' }],
  'model-policy:default-model-claude': [{ section: 'model-policy', row: 'default-model' }],
  'model-policy:default-model-codex': [{ section: 'model-policy', row: 'default-model' }],
  'model-policy:web-search': [{ section: 'general', row: 'web-search' }],
  'model-policy:web-search-model-row': [{ section: 'general', row: 'web-search' }],
  'model-policy:personal-agent-plans': [{ section: 'general', row: 'personal-plans' }],
  // A member has no page of limits: Usage says what is left for them.
  'usage-limits': [{ section: 'usage-limits' }, { section: 'usage' }],
  'usage:calls': [{ section: 'usage-calls', row: 'calls' }, { section: 'usage' }],
  'usage:budgets': [{ section: 'usage-limits', row: 'budgets' }, { section: 'usage' }],
  'usage:people-limits': [{ section: 'usage-limits', row: 'people-limits' }, { section: 'usage' }],
  'usage:limit-managers': [{ section: 'usage-limits', row: 'limit-managers' }, { section: 'usage' }],
}
export const MOVES = Object.keys(MOVED)

/** Where a name leads, best first. */
export function addressesOf(name: string, row?: string): readonly Address[] {
  const section = ALSO[name] ?? name
  return (row !== undefined && MOVED[`${section}:${row}`]) || MOVED[section] || [{ section, row }]
}
