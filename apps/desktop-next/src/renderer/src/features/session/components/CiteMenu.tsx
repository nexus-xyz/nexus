import { useState } from 'react'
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
  const [replying, setReplying] = useState<string>()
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
    <div className="animate-pop fixed z-40 -translate-x-1/2 -translate-y-full rounded-md bg-lid p-1 shadow-pop ring-1 ring-ring-menu" style={{ top: picked.top - 6, left: picked.left }}>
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
        <div data-box className="flex w-80 items-end gap-1">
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
