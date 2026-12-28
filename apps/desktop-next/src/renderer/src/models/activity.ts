import { call } from '@/services/platform'
import { queryClient } from '@/services/query'
import { activityOf, type Surface } from '@shared/activity'
import { useAccount } from './account'
import { mayReport } from './errors/choice'
import { useNavigation } from './navigation'
import { toolShown } from './pane'
import { samePerson } from './scope'
import { knownSession } from './sessions'
import { artifactOf } from './workbench/artifacts'

// In a browser only: tells Nexus once a minute that the person uses the app, by the website's own rules (its
// components/nexus-ui/usage-signals.tsx). Nothing goes, and no timer runs, in a tab that is hidden.

const MINUTE = 60_000
const LOOK = 15_000
/** So long what the page already read of the organization's lock is good enough. */
const LOCK = 5 * MINUTE
/** Not `scroll`: the app scrolls by itself, after an answer that grows. */
const ACTIONS = ['keydown', 'pointerdown', 'wheel', 'touchstart'] as const

/** What the person looks at, as Nexus counts it. */
export function surfaceNow(): Surface {
  const { route } = useNavigation.getState()
  switch (route.name) {
    case 'home':
    case 'nexus':
    case 'channel':
    case 'channels':
      return 'chat'
    case 'pull':
      return 'review'
    case 'library':
      return route.params.open ? 'pages' : 'other'
    case 'session': {
      const { session } = route.params
      if (toolShown(session) === 'artifacts' && artifactOf(session).open) return 'pages'
      return knownSession(session)?.row.kind === 'chat' ? 'chat' : 'code'
    }
    default:
      return 'other'
  }
}

let acted = -Infinity
let told = -Infinity

async function look() {
  const now = Date.now()
  if (now - told < MINUTE || now - acted > MINUTE) return
  if (document.hidden || !document.hasFocus() || useAccount.getState().auth.status !== 'signed-in') return
  // Now, so that whatever comes of it, the next look is a minute away.
  told = now
  const surface = surfaceNow()
  const still = samePerson()
  const { errorLock } = await queryClient.fetchQuery({ queryKey: ['org'], queryFn: () => call('org.settings'), staleTime: LOCK, retry: false })
  // A browser has one switch, whatever the kind.
  if (!(await mayReport(errorLock, 'crash'))) return
  const { version } = await call('app.info')
  if (still()) await call('errors.active', activityOf(surface, version, navigator.userAgent))
}
const quietly = () => void look().catch(() => {})

export function startActivity() {
  const act = () => {
    acted = Date.now()
    quietly()
  }
  for (const name of ACTIONS) window.addEventListener(name, act, { passive: true, capture: true })
  let timer: ReturnType<typeof setInterval> | undefined
  const rest = () => {
    clearInterval(timer)
    timer = document.hidden ? undefined : setInterval(quietly, LOOK)
  }
  document.addEventListener('visibilitychange', rest)
  rest()
}
