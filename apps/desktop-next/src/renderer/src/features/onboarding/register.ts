import { ListChecks } from 'lucide-react'
import { goesWithout, standingOf, useAccount } from '@/models/account'
import { setPrefs, useDesktop } from '@/models/desktop'
import { defineMenuItem } from '@/models/registry'
import { surface } from '@/models/surface'
import { orgPath, site } from '@/services/site'
import { goTo, stepsNow, useHere } from './state'
import { firstRun } from './steps'

defineMenuItem({ id: 'person.setup', menu: 'person', label: 'Set up Nexus', icon: ListChecks, order: 40, when: () => useAccount.getState().auth.status === 'signed-in' || goesWithout(), run: () => goTo(stepsNow()[0]!) })

// Somebody who comes in here for the first time, with an account or without, gets the steps. Who is signed in already when the app first starts
// comes from the other Nexus app, and knows them.
let sawSignedOut = false
function look() {
  const { auth } = useAccount.getState()
  const saved = useDesktop.getState().state?.prefs.onboarding
  if (standingOf(auth) === 'out') sawSignedOut = true
  const next = saved === undefined ? undefined : firstRun(saved, auth, sawSignedOut)
  if (next) void setPrefs({ onboarding: next })
}
if (surface === 'app') {
  useAccount.subscribe(look)
  useDesktop.subscribe(look)
  // On the website, whether they are new is asked. Only on the way to New session: a link to something else opens that.
  if (site?.fresh && site.agent && useHere.getState().step === null && location.pathname.replace(/\/$/, '') === orgPath(site.org)) {
    useHere.setState({ deciding: true })
    void import('./onWeb').then((m) => m.decideOnWeb()).catch(() => useHere.setState({ deciding: false }))
  }
}
