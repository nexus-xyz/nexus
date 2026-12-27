import { useAgents } from '@/models/agents'
import { defineSettingsSection, part } from '@/models/registry'
import { call, platform } from '@/services/platform'
import { queryClient } from '@/services/query'
import type { AgentAccess } from '@shared/rest/agents'

const here = () => platform().has.localEngine
/** What someone types who wants to connect one, change it, or see what is left of it. */
const ACCOUNT = 'connect sign in sign out disconnect add another switch account plan subscription limits usage left'
defineSettingsSection({
  id: 'agents',
  label: 'Agents and plans',
  row: 'agents',
  order: 10,
  words: 'coding agent claude codex routing install terminal command',
  rows: [
    { anchor: 'plan-claude', label: 'Claude account', words: `anthropic claude code pro max ${ACCOUNT}`, visible: here },
    { anchor: 'plan-codex', label: 'ChatGPT account', words: `openai codex gpt plus pro ${ACCOUNT}`, visible: here },
    { anchor: 'plan-devices', label: 'Devices', words: 'device allow remove approved claude chatgpt cloud' },
    { anchor: 'plans', label: 'Your plans', words: `claude chatgpt codex cloud ${ACCOUNT}` },
    { anchor: 'own-agents', label: 'Your own agents', words: 'custom agent acp program hermes add remove revoke local', visible: here },
    { anchor: 'who-pays', label: 'Billing for each agent', words: 'who pays payer nexus credit provider key byok route claude codex' },
  ],
  loads: () => queryClient.prefetchQuery({ queryKey: ['agents'], queryFn: () => call('agents.access') }),
  finds: () => [
    ...(useAgents.getState().agents ?? []).filter(({ agent, plan }) => plan && agent !== 'claude' && agent !== 'codex').map(({ agent, plan, name }) => ({ anchor: `plan-${agent}`, label: `${plan} account`, words: `${name} ${ACCOUNT}` })),
    ...(queryClient.getQueryData<AgentAccess>(['agents'])?.agents ?? []).map(({ agent, name }) => ({ anchor: agent, label: `Billing for ${name}`, words: `who pays payer nexus credit provider key byok api route install ${agent}` })),
  ],
  component: part(() => import('./Agents').then((m) => m.Agents)),
})
