import { signOut, useSignedIn } from '@/models/account'
import { useDesktop } from '@/models/desktop'
import { failed } from '@/models/notices'
import { call, platform } from '@/services/platform'
import { Button } from '@/ui'
import { Card } from './Card'
import type { useNotices } from './state'

const open = (url: string) => void call('app.openExternal', { url }).catch(failed("Couldn't open the browser"))
const DOWNLOAD = 'https://nexus.inc/download'

/** A withdrawn build before anything, then Nexus's notices, one at a time. */
export function Notices({ revoked, notice, server, dismiss, checking, checkFailed, again, onClose }: ReturnType<typeof useNotices> & { onClose(text: string): void }) {
  const account = useSignedIn()
  const update = useDesktop((s) => s.state?.update)
  const phase = update?.phase
  const busy = checking || phase === 'checking' || phase === 'downloading'
  const check = () => {
    if (platform().has.desktop) void call('app.desktop.checkForUpdates').catch(failed("Couldn't check for updates"))
    again()
  }
  if (revoked)
    return (
      <Card
        title="This version of Nexus is no longer supported"
        actions={
          <>
            {account && <Button size="sm" onClick={() => void signOut()}>Sign out</Button>}
            <Button size="sm" loading={busy} onClick={check}>Check again</Button>
            <Button size="sm" variant={phase === 'ready' ? 'secondary' : 'primary'} onClick={() => open(DOWNLOAD)}>Download</Button>
            {phase === 'ready' && <Button size="sm" variant="primary" onClick={() => void call('app.desktop.restartToUpdate').catch(failed("Couldn't restart"))}>Restart to update</Button>}
          </>
        }
      >
        {revoked}
        {!busy && checkFailed && <p role="alert">Couldn&apos;t check whether this version is supported.</p>}
        {!busy && update?.phase === 'error' && <p role="alert">{update.message}</p>}
      </Card>
    )
  if (notice)
    return (
      <Card
        title={notice.title}
        actions={
          <>
            <Button size="sm" onClick={() => dismiss(notice.id)}>Dismiss</Button>
            {notice.url && <Button size="sm" variant="primary" onClick={() => open(notice.url!)}>Open</Button>}
          </>
        }
      >
        {notice.message}
      </Card>
    )
  if (server)
    return (
      <Card
        title={server.required ? 'Update Nexus' : 'From Nexus'}
        actions={
          <>
            <Button size="sm" onClick={() => onClose(server.text)}>Close</Button>
            <Button size="sm" variant="primary" onClick={() => open(server.url ?? DOWNLOAD)}>{server.url ? 'Open' : 'Download'}</Button>
          </>
        }
      >
        {server.text}
      </Card>
    )
  return null
}
