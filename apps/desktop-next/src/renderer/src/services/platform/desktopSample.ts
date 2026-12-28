import type { DesktopData, OtherConversation } from '@shared/contract'

/** What `npm run dev:web` shows for the settings of the Nexus app: a browser has no computer to read. */
export const sample: DesktopData = {
  settingsPath: '~/.config/xyz.nexus.desktop/settings.json',
  hooks: [{ event: 'turnFinished', command: 'say Done', timeoutSecs: 30 }],
  mcpServers: [
    { name: 'sentry', enabled: true, command: 'npx', args: ['-y', '@sentry/mcp-server'], url: '', secretNames: ['SENTRY_ACCESS_TOKEN'] },
    { name: 'linear', enabled: false, command: '', args: [], url: 'https://mcp.linear.example/mcp', secretNames: ['Authorization'] },
  ],
  worktreesDir: '/home/sam/nexus-electron/worktrees',
  reviewsDir: '/home/sam/nexus-electron/reviews',
  usualFolders: { worktrees: '/home/sam/nexus-electron/worktrees', reviews: '/home/sam/nexus-electron/reviews' },
  branchPrefix: 'sam/',
  cleanup: { merged: true, archived: false, idleDays: 14 },
  historyOn: true,
  outsideAccess: false,
  gateways: [{ url: 'https://gateway.acme.example', org: 'acme' }],
  servers: [{ name: 'build box', ssh: 'me@build.example.com' }],
}

export const conversations: OtherConversation[] = [
  { agent: 'claude', id: '5f0c', title: 'Why is the build slow?', folder: '~/code/website', at: Date.parse('2026-12-20T10:00:00Z') },
  { agent: 'codex', id: '91aa', title: 'Add a health check', folder: '~/code/api', at: Date.parse('2026-12-18T10:00:00Z') },
]
