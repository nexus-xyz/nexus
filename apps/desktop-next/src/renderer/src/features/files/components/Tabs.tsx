import { type ReactNode, useEffect, useRef } from 'react'
import { MessageSquarePlus, Trash2, X } from 'lucide-react'
import { ADD_KEYS } from '@/models/ide'
import { keyCaps } from '@/models/keys'
import { closeFile, openFile, useFilesView } from '@/models/workbench/files'
import { addSelection } from '@/models/workbench/selection'
import { cn } from '@/lib/cn'
import { IconButton } from '@/ui'

/** The open files. The one that is only looked at is in italics, and a dot says that a file has unsaved text. */
export function Tabs({ session, tall, trailing }: { session: string; tall?: boolean; trailing?: ReactNode }) {
  const { path, tabs, drafts, discard } = useFilesView(session)
  const strip = useRef<HTMLDivElement>(null)
  useEffect(() => {
    // A block: new Chrome's scrollIntoView answers a promise, which React would take for a cleanup.
    strip.current?.querySelector('[aria-selected=true]')?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
  }, [path])
  return (
    <div className={cn('flex shrink-0 items-center gap-1 border-b border-border px-2', tall ? 'h-head' : 'h-[34px]')}>
      <div ref={strip} role="tablist" aria-label="Open files" className="scroll-x flex min-w-0 flex-1 items-center gap-0.5 overflow-x-auto">
        {tabs.map((tab, index) => {
          const unsaved = !!drafts[tab.path]
          const warned = discard?.what === tab.path
          return (
            <span key={tab.path} className={cn('transition-state flex h-7 max-w-45 shrink-0 items-center rounded-control pr-0.5 text-xs', tab.path === path ? 'font-semibold text-foreground' : 'text-muted-foreground hover:bg-hover')}>
              <button
                type="button"
                role="tab"
                aria-selected={tab.path === path}
                title={tab.path}
                onClick={() => openFile(session, tab.path)}
                onDoubleClick={() => openFile(session, tab.path, { pin: true })}
                onAuxClick={(e) => e.button === 1 && closeFile(session, tab.path)}
                onKeyDown={(e) => {
                  if (e.key !== 'Delete' || e.repeat) return
                  e.preventDefault()
                  const button = e.currentTarget
                  closeFile(session, tab.path)
                  requestAnimationFrame(() => {
                    // A first press on an unsaved file warns without closing it.
                    if (button.isConnected) return
                    const left = strip.current?.querySelectorAll<HTMLButtonElement>('[role=tab]')
                    left?.[Math.min(index, left.length - 1)]?.focus()
                  })
                }}
                className={cn('flex h-7 min-w-0 items-center gap-1.5 pr-1 pl-2', !tab.pinned && 'italic')}
              >
                {unsaved && <span aria-label="Unsaved" className="size-1.5 shrink-0 rounded-full bg-primary" />}
                <span className="truncate">{tab.path.slice(tab.path.lastIndexOf('/') + 1)}</span>
              </button>
              <IconButton
                size="sm"
                // Warned: the same place now says what a press would do.
                icon={warned ? Trash2 : X}
                label={warned ? `Discard changes and close ${tab.path}` : `Close ${tab.path}`}
                className={warned ? 'bg-destructive/14 text-destructive' : undefined}
                tooltip={false}
                onClick={() => closeFile(session, tab.path)}
              />
            </span>
          )
        })}
      </div>
      {/* The press must not take the selection it is about. */}
      {tabs.length > 0 && <IconButton size="sm" icon={MessageSquarePlus} label="Add the selected code to the message" shortcut={keyCaps(ADD_KEYS)} onMouseDown={(e) => e.preventDefault()} onClick={() => addSelection(session)} />}
      {trailing}
    </div>
  )
}
