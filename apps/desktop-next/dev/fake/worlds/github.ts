import { cloudStart, type World } from '../world'
import world from './default'

// An ordinary day in an organization with more repositories on GitHub than projects. One of them can become a project.

// The first cloud session asks who pays, and credits are one of the answers.
const start = cloudStart(['pr_docs', 'pr_new'])

export default {
  ...world,
  cloud: { ...world.cloud, projects: [...world.cloud.projects, { id: 'pr_new', name: 'new', org: 'org_acme' }], start: { ...start, person: { ...start.person, provider: 'nexus' }, choices: { ...start.choices, provider: ['nexus'] } } },
  spare: 'pr_new',
  linked: ['acme/billing', 'acme/brand', 'acme/design-tokens', 'acme/handbook', 'acme/infra', 'acme/mobile', 'acme/recipes', 'acme/status-page'],
  repositories: { pr_app: ['github.com/acme/website'], pr_api: ['github.com/acme/api'] },
} satisfies World
