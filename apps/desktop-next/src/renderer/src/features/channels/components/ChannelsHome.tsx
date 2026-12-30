import { useEffect } from 'react'
import { MessageCircle } from 'lucide-react'
import { replaceRoute } from '@/models/navigation'
import { openOverlay } from '@/models/overlay'
import { Button, EmptyState, ViewBar } from '@/ui'
import { useBoard, useDirectory, useMarks } from '../board'
import { useGroups } from '../groups'
import { firstToOpen } from '../first'
import { Rows } from './Rows'
import { type Inbox } from '../activity'
import { byPriority } from '../unread'
import { Activity } from './Activity'

/** The Channels tab with no channel open yet: it opens the right one, or says that there is none. */
export function ChannelsHome({ view }: { view?: Inbox }) {
  const info = useBoard()
  const { data, isError, refetch } = useDirectory()
  const groups = useGroups()
  const unread = byPriority(useMarks())
  const channel = data && firstToOpen(data, groups, unread)
  const inbox = view === 'unread' || view === 'threads' || view === 'drafts' ? view : undefined
  useEffect(() => {
    if (channel && !inbox) replaceRoute('channel', { channel })
  }, [channel, inbox])
  if (inbox && info && data) return <Activity view={inbox} info={info} directory={data} />
  // No board at all: no channels for this person.
  const none = info === null || (!!data && !channel)
  return (
    <>
      <ViewBar>{!none && <h1 className="sr-only">Channels</h1>}</ViewBar>
      {none ? (
        <EmptyState
          page
          className="flex-1"
          icon={MessageCircle}
          title="No channels yet"
          description="Your organization's channels and your direct messages show here."
          action={
            info ? (
              <div className="flex flex-wrap justify-center gap-2">
                <Button onClick={() => openOverlay('new-channel')}>New channel</Button>
                {data?.rooms && <Button onClick={() => openOverlay('new-direct-message')}>New direct message</Button>}
              </div>
            ) : undefined
          }
        />
      ) : isError && !data ? (
        <EmptyState className="flex-1" icon={MessageCircle} title="Couldn't load your channels" action={<Button onClick={() => void refetch()}>Retry</Button>} />
      ) : !data ? (
        <Rows />
      ) : null}
    </>
  )
}
