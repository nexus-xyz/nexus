// Where the person's own agent answers, as the desktop app decides it (crates/nexus-assistant/src/agent.rs: `agents_url`,
// `default_agents_url`, `target`). The person's token goes there, so nothing else ever qualifies.

const PRODUCTION_GATEWAY = 'https://api.nexus.inc'
const PRODUCTION_AGENTS = 'https://agents.nexus.inc'

const loopback = (url: URL) => ['127.0.0.1', 'localhost', '[::1]'].includes(url.hostname)

/** HTTPS, or HTTP to this computer only, with no user, password or query. */
function agentsUrl(value: string): string | undefined {
  try {
    const url = new URL(value.trim())
    const allowed = url.protocol === 'https:' || (url.protocol === 'http:' && loopback(url))
    return allowed && !url.username && !url.password && !url.search ? value.trim().replace(/\/+$/, '') : undefined
  } catch {
    return undefined
  }
}

export interface AgentEnv {
  /** `NEXUS_AGENTS_API_URL`. */
  url?: string
  /** `NEXUS_AGENT_VIA_GATEWAY`. */
  viaGateway?: string
  /** The `agentsApiUrl` of the settings file the desktop app writes. */
  setting?: string
}

/** What this computer says about it. Empty in a browser. */
export const agentEnv = (): AgentEnv => {
  const env = (globalThis as { process?: { env?: Record<string, string | undefined> } }).process?.env ?? {}
  return { url: env.NEXUS_AGENTS_API_URL, viaGateway: env.NEXUS_AGENT_VIA_GATEWAY, setting: env.NEXUS_AGENTS_API_SETTING }
}

/** What stands before `/agent/…`, or nothing: this app has no agent to ask. */
export function agentBase(gateway: string, env: AgentEnv): string | undefined {
  const own = gateway.trim().replace(/\/+$/, '')
  // A Gateway on this computer is for development (the fake of the tests), and forwards to its own agent.
  let local: boolean
  try {
    local = loopback(new URL(own))
  } catch {
    return undefined
  }
  if (env.viaGateway?.trim().toLowerCase() === 'on') return `${own}/v1`
  const named = [env.url, env.setting].find((value) => value?.trim())
  if (named) return agentsUrl(named)
  if (own === PRODUCTION_GATEWAY) return PRODUCTION_AGENTS
  return local ? `${own}/v1` : undefined
}

/** The URL of `POST /agent/ask`. */
export function askUrl(gateway: string, env: AgentEnv): string | undefined {
  const base = agentBase(gateway, env)
  return base && `${base}/agent/ask`
}
