import type { World } from '../world'
import world from './default'

// An ordinary day, with shared memory on: notes for all projects, for two repositories, and for one that is gone.

const website = { kind: 'repository', repository: 'remote:github.com/acme/website' } as const
const old = { kind: 'repository', repository: 'remote:github.com/ana/old-shop' } as const

export default {
  ...world,
  local: {
    ...world.local,
    notes: [
      { text: 'The old shop keeps its orders in SQLite.', place: old },
      { text: 'Deploys go out from main, never from a branch.\n\nAsk in #releases first when it is after 17:00.', place: website },
      { text: 'The header is shared with the docs: change both.', place: website },
      { text: 'Ana wants short commit messages, in English.', place: { kind: 'everywhere' } },
    ],
  },
  ownNotes: ['Use pnpm in every project, not npm.'],
  noteRepositories: {
    [website.repository]: { name: 'acme/website', folders: ['/home/ana/code/website', '/home/ana/code/website-2'] },
    'remote:github.com/ana/api-old': { name: 'ana/api-old', folders: ['/home/ana/code/api-old'] },
    [old.repository]: { name: 'ana/old-shop', gone: true },
  },
} satisfies World
