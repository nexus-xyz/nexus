import { createContext, useContext, type ReactNode } from 'react'

// Where Radix portals mount. The app leaves it unset (document.body). The gallery sets it per theme pane, so a menu
// opened in the dark pane draws dark.

const PortalContainer = createContext<HTMLElement | null>(null)

export function PortalContainerProvider({ container, children }: { container: HTMLElement | null; children: ReactNode }) {
  return <PortalContainer.Provider value={container}>{children}</PortalContainer.Provider>
}

export const usePortalContainer = () => useContext(PortalContainer) ?? undefined
