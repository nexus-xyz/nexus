import { ahead, part } from '@/models/registry'
import type { ShownMedia } from './components/MediaViewer'

export { FileLinks } from './components/FileLinks'
/** The files and the editor over the whole page. They load with the first IDE. */
export const Workspace = part<{ place: string }>(() => import('./components/Workspace').then((m) => m.Workspace))
/** A video or a picture that an answer names, over the app. */
export const MediaViewer = part<ShownMedia>(() => import('./components/MediaViewer').then((m) => m.MediaViewer))
/** What another editor of the app needs to look and find as this one does. It loads with that editor. */
export const editorParts = async () => {
  const [{ editorLook }, { editorFind }, { language }] = await Promise.all([import('./components/editorLook'), import('./components/editorFind'), import('./code/languages')])
  return { editorLook, editorFind, language }
}

ahead(() => import('./code/languages'))
