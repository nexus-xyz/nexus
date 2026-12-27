import type { World } from '../world'
import cloudPlan from './cloud-plan'
import none from './no-account'

/** Somebody without an account (`&none`), whose Claude plan runs here, and who has a project in the cloud once they sign in. */
export default { ...cloudPlan, local: none.local } satisfies World
