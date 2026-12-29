import * as D from '@radix-ui/react-dialog'
import { X } from 'lucide-react'
import { type ComponentProps, type ReactNode, useRef } from 'react'
import { cn } from '@/lib/cn'
import { stayWhereTheyAre } from './afterClose'
import { Button, IconButton } from './Button'
import { Comes } from './Comes'
import { InDialog } from './cover'
import { useLeave } from './motion'
import { usePortalContainer } from './portal'

// Modal dialog and side sheet. Controlled: bind `open` / `onOpenChange` to models/overlay's `useOverlay` so only one
// overlay is open per window. Focus trap, Esc and focus return come from Radix.

// Most dialogs are unmounted to close them, with no time to leave: `Leaves` shows them out then too.

/** Goes inside the box that it shows out. */
function Leaves({ sheet, quick }: { sheet?: boolean; quick?: boolean }) {
  const mark = useRef<HTMLSpanElement>(null)
  useLeave(() => mark.current?.parentElement, sheet ? 'panel-out' : quick ? 'quick' : 'pop-out', sheet ? { translate: 'var(--sheet-travel) 0' } : {})
  return <span ref={mark} hidden />
}

function Shade({ quick }: { quick?: boolean }) {
  return (
    <D.Overlay className={cn(quick ? 'animate-quick' : 'animate-fade', 'fixed inset-0 z-40 bg-scrim')}>
      <Leaves quick />
    </D.Overlay>
  )
}

/** A menu in it knows that the page is blocked (cover.ts). */
const Content = (props: ComponentProps<typeof D.Content>) => (
  <InDialog.Provider value>
    <D.Content {...props} />
  </InDialog.Provider>
)

interface ModalProps {
  open: boolean
  onOpenChange(open: boolean): void
  title: string
  /** Before the title: the logo of the service it is about. */
  mark?: ReactNode
  description?: string
  children?: ReactNode
  /** Buttons, right aligned. It holds the one way out, so a box with a footer has no X. */
  footer?: ReactNode
  /** The way out beside the action, when the footer does not bring its own: `Cancel`. */
  cancel?: string
  className?: string
  /** At the width of a phone it takes the whole screen, and its content can fill it. */
  full?: boolean
  /** A field in it may keep Escape for itself. */
  onEscape?(event: KeyboardEvent): void
}

/** A question, or a short form. Esc and a press beside it are a way out too. */
export function Dialog({ open, onOpenChange, title, mark, description, children, footer, cancel, className, full, onEscape }: ModalProps) {
  const container = usePortalContainer()
  return (
    <D.Root open={open} onOpenChange={onOpenChange}>
      <D.Portal container={container}>
        <Shade />
        <Content
          onCloseAutoFocus={stayWhereTheyAre}
          onEscapeKeyDown={onEscape}
          data-rises
          className={cn('animate-pop fixed inset-0 z-50 m-auto flex h-fit max-h-[calc(100vh-32px)] w-[min(440px,calc(100vw-32px))] flex-col rounded-lg bg-menu floats shadow-pop ring-1 ring-ring-menu outline-none', className, full && 'max-sm:h-dvh max-sm:max-h-none max-sm:w-full max-sm:rounded-none')}
        >
          <div className="flex shrink-0 items-start gap-3 px-5 pt-4.5 pb-5">
            {mark && <span className="flex h-6 shrink-0 items-center">{mark}</span>}
            <div className="flex min-w-0 flex-1 flex-col gap-1.5">
              <D.Title className="text-md font-semibold break-words text-foreground">{title}</D.Title>
              {description ? <D.Description className="text-sm break-words text-muted-foreground">{description}</D.Description> : <D.Description className="sr-only">{title}</D.Description>}
            </div>
            {!footer && (
              <D.Close asChild>
                <IconButton icon={X} label="Close" tooltip={false} className="-mt-0.5 -mr-2" />
              </D.Close>
            )}
          </div>
          {/* The room above it: what fills the box to its edges, and what scrolls in it, start at the same line. */}
          <div className={cn('scroll-y -mt-1 flex min-h-0 flex-col gap-4 px-5 pb-5 empty:hidden', full && 'max-sm:flex-1')}><Comes>{children}</Comes></div>
          {footer && (
            <div className="flex shrink-0 items-center justify-end gap-2 border-t border-border px-5 py-3">
              {cancel && (
                <D.Close asChild>
                  <Button>{cancel}</Button>
                </D.Close>
              )}
              {footer}
            </div>
          )}
          <Leaves />
        </Content>
      </D.Portal>
    </D.Root>
  )
}

/** A part marked `data-autofocus` takes the focus, in place of the first button. */
function focusOwn(event: Event) {
  const own = (event.currentTarget as HTMLElement).querySelector<HTMLElement>('[data-autofocus]')
  if (!own) return
  event.preventDefault()
  own.focus()
}

/** An empty modal box, for what has a look of its own, such as the palette. It is here with the key: a very short fade. Always open: unmount it to close it. */
export function Modal({ title, onClose, children, className }: { title: string; onClose(): void; children: ReactNode; className?: string }) {
  const container = usePortalContainer()
  return (
    <D.Root open onOpenChange={(open) => !open && onClose()}>
      <D.Portal container={container}>
        <Shade quick />
        <Content onCloseAutoFocus={stayWhereTheyAre} aria-describedby={undefined} onOpenAutoFocus={focusOwn} className={cn('animate-quick fixed left-1/2 z-50 flex -translate-x-1/2 flex-col overflow-hidden rounded-lg bg-menu floats shadow-pop ring-1 ring-ring-menu outline-none', className)}>
          <D.Title className="sr-only">{title}</D.Title>
          <Comes>{children}</Comes>
          <Leaves quick />
        </Content>
      </D.Portal>
    </D.Root>
  )
}

/** A panel that slides in from the right edge (settings sections, details). */
export function Sheet({ open, onOpenChange, title, mark, description, children, footer, className }: ModalProps) {
  const container = usePortalContainer()
  return (
    <D.Root open={open} onOpenChange={onOpenChange}>
      <D.Portal container={container}>
        <Shade />
        <Content onCloseAutoFocus={stayWhereTheyAre} className={cn('animate-sheet fixed top-2 right-2 bottom-2 z-50 flex w-[min(420px,calc(100vw-32px))] flex-col rounded-lg bg-menu floats shadow-pop ring-1 ring-ring-menu outline-none', className)}>
          <div className="flex h-head shrink-0 items-center gap-2 border-b border-border pr-2 pl-4">
            {mark}
            <D.Title className="min-w-0 flex-1 truncate text-base font-semibold text-foreground">{title}</D.Title>
            <D.Close asChild>
              <IconButton icon={X} label="Close" tooltip={false} />
            </D.Close>
          </div>
          {description ? <D.Description className="px-4 pt-3 text-sm text-muted-foreground">{description}</D.Description> : <D.Description className="sr-only">{title}</D.Description>}
          <div className="scroll-y min-h-0 flex-1 p-4"><Comes>{children}</Comes></div>
          {footer && <div className="flex justify-end gap-2 border-t border-border p-3">{footer}</div>}
          <Leaves sheet />
        </Content>
      </D.Portal>
    </D.Root>
  )
}
