import { useQuery } from '@tanstack/react-query'
import { useState } from 'react'
import { confirm, Loaded, Note, Row, Section } from '@/features/settings'
import { useAccess } from '@/models/access'
import { call } from '@/services/platform'
import { Select, Switch } from '@/ui'
import type { BotRules as Bots, MeetingRules as Meetings } from '@shared/rest/policy'

const TRUST = [['never', 'Never sends'], ['ask_first', 'Asks first'], ['replies', 'Sends replies'], ['trusted', 'Trusted']] as const
const GUESTS = [['allowed', 'Allowed'], ['internal_only', 'Internal only']] as const
const options = <V extends string>(all: readonly (readonly [V, string])[]) => all.map(([value, label]) => ({ value, label }))

/** What bots and meeting notes may do, for the organization or one team. */
export function BotRules() {
  const access = useAccess()
  const teams = useQuery({ queryKey: ['teams', 'tree'], queryFn: () => call('teams.tree'), retry: false, enabled: !access.personal })
  const [scope, setScope] = useState('organization')
  // A team's slug comes after a colon, so that no team can be named as the organization is.
  const team = scope.startsWith('team:') ? scope.slice(5) : undefined
  const manage = access.can('policy.manage')
  return (
    <>
      {!manage && <Note>Only owners and admins can change this.</Note>}
      {!!teams.data?.length && (
        <div className="mb-6 flex flex-wrap items-center gap-3">
          <Select label="Rules for" value={scope} onValueChange={setScope} options={[{ value: 'organization', label: 'Organization' }, ...teams.data.map((t) => ({ value: `team:${t.slug}`, label: `Team ${t.name}` }))]} />
          <span className="text-hint text-muted-foreground">Someone in several teams gets the strictest of each.</span>
        </div>
      )}
      <Sections key={scope} team={team} lock={!manage} />
    </>
  )
}

function Sections({ team, lock }: { team?: string; lock: boolean }) {
  const bots = useQuery({ queryKey: ['bot-rules', team], queryFn: () => call('policy.bots', { team }) })
  const meetings = useQuery({ queryKey: ['meeting-rules', team], queryFn: () => call('policy.meetings', { team }) })
  const whose = team ? 'this team' : 'everyone'
  const setBots = (title: string, action: string, change: Partial<Bots>) => confirm({ title, body: change.enabled === false ? `Every personal bot stops for ${whose}, Nexus included.` : `It applies to ${whose}.`, action, run: () => call('policy.setBots', { team, change }) })
  const setMeetings = (title: string, action: string, change: Partial<Meetings>) => confirm({ title, body: `It applies to ${whose}.`, action, run: () => call('policy.setMeetings', { team, change }) })
  return (
    <>
      <Loaded query={bots} what="the bot rules">
        {(rules) =>
          rules && (
            <Section title="Bots" anchor="bot-rules" hint="Personal bots, Nexus included. Company bots follow the organization's model policy.">
              <Row label="Personal bots" lock={lock}>
                <Switch label="Personal bots" checked={rules.enabled} onCheckedChange={(enabled) => setBots(enabled ? 'Turn personal bots on?' : 'Stop every personal bot?', enabled ? 'Turn bots on' : 'Stop bots', { enabled })} />
              </Row>
              <Row label="Highest trust" hint="What a bot may send without asking." lock={lock}>
                <Select label="Highest trust" value={rules.trustCap} options={options(TRUST)} onValueChange={(trustCap) => setBots('Change how much bots are trusted?', 'Change trust', { trustCap: trustCap as Bots['trustCap'] })} />
              </Row>
              <Row label="Message other people's bots" hint="Whether a bot may message another person's bots and sessions." lock={lock}>
                <Switch label="Message other people's bots" checked={rules.crossOwnerMessaging} onCheckedChange={(crossOwnerMessaging) => setBots(crossOwnerMessaging ? "Let bots message other people's bots?" : "Stop bots messaging other people's bots?", crossOwnerMessaging ? 'Allow messages' : 'Stop messages', { crossOwnerMessaging })} />
              </Row>
            </Section>
          )
        }
      </Loaded>
      <Loaded query={meetings} what="the meeting rules">
        {(rules) =>
          rules && (
            <Section title="Meetings" anchor="meeting-rules">
              <Row label="Meeting notes" hint="When off, no new notes are taken. Notes already taken stay readable." lock={lock}>
                <Switch label="Meeting notes" checked={rules.enabled} onCheckedChange={(enabled) => setMeetings(`Turn meeting notes ${enabled ? 'on' : 'off'}?`, enabled ? 'Turn notes on' : 'Turn notes off', { enabled })} />
              </Row>
              <Row label="Meetings with outside guests" hint="Internal only keeps Nexus out of calls with people outside the organization." lock={lock}>
                <Select label="Meetings with outside guests" value={rules.externalGuests} options={options(GUESTS)} onValueChange={(externalGuests) => setMeetings('Change which meetings get notes?', externalGuests === 'internal_only' ? 'Keep to internal' : 'Allow guests', { externalGuests: externalGuests as Meetings['externalGuests'] })} />
              </Row>
              <Row label="Ask before recording outside guests" hint="The desktop app asks first." lock={lock}>
                <Switch label="Ask before recording outside guests" checked={rules.askBeforeExternals} onCheckedChange={(askBeforeExternals) => setMeetings(`${askBeforeExternals ? 'Ask' : 'Stop asking'} before recording outside guests?`, askBeforeExternals ? 'Ask first' : 'Stop asking', { askBeforeExternals })} />
              </Row>
            </Section>
          )
        }
      </Loaded>
      {bots.data === null && meetings.data === null && <Note>Rules for bots and meetings are unavailable.</Note>}
    </>
  )
}
