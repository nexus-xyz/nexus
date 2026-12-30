import type { BrowserWindow } from 'electron'
import { isDefaultInterface, withDefaultInterface } from '@shared/defaultInterface'

// The default interface holds for the whole run once it starts (src/shared/defaultInterface.ts): from
// `--default-interface`, or from the dialog after crashes. Every window that opens meanwhile has it too.

let on = false

export const inDefaultInterface = () => on
export const enterDefaultInterface = () => void (on = true)

/** The address of a page that opens now. */
export const addressFor = (address: string) => (on ? withDefaultInterface(address) : address)

/** "Reopen normally": every window that has the default interface loads again without it. */
export function leaveDefaultInterface(windows: readonly BrowserWindow[]) {
  on = false
  for (const win of windows) {
    if (win.isDestroyed()) continue
    const address = win.webContents.getURL()
    if (URL.canParse(address) && isDefaultInterface(new URL(address).search)) void win.webContents.loadURL(withDefaultInterface(address, false))
  }
}
