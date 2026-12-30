import { addToDraft } from '@/models/drafts'
import { navigate } from '@/models/navigation'
import type { LibraryRow } from '@shared/rest/library'
import { referenceBlock } from '../../reference'
import { type Shapes, shapeAt } from './board'

// Asking Nexus about some shapes of a whiteboard. The words go in a message box, and the person sends them.

export const ASKS = [
  { label: 'Tidy up', words: 'Tidy up these shapes of the whiteboard: line them up with even space, and keep each one and its text.' },
  { label: 'Group by theme', words: 'Group these shapes of the whiteboard by theme: a frame with a short name for each theme, and keep the text of each shape.' },
  { label: 'Make a timeline', words: 'Turn these shapes of the whiteboard into a timeline with owners and dates, and keep the text of each shape.' },
] as const
/** So many letters of a shape are enough to know it by. */
const KNOWN = 200

export function askWords(ask: string, shapes: Shapes, ids: readonly string[]): string {
  const lines = ids.map((id) => {
    const text = shapeAt(shapes, id)?.text?.replace(/\s+/g, ' ').trim()
    return text ? `- ${id}: ${[...text].slice(0, KNOWN).join('')}` : `- ${id}`
  })
  return `${ask} Change only these shapes.\n\n${lines.join('\n')}`
}

/** Into the message box of the session beside the board, or else of a new one. */
export function askAbout(words: string, row: LibraryRow, session?: string) {
  addToDraft(session ?? 'home', `${words}\n\n${referenceBlock(row)}`)
  if (!session) navigate('home')
}
