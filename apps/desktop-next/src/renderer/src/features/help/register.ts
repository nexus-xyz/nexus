import { BookOpen } from 'lucide-react'
import { useAccount } from '@/models/account'
import { failed } from '@/models/notices'
import { defineCommand, defineMenuItem } from '@/models/registry'
import { call } from '@/services/platform'
import { site } from '@/services/site'
import { uiUrlFor, webSite } from '@shared/webUrl'

// The way to the docs, with an account and without one.

function run() {
  const { auth, gateway } = useAccount.getState()
  const account = auth.status === 'signed-in' ? auth.account : undefined
  const web = webSite(account?.ui ?? uiUrlFor(account?.gateway ?? gateway ?? 'https://api.nexus.inc'))
  void call('app.openExternal', { url: `${web}/docs` }).catch(failed("Couldn't open the browser"))
}
// The website brings its own links ("More on Nexus").
const when = () => !site
defineCommand({ id: 'help.docs', label: 'Docs', icon: BookOpen, group: 'Window', when, run })
defineMenuItem({ id: 'person.docs', menu: 'person', label: 'Docs', icon: BookOpen, order: 25, when, run })
