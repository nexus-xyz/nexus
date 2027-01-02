import { confirm, Row } from '@/features/settings'
import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Select } from '@/ui'
import { policyChange } from '@shared/rest/incognito'
import type { OrgSettings } from '@shared/rest/org'

const WHO = [
  { value: 'allowed', label: 'Allowed' },
  { value: 'required', label: 'Required' },
  { value: 'off', label: 'Off' },
] as const
type Who = (typeof WHO)[number]['value']
const nameOf = (value: Who) => WHO.find((one) => one.value === value)!.label

const SAVED: Record<Who, string> = {
  allowed: 'Saved. Members can start incognito chats.',
  required: 'Saved. Every new chat is incognito.',
  off: 'Saved. Every chat is kept by your retention rules.',
}

/** Who can use incognito chats. A Gateway that does not report the setting shows no row. */
export function IncognitoPolicy({ settings, lock }: { settings: OrgSettings; lock: boolean }) {
  const now = settings.incognito
  if (!now) return null
  const pick = (value: Who) =>
    confirm({
      title: 'Change who can use incognito?',
      body: `Now: ${nameOf(now)}. After: ${nameOf(value)}. It applies to everyone in the organization.`,
      action: 'Save',
      run: () => call('org.setSetting', policyChange(value)).then(() => void notify(SAVED[value], { tone: 'success' })),
    })
  return (
    <Row label="Who can use incognito" hint="Required makes every chat incognito. Off keeps every chat for retention rules." lock={lock} anchor="incognito">
      <Select label="Who can use incognito" value={now} options={[...WHO]} onValueChange={(value) => pick(value as Who)} />
    </Row>
  )
}
