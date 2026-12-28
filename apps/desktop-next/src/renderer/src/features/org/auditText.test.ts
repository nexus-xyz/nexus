import { expect, it , test } from 'vitest'
import type { AuditEvent } from '@shared/rest/audit'
import { changes, targetName, eventText } from './auditText'

const event = (over: Partial<AuditEvent>) => ({ targetType: 'member', targetId: 'u_1', targetSlug: '', before: null, after: null, metadata: null, ...over }) as AuditEvent

it('names the target and shows only what differs', () => {
  const e = event({ before: { role: 'member', email: 'bo@acme.test' }, after: { role: 'admin', email: 'bo@acme.test' } })
  expect(targetName(e)).toBe('bo@acme.test')
  expect(changes(e)).toEqual([{ field: 'role', before: 'member', after: 'admin' }])
  expect(changes(event({ after: true }))).toEqual([{ field: 'value', before: null, after: 'true' }])
  expect(targetName(event({ targetType: 'org' }))).toBe('This organization')
})

test('an event reads in words, not as its code', () => {
  expect(eventText('member.role_changed')).toBe('Member role changed')
  expect(eventText('org.budget_changed')).toBe('Organization budget changed')
  expect(eventText('provider_key.added')).toBe('Provider key added')
})
