import { CLOUD, session, text, turn } from '../data'
import { type World } from '../world'
import world from './machines-pushed'

// A cloud session whose machine is up and whose turn has ended: its engine can start again under the page.

const open = session('cs_deploy', 'Move the docs build to the new runner', { project: 'pr_docs', where: CLOUD, minutes: 3 }, turn('Move the build', text('The runner has no Node 22 image.')), { workspace: { files: { 'docs/build.ts': { text: 'export {}\n' } } } })

export default { ...world, cloud: { ...world.cloud!, sessions: world.cloud!.sessions!.map((one) => ((one as { id?: string; row?: { id: string } }).row?.id === 'cs_deploy' || (one as { id?: string }).id === 'cs_deploy' ? open : one)) } } satisfies World
