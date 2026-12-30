import { useEffect } from 'react'
import { useQuery } from '@tanstack/react-query'
import { part } from '@/models/registry'
import { onScopeReset } from '@/models/scope'
import { useBoard, useMarks } from './access'

export { useBoard } from './access'

let stop: (() => void) | undefined
function stopFollowing() {
  stop?.()
  stop = undefined
}
onScopeReset(stopFollowing)

/** The rail needs the unread dot only after the account has access to Channels. */
export function useUnreadDirect(): boolean {
  const me = useBoard()?.me
  const { data: follow } = useQuery({
    queryKey: ['channel-feed'],
    queryFn: async () => (await import('./board')).follow,
    enabled: !!me,
    staleTime: Infinity,
  })
  useEffect(() => {
    if (!me || !follow) return
    stopFollowing()
    const close = follow(me)
    stop = close
    return () => {
      if (stop === close) stopFollowing()
    }
  }, [me, follow])
  return useMarks((marks) => marks.paths.some((path) => path.startsWith('dm/')) || !!marks.mentions?.length)
}

/** Not in the first load: only who has channels sees them. */
export const ChannelActions = part(() => import('./components/ChannelNav').then((m) => m.ChannelActions))
export const ChannelNav = part(() => import('./components/ChannelNav').then((m) => m.ChannelNav))
