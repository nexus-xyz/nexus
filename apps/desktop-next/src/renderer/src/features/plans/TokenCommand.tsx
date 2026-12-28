import { Check, Copy } from 'lucide-react'
import { type ReactNode, useEffect, useState } from 'react'
import { pastePlan, takeCopiedPlan } from '@/models/plans'
import { Button, Input, Swap } from '@/ui'

/** What a person runs in a terminal when Nexus cannot. */
const COMMAND = 'claude setup-token'

/** The command that prints a token of the Claude plan, to copy. */
export function TokenCommand() {
  return (
    <div className="flex items-center gap-2 overflow-hidden rounded-control bg-sunk py-1.5 pr-1.5 pl-3 shadow-sunk">
      <code className="selectable flex-1 font-mono text-sm text-strong">{COMMAND}</code>
      <CopyButton text={COMMAND} label="Copy the command" />
    </div>
  )
}

/** The token's way out of the terminal: one press in the desktop app, which reads the clipboard, and a paste on the website. */
export function GiveToken({ quit }: { quit?: ReactNode }) {
  const [text, setText] = useState('')
  const paste = pastePlan()
  if (!paste)
    return (
      <div className="flex justify-end gap-1.5">
        <Button size="sm" onClick={takeCopiedPlan}>
          I copied the token
        </Button>
        {quit}
      </div>
    )
  // It leaves the field with the press, whatever comes of it.
  const send = () => {
    if (!text.trim()) return
    setText('')
    void paste(text)
  }
  return (
    <div className="flex gap-1.5">
      <Input
        type="password"
        aria-label="Claude's token"
        placeholder="Paste the token"
        autoComplete="off"
        value={text}
        onChange={(event) => setText(event.target.value)}
        onKeyDown={(event) => {
          // It belongs to this row: the view around it does not go on.
          if (event.key !== 'Enter') return
          event.preventDefault()
          send()
        }}
      />
      <Button disabled={!text.trim()} onClick={send}>
        Connect
      </Button>
      {quit}
    </div>
  )
}

/** Says "Copied" for a moment. */
export function CopyButton({ text, label }: { text: string; label: string }) {
  const [copied, setCopied] = useState(false)
  useEffect(() => {
    if (!copied) return
    const timer = setTimeout(() => setCopied(false), 2_000)
    return () => clearTimeout(timer)
  }, [copied])
  return (
    <Button size="sm" icon={copied ? Check : Copy} aria-label={label} onClick={() => void navigator.clipboard.writeText(text).then(() => setCopied(true))}>
      <Swap of={copied}>{copied ? 'Copied' : 'Copy'}</Swap>
    </Button>
  )
}
