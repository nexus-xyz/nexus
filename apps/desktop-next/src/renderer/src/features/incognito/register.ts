import { HatGlasses } from 'lucide-react'
import { privateSessions, releasePrivate } from '@/models/incognito'
import { defineRoute, useNavigation } from '@/models/navigation'
import { defineCommand, defineSlot, part } from '@/models/registry'
import { onScopeReset } from '@/models/scope'
import { deleteSession } from '@/models/sessions/actions'
import { endChat } from './cloudChat'
import { SAYS } from './rules'
import { SHORTCUT, toggleIncognito, useOffered } from './turn'

declare module '@/models/navigation/route' {
  interface Routes {
    incognito: object
  }
}

defineRoute({ id: 'incognito', path: '/incognito', title: SAYS.title, needs: 'account', component: part(() => import('./Chat').then((m) => m.IncognitoChat)) })

defineCommand({
  id: 'incognito.toggle',
  label: 'Incognito chat',
  icon: HatGlasses,
  keys: SHORTCUT,
  group: 'Session',
  words: 'private',
  when: () => useNavigation.getState().route.name === 'home' && useOffered.getState().shown && !useOffered.getState().must,
  run: () => toggleIncognito(),
})

defineSlot({ id: 'incognito.row', slot: 'sidebar.top', component: part(() => import('./Ghost').then((m) => m.GhostRow)) })

// A new chat ends the one before: New session is where one starts.
useNavigation.subscribe((now, before) => {
  if (now.route.name === 'home' && before.route.name !== 'home') void endChat()
})

// A sign-out deletes the sessions that started incognito on this computer. The engine deletes any that a crash left.
onScopeReset((first) => {
  if (first) return
  for (const session of privateSessions()) {
    releasePrivate(session)
    void deleteSession(session, true)
  }
})
