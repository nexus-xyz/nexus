import { queryClient } from '@/services/query'
import type { CloudMachine } from '@shared/rest/cloud'

// A read that meets a machine which is up but not connected, as while its engine starts again, is asked once more until it is
// back. Only reads: nothing that changes something is sent twice.

const EVERY = 1_500
const TIMES = 8

/** `run` again while the machine of `session` is up. The first other answer, or `error` after the last try. */
export async function again<T>(session: string, run: () => Promise<T>, error: unknown): Promise<T> {
  for (let tried = 0; tried < TIMES; tried++) {
    // The list of the person's machines, as features/cloud-machines keeps it.
    if (queryClient.getQueryData<CloudMachine[]>(['cloud-machines'])?.find((one) => one.session === session)?.state !== 'ready') break
    await new Promise((done) => setTimeout(done, EVERY))
    try {
      return await run()
    } catch (next) {
      if ((next as { code?: string }).code !== 'host_offline') throw next
      error = next
    }
  }
  throw error
}
