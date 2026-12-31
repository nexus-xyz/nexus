import { navigate, useNavigation } from './navigation'
import { openOverlay } from './overlay'
import { archiveSessions, familyOf, hasTurn, knownSession, sessionOf, stopTurn, useLists } from './sessions'

/** The sessions under `session` that are still open. */
function openUnder(session: string) {
  const { sessions, beside } = useLists.getState()
  return familyOf(sessions, session).filter((row) => row.id !== session && !row.archived && !beside.has(row.id))
}

async function put(ids: readonly string[]) {
  const open = sessionOf(useNavigation.getState().route)
  if (open && ids.includes(open)) navigate('home')
  await archiveSessions(ids)
}

/** Archives a session. One with open subsessions asks whether they go too; what still runs in them stops first. */
export function archive(session: string) {
  const under = openUnder(session)
  const own = knownSession(session)?.row
  if (!own || !under.length) return void put([session])
  const works = [own, ...under].some(hasTurn)
  openOverlay('confirm', {
    ask: {
      title: `Archive “${own.title}”?`,
      body: `It has ${under.length === 1 ? 'an open subsession' : `${under.length} open subsessions`}.${works ? ' Archiving all of them stops what still runs.' : ''}`,
      action: under.length === 1 ? 'Archive both' : 'Archive all',
      run: async () => {
        const all = [own, ...under].map(({ id }) => id)
        await Promise.all(all.filter((id) => hasTurn(knownSession(id)?.row)).map(stopTurn))
        await put(all)
      },
      other: { label: 'Only this session', run: () => put([session]) },
    },
  })
}
