import { movedAt } from '@shared/view-models'
import { useNavigation } from '../navigation'
import { onScopeReset } from '../scope'
import { knownSession, useLists } from './lists'
import { readTail } from './live'
import { signedIn } from './readRecent'

// What a person is likely to open next is read before they do (./live.ts, `tails`): the sessions that moved last, and on
// a touch screen, which has no pointer to rest on a row, those whose rows are on it. It reads what is stored, so it
// wakes no cloud machine.

/** How many of the latest sessions are read: two calls each, one session at a time. */
const RECENT = 8
/** After the list came, so that what is on screen is first. */
const AFTER = 1_500
/** How often a touch screen is looked at, in ms. A row is read once it is there twice: each read costs the database. */
const LOOK = 700

const shown = () => {
  const { route } = useNavigation.getState()
  return route.name === 'session' ? route.params.session : undefined
}

async function readRecent() {
  const recent = [...useLists.getState().sessions.values()]
    .filter(({ row, server }) => server === 'cloud' && !row.archived && !row.parent && row.id !== shown())
    .sort((a, b) => movedAt(b.row) - movedAt(a.row))
    .slice(0, RECENT)
  for (const { row, server } of recent) {
    // A window that nobody looks at asks for nothing.
    if (document.hidden) return
    await readTail(row.id, server)
  }
}

/** The sessions whose rows a person can see: not one in a closed drawer, or under a window. */
function onScreen(): Set<string> {
  const seen = new Set<string>()
  for (const row of document.querySelectorAll<HTMLElement>('[data-session]')) {
    const { left, top, width, height } = row.getBoundingClientRect()
    if (row.contains(document.elementFromPoint(left + width / 2, top + height / 2))) seen.add(row.dataset.session!)
  }
  return seen
}

function readRows() {
  let before = new Set<string>()
  let reading = false
  const look = async () => {
    if (reading || document.hidden || !signedIn()) return
    const now = onScreen()
    const stayed = [...now].filter((session) => before.has(session))
    before = now
    reading = true
    for (const session of stayed) if (!document.hidden && signedIn() && knownSession(session)?.server === 'cloud') await readTail(session, 'cloud')
    reading = false
  }
  setInterval(() => void look(), LOOK)
}

let started = false
/** Starts both, once. The window of the app calls it while it is idle. */
export function readLikely() {
  if (started) return
  started = true
  let done = false
  let timer: ReturnType<typeof setTimeout> | undefined
  const listed = ({ loaded }: { loaded: { cloud: boolean } }) => {
    if (done || !loaded.cloud || !signedIn()) return
    done = true
    timer = setTimeout(() => void readRecent(), AFTER)
  }
  listed(useLists.getState())
  useLists.subscribe(listed)
  onScopeReset(() => {
    clearTimeout(timer)
    done = false
  })
  if (window.matchMedia?.('(hover: none)').matches) readRows()
}
