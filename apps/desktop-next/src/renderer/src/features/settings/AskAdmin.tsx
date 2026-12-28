import { Check } from 'lucide-react'
import { useState } from 'react'
import { failed } from '@/models/notices'
import { Button, Icon } from '@/ui'

/** For what the person's role can't do: the question to send an owner or admin, copied (GPUI's locked controls). */
export function AskAdmin({ message, label = 'Ask an admin' }: { message: string; label?: string }) {
  const [asked, setAsked] = useState(false)
  if (asked)
    return (
      <span role="status" className="inline-flex items-center gap-1 text-sm text-muted-foreground">
        <Icon icon={Check} size={14} /> Copied. Now send it to an admin.
      </span>
    )
  return (
    <Button
      size="sm"
      title={message}
      onClick={() => void navigator.clipboard.writeText(message).then(() => setAsked(true), () => failed("Couldn't copy the question")(message))}
    >
      {label}
    </Button>
  )
}
