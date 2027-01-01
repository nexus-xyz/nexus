import type { MessageNotice } from '@shared/contract'
import { cue } from './cue'
import { navigate } from './navigation'
import { notify } from './notices'

export const openMessage = ({ channel, thread, id }: MessageNotice) => navigate('channel', { channel, thread, message: id })

/** Main sends only the sound when the system has already shown a banner. */
export function announceMessage(popup?: MessageNotice) {
  cue('message')
  if (!popup) return
  notify(popup.title, {
    description: popup.body,
    about: `channel:${popup.channel}`,
    action: { label: 'Open', run: () => openMessage(popup) },
  })
}
