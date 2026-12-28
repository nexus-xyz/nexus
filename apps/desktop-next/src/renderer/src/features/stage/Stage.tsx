import { Monitor, Moon, Sun } from 'lucide-react'
import { type ReactNode, useRef } from 'react'
import { setTheme, useSettings } from '@/models/settings'
import { IconButton, Menu, MenuCheckItem, MenuContent, MenuTrigger, useLeave } from '@/ui'
import { Mark } from './Mark'
import { useStage } from './state'
import { World } from './World'

const THEMES = [
  { value: 'system', label: 'Like the system', icon: Monitor },
  { value: 'light', label: 'Light', icon: Sun },
  { value: 'dark', label: 'Dark', icon: Moon },
] as const

/**
 * The place of everything before the app itself: signing in and the first steps. It stays while the steps change: the
 * mark keeps its place, and the camera goes from one part of what is behind it to the next.
 */
export function Stage({ children }: { children: ReactNode }) {
  const { at, wave } = useStage()
  const theme = useSettings((s) => s.theme)
  const root = useRef<HTMLDivElement>(null)
  // The app is there already as this goes.
  useLeave(() => root.current, 'panel')
  return (
    <div ref={root} className="absolute inset-0 z-1 overflow-clip bg-cover text-base text-foreground">
      <World at={at} wave={wave} />
      <main className="relative flex h-full flex-col">
        <div aria-hidden className="drag h-11 shrink-0" />
        {/* Without a bar: it would push the mark aside as a card grows. The card keeps its buttons in reach. */}
        <div className="scroll-y drag flex min-h-0 flex-1 flex-col [scrollbar-width:none]">
          {/* From a fixed height down, so that the mark never moves while the cards below it change size. */}
          <div className="no-drag mx-auto flex w-full max-w-128 flex-col items-center px-6 pt-[clamp(0px,min(50vh-22rem,100vh-51rem),20vh)] pb-1">
            <Mark />
            {children}
          </div>
        </div>
        {/* A row of its own, so that in a small window nothing of it lies on the step. */}
        <div className="flex h-13 shrink-0 items-center justify-end px-3">
          <Menu>
            <MenuTrigger asChild>
              <IconButton icon={THEMES.find(({ value }) => value === theme)!.icon} label="Theme" side="left" />
            </MenuTrigger>
            <MenuContent align="end">
              {THEMES.map(({ value, label }) => (
                <MenuCheckItem key={value} checked={value === theme} onSelect={() => setTheme(value)}>
                  {label}
                </MenuCheckItem>
              ))}
            </MenuContent>
          </Menu>
        </div>
      </main>
    </div>
  )
}

/** What stands in the lower left corner, away from the step. */
export const Corner = ({ children }: { children: ReactNode }) => <div className="absolute bottom-3 left-4 z-1 flex h-7 max-w-[60%] items-center gap-2 text-xs text-faint">{children}</div>
