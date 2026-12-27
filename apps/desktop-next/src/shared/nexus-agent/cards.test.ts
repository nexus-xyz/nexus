import { expect, it } from 'vitest'
import { consentOf, textsOf } from './cards'

it('allows changes only by the one call for that account’s own service', () => {
  const says = (more: object = {}, inner: object = {}, body: object = {}) => ({ connector: 'gmail', account: 'sam', scopes: ['send'], consent: { method: 'POST', path: '/v1/connections/gmail/oauth', body: { scope: 'user', access: 'write', ...body }, ...inner }, ...more })
  expect(consentOf(says())).toEqual({ connector: 'gmail', account: 'sam', org: false })
  expect(consentOf(says({}, {}, { scope: 'org' }))?.org).toBe(true)
  for (const wrong of [undefined, says({ connector: 'slack' }), says({ connector: '../orgs' }), says({ account: 1 }), says({}, { method: 'DELETE' }), says({}, { path: '/v1/orgs' }), says({}, {}, { access: 'read' }), says({}, {}, { scope: 'all' })]) expect(consentOf(wrong), JSON.stringify(wrong)).toBeUndefined()
})

it('shows a text whole, on the name the person gave, or not at all', () => {
  expect(textsOf([{ to: ' Ana\n Souza ', text: 'Hi\r\nthere ' }])).toEqual([{ type: 'draft', to: 'Ana Souza', text: 'Hi\nthere' }])
  const wrong = [{ to: '', text: 'Hi' }, { to: 'Ana', text: ' ' }, { to: 'Ana', text: 'a'.repeat(1_001) }, { to: 'Ana', text: 'Hi\u0007' }, 'Ana', null]
  expect(textsOf(wrong)).toEqual([])
})

it('shows each text once, three at most, and only a plain yes makes an invitation', () => {
  expect(textsOf([{ to: 'Ana', text: 'Hi', invite: 'yes' }, { to: 'ana', text: 'Hi', invite: true }])).toEqual([{ type: 'draft', to: 'Ana', text: 'Hi' }])
  expect(textsOf([1, 2, 3, 4].map((n) => ({ to: 'Ana', text: `Hi ${n}`, invite: true })))).toHaveLength(3)
})
