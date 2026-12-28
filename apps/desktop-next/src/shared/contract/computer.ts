// What settings.json holds, for what the core protocol has no words for and for an engine from before it had them
// (models/engineSettings.ts). It is read, never written: every change goes through the engine. Secrets are in the
// keychain; only their names are here.

export interface DesktopData {
  /** The settings file it was read from. Empty: there is none. */
  settingsPath: string
  hooks: { event: string; command: string; timeoutSecs: number | null }[]
  mcpServers: { name: string; enabled: boolean; command: string; args: string[]; url: string; secretNames: string[] }[]
  worktreesDir: string
  reviewsDir: string
  /** Where this app puts them when the person chose no folder. The engine's own usual folders are the Nexus app's. */
  usualFolders: { worktrees: string; reviews: string }
  branchPrefix: string
  cleanup: { merged: boolean; archived: boolean; idleDays: number | null }
  historyOn: boolean
  outsideAccess: boolean
  /** The Gateways it knows. */
  gateways: { url: string; org: string }[]
  servers: { name: string; ssh: string }[]
}

/** A conversation that another coding agent keeps on this computer. */
export interface OtherConversation {
  agent: 'claude' | 'codex'
  id: string
  title: string
  folder: string
  at: number
}
