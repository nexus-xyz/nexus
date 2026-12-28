import { FolderTree } from 'lucide-react'
import { placeNow } from '@/models/ide'
import { openOverlay } from '@/models/overlay'
import { defineCommand, defineOverlay, defineTool, part } from '@/models/registry'
import { wordsLast } from '@/models/kept'
import { hasFiles, unsavedCount, useFilesViews } from '@/models/workbench/files'
import { isLeaving } from '@/services/leaving'
import { platform } from '@/services/platform'

const place = () => {
  const now = placeNow()
  return now && hasFiles(now) ? now : undefined
}

defineTool({ id: 'files', label: 'Files', icon: FolderTree, order: 20, component: part(() => import('./components/Files').then((m) => m.Files)) })
defineCommand({
  id: 'files.find',
  label: 'Go to file',
  words: 'files open find folder',
  icon: FolderTree,
  keys: 'Mod+P',
  group: 'Session',
  when: () => !!place(),
  run: () => openOverlay('go-to-file', { session: place()! }),
})
defineOverlay({ id: 'go-to-file', component: part(() => import('./components/GoToFile').then((m) => m.GoToFile)) })

// Unsaved words are never dropped without a word: the app asks before it closes a window or quits, and a page asks
// before it goes when nothing would bring them back.
let told = 0
useFilesViews.subscribe((views) => {
  const count = unsavedCount(views)
  if (count === told || !platform().has.desktop) return
  told = count
  void platform().call('app.desktop.unsaved', { count, kept: wordsLast() })
})
if (typeof window !== 'undefined') window.addEventListener('beforeunload', (event) => {
  // What this page leaves for has asked already, and the words are kept.
  if (unsavedCount() && !isLeaving() && !(platform().has.desktop && wordsLast())) event.preventDefault()
})
