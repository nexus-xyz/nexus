import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { DangerRow, More, Row, Section, Waiting } from '@/features/settings'
import { setFollowEdits, setVim, useSettings } from '@/models/settings'
import { plain, setPrefs, useDesktop } from '@/models/desktop'
import { failed } from '@/models/notices'
import { call, platform } from '@/services/platform'
import { Button, Switch } from '@/ui'

/** What the installed app does here, also while none of its windows is open. */
export function ThisComputer() {
  const followEdits = useSettings((s) => s.followEdits)
  const vim = useSettings((s) => s.vim)
  const state = useDesktop((s) => s.state)
  const settings = useQuery({ queryKey: ['desktop-data'], queryFn: () => call('local.desktopData') }).data?.settingsPath
  if (!state) return <Waiting />
  const { prefs, tray, links } = state
  const mac = platform().os === 'mac'
  const place = mac ? 'menu bar' : 'tray'
  const claim = (on: boolean) => void call('app.desktop.claimLinks', { on }).catch((error: unknown) => failed("Couldn't change it")(plain(error)))
  return (
    <>
      <Section title="While agents work" foot="To change when one session keeps it awake, right-click it in the sidebar.">
        <Row anchor="awake" label="Keep this computer awake" hint="It still sleeps when you close the lid.">
          <Switch label="Keep this computer awake" checked={prefs.keepAwake} onCheckedChange={(keepAwake) => void setPrefs({ keepAwake })} />
        </Row>
        <Row anchor="display" nested label="Keep the display on">
          <Switch label="Keep the display on" checked={prefs.keepDisplayOn} onCheckedChange={(keepDisplayOn) => void setPrefs({ keepDisplayOn })} />
        </Row>
        <Row anchor="keep-agents" label="Keep agents running when Nexus quits" hint="When this is off, Nexus asks before it stops them.">
          <Switch label="Keep agents running when Nexus quits" checked={prefs.keepAgents} onCheckedChange={(keepAgents) => void setPrefs({ keepAgents })} />
        </Row>
        <Row anchor="follow-edits" label="Follow the agent's edits" hint="Changes opens each file as the agent edits it.">
          <Switch label="Follow the agent's edits" checked={followEdits} onCheckedChange={setFollowEdits} />
        </Row>
        <Row anchor="servers" label="Open the browser when the agent starts a server">
          <Switch label="Open the browser when the agent starts a server" checked={prefs.openServers} onCheckedChange={(openServers) => void setPrefs({ openServers })} />
        </Row>
        <CoAuthor />
      </Section>
      <Section title="Startup">
        <Row anchor="login" label="Open at login">
          <Switch label="Open at login" checked={prefs.openAtLogin} onCheckedChange={(openAtLogin) => void setPrefs({ openAtLogin })} />
        </Row>
        <Row anchor="hidden" label={`Start in the ${place}`} hint="Nexus opens without a window." lock={!tray && 'Your desktop has no tray, so Nexus always opens a window.'}>
          <Switch label={`Start in the ${place}`} checked={prefs.startHidden && tray} onCheckedChange={(startHidden) => void setPrefs({ startHidden })} />
        </Row>
      </Section>
      <Policy />
      <More holds={['vim', 'links', 'websites', 'files']}>
        <Row anchor="vim" label="Vim mode" hint="The editor starts in Normal mode: i to type, Esc to go back.">
          <Switch label="Vim mode" checked={vim} onCheckedChange={setVim} />
        </Row>
        <Row anchor="links" label="Open Nexus links in this app" hint="A link can fill in a message, but it's only sent when you send it.">
          <Switch label="Open Nexus links in this app" checked={links} onCheckedChange={claim} />
        </Row>
        <div data-anchor="websites">
          <DangerRow
            label="Clear website data"
            hint="Signs you out of every website in the Browser tool, deletes their cookies and files, and forgets the sites you let agents use."
            action="Clear…"
            confirm={{ title: 'Clear the data of all websites?', body: "You'll be signed out of every website in the Browser tool, and agents ask again before they use a site. You stay signed in to Nexus.", run: () => Promise.all([call('app.web.clear'), call('local.forgetSites')]).then(() => {}) }}
          />
        </div>
        {settings && (
          <Row anchor="files" label="Settings file" hint={<span className="selectable font-hint break-all">{settings}</span>}>
            <Button size="sm" onClick={() => void call('app.showInFolder', { path: settings })}>
              {mac ? 'Show in Finder' : 'Show in its folder'}
            </Button>
          </Row>
        )}
      </More>
    </>
  )
}

/** The person's git settings hold it, so the command line and every agent follow it too. */
function CoAuthor() {
  const client = useQueryClient()
  const key = ['co-author']
  const now = useQuery({ queryKey: key, queryFn: () => call('app.desktop.coAuthor', {}) })
  const change = useMutation({ mutationFn: (on: boolean) => call('app.desktop.coAuthor', { on }), onSuccess: (saved) => client.setQueryData(key, saved), onError: (error) => failed("Couldn't change your git settings")(plain(error)) })
  return (
    <Row anchor="co-author" label="Credit Nexus as co-author" hint="Adds a “Co-authored-by: Nexus” line to commits made in your sessions.">
      <Switch label="Credit Nexus as co-author" checked={now.data?.on ?? true} disabled={!now.data || change.isPending} onCheckedChange={(on) => change.mutate(on)} />
    </Row>
  )
}

/** What an administrator set on this computer. */
function Policy() {
  const info = useQuery({ queryKey: ['app-info'], queryFn: () => call('app.info') }).data
  const forced = [
    info?.localSaving === false && ['Saving on this computer', "Off. Files you work on aren't saved here."],
    info?.hooks === false && ['Hooks', 'Off. No hooks run.'],
    info?.organization?.pinned && ['Organization', info.organization.pinned],
    info?.organization?.switching === false && ['Switching organizations', 'Off'],
  ].filter((row): row is string[] => !!row)
  if (!forced.length) return null
  return (
    <Section title="Managed by your organization" anchor="managed">
      {forced.map(([label, value]) => (
        <Row key={label} label={label} hint={value} />
      ))}
    </Section>
  )
}
