// Whether Remote control is on, as the host process last said (src/host/remote.ts). Keeping awake reads it.

let on = false
const listeners = new Set<() => void>()

export const remoteOn = () => on
export const onRemoteOn = (listener: () => void) => void listeners.add(listener)
export function setRemoteOn(next: boolean) {
  if (next === on) return
  on = next
  for (const listener of listeners) listener()
}
