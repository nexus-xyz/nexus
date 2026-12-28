import type { Access } from '@/models/access'
import { queryClient } from '@/services/query'

/** Whether bots are on for the sign-in, as last read. In a view, ask `useAccess().features.bots`: that draws again. */
export const botsOn = () => !!queryClient.getQueryData<Pick<Access, 'features'>>(['me'])?.features.bots
