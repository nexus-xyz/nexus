import { scopedStore } from '@/models/scope'

// Whether Remote control is on, as the watcher last read it (./state.ts). Small, so what only matters while it is on,
// such as the "Controlled from" tag, loads only then.
export const useRemoteOn = scopedStore<{ on: boolean }>(() => ({ on: false }))
