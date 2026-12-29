import { filesOf, moveFiles } from '@/features/composer'
import { cue } from '@/models/cue'
import { renameDraft } from '@/models/drafts'
import { flushKept } from '@/models/kept'
import { navigate, replaceRoute, useNavigation } from '@/models/navigation'
import { onScopeReset } from '@/models/scope'
import { fileSessions, startFiles } from '@/models/sessions'
import type { Again } from '@/models/sessions/startAgain'
import { type Begun, keepBegun, tellStart } from '@/models/sessions/starts'
import type { CoreServerName } from '@/services/core'
import type { LinkedRepo } from '@shared/rest/projects'
import type { Intent } from './start'
import type { NotSeen, Pay, Start } from './startWith'

// Not in the first load. Without it the page is there with no motion.
let takeOff: (() => void) | undefined
export const warm = async () => void ({ takeOff } = await import('@/ui/takeOff'))

// Send on New session. The session's page opens in the same frame with the message in it, and what the start needs is
// asked for behind it (./run.ts). What a person must answer first is asked before this.

interface Common {
  /** What was typed: a message can be of files alone. */
  words: string
  section?: string
  /** Another box than that of New session: its words go back there. */
  from?: 'schedule'
}
/** All that a start is. It is kept on this device, so it can be done again after a quit. */
export type Spec = Common &
  (
    | {
        way: 'project'
        /** Undefined: the project of `repo`, or the folder for no project, is made first. `CLOUD_ALONE`: none, in the cloud. */
        project?: { id: string; server: CoreServerName }
        repo?: LinkedRepo & { project?: string }
        none: boolean
        chosen: Intent
        /** The payer is asked about: it is a cloud session of its own. */
        byPlan: boolean
        /** What the person answered to the question who pays. */
        login?: string | null
        /** New session said that the notes about this repository go along. */
        notes?: string
        /** The repository's project is the person's own. */
        personal: boolean
      }
    | { way: 'nexus'; draft: string }
    | { way: 'again'; again: Again }
  )

/** What the page showed when it was sent. Only this window knows it. */
export interface Shown {
  start?: Start
  pay?: Pay
  said?: NotSeen
  /** Why it was refused, where New session has a card for it. */
  refused?: Error
}
export const shown = new Map<string, Shown>()
onScopeReset(() => shown.clear())
export const shownOf = (id: string): Shown => shown.get(id) ?? {}
export const nowShown = (id: string, more: Shown) => void shown.set(id, { ...shown.get(id), ...more })

/** `box`: whose files go along. `goesOn`: the page of this session goes on as the start's. */
export function begin(one: Omit<Begun, 'by' | 'at' | 'files' | 'spec'>, spec: Spec, { box, goesOn, seen = {} }: { box?: string; goesOn?: string; seen?: Shown } = {}): string {
  const id = keepBegun({ ...one, spec, files: box ? filesOf(box).length : 0 }, goesOn)
  shown.set(id, seen)
  if (box) moveFiles(box, startFiles(id))
  // What was typed for after it goes along.
  if (goesOn) {
    renameDraft(goesOn, id)
    moveFiles(goesOn, id)
  }
  if (spec.section) fileSessions([id], spec.section)
  // On the disk before the box lets go of them.
  flushKept()
  if (!goesOn) {
    cue('send')
    takeOff?.()
  }
  if (spec.way === 'nexus' && spec.draft !== 'home') navigate('session', { session: id })
  else if (!goesOn || onPage(goesOn)) replaceRoute('session', { session: id })
  go(id)
  return id
}
export const onPage = (session: string) => (useNavigation.getState().route.params as { session?: string }).session === session

const go = (id: string) => void import('./run').then((m) => m.run(id), () => tellStart(id, { failed: { words: "Couldn't load this part of Nexus. Check your connection, then try again." } }))
