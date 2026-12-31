import { useQuery } from '@tanstack/react-query'
import { Loaded, Row, Section, Status, useSave, useWeb } from '@/features/settings'
import { useAccess } from '@/models/access'
import { setErrorReports, useErrorReports } from '@/models/errors/choice'
import { navigate } from '@/models/navigation'
import { call, platform } from '@/services/platform'
import { Switch } from '@/ui'
import { useDesktopData } from './data'
import { SwitchRow } from './EngineSettings'
import { useHistorySetting } from './history'
import { OUTSIDE_HINT, outsideChange, useOutsideAccess } from './outside'

/** What Nexus reads here, who may drive it, and where the rest of a person's privacy is set. */
export function Privacy() {
  const { signedIn, personal } = useAccess()
  const web = useWeb()
  const go = (section: string, row?: string) => () => navigate('settings', row ? { section, row } : { section })
  return (
    <>
      {platform().has.localEngine && <Here />}
      {signedIn && (
        <Section title="Your account">
          {!personal && <Online />}
          <Row label="Trusted devices" hint="They can read your synced sessions." open={() => web.open('/settings/devices')} away />
          <Row label="Sharing and retention" open={go('general', 'sharing')} />
        </Section>
      )}
      {signedIn && <Errors />}
    </>
  )
}

/** Whether teammates see the person online. Gateway keeps it. */
function Online() {
  const presence = useQuery({ queryKey: ['presence'], queryFn: () => call('members.presenceSettings'), retry: false })
  const save = useSave(['presence'], ['team'])
  if (!presence.data) return null
  return (
    <Row anchor="show-online" label="Show when I'm online" hint="Teammates can see when Nexus is open and what you're working on. They can't see your content.">
      {save.status}
      <Switch label="Show when I'm online" checked={presence.data.visible} disabled={save.busy} onCheckedChange={(visible) => void save.save(() => call('members.setPresence', { visible }))} />
    </Row>
  )
}

/** What breaks in the app itself. shared/errorReport.ts lists what is sent. */
function Errors() {
  return (
    <Section title="Diagnostics">
      {platform().has.desktop ? (
        <>
          <Reports kind="crash" anchor="error-reports" label="Send crash reports" hint="They never include your messages, code or files. When off, Nexus asks after a crash." />
          <Reports kind="error" anchor="other-errors" label="Send other error reports" hint="When something goes wrong without a crash. They never include your messages, code or files." />
        </>
      ) : (
        <Reports kind="crash" anchor="error-reports" label="Send crash and error reports" hint="They never include your messages, code or files. This also tells Nexus when you use the app, and which part." />
      )}
    </Section>
  )
}

function Reports({ kind, label, ...row }: { kind: 'crash' | 'error'; anchor: string; label: string; hint: string }) {
  const { on, lock } = useErrorReports(kind)
  return (
    <Row {...row} label={label} lock={lock}>
      {on !== undefined && <Switch label={label} checked={on} onCheckedChange={(on) => setErrorReports(on, kind)} />}
    </Row>
  )
}

/** Conversations of other coding agents. Off until the person turns it on. */
function History() {
  const { on, lock, canChange, older } = useHistorySetting()
  const row = { anchor: 'history', label: 'Show Claude Code and Codex conversations', hint: 'Nothing leaves this computer. Nexus only reads the titles and folders.' + (older && !lock ? ' Update Nexus on this computer to change this.' : ''), ...(lock && { lock }) }
  if (canChange && on !== undefined) return <SwitchRow {...row} on={on} change={(localHistory) => ({ localHistory })} />
  return (
    <Row {...row}>
      <Status tone={on ? 'good' : 'quiet'}>{on === undefined ? 'Loading…' : on ? 'On' : 'Off'}</Status>
    </Row>
  )
}

/** Other programs of the person's, such as the nexus CLI. Off until the person turns it on. */
function Outside() {
  const { on, canChange } = useOutsideAccess()
  const label = 'Let other apps control sessions'
  if (canChange && on !== undefined) return <SwitchRow anchor="outside-access" label={label} hint={OUTSIDE_HINT} on={on} change={outsideChange} />
  return (
    <Row anchor="outside-access" label={label} hint={OUTSIDE_HINT}>
      <Status tone={on ? 'good' : 'quiet'}>{on ? 'On' : 'Off'}</Status>
    </Row>
  )
}

function Here() {
  const data = useDesktopData()
  return (
    <Loaded query={data} what="what this computer shares">
      {() => (
        <Section title="This computer">
          <History />
          <Outside />
        </Section>
      )}
    </Loaded>
  )
}
