import type { World } from '../world'
import slow from './slow-start'
import shared from './shared-notes'

// A cloud that takes the notes of this computer with a new session. Two are about the repository of the project "docs".

const docs = { kind: 'repository', repository: 'remote:github.com/acme/docs' } as const
export default {
  ...slow,
  cloudCan: ['startNotes'],
  ownNotes: shared.ownNotes,
  noteRepositories: { ...shared.noteRepositories, [docs.repository]: { name: 'acme/docs', folders: ['/home/ana/code/docs'] } },
  local: {
    ...slow.local,
    notes: [
      ...shared.local.notes,
      { text: 'Every page of the docs has one example that runs.', place: docs },
      { text: 'The quick start is tested on Windows by hand.', place: docs },
    ],
  },
} satisfies World
