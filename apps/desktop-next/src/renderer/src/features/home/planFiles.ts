import { core } from '@/services/core'

/** Whether the cloud takes files on a session that the person's own plan pays for. An older server would ignore them. */
export const planTakesFiles = (): boolean => core('cloud').hello()?.features?.includes('planAttachments') ?? false
