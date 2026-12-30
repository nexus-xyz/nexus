import { moveFiles } from '@/features/composer'
import { addToDraft, moveDraft } from '@/models/drafts'
import { flushKept } from '@/models/kept'
import { replaceRoute } from '@/models/navigation'
import { pickRepository } from '@/models/repositories'
import { fileSessions, startFiles } from '@/models/sessions'
import { keepAgain } from '@/models/sessions/startAgain'
import { useRefused } from '@/models/sessions/starting'
import { dropBegun, startNow } from '@/models/sessions/starts'
import { onPage, shown, shownOf, type Spec } from './begin'
import { chooseAs, forgetChoices, keepLast, NONE, useChosen, usePicked } from './start'

/** The words, the files and the choices go back to New session, and the start is no more. */
export function giveBack(id: string) {
  const one = startNow(id)
  if (!one) return
  const spec = one.spec as Spec | undefined
  const to = spec?.way === 'nexus' ? spec.draft : (spec?.from ?? 'home')
  const words = spec ? spec.words : one.text
  addToDraft(to, [words, ...(one.rest ?? [])].map((text) => text.trim()).filter(Boolean).join('\n\n'))
  moveDraft(id, to)
  for (const box of [startFiles(id), id]) moveFiles(box, to)
  // It may run: the same words are that start.
  if (spec?.way === 'again' && one.failed?.unsure) keepAgain(spec.again)
  if (to === 'schedule') {
    // Its page has its own choices.
  } else if (spec?.way === 'project') {
    if (spec.repo) pickRepository(spec.repo)
    else keepLast(spec.none ? NONE : spec.project!.id)
    useChosen.setState({ ...spec.chosen, of: spec.none || spec.repo ? undefined : spec.project?.id }, true)
    usePicked.setState({ cloud: spec.none && spec.project?.server === 'cloud', section: spec.section }, true)
  } else if (spec?.way === 'again') {
    const { start } = spec.again
    keepLast(start.args.project || NONE)
    chooseAs(start)
    usePicked.setState({ cloud: !start.args.project, section: spec.section }, true)
  } else if (spec && to === 'home') {
    keepLast(NONE)
    forgetChoices({ section: spec.section })
  }
  if (spec?.section) fileSessions([id], undefined)
  // The words are in their new place before they leave the old one, also on the disk.
  flushKept()
  const there = onPage(id)
  const { refused } = shownOf(id)
  dropBegun(id)
  shown.delete(id)
  if (refused && to === 'home') useRefused.setState({ refused })
  if (!there) return
  if (to === 'home') replaceRoute('home')
  else if (to === 'schedule') replaceRoute('new-schedule', { project: spec?.way === 'project' ? spec.project?.id : undefined })
  else replaceRoute('nexus')
}
