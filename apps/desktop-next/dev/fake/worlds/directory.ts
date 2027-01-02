import type { World } from '../world'
import day from './default'

// The day's sessions, and one that runs on the person's other computer: the local engine's directory lists it.

export default {
  ...day,
  directory: [{ id: 'ls_laptop1', kind: 'local', title: 'Add a dark mode to the docs', status: 'running', projectName: 'docs', computerId: 'cmp_laptop', online: true, reach: 'direct' }],
} satisfies World
