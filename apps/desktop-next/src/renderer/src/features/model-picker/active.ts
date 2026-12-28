import { scopedStore } from '@/models/scope'

/** What the shortcuts do to the picker that is on screen: the new session's, or the open session's. */
export interface Active {
  nextModel(): void
  nextEffort(): void
  nextMode(): void
}
export const usePicker = scopedStore<{ open: boolean; /** The menu of permissions beside it. */ modes: boolean; active?: Active }>(() => ({ open: false, modes: false }))
export const setOpen = (open: boolean) => usePicker.setState({ open })
export const setModes = (modes: boolean) => usePicker.setState({ modes })
