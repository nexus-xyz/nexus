import { Bell, BellOff } from 'lucide-react'
import { useState } from 'react'
import { Row, Section } from '@/features/settings'
import { useTick } from '@/lib/useTick'
import { useBotAttention } from '@/models/botAttention'
import { setPrefs, useDesktop } from '@/models/desktop'
import { failed } from '@/models/notices'
import { knownSession } from '@/models/sessions'
import { call } from '@/services/platform'
import { Button, Chevron, Menu, MenuContent, MenuItem, MenuTrigger, Select, type SelectOption, Switch } from '@/ui'

const KINDS = [
  ['needsYou', 'Needs input', 'Approvals, questions, and requests for a secret or the browser.'],
  ['finished', 'Finished', undefined],
  ['failed', 'Errors', undefined],
] as const

const PULLS: SelectOption<'untaken' | 'every' | 'off'>[] = [
  { value: 'untaken', label: "Only what agents don't handle" },
  { value: 'every', label: 'Every change' },
  { value: 'off', label: 'Off' },
]

// This computer's clock, not Gateway's: the main process holds the pause against it.
const now = () => Date.now()
const HOUR = 3_600_000
/** Far enough that only Resume ends it: the last moment a date can hold. */
const RESUMED = 8_640_000_000_000_000
const PAUSES = [
  ['1 hour', () => now() + HOUR],
  ['8 hours', () => now() + 8 * HOUR],
  ['Until I resume', () => RESUMED],
] as const
const until = new Intl.DateTimeFormat(undefined, { weekday: 'short', hour: 'numeric', minute: '2-digit' })

/** Nothing on this computer tells anything until then. */
export function Pause() {
  const prefs = useDesktop((s) => s.state?.prefs.notify)
  const [tried, setTried] = useState<boolean>()
  useTick(30_000)
  if (!prefs) return null
  const { pausedUntil } = prefs
  const paused = pausedUntil !== null && pausedUntil > now() ? pausedUntil : null
  const set = (to: number | null) => void setPrefs({ notify: { pausedUntil: to } })
  return (
    <Section>
      <Row
        anchor="pause"
        icon={paused ? BellOff : Bell}
        label={paused === RESUMED ? 'Paused until you resume' : paused ? `Paused until ${until.format(paused)}` : prefs.sessions ? 'Session notifications are on' : 'Session notifications are off'}
        hint={tried === false ? <span role="alert">This computer can&apos;t show notifications, so they appear in the Nexus window.</span> : paused ? 'No notifications on this computer until then.' : undefined}
      >
        <Button size="sm" onClick={() => void call('app.desktop.tryNotification').then(({ shown }) => setTried(shown), failed("Couldn't show it"))}>
          Send a test
        </Button>
        {paused ? (
          <Button size="sm" onClick={() => set(null)}>
            Resume
          </Button>
        ) : (
          <Menu>
            <MenuTrigger asChild>
              <Button size="sm">
                Pause
                <Chevron open />
              </Button>
            </MenuTrigger>
            <MenuContent align="end">
              {PAUSES.map(([label, end]) => (
                <MenuItem key={label} onSelect={() => set(end())}>
                  {label}
                </MenuItem>
              ))}
            </MenuContent>
          </Menu>
        )}
      </Row>
    </Section>
  )
}

/** What this computer tells about sessions and bots. It is kept here, not in the account. */
export function YourWork() {
  const prefs = useDesktop((s) => s.state?.prefs.notify)
  const bots = useBotAttention((s) => s.news?.bots)
  if (!prefs) return null
  const set = (notify: Partial<typeof prefs>) => void setPrefs({ notify })
  return (
    <>
      <Section title="Your sessions" anchor="computer">
        <Row label="Session notifications" hint="You aren't notified about the session you have open.">
          <Switch label="Session notifications" checked={prefs.sessions} onCheckedChange={(sessions) => set({ sessions })} />
        </Row>
        {prefs.sessions && (
          <>
            {KINDS.map(([id, label, hint]) => (
              <Row key={id} nested label={label} hint={hint}>
                <Switch label={label} checked={prefs[id]} onCheckedChange={(on) => set({ [id]: on })} />
              </Row>
            ))}
            <Row nested label="Pull requests" hint="Failed checks, requested changes and conflicts.">
              <Select label="Pull requests" value={prefs.pull} onValueChange={(pull) => set({ pull })} options={PULLS} />
            </Row>
            <Row nested label="Cloud sessions">
              <Switch label="Cloud sessions" checked={prefs.servers} onCheckedChange={(servers) => set({ servers })} />
            </Row>
          </>
        )}
        <Row label="Bot notifications" hint="When a bot needs your input or its run fails.">
          <Switch label="Bot notifications" checked={prefs.bots} onCheckedChange={(bots) => set({ bots })} />
        </Row>
      </Section>
      {prefs.muted.length > 0 && (
        <Section title="Muted" anchor="muted" foot="You're still notified when a muted session or bot needs your input.">
          {prefs.muted.map((session) => (
            <Row key={session} label={knownSession(session)?.row.title || bots?.find(({ id }) => id === session)?.name || "A session or bot that isn't in your list"}>
              <Button size="sm" onClick={() => set({ muted: prefs.muted.filter((id) => id !== session) })}>
                Unmute
              </Button>
            </Row>
          ))}
        </Section>
      )}
    </>
  )
}
