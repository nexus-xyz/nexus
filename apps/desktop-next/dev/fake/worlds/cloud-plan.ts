import { one } from '../accounts'
import type { World } from '../world'
import day from './default'

/** A Claude plan is signed in on this computer, and the server keeps logins, but nothing is connected for the cloud. */
export default { ...day, cloud: { ...day.cloud, start: { ...day.cloud.start, person: { ...day.cloud.start.person, where: { kind: 'cloud' } }, choices: { ...day.cloud.start.choices, where: [{ kind: 'cloud' }] } } }, local: one.local, rest: { ...one.rest, planLogins: { claude: 'on', chatgpt: 'on' } } } satisfies World
