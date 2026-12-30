import type { ReactNode } from 'react'

/**
 * Over the message box of a bot that has nothing to show yet: its mark, its name and a short line. The box under it
 * stands where that of a new session does (features/home). More words grow up, so the box stays in its place.
 */
export const StartHead = ({ mark, name, line }: { mark: ReactNode; name: string; line?: string }) => (
  <div data-title className="flex h-[calc(45%-42px)] min-h-36 shrink-0 flex-col items-center justify-end gap-1 px-6 pb-5 text-center phone:h-auto phone:grow phone:justify-center">
    {mark}
    <h2 className="mt-1 max-w-full truncate text-lg text-foreground">{name}</h2>
    {line && <p className="selectable line-clamp-2 max-w-120 text-sm text-pretty text-muted-foreground">{line}</p>}
  </div>
)
