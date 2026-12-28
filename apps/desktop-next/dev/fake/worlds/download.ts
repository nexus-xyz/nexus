import day from './clones'
import type { World } from '../world'

export default { ...day, downloadRepos: ['acme/docs', 'acme/api'] } satisfies World
