import { expect, it } from 'vitest'
import { engineFor, sameModel } from './engine'

// A local bot's turn in the engine: the bot's own model, else the one of the person's Nexus chat when the agent runs it.

const nexus = { model: 'claude-opus-5-6', models: [{ id: 'claude-opus-5-6', maker: 'anthropic' }, { id: 'gpt-5', maker: 'openai' }] }

it("takes the Nexus chat's model only for an agent that runs its maker's models", () => {
  expect(sameModel('claude', nexus)).toBe('claude-opus-5-6')
  expect(sameModel('codex', nexus)).toBeUndefined()
  expect(sameModel('codex', { ...nexus, model: 'gpt-5' })).toBe('gpt-5')
  expect(sameModel('claude', undefined)).toBeUndefined()
})

it("opens the bot's session with the Nexus chat's model, or its own, and sends later turns to the same session", async () => {
  const asked: [string, Record<string, unknown>][] = []
  const engine = engineFor(
    {
      ready: () => true,
      ask: (async (name: string, args: Record<string, unknown>) => {
        asked.push([name, args])
        if (name === 'createSession') return { row: { id: 'ses_1' }, turn: 't1' }
        if (name === 'listSessionEvents') return { events: [], head: 12 }
        if (name === 'sendSessionMessage') return { turn: 't2', queued: false }
        if (name === 'getTurn') return { id: 't2', state: 'interrupted' }
        return {}
      }) as never,
    },
    async () => nexus,
  )
  expect(await engine.start({ bot: { id: 'b', name: 'Scout', agent: 'claude-code' }, prompt: 'Hi', key: 'r1' })).toEqual({ session: 'ses_1', turn: 't1', start: 1 })
  expect(asked[0]).toEqual(['createSession', { project: null, text: 'Hi', agent: 'claude', model: 'claude-opus-5-6', idempotencyKey: 'r1:start' }])
  await engine.start({ bot: { id: 'b', agent: 'claude-code', model: 'claude-sonnet-5' }, prompt: 'Hi', key: 'r9' })
  expect(asked.at(-1)![1]).toMatchObject({ model: 'claude-sonnet-5' })
  expect(await engine.start({ session: 'ses_1', bot: { id: 'b' }, prompt: 'Again', key: 'r2' })).toEqual({ session: 'ses_1', turn: 't2', start: 13 })
  expect(await engine.wait('ses_1', 't2', 10_000)).toBe('stopped')
})
