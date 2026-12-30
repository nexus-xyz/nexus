import { useLayoutEffect, useRef, useState } from 'react'
import { MessageSquarePlus, Mic, Reply } from 'lucide-react'
import { Dictate, useInvite } from '@/features/dictation'
import { openSideChat } from '@/models/beside'
import { useSignedIn } from '@/models/account'
import { messageBox } from '@/models/box'
import { addReply, writeDraft } from '@/models/drafts'
import { useHasMachine, useIsSideChat } from '@/models/sessions'
import { cn } from '@/lib/cn'
import { quoteBlock } from '@/lib/quote'
import { Button, IconButton } from '@/ui'
import type { Picked } from './Cite'

/** Over the passage: the ways to answer it, then a box for the reply. */
export function CiteMenu({ session, picked, onReply, onClose }: { session: string; picked: Picked; onReply(): void; onClose(): void }) {
  const menu = useRef<HTMLDivElement>(null)
  const [replying, setReplying] = useState<string>()
  // The reply can be wider than the toolbar and grow as the person types.
  useLayoutEffect(() => {
    const box = menu.current!
    const place = () => {
      const { offsetWidth: width, offsetHeight: height } = box
      const above = picked.top - 6 - height
      const top = above >= 8 ? above : picked.bottom + 6
      box.style.left = `${Math.max(8, Math.min(picked.left - width / 2, innerWidth - width - 8))}px`
      box.style.top = `${Math.max(8, Math.min(top, innerHeight - height - 8))}px`
    }
    place()
    const resize = new ResizeObserver(place)
    resize.observe(box)
    window.addEventListener('resize', place)
    return () => {
      resize.disconnect()
      window.removeEventListener('resize', place)
    }
  }, [picked])
  /** The reply is spoken. */
  const [spoken, setSpoken] = useState(false)
  const signedIn = useSignedIn()
  const invite = useInvite(`reply:${session}`)
  const side = useIsSideChat(session)
  const chat = !useHasMachine(session)
  const reply = () => (onReply(), setReplying(''))
  const close = () => (onClose(), window.getSelection()?.removeAllRanges())
  async function aside() {
    const { quote } = picked
    close()
    await openSideChat(session, undefined, (side) => writeDraft(side, `${quoteBlock(quote)}\n\n`))
  }
  return (
    <div ref={menu} className="animate-pop fixed z-40 w-max max-w-[calc(100vw-16px)] rounded-md bg-lid p-1 shadow-pop ring-1 ring-ring-menu">
      {replying === undefined ? (
        // Pressing a button must not clear the selection first.
        <div role="toolbar" aria-label="Selected text" className="flex gap-0.5" onPointerDown={(e) => e.preventDefault()}>
          <Button size="sm" variant="ghost" icon={Reply} onClick={reply}>
            Reply
          </Button>
          {!side && !chat && (
            <Button size="sm" variant="ghost" icon={MessageSquarePlus} onClick={() => void aside()}>
              Ask in a side chat
            </Button>
          )}
          {signedIn && <IconButton icon={Mic} label="Reply by voice" onClick={() => (setSpoken(true), reply())} />}
        </div>
      ) : (
        <div data-box className="flex w-80 max-w-full items-end gap-1">
          <textarea
            autoFocus
            rows={1}
            aria-label="Reply to the selected text"
            placeholder={invite ?? 'Reply, then Enter'}
            value={replying}
            onChange={(e) => setReplying(e.target.value)}
            onBlur={(e) => !replying && !(e.relatedTarget as Element | null)?.closest('[data-box], [role=menu]') && close()}
            onKeyDown={(e) => {
              // Words stay: the press leaves the field.
              if (e.key === 'Escape') replying ? e.currentTarget.blur() : close()
              else if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) {
                addReply(session, picked.quote, replying)
                close()
                messageBox()?.focus()
              } else return
              e.preventDefault()
              e.stopPropagation()
            }}
            className={cn('selectable field-sizing-content max-h-32 min-w-0 flex-1 resize-none bg-transparent px-2 py-1 text-sm outline-none', invite === 'Speak now' && 'placeholder:text-foreground')}
          />
          <Dictate field={`reply:${session}`} starts={spoken} />
        </div>
      )}
    </div>
  )
}
