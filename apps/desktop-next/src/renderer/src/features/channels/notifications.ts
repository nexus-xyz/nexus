import type { MessageNotice } from '@shared/contract'
import type { BoardInfo, BoardMessage } from '@shared/rest/board'
import { soundsOn } from '@/models/cue'
import { announceMessage, openMessage } from '@/models/messageNotice'
import { useNavigation } from '@/models/navigation'
import { samePerson } from '@/models/scope'
import { call, platform } from '@/services/platform'
import { queryClient } from '@/services/query'
import { showTabNotice } from '@/services/tabNotices'
import { readable } from './text'

/** A short, single-line preview, including for a post with just a file. */
function preview(text: string, limit: number) {
  const chars = [...text.replace(/\s+/g, ' ').trim()]
  return chars.length > limit ? `${chars.slice(0, limit - 1).join('')}…` : chars.join('')
}

export function ring(message: BoardMessage) {
  const people = queryClient.getQueryData<BoardInfo | null>(['board', 'open'])?.people ?? []
  const who = (actor: string) => people.find((one) => one.actor === actor)
  const name = message.author?.name || who(message.actor)?.name || 'Workspace member'
  const { channel, id, re } = message
  const notice: MessageNotice = {
    id,
    channel,
    thread: re ?? undefined,
    title: preview(channel.startsWith('dm/') ? name : `${name} in #${channel}`, 80),
    body: preview(readable(message.text, (actor) => who(actor)?.handle), 160) || 'Sent a file',
  }
  // Every desktop window follows the same feed. Main picks just one to play the sound.
  if (platform().has.desktop) return void call('app.desktop.tellMessage', notice)
  if (document.hidden) {
    const same = samePerson()
    return showTabNotice(`channel:${channel}`, notice.title, notice.body, () => same() && openMessage(notice), !soundsOn())
  }
  const { route } = useNavigation.getState()
  if (route.name === 'channel' && route.params.channel === channel && (!re || route.params.thread === re)) return
  announceMessage(notice)
}
