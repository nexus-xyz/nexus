import { Copy } from 'lucide-react'
import { confirm, Row, Section } from '@/features/settings'
import { useAccess } from '@/models/access'
import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Button, Select, Switch } from '@/ui'
import type { OrgSettings } from '@shared/rest/org'

/** What the admin runs on their own computer to check the organization's recovery key before they trust it. */
const FINGERPRINT = 'nexus devices org-key --vault-public-key <public-key-file>'

const CONTENT = [
  { value: 'never', label: 'Nothing', hint: 'Only usage numbers sync. Content already synced stays until its owner deletes it.', title: 'Stop syncing session content?', body: 'From now on only usage numbers sync. What already synced stays until its owner deletes it.' },
  { value: 'user', label: 'Only the person can read it', hint: "Sessions on laptops and servers sync end-to-end encrypted, so Nexus can't read them. Someone who loses every device loses that history.", title: 'Let only each person read their sessions?', body: "Sessions sync, and only that person's devices can read them." },
  { value: 'user_and_org', label: 'The organization can read it too', hint: "Sessions sync encrypted. The person's devices and the organization's recovery key can read them. Nexus can't.", title: 'Let the organization read synced sessions?', body: "The organization's recovery key, which it holds itself, can read them too." },
]

function set(title: string, name: string, value: unknown, body?: string, danger = false) {
  confirm({
    title,
    body,
    danger,
    action: danger ? 'Turn off and delete' : 'Save',
    run: () =>
      call('org.setSetting', { name, value }).then(
        () => void notify('Saved.', { tone: 'success' }),
        (error: Error & { code?: string }) => {
          throw error.code === 'org_recovery_key_required' ? new Error("Register your organization's recovery key first.") : error
        },
      ),
  })
}

export function SyncedSessions({ synced, lock }: { synced: NonNullable<OrgSettings['synced']>; lock: boolean }) {
  const access = useAccess()
  // Who reads the content needs one right more than the other choices.
  const readers = lock || (!access.can('synced_sessions.manage_policy') && 'Only owners and admins can change this.')
  return (
    <Section title="Synced sessions" anchor="synced-sessions">
      <Row label="What leaves a person's computer" hint={CONTENT.find((one) => one.value === synced.content)?.hint} lock={readers}>
        <Select
          label="What leaves a person's computer"
          value={synced.content}
          options={CONTENT.map(({ value, label }) => ({ value, label }))}
          onValueChange={(value) => {
            const next = CONTENT.find((one) => one.value === value)
            if (next) set(next.title, 'sessionContent', value, next.body)
          }}
        />
      </Row>
      {!readers && (
        <Row label="Check the recovery key" hint="Compare its fingerprint on your own computer, with the public key from your vault.">
          <Button size="sm" icon={Copy} onClick={() => void navigator.clipboard.writeText(FINGERPRINT).then(() => notify('Copied'))}>
            Copy command
          </Button>
        </Row>
      )}
      {synced.watching !== undefined && !access.personal && (
        <Row label="Teammates watch sessions" hint="Members can watch each other's sessions live, unless one is private." lock={lock}>
          <Switch label="Teammates watch sessions" checked={synced.watching} onCheckedChange={(on) => set(`${on ? 'Let' : 'Stop letting'} teammates watch sessions?`, 'multiplayerSessions', on, on ? undefined : 'New sessions become private.')} />
        </Row>
      )}
      {synced.browser !== undefined && (
        <Row label="Open sessions in a browser" hint="When off, synced sessions open only in the desktop and phone apps." lock={readers}>
          <Switch label="Open sessions in a browser" checked={synced.browser} onCheckedChange={(on) => set(`${on ? 'Open' : 'Stop opening'} synced sessions in a browser?`, 'webSessionViewer', on)} />
        </Row>
      )}
      {synced.cloudHistory !== undefined && (
        <Row label="Cloud session history" hint="Keeps each cloud session's history for every device. Nexus does not read it." lock={lock}>
          <Switch
            label="Cloud session history"
            checked={synced.cloudHistory}
            onCheckedChange={(on) => (on ? set('Keep cloud session history?', 'cloudHistory', true) : set('Turn off cloud session history?', 'cloudHistory', false, 'This deletes the history of every cloud session in the organization. Sleeping sessions open empty until their machine wakes.', true))}
          />
        </Row>
      )}
    </Section>
  )
}
