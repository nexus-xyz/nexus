import type { OperationName, Operations } from '@shared/nexus-kit/protocol/types'
import type { Ended } from './kept'
import type { Engine } from './turns'

// The engine on this computer, for a local bot's turns: the bot's one session, a message in it, and its end.

export interface EngineCalls {
  ready(): boolean
  ask<Name extends OperationName>(name: Name, args: Operations[Name]['args']): Promise<Operations[Name]['answer']>
}

/** `claude-code` and `claude` are one agent. The engine names it `claude`. */
export const engineAgent = (agent: string | undefined) => (agent ? agent.replace(/-code$/, '') : 'claude')

/** Which maker's models each agent runs. */
const MAKERS: Record<string, string> = { claude: 'anthropic', codex: 'openai' }

/** The model of the person's Nexus chat (`GET /agent/model`), when the agent can run it. Undefined: the agent's own. */
export function sameModel(agent: string, nexus: { model: string; models: { id: string; maker: string }[] } | undefined): string | undefined {
  if (!nexus?.model) return undefined
  const maker = nexus.models.find(({ id }) => id === nexus.model)?.maker
  return maker && maker === MAKERS[agent] ? nexus.model : undefined
}

const ENDS: Record<string, Ended> = { done: 'done', failed: 'failed', interrupted: 'stopped' }
/** A turn's end as the server takes it. Undefined: it has not ended. */
export const endOf = (state: string): Ended | undefined => ENDS[state]

export function engineFor(engine: EngineCalls, nexusModel: () => Promise<{ model: string; models: { id: string; maker: string }[] } | undefined>): Engine {
  const head = async (session: string) => (await engine.ask('listSessionEvents', { session, after: 0, limit: 1 })).head
  return {
    ready: () => engine.ready(),
    head,
    async start({ session, bot, prompt, key }) {
      if (session) {
        const start = (await head(session)) + 1
        const sent = await engine.ask('sendSessionMessage', { session, text: prompt, idempotencyKey: `${key}:send` })
        return { session, turn: sent.turn, start }
      }
      const agent = engineAgent(bot.agent)
      const model = bot.model ?? sameModel(agent, await nexusModel().catch(() => undefined))
      // No project: the bot's conversation is its own. An engine without `noProject` refuses it, and the turn fails.
      const made = await engine.ask('createSession', { project: null, text: prompt, agent, ...(model && { model }), ...(bot.effort && { effort: bot.effort }), idempotencyKey: `${key}:start` })
      const id = made.row.id
      if (bot.name) await engine.ask('updateSession', { session: id, title: bot.name, idempotencyKey: `${key}:title` }).catch(() => {})
      return { session: id, turn: made.turn, start: 1 }
    },
    async wait(session, turn, ms) {
      const found = await engine.ask('getTurn', { session, turn, waitMs: Math.round(ms) })
      return endOf(found.state)
    },
    async stop(session) {
      await engine.ask('interruptSession', { session, idempotencyKey: `stop:${session}:${Date.now()}` })
    },
  }
}
