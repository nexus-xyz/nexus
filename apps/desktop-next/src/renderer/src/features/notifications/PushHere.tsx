import { useQuery } from '@tanstack/react-query'
import { Row } from '@/features/settings'
import { setWebPush, webPush } from '@/services/webPush'
import { Switch } from '@/ui'

const KEY = ['notifications', 'push-here']

/** Whether the groups with Push on also come to this browser. Only on the website: the installed app shows its own. */
export function PushHere({ save, busy }: { save: (change: () => Promise<unknown>) => Promise<unknown>; busy: boolean }) {
  const { data: state = 'none' } = useQuery({ queryKey: KEY, queryFn: webPush, retry: false })
  if (state === 'none') return null
  return (
    <Row
      label="Push in this browser"
      anchor="web-push"
      hint={state === 'blocked' ? "Your browser blocks notifications from Nexus. Allow them in your browser's settings for this site." : 'Shown even when Nexus is closed.'}
    >
      <Switch label="Push in this browser" checked={state === 'on'} disabled={busy || state === 'blocked'} onCheckedChange={(on) => void save(() => setWebPush(on))} />
    </Row>
  )
}
