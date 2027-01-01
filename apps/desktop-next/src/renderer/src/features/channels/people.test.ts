import { expect, it } from 'vitest'
import { canMessage } from './people'

it('offers a direct message to others of the organization, where there are any', () => {
  const person = (id: string) => ({ actor: `nexus:user:${id}`, name: id, handle: id })
  const info = { me: 'nexus:user:sam', orgName: 'Acme', people: [person('sam'), person('kim')] }
  expect(canMessage('nexus:user:kim', info, [])).toBe(true)
  expect(canMessage('nexus:user:sam', info, [])).toBe(false)
  expect(canMessage('nexus:agent:review', info, [])).toBe(false)
  expect(canMessage('nexus:user:kim', info, null)).toBe(false)
  expect(canMessage('nexus:user:kim', info, undefined)).toBe(false)
  const guest = { ...person('kim'), actor: 'slack:user:kim' }
  expect(canMessage(guest.actor, { ...info, people: [guest] }, [])).toBe(false)
})
