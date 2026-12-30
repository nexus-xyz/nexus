import { useInfiniteQuery } from '@tanstack/react-query'
import { Loaded, Row, Section, Status } from '@/features/settings'
import { navigate } from '@/models/navigation'
import { call } from '@/services/platform'
import { Button, EmptyState } from '@/ui'
import { whole } from './useMeetings'
import { attendeesOf, momentOf, stateOf } from './words'

export const useNotes = () => useInfiniteQuery({ queryKey: ['meetings', 'list'], queryFn: ({ pageParam }) => call('meetings.list', { after: pageParam }), initialPageParam: undefined as string | undefined, getNextPageParam: (last) => last.next, refetchOnWindowFocus: true })

/** Every meeting that the person recorded or was invited to, newest first. */
export function Notes() {
  const list = useNotes()
  return (
    <Loaded query={whole(list, list.data?.pages.flatMap((page) => page.meetings))} what="your meetings" rows={6} isEmpty={(all) => all.length === 0} empty={<EmptyState title="No notes yet" description="Add Nexus to a call, and its notes show here." />}>
      {(all) => (
        <>
          <Section>
            {all.map((one) => {
              const { word, tone } = stateOf(one.state, one.bot)
              return (
                <Row key={one.id} label={one.title || 'No title'} hint={[momentOf(one.startedAt), attendeesOf(one), !one.mine && `${one.bot ? 'added' : 'recorded'} by ${one.by.name || 'a member'}`].filter(Boolean).join(' · ')} open={() => navigate('meeting', { meeting: one.id })}>
                  <Status tone={tone}>{word}</Status>
                </Row>
              )
            })}
          </Section>
          {list.hasNextPage && (
            <Button size="sm" loading={list.isFetchingNextPage} onClick={() => void list.fetchNextPage()}>
              {list.isFetchNextPageError ? 'Try again' : 'Show more'}
            </Button>
          )}
        </>
      )}
    </Loaded>
  )
}
