import day from './joined'
import type { World } from '../world'

export default {
  ...day,
  local: { ...day.local, projects: day.local.projects.map((p) => ({ ...p, name: p.id === 'pr_app' ? '~/code/docs' : '~/sites/docs' })) },
  repositories: { ...day.repositories, pr_api: ['github.com/acme/docs'] },
} satisfies World
