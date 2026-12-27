import { dropCover, leaveForWebsite } from './appOff'
import { forgetPerson, rememberName } from './forgetPerson'
import { writeNothing } from './persist'
import { SiteSession } from './platform/siteSession'
import { siteTabs } from './platform/siteTabs'
import { leaveFor, onSite, site } from './site'
import { pathBar } from './siteBar'
import { clearScreen, startOver } from './startOver'

// What only the website's page has (docs/WEB.md). boot.ts loads this before the app.

onSite.bar = pathBar
if (site) {
  const whose = site
  const { person, signOut } = whose
  let session: SiteSession | undefined
  /** The app lets go of the person first, so that nothing writes what the browser then forgets. */
  const letGo = () => {
    dropCover()
    session?.leave()
    writeNothing(true)
    return forgetPerson(session?.user)
  }
  const back = () => {
    writeNothing(false)
    session?.back()
  }
  const say = siteTabs(person, { another: startOver, out: () => void letGo(), back })
  onSite.session = (gateway, tell) => (session = new SiteSession(gateway, { whose, ui: `${location.origin}/app`, tell, startOver, appOff: () => void leaveForWebsite(), met: (user) => rememberName(person, user) }))
  onSite.signOut = async () => {
    const forgotten = letGo()
    clearScreen()
    say({ person, out: true })
    await forgotten
    leaveFor(signOut)
    return new Promise<never>(() => {})
  }
  // Back brings a page as it was left, without a word to the website: who is signed in may have changed since.
  window.addEventListener('pageshow', ({ persisted }) => persisted && location.reload())
}
