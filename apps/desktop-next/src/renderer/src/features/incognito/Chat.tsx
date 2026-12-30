import { X } from 'lucide-react'
import { useState } from 'react'
import { Composer } from '@/features/composer'
import { CHAT_BOX } from '@/models/incognito'
import { navigate } from '@/models/navigation'
import { IconButton, ViewBar } from '@/ui'
import { Markdown } from '@/ui/Markdown'
import { chooseModel, endChat, sendChat, useChat } from './cloudChat'
import { CloseDialog } from './CloseDialog'
import { ModelMenu } from './ModelMenu'
import { IncognitoNote, IncognitoPill } from './Page'
import { asksToClose, SAYS } from './rules'
import './incognito.css'

/** An incognito chat in Nexus's cloud. What it says lives in this view's model only. */
export function IncognitoChat() {
  const { turns, sending, error, model } = useChat()
  const [asking, setAsking] = useState(false)
  const close = () => void endChat().then(() => navigate('home', {}))
  return (
    <div data-incognito-page data-on className="isolate relative flex min-h-0 flex-1 flex-col bg-incognito">
      <ViewBar>
        <IncognitoPill />
        <span className="flex-1" />
        <IconButton icon={X} label="Close incognito chat" onClick={() => (asksToClose(turns) ? setAsking(true) : close())} />
      </ViewBar>
      <ol aria-label={SAYS.title} className="scroll-y mx-auto flex w-full max-w-(--spacing-lane) flex-1 flex-col gap-4 px-6 py-6 selectable">
        {turns.map((turn, at) =>
          turn.role === 'user' ? (
            <li key={at} className="max-w-[80%] self-end rounded-lg bg-bubble px-3 py-2 text-base whitespace-pre-wrap text-foreground">
              {turn.content}
            </li>
          ) : (
            <li key={at} className="text-base text-foreground">
              <Markdown text={turn.content} />
            </li>
          ),
        )}
        {error && (
          <li role="alert" className="text-sm text-destructive">
            {error}
          </li>
        )}
      </ol>
      <div className="mx-auto w-full max-w-(--spacing-lane) px-6 pb-6">
        <Composer draft={CHAT_BOX} placeholder={SAYS.reply} busy={sending} onSend={(text) => void sendChat(text)}>
          <ModelMenu value={model} onPick={chooseModel} />
        </Composer>
        <IncognitoNote backend="cloud" />
      </div>
      <CloseDialog open={asking} onKeep={() => setAsking(false)} onClose={() => (setAsking(false), close())} />
    </div>
  )
}
