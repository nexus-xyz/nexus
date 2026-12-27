import { addToDraft, readDraft, writeDraft } from '@/models/drafts'
import { navigate } from '@/models/navigation'
import type { Canvas } from './opened'
import type { Kind } from './items'

// What a person can ask Nexus to make. A press opens New session with the first words. It sends nothing.

export type Made = Exclude<Kind, 'chat'> | Canvas
export const MAKES: { made: Made; label: string; words: string }[] = [
  { made: 'doc', label: 'Doc', words: 'Write a doc about ' },
  { made: 'slides', label: 'Slides', words: 'Make slides about ' },
  { made: 'site', label: 'Site', words: 'Make a site for ' },
  { made: 'sheet', label: 'Sheet', words: 'Make a sheet of ' },
  { made: 'design', label: 'Design', words: 'Make a design of ' },
  { made: 'board', label: 'Whiteboard', words: 'Make a whiteboard of ' },
]

export function make(made: Made) {
  const { words } = MAKES.find((one) => one.made === made)!
  const typed = readDraft('home').trim()
  // The words of another tile make room. A person's own stay, and these come after them.
  if (!typed || MAKES.some((one) => one.words.trim() === typed)) writeDraft('home', words)
  else addToDraft('home', words)
  navigate('home')
}
