import { environmentManager, focusManager, QueryObserver } from '@tanstack/react-query'
import type { Bot } from '@shared/rest/bots'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { queryClient } from '@/services/query'
import { botsQuery, deleteBot, keep, pauseBot, runsQuery } from './api'
import { botsOn } from './on'

const call = vi.hoisted(() => vi.fn())
vi.mock('@/services/platform', () => ({ call, on: () => () => {}, platform: () => ({ has: { desktop: true }, os: 'linux' }) }))

const bot = (id: string, more: Partial<Bot> = {}) => ({ id, name: id, paused: false, ...more }) as Bot
const names = () => queryClient.getQueryData<Bot[]>(['bots'])?.map(({ name }) => name)
const refusal = (status: number) => Object.assign(new Error('No.'), { status })

beforeEach(() => {
  call.mockReset()
  queryClient.clear()
})
afterEach(() => {
  vi.useRealTimers()
  focusManager.setFocused(undefined)
  environmentManager.setIsServer(() => true)
})

test('the sidebar asks nothing while the window is hidden, and again once it is back', async () => {
  vi.useFakeTimers()
  environmentManager.setIsServer(() => false)
  call.mockImplementation(async (name: string) => (name === 'bots.list' ? [bot('a')] : { runs: [{ id: 'r', status: 'running' }], cursor: true }))
  const off = [new QueryObserver(queryClient, botsQuery()).subscribe(() => {}), new QueryObserver(queryClient, runsQuery('a')).subscribe(() => {})]
  await vi.advanceTimersByTimeAsync(121_000)
  const seen = call.mock.calls.length
  expect(seen).toBeGreaterThan(8)
  focusManager.setFocused(false)
  await vi.advanceTimersByTimeAsync(600_000)
  expect(call.mock.calls.length).toBe(seen)
  focusManager.setFocused(true)
  await vi.advanceTimersByTimeAsync(16_000)
  expect(call.mock.calls.length).toBeGreaterThan(seen)
  off.forEach((stop) => stop())
})

test('a bot that changed takes the place of the old one, and a new one comes last', () => {
  queryClient.setQueryData(['bots'], [bot('a'), bot('b')])
  keep(bot('a', { name: 'Ada' }))
  keep(bot('c'))
  expect(names()).toEqual(['Ada', 'b', 'c'])
})

test('a list that was asked for before a change does not bring the old one back', async () => {
  queryClient.setQueryData(['bots'], [bot('a')])
  const answers: ((bots: Bot[]) => void)[] = []
  call.mockImplementation(() => new Promise((give) => answers.push(give)))
  const off = new QueryObserver(queryClient, botsQuery()).subscribe(() => {})
  void queryClient.refetchQueries({ queryKey: ['bots'] })
  await vi.waitFor(() => expect(answers).toHaveLength(1))
  keep(bot('a', { name: 'Ada' }))
  answers[0]!([bot('a')])
  await new Promise((next) => setTimeout(next, 20))
  expect(names()).toEqual(['Ada'])
  answers[1]!([bot('a', { name: 'Ada' }), bot('b')])
  await vi.waitFor(() => expect(names()).toEqual(['Ada', 'b']))
  off()
})

test('a refused pause changes nothing', async () => {
  queryClient.setQueryData(['bots'], [bot('a')])
  call.mockRejectedValue(refusal(403))
  await pauseBot(bot('a'), true)
  expect(queryClient.getQueryData<Bot[]>(['bots'])![0]!.paused).toBe(false)
})

test('a deleted bot leaves at once, and is back when Gateway refuses', async () => {
  queryClient.setQueryData(['bots'], [bot('a'), bot('b')])
  let refuse!: (error: Error) => void
  call.mockReturnValue(new Promise((_, no) => (refuse = no)))
  const done = deleteBot(bot('b'))
  await vi.waitFor(() => expect(names()).toEqual(['a']))
  refuse(refusal(403))
  await done
  expect(names()).toEqual(['a', 'b'])
  call.mockResolvedValue(undefined)
  queryClient.setQueryData(['bot-triggers', 'b'], [])
  await deleteBot(bot('b'))
  expect(names()).toEqual(['a'])
  expect(queryClient.getQueryData(['bot-triggers', 'b'])).toBeUndefined()
})

test('bots show only where the organization has them', () => {
  expect(botsOn()).toBe(false)
})
