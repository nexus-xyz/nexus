import { type World } from '../world'
import world from './workbench'

// The workbench, on a machine that cannot give Git the GitHub sign-in.

export default { ...world, remotes: { ...world.remotes, cs_nopr: { ...world.remotes!.cs_nopr!, upstream: undefined, denied: true } } } satisfies World
