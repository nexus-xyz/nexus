import type { BoardPerson, BoardRoom } from '@shared/rest/board'

/** A stored mention is an actor, `@[nexus:user:…]`. Shows it as the person's handle, and leaves code as it is. */
export function readable(text: string, handle: (actor: string) => string | undefined, mark: (name: string, actor: string, offset: number) => string = (name) => name): string {
  return text.replace(/(```[\s\S]*?```|~~~[\s\S]*?~~~|`[^`\n]*`)|(?<![\p{L}\p{N}_@.\\-])@\[((?:nexus|slack):user:[^\s\]]+)\]/gu, (all, code: string | undefined, actor: string, offset: number) => {
    if (code) return code
    const name = handle(actor)
    // Never markup from a profile.
    return mark(`@${name && /^[\p{L}\p{N}._+/-]{1,128}$/u.test(name) ? name : 'member'}`, actor, offset)
  })
}

/** Who a direct message is with, as its title: everyone but the person. */
export function roomName(room: BoardRoom, me: string, people: readonly BoardPerson[]): string {
  const others = room.members.map((id) => (id.includes(':') ? id : `nexus:user:${id}`)).filter((actor) => actor !== me)
  const names = others.map((actor) => people.find((person) => person.actor === actor)?.name ?? 'Workspace member')
  return names.join(', ') || 'Just you'
}

/** The `@name` being typed at the caret, and where it starts. */
export function mentionAt(text: string, caret: number): { from: number; typed: string } | undefined {
  const found = /(?:^|\s)@([\p{L}\p{N}._-]*)$/u.exec(text.slice(0, caret))
  return found ? { from: caret - found[1]!.length - 1, typed: found[1]!.toLowerCase() } : undefined
}

export const EMOJI: Record<string, string> = {
  thumbs_up: '👍', thumbs_down: '👎', eyes: '👀', heart: '❤️', tada: '🎉', white_check_mark: '✅', rocket: '🚀', laughing: '😄',
  smile: '🙂', thinking: '🤔', sweat_smile: '😅', cry: '😢', fire: '🔥', clap: '👏', pray: '🙏', wave: '👋',
  '100': '💯', x: '❌', warning: '⚠️', question: '❓', bulb: '💡', bug: '🐛', coffee: '☕', sparkles: '✨',
}

export type Format = 'bold' | 'italic' | 'strike' | 'link' | 'list' | 'code'

/** The text with `format` put on what is selected, and what is selected after. */
export function format(text: string, from: number, to: number, kind: Format): { text: string; from: number; to: number } {
  const picked = text.slice(from, to)
  const put = (before: string, inner: string, after: string, start: number, end: number) => ({ text: text.slice(0, from) + before + inner + after + text.slice(to), from: from + start, to: from + end })
  if (kind === 'list') {
    const lines = picked.split('\n').map((line) => `- ${line}`).join('\n')
    const lead = from > 0 && text[from - 1] !== '\n' ? '\n' : ''
    return put(lead, lines, '', lead.length + (picked ? 0 : lines.length), lead.length + lines.length)
  }
  if (kind === 'link') {
    const start = picked.length + 3
    return put('[', picked, '](https://)', start, start + 'https://'.length)
  }
  const mark = { bold: '**', italic: '_', strike: '~~', code: '`' }[kind]
  return put(mark, picked, mark, mark.length, mark.length + picked.length)
}

/** Nexus as the "@" list offers it. */
export const NEXUS: BoardPerson = { actor: 'nexus', name: 'Nexus', handle: 'nexus' }

/** Whether a message asks Nexus: "@nexus" as a word of its own, outside code and quotes. */
export function asksNexus(text: string): boolean {
  const prose = text.replace(/```[\s\S]*?(?:```|(?![\s\S]))|~~~[\s\S]*?(?:~~~|(?![\s\S]))|``[^`\n]*``|`[^`\n]*`|^(?: {0,3}>| {4}|\t).*$/gm, ' ')
  return /(?:^|[\s([{"'“])@nexus(?:$|[\s,;:!?)\]}"'”]|\.(?:\s|$))/i.test(prose)
}

/** What was typed as a channel's address, or undefined when the Board would refuse it. `dm/` is the direct messages'. */
export function channelName(typed: string): string | undefined {
  const path = typed.trim().toLowerCase().replace(/^#/, '').replace(/\s+/g, '-')
  return /^[a-z0-9][a-z0-9_-]*(\/[a-z0-9][a-z0-9_-]*)*$/.test(path) && !/^dm(\/|$)/.test(path) ? path : undefined
}
