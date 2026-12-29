import { navigate, type Route, useNavigation } from '@/models/navigation'
import { knownSession } from '@/models/sessions'
import { scopedStore } from '@/models/scope'

// The Channels tab reopens the conversation last on screen, and Work gives back the session or page it covered.
export const CONVERSATION_ROUTES = ['channel', 'channels'] as const
export const WORK_ROUTES = ['home', 'new-schedule', 'project', 'session', 'pull'] as const

const useLast = scopedStore<{ channel?: Route; work?: Route }>(() => ({}))

const sessionIn = (route: Route) => (route.params as { session?: string }).session
/** A channel or a direct message, or the page that opens one. */
export const isConversation = (route: Route) => (CONVERSATION_ROUTES as readonly string[]).includes(route.name)
const isWork = (route: Route) => (WORK_ROUTES as readonly string[]).includes(route.name)

function remember(route: Route) {
  if (isConversation(route)) useLast.setState({ channel: route })
  else if (isWork(route)) useLast.setState({ work: route })
}

export function watchConversations() {
  useNavigation.subscribe(({ route }, was) => {
    if (route !== was.route) {
      remember(was.route)
      remember(route)
    }
  })
}

const go = (route: Route) => (navigate as (name: string, params: object) => void)(route.name, route.params)
const gone = (route: Route) => route.name === 'session' && !knownSession(sessionIn(route)!)

export function openChannels() {
  const { channel } = useLast.getState()
  if (!isConversation(useNavigation.getState().route)) go(channel ?? ({ name: 'channels', params: {} } as Route))
}

export function openWork() {
  if (isWork(useNavigation.getState().route)) return
  const { work } = useLast.getState()
  if (work && !gone(work)) go(work)
  else go({ name: 'home', params: {} } as Route)
}
