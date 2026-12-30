import { addToDraft, readDraft, writeDraft } from '@/models/drafts'
import { navigate } from '@/models/navigation'

/** Opens New session with the words that deploy. It sends nothing, and the words that are there stay. */
export function askToDeploy(name?: string) {
  const words = name ? `Deploy a new version of this project with \`nexus apps deploy --name ${name}\`. ` : 'Deploy this project with `nexus apps deploy`. '
  if (readDraft('home').trim()) addToDraft('home', words)
  else writeDraft('home', words)
  navigate('home')
}
