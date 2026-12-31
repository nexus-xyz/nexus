import { Loaded, Options, Row, Section, useSave } from '@/features/settings'
import { navigate } from '@/models/navigation'
import { isPhone } from '@/models/settings'
import { call } from '@/services/platform'
import { Select } from '@/ui'
import { AUTO_JOIN, type Meetings as Set, type Place, PLACES } from '@shared/rest/nexus'
import { useMeetings, useRunsOn } from './parts'

// Where Nexus is at work for the person: the machine it runs on, and the calls it joins. Each shows only where the
// server offers it, and each shows what the server has: a change that fails says so and the old value stays.

const PLACE: Record<Place, { label: string; hint: string }> = {
  cloud: { label: 'Nexus Cloud', hint: 'Works while your computer sleeps.' },
  'this-computer': { label: 'This computer', hint: 'Free and private. Routines wait while it sleeps.' },
  'own-machine': { label: 'Your own machine', hint: 'Always on. You run it.' },
}

export function RunsOn() {
  const query = useRunsOn()
  const save = useSave(['nexus', 'runs-on'])
  if (query.isError && !query.data) return <Section title="Runs on"><Loaded query={query} what="where Nexus runs">{() => null}</Loaded></Section>
  const now = query.data
  if (!now) return null
  const said = now.limited ? 'Your organization no longer allows the place you chose, so Nexus runs on another one.' : now.unread ? "Couldn't read your organization's limit, so only Nexus Cloud is open for now." : undefined
  return (
    <Section title="Runs on" anchor="runs-on" action={save.status} foot={said}>
      <Options<Place>
        label="Runs on"
        value={now.place}
        disabled={save.busy}
        options={PLACES.map((place) => ({ value: place, ...PLACE[place], lock: now.allowed.includes(place) ? undefined : 'Your organization does not allow this.' }))}
        onPick={(place) => void save.save(() => call('nexus.setRunsOn', { place }))}
      />
    </Section>
  )
}

const JOIN: Record<Set['autoJoin'], string> = { off: 'Off', all: 'All my meetings', all_except_one_on_one: 'All except one-on-ones' }

export function Meetings() {
  const query = useMeetings()
  const save = useSave(['nexus', 'meetings'])
  if (query.isError && !query.data) return <Section title="Meetings"><Loaded query={query} what="the meetings">{() => null}</Loaded></Section>
  const now = query.data
  if (!now) return null
  const set = (change: Parameters<typeof call<'nexus.setMeetings'>>[1]) => void save.save(() => call('nexus.setMeetings', change))
  return (
    <Section title="Meetings" anchor="meetings" action={save.status}>
      <Row label="Calendar and notes" open={() => navigate('meetings')} />
      <Row label="Join my meetings" hint={`Nexus joins your Google Meet calls without a ${isPhone() ? 'tap' : 'click'}.`}>
        <Select label="Join my meetings" value={now.autoJoin} disabled={save.busy} options={AUTO_JOIN.map((value) => ({ value, label: JOIN[value] }))} onValueChange={(autoJoin) => set({ autoJoin: autoJoin as Set['autoJoin'] })} />
      </Row>
      <Row label="Meetings with outside guests" hint={!now.stricter && 'Internal only keeps it out of calls with outside people.'} lock={now.stricter && 'Your organization allows internal meetings only.'}>
        <Select
          label="Meetings with outside guests"
          value={now.stricter ? 'internal_only' : now.externalGuests}
          disabled={save.busy || now.stricter}
          options={[{ value: 'allowed', label: 'Allowed' }, { value: 'internal_only', label: 'Internal only' }]}
          onValueChange={(externalGuests) => set({ externalGuests: externalGuests as Set['externalGuests'] })}
        />
      </Row>
    </Section>
  )
}
