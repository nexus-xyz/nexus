import { Coffee } from 'lucide-react'
import { setPrefs, useDesktop } from '@/models/desktop'
import { defineMenuItem } from '@/models/registry'
import { knownSession } from '@/models/sessions'
import { platform } from '@/services/platform'

const visible = () => platform().has.desktop

// A session's own say over "Keep the computer awake", in its menu.
const own = () => useDesktop.getState().state?.prefs.keepAwakeSessions ?? {}
for (const [order, choice, label] of [
  [70, undefined, 'Keep awake: follow settings'],
  [71, 'always', 'Keep awake: also while it waits for you'],
  [72, 'never', 'Keep awake: never'],
] as const)
  defineMenuItem({
    id: `session.menu.awake-${choice ?? 'follow'}`,
    menu: 'session',
    group: 1,
    order,
    label,
    icon: Coffee,
    when: ({ session }) => visible() && knownSession(session)?.row.where.kind === 'local' && own()[session] !== choice,
    run: ({ session }) => {
      const { [session]: _, ...rest } = own()
      void setPrefs({ keepAwakeSessions: choice ? { ...rest, [session]: choice } : rest })
    },
  })
