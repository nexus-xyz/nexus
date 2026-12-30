import { beforeEach, expect, test, vi } from 'vitest'
import { statusOf } from '@shared/view-models/attention'
import { readDraft, renameDraft, writeDraft } from '../drafts'
import { defineRoute, goBack, navigate, useNavigation } from '../navigation'
import { arriveAs } from './arrive'
import { arrivedAs, dropBegun, isFresh, isOnItsWay, isStart, keepBegun, nameHere, rowOf, startNow, tellStart, useStarts, viewOf, whenNamed } from './starts'

const View = () => null
defineRoute({ id: 'home', path: '/', title: 'New session', component: View })
defineRoute({ id: 'session', path: '/session/:session', title: 'Session', component: View })
defineRoute({ id: 'settings', path: '/settings', title: 'Settings', component: View })

const begin = (text = 'Fix the login\nand its test', goesOn?: string) => keepBegun({ text, server: 'local', project: 'pr', agent: 'claude' }, goesOn)
const shown = () => useNavigation.getState().route

beforeEach(() => {
  for (const id of Object.keys(useStarts.getState())) dropBegun(id)
  navigate('home')
})

test('a start has a row from the press on, with the first line as its name', () => {
  const id = begin()
  expect(isStart(id)).toBe(true)
  expect(rowOf(id, startNow(id)!)).toMatchObject({ id, title: 'Fix the login', state: 'starting', project: 'pr', agent: 'claude' })
  tellStart(id, { failed: { words: 'No.' } })
  expect(rowOf(id, startNow(id)!).state).toBe('failed')
})

test('the sidebar asks for input only while a start waits for the person to confirm the plan', () => {
  const id = begin()
  const status = () => statusOf(rowOf(id, startNow(id)!))
  expect(status()).toBe('starting')
  tellStart(id, { failed: { words: 'Use your plan?', pays: true } })
  expect(status()).toBe('approval')
  tellStart(id, { failed: undefined })
  expect(status()).toBe('starting')
  tellStart(id, { failed: { words: 'Could not start.' } })
  expect(status()).toBe('error')
})

test('the page, the way back and the name go over to the real session', () => {
  const id = begin()
  navigate('session', { session: id })
  navigate('settings', {})
  arriveAs(id, 's1')
  expect(viewOf('s1')).toBe(id)
  expect(arrivedAs(id)).toBe('s1')
  expect(nameHere('s1')).toBe('Fix the login')
  goBack()
  expect(shown()).toMatchObject({ name: 'session', params: { session: 's1' } })
  expect([isFresh('s1'), isFresh('s1')]).toEqual([true, false])
})

test('a start that goes on in the page of another session is the same view all along', () => {
  const first = begin()
  arriveAs(first, 's2')
  const again = begin('Fix the login', 's2')
  arriveAs(again, 's3')
  expect([viewOf('s2'), viewOf(again), viewOf('s3')]).toEqual([first, first, first])
})

test('another start of the same words that got no answer is the same session, one of other words is not', () => {
  const sent = (text: string) => ({ by: 'core', key: `k-${text}`, args: { project: 'pr', text } }) as never
  const [lost, now, other] = [begin(), begin(), begin('Other')]
  tellStart(lost, { sent: sent('a'), failed: { words: 'No answer.', unsure: true } })
  tellStart(other, { sent: sent('b'), failed: { words: 'No answer.', unsure: true } })
  tellStart(now, { sent: sent('a') })
  arriveAs(now, 's4')
  expect(startNow(lost)?.session).toBe('s4')
  expect(startNow(other)?.session).toBeUndefined()
})

test('a late word about a start that arrived or is over says nothing', () => {
  const id = begin()
  arriveAs(id, 's5')
  tellStart(id, { failed: { words: 'Late.' } })
  expect(startNow(id)?.failed).toBeUndefined()
  dropBegun(id)
  tellStart(id, { step: 'Late' })
  arriveAs(id, 's6')
  expect(startNow(id)).toBeUndefined()
})

test('once every window heard of it the start is gone, and the session keeps its view', () => {
  vi.useFakeTimers()
  const id = begin()
  arriveAs(id, 's7')
  vi.advanceTimersByTime(20_000)
  vi.useRealTimers()
  expect(startNow(id)).toBeUndefined()
  expect(viewOf('s7')).toBe(id)
})

test('what is typed for after it goes to the session’s own box', () => {
  writeDraft('new_1', 'and then')
  renameDraft('new_1', 's8')
  expect([readDraft('new_1'), readDraft('s8')]).toEqual(['', 'and then'])
})

test('a row that a list has before the start is answered belongs to that start, until it is over', () => {
  useStarts.setState({}, true)
  const id = keepBegun({ text: 'Bake the bread\nwith seeds', server: 'local', project: 'pr' })
  const row = (more = {}) => ({ ...rowOf('new_x', { text: 'Bake the bread', server: 'local', project: 'pr', by: 'w', at: 0 }), id: 'cs_9', ...more })
  // Nothing left for the server yet.
  expect(isOnItsWay(row(), 'local')).toBe(false)
  tellStart(id, { sent: { by: 'core', args: {} } as never })
  expect(isOnItsWay(row(), 'local')).toBe(true)
  expect(isOnItsWay(row({ title: '' }), 'local')).toBe(true)
  expect([isOnItsWay(row(), 'cloud'), isOnItsWay(row({ project: 'other' }), 'local'), isOnItsWay(row({ title: 'Wash the car' }), 'local')]).toEqual([false, false, false])
  tellStart(id, { failed: { words: 'No answer.', unsure: true } })
  expect(isOnItsWay(row(), 'local')).toBe(false)
})

test('says the session of a start once it is named, and nothing for one that failed or was given up', async () => {
  const [named, failed, gone] = ['a', 'b', 'c'].map((text) => keepBegun({ text, server: 'local' }))
  const all = Promise.all([named!, failed!, gone!].map(whenNamed))
  useStarts.put(named!, { ...startNow(named!)!, session: 's9' })
  tellStart(failed!, { failed: { words: 'Not now.' } })
  dropBegun(gone!)
  expect(await all).toEqual(['s9', undefined, undefined])
  expect(await whenNamed(named!)).toBe('s9')
})
