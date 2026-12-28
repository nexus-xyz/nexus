import { AppWindow } from 'lucide-react'
import { useAccount } from '@/models/account'
import { useNavigation } from '@/models/navigation'
import { toggleTool } from '@/models/pane'
import { defineCommand, defineTool, part, tools } from '@/models/registry'
import { sessionOf } from '@/models/sessions'

const signedIn = () => useAccount.getState().auth.status === 'signed-in'
const open = () => sessionOf(useNavigation.getState().route)

// Pages are Nexus's: without an account there are none.
defineTool({ id: 'artifacts', label: 'Artifacts', icon: AppWindow, order: 70, when: signedIn, component: part(() => import('./Artifacts').then((m) => m.Artifacts)) })
defineCommand({ id: 'artifacts.toggle', label: "Show the session's artifacts", icon: AppWindow, group: 'Session', when: () => !!open() && tools.get('artifacts')?.when?.(open()!) !== false, run: () => toggleTool(open()!, 'artifacts') })
