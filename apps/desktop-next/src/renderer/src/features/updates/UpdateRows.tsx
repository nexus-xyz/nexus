import { useQuery } from '@tanstack/react-query'
import type { DesktopState, UpdateState } from '@shared/contract'
import { Row, Section } from '@/features/settings'
import { setPrefs } from '@/models/desktop'
import { failed } from '@/models/notices'
import { openOverlay } from '@/models/overlay'
import { call } from '@/services/platform'
import { Badge, Button, LogoMarkSmall, Segmented, Switch } from '@/ui'
import { download, restart } from './restart'

const CHANNELS: { value: 'stable' | 'beta'; label: string }[] = [
  { value: 'stable', label: 'Stable' },
  { value: 'beta', label: 'Beta' },
]

const time = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' })
function words(update: UpdateState): string {
  switch (update.phase) {
    case 'off':
      return "This version can't update itself."
    case 'idle':
      return update.checkedAt ? `Up to date · checked ${time.format(update.checkedAt)}` : 'Not checked yet.'
    case 'checking':
      return 'Checking…'
    case 'downloading':
      return `Downloading ${update.version}: ${update.percent}%`
    case 'ready':
      return `Nexus ${update.version} is ready. It installs when you restart Nexus.`
    case 'available':
      return `Nexus ${update.version} is available. Download it, then open the file to install it.`
    case 'error':
      return `Update failed. ${update.message}`
  }
}

/** What this build is, and how it gets the next one. */
export function UpdateRows({ state: { update, prefs, channels, updatesByHand: byHand } }: { state: DesktopState }) {
  const info = useQuery({ queryKey: ['app.info'], queryFn: () => call('app.info'), staleTime: Infinity })
  const off = update.phase === 'off'
  return (
    <Section>
      <Row
        anchor="updates"
        lead={
          <span aria-hidden className="flex size-11 shrink-0 items-center justify-center rounded-md bg-primary text-primary-foreground">
            <LogoMarkSmall className="size-6" />
          </span>
        }
        label={
          <span className="flex flex-wrap items-center gap-2 font-medium">
            Nexus {info.data?.version ?? '…'} {info.data?.version.includes('-') && <Badge>Beta</Badge>}
          </span>
        }
        hint={
          <span role="status" className={update.phase === 'error' ? 'text-destructive' : undefined}>
            {words(update)}
          </span>
        }
      >
        {(update.phase === 'ready' || update.phase === 'available') && update.notes && (
          <Button size="sm" variant="ghost" onClick={() => openOverlay('release-notes', { version: update.version, notes: update.notes! })}>
            What&apos;s new
          </Button>
        )}
        {update.phase === 'ready' ? (
          <Button size="sm" variant="primary" onClick={() => void restart()}>
            Restart to update
          </Button>
        ) : update.phase === 'available' ? (
          <Button size="sm" variant="primary" onClick={() => void download()}>
            Download
          </Button>
        ) : (
          <Button size="sm" disabled={off} loading={update.phase === 'checking' || update.phase === 'downloading'} onClick={() => void call('app.desktop.checkForUpdates').catch(failed("Couldn't check"))}>
            Check for updates
          </Button>
        )}
      </Row>
      {!off && (
        <>
          <Row label={byHand ? 'Check for updates automatically' : 'Automatic updates'} hint={byHand ? 'You download and install each update yourself.' : 'Updates download automatically. You choose when to restart.'}>
            <Switch label={byHand ? 'Check for updates automatically' : 'Automatic updates'} checked={prefs.updates.automatic} onCheckedChange={(automatic) => void setPrefs({ updates: { automatic } })} />
          </Row>
          {channels.length > 1 && (
            <Row anchor="update-channel" label="Update channel" hint="Beta gets new features first, but has more problems.">
              <Segmented size="sm" label="Update channel" value={prefs.updates.channel} options={CHANNELS} onValueChange={(channel) => void setPrefs({ updates: { channel } })} />
            </Row>
          )}
        </>
      )}
    </Section>
  )
}
