import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import { modeName } from '@/lib/agentWords'
import { agentOf } from '@/lib/format'

// What the connection view says (GPUI nexus-workbench/src/connection_view.rs): what was not reported says so.

/** The agent's own report about its process. */
export interface Connection {
  generation?: string
  via?: 'nexus' | 'subscription' | null
  provider?: string | null
  model?: string | null
  version?: string | null
  effort?: string | null
  permissions?: string | null
  selectedAccount?: string | null
  account?: { kind: string; email?: string | null; plan?: string | null } | null
  mcp?: { name: string; status: string; detail?: string | null }[] | null
  mcpUnavailable?: string | null
  skills?: string[] | null
  plugins?: string[] | null
  attribution?: { gateway?: string | null; organization?: string | null; team?: string | null; access?: string | null; configuredMcp?: string[] | null }
}

const PAYER: Record<string, string> = { byok: "Your organization's key", nexus: 'Nexus credits' }
const UNREPORTED = 'Not reported'

export const route = (via: Connection['via']) => (via === 'subscription' ? 'Plan' : via === 'nexus' ? 'API' : undefined)

export function model(row: SessionRow, connection: Connection | undefined) {
  return connection?.model ?? (row.model ? `${row.model} (requested)` : 'Model not reported')
}

export function facts(row: SessionRow, connection: Connection | undefined, host: string): [string, string][] {
  const { account, attribution } = connection ?? {}
  const say = (value: string | null | undefined) => value ?? UNREPORTED
  const access = attribution?.access
  return [
    ['Runs on', host],
    ['Agent version', say(connection?.version)],
    ['Model', say(connection?.model)],
    ['Provider', say(connection?.provider)],
    ['Connected through', say(route(connection?.via))],
    ['Model you chose', row.model ?? 'Organization default'],
    ['Effort you chose', row.effort ?? 'Model default'],
    ['Effort', say(connection?.effort)],
    ['Permission mode you chose', row.mode ? modeName(row.mode) : UNREPORTED],
    ['Permission mode', say(connection?.permissions)],
    ['Agent account', account ? (account.email ?? `${account.kind}, no email reported`) : UNREPORTED],
    ['Agent plan', say(account?.plan)],
    ['Account ID', say(connection?.selectedAccount)],
    ['Nexus organization', say(attribution?.organization)],
    ['Nexus team', say(attribution?.team)],
    ['Nexus server', say(attribution?.gateway)],
    ['Billed to at start', access === 'subscription' ? 'Your plan' : say(access ? PAYER[access] : undefined)],
    ['Billing account', UNREPORTED],
  ]
}

export function notes(row: SessionRow, connection: Connection | undefined): string[] {
  const plan = connection?.via === 'subscription'
  return [
    ...(plan && connection?.account?.kind === 'apiKey' ? ["This session should use your plan, but the agent says it signed in with an API key. Nexus can't confirm what is billed."] : []),
    ...(connection?.via
      ? [
          plan
            ? 'With a plan, the agent calls the model provider directly. The provider or account it reports can be different. Nexus still records the session and its usage.'
            : "With API, model calls go through Nexus. This alone doesn't show which key or account is billed.",
        ]
      : []),
    '“Billed to at start” is how the session started. Later calls can be billed differently.',
    ...(row.agent === 'claude' || row.agent === 'codex' ? ["The “Plan only” permission mode isn't related to your plan or billing."] : []),
  ]
}

export const headline = (row: SessionRow, connection: Connection | undefined, host: string) => [agentOf(row), route(connection?.via), host].filter(Boolean).join(' · ')

/** The named lists: what the app turned on, and what the agent found. */
export function inventories(row: SessionRow, connection: Connection | undefined) {
  const list = (title: string, names: string[] | null | undefined, unavailable: string, note?: string) => ({ title, names: names?.length ? names : undefined, line: names ? 'None reported.' : unavailable, note })
  return [
    list('MCP servers turned on by Nexus', connection?.attribution?.configuredMcp, "This computer didn't report which MCP servers Nexus turned on.", 'A server that is turned on may still not be connected. Changes apply the next time the agent starts.'),
    list(row.agent === 'codex' ? 'Skills found' : 'Skills', connection?.skills, "This agent doesn't report its skills.", 'These skills are available. The agent may not have used them.'),
    list('Plugins', connection?.plugins, "This agent doesn't report its plugins."),
  ]
}
