import type { World } from '../world'
import world from './default'

// An ordinary day, on an engine that clones and knows each folder's repositories.

export default {
  ...world,
  local: { ...world.local, projects: [...world.local.projects, { id: 'pr_notes', name: 'notes', org: 'org_acme' }] },
  repositories: { pr_app: ['github.com/acme/website'], pr_api: ['github.com/ana/api-old'] },
} satisfies World
