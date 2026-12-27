import { useState } from 'react'
import type { Bot } from '@shared/rest/bots'
import { Input } from '@/ui'
import { renameBot, useRenamingBot } from './api'
import { NAME_MAX, newName } from './rules/bots'

/** The name in place. Enter saves; Escape and a press elsewhere keep the old one. */
export function RenameBot({ bot, className }: { bot: Bot; className?: string }) {
  const [text, setText] = useState(bot.name)
  const end = () => useRenamingBot.setState({ bot: undefined })
  return (
    <Input
      autoFocus
      aria-label="Bot name"
      value={text}
      maxLength={NAME_MAX}
      onFocus={(e) => e.target.select()}
      onChange={(e) => setText(e.target.value)}
      onBlur={end}
      onKeyDown={(e) => {
        if (e.nativeEvent.isComposing) return
        if (e.key === 'Enter') {
          const name = newName(text, bot.name)
          if (name) void renameBot(bot, name)
        } else if (e.key !== 'Escape') return
        e.preventDefault()
        e.stopPropagation()
        end()
      }}
      className={className}
    />
  )
}
