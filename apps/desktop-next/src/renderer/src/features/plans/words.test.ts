import { expect, it } from 'vitest'
import type { AgentStatus } from '@shared/nexus-kit/protocol/types'
import type { PlanAccount, PlanMaker } from '@/models/plans'
import { bareAgent, nextStep } from './next'
import { about, carries, inOrder, isHere, runsWhere } from './words'

const account = (rest: Partial<PlanAccount> = {}): PlanAccount => ({ id: '', email: 'ana@acme.com', plan: 'Claude Max', connected: false, starts: true, ...rest })
const maker = (rest: Partial<PlanMaker> = {}): PlanMaker => ({ agent: 'claude', plan: 'Claude', name: 'Claude Code', missing: false, signsIn: true, adds: true, accounts: [], ...rest })

it('says under a plan whose it is, or how to get it here', () => {
  expect(about(maker())).toBe('Use your Claude plan')
  expect(about(maker({ accounts: [account()] }))).toBe('Claude Max, ana@acme.com')
  expect(about(maker({ missing: true }))).toBe("Claude Code isn't installed yet")
  expect(about(maker({ signsIn: false }))).toBe('Sign in to Claude Code in a terminal')
})
it('offers a choice only between accounts of this computer', () => {
  expect(about(maker({ accounts: [account(), account({ id: 'a_2' })] }))).toBe('Pick an account for new sessions')
  expect(about(maker({ accounts: [account(), account({ id: 'pln_2' })] }))).toBe('2 accounts')
  expect(['', 'a_2', 'c_1', 'pln_1'].map((id) => isHere(account({ id })))).toEqual([true, true, false, false])
})
it('puts Claude and ChatGPT first, and what is not installed last', () => {
  expect(inOrder([maker({ agent: 'grok' }), maker({ missing: true }), maker({ agent: 'codex' })]).map(({ agent }) => agent)).toEqual(['codex', 'grok', 'claude'])
})
it('has one next step for an agent, or none', () => {
  expect(nextStep(maker({ missing: true, install: 'npm i -g x' }))).toEqual({ kind: 'install', command: 'npm i -g x' })
  expect(nextStep(maker({ missing: true }))).toBeUndefined()
  expect(nextStep(maker({ accounts: [account()] }))).toEqual({ kind: 'connect' })
  expect(nextStep(maker({ accounts: [account({ connected: true })] }))).toBeUndefined()
  expect(nextStep(maker({ accounts: [account({ off: true })] }))).toBeUndefined()
  expect(nextStep(maker({ signsIn: false }))).toBeUndefined()
})
it('says how an agent without a plan is here', () => {
  const status = (install: object, checkedAt: string | null = '2026-12-24T10:00:00Z') => bareAgent({ agent: 'opencode', name: 'OpenCode', install, checkedAt } as AgentStatus)
  expect(status({ state: 'installed', version: '1.4.0' })).toEqual({ line: 'Installed, 1.4.0' })
  expect(status({ state: 'missing', command: 'npm i -g opencode-ai' })).toEqual({ line: 'Not installed', next: { kind: 'install', command: 'npm i -g opencode-ai' } })
  expect(status({ state: 'installed', problem: 'It needs Node 22.' })).toEqual({ line: 'It needs Node 22.', wrong: true })
  // Before the first look its state says nothing.
  expect(status({ state: 'missing' }, null)).toEqual({ line: 'Checking…' })
})
it('names the cloud only for the plans that the server takes there', () => {
  const chatgpt = maker({ agent: 'codex', plan: 'ChatGPT' })
  expect(runsWhere([maker(), chatgpt], true)).toBe('Your sessions run on a connected plan, in the cloud too.')
  expect(runsWhere([maker({ onlyHere: true }), chatgpt], true)).toBe('Your sessions run on a connected plan. In the cloud, only a ChatGPT plan works.')
  expect(runsWhere([maker({ onlyHere: true })], true)).toBe("Your sessions on this computer run on a connected plan. Cloud sessions run on your organization's key.")
  expect(runsWhere([maker()], false)).toBe('Your sessions run on a connected plan.')
})
it('shows no code to type where the page has it', () => {
  expect(carries('https://auth.openai.com/codex/device?user_code=KQ7M-X2VD', 'KQ7M-X2VD')).toBe(true)
  expect(carries('https://auth.openai.com/codex/device?user_code=kq7mx2vd', 'KQ7M-X2VD')).toBe(true)
  for (const link of ['https://auth.openai.com/codex/device', 'https://auth.openai.com/codex/device?user_code=OTHER', 'nonsense', undefined]) expect(carries(link, 'KQ7M-X2VD')).toBe(false)
})
