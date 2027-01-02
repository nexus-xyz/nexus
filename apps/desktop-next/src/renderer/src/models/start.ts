import { applySettings, foldSidebar } from './settings'
import { applyGlass } from './glass'
import { setAuth, useAccount } from './account'
import { setLocal, takeCloudOff, useCloudOff } from './connection'
import { startDesktop } from './desktop'
import { startBotAttention } from './botAttention'
import { surface } from './surface'
import { restoreHere } from './interface'
import { startWeb } from './web'
import { startNavigation, useNavigation } from './navigation'
import { markSeen, startArrangement } from './sessions/arrangement'
import { knownSession, useLists } from './sessions/lists'
import { startReadingFirst } from './sessions/readRecent'
import { startSaved } from './sessions/saved'
import { watchStore } from './freshStore'
import { sessionOf, startSidebar, wakeSidebar } from './sessions/sidebar'
import { onCloudRefused, reconnectCore } from '@/services/core'
import { call, on, platform } from '@/services/platform'
import { askAgain } from '@/services/query'

/** Starts the app's state, once, before the first draw. Features have registered by then. */
export function startModels() {
  applySettings()
  // The Ask Nexus panel is small and lies over other apps: it stays solid.
  if (surface === 'app') applyGlass((through) => void call('app.setGlass', { through }))
  startNavigation()
  // The other windows of the app show no sidebar, so they arrange nothing.
  if (surface === 'app') startArrangement()
  if (surface === 'app')
    startReadingFirst(() => {
      const { route } = useNavigation.getState()
      return route.name === 'session' ? route.params.session : undefined
    })
  startSidebar()
  startSaved()
  watchStore()

  on('auth.state', setAuth)
  on('auth.device', (device) => useAccount.setState({ device }))
  on('local.state', setLocal)
  on('cloud.off', takeCloudOff)
  // Gateway is asked for the cloud's sessions only while somebody looks.
  const looked = () => useCloudOff.getState().reads && void call('host.looked', { looks: !document.hidden }).catch(() => {})
  setInterval(() => !document.hidden && looked(), 60_000)
  document.addEventListener('visibilitychange', looked)
  onCloudRefused((org) => useCloudOff.setState({ org }))
  let again = false
  platform().onConnected(() => {
    // The host process came back: no reason to wait for the next try.
    if (again) reconnectCore()
    again = true
    call('host.state').then(
      ({ auth, local, gateway, cloudOff = false }) => {
        takeCloudOff(cloudOff)
        // Before the person: the lists start with them, and must know whether this computer has one.
        if (local.state === 'not-allowed') setLocal(local)
        useAccount.setState({ gateway })
        setAuth(auth)
        setLocal(local)
      },
      (error: unknown) => console.error("the host didn't answer", error),
    )
  })

  // A computer that slept or a network that came back: try now, not after the wait.
  window.addEventListener('online', () => reconnectCore())
  document.addEventListener('visibilitychange', () => {
    if (!document.hidden) {
      reconnectCore()
      askAgain()
      see()
    }
  })

  // The person reads the session on screen as it moves.
  const see = () => {
    const known = knownSession(sessionOf(useNavigation.getState().route) ?? '')
    if (known && !document.hidden) markSeen(known.row)
  }
  // "Restore default interface", from this window or another one (models/interface.ts).
  on('app.restoreDefaultInterface', restoreHere)
  on('app.woke', () => {
    reconnectCore()
    askAgain()
    wakeSidebar()
  })
  startDesktop()
  if (surface === 'app') startBotAttention()
  if (surface === 'app' && platform().has.desktop) void import('./errors/take').then((m) => m.takeErrors(), () => {})
  // Once the app rests: it adds nothing to the start.
  if (surface === 'app' && !platform().has.desktop) requestIdleCallback(() => void import('./activity').then((m) => m.startActivity(), () => {}))
  startWeb()
  useLists.subscribe(see)
  useNavigation.subscribe(see)
  // In a tiny window the sidebar lies over the page, and what was picked in it is under it.
  useNavigation.subscribe(({ route }, was) => route !== was.route && foldSidebar())
}
