import type { Agent } from './agents'

// Who pays for an agent's calls, in GPUI's words (nexus-desktop-pages `pays_line`, nexus-client `payer_label`).

const PROVIDERS: Record<string, string> = { anthropic: 'Anthropic', openai: 'OpenAI', google: 'Google', xai: 'xAI', zai: 'Z.ai', mistral: 'Mistral', meta: 'Meta' }

export function paysLine(agent: Agent): string {
  const plan = agent.routes.find((r) => r.route === 'subscription')?.plan || 'own'
  if (agent.route === 'subscription') return `Uses your ${plan} plan. Nexus records each session but doesn't charge for it.`
  const gateway = agent.routes.find((r) => r.route === 'gateway')
  const provider = (gateway && (PROVIDERS[gateway.provider] ?? gateway.provider)) || ''
  if (gateway && !gateway.available) return `Uses your organization's ${provider || 'provider'} key. Nobody has added the key yet, so ${agent.name} can't run.`
  const payer =
    gateway?.access === 'byok'
      ? `your organization's ${provider || 'own provider'} key`
      : gateway?.access === 'nexus'
        ? 'Nexus credits'
        : `your organization's ${provider || 'own provider'} key or Nexus credits`
  return `Uses ${payer}. Usage counts toward your limits.`
}

/** Why the person's own plan is locked. Empty: it is not. */
export function planLocked(agent: Agent, plansAllowed: boolean): string {
  const plan = agent.routes.find((r) => r.route === 'subscription')
  if (!plan || (plan.available && plansAllowed)) return ''
  return plan.reason || "Your organization doesn't allow personal plans."
}
