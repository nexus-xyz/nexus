import { expect, it } from 'vitest'
import type { Row } from '@/models/sessions'
import { offerGaveResult } from './offered'

it('knows the first result of an offer: not before its turn ends, not when it only started a session, not for other work', () => {
  const user = (text: string): Row => ({ kind: 'user', key: text, seq: 1, text, images: [] })
  const end = (key: string, status = 'completed'): Row => ({ kind: 'end', key, seq: 9, status })
  const text: Row = { kind: 'text', key: 't', text: 'Here it is.' }
  const session = (state: string): Row => ({ kind: 'nexus', key: `s${state}`, card: { type: 'session', title: 'Fix', state, url: 'https://nexus.inc' } })
  const offers: Row[] = [user('Getting started'), { kind: 'nexus', key: 'o', card: { type: 'offers', offers: [{ title: 'Fix', connectors: [] }] } }, end('e1')]
  const started = [...offers, user('Fix'), text, session('running'), end('e2')]
  expect(offerGaveResult(offers)).toBe(false)
  expect(offerGaveResult([...offers, user('Fix'), text])).toBe(false)
  expect(offerGaveResult([...offers, user('Fix'), text, end('e2')])).toBe(true)
  expect(offerGaveResult([...offers, user('Fix'), text, end('e2', 'error')])).toBe(false)
  expect(offerGaveResult([...offers, user('Something else'), text, end('e2')])).toBe(false)
  expect(offerGaveResult(started)).toBe(false)
  expect(offerGaveResult([...started, { ...text, key: 't2' }, session('done'), end('e3')])).toBe(true)
})
