import { Mic } from 'lucide-react'
import { useAccount } from '@/models/account'
import { defineCommand } from '@/models/registry'

/** The microphone of the box the person is in, or else of the view's message box. */
function button(): HTMLElement | null {
  const near = document.activeElement?.closest('[data-box], [data-drop-zone]')?.querySelector('[data-dictates]')
  const one = near ?? document.querySelector('[data-view]:not([inert]) [data-dictates]')
  return one?.querySelector<HTMLElement>('[aria-label="Stop dictating"], button') ?? null
}
defineCommand({
  id: 'dictation.toggle',
  label: 'Dictate',
  icon: Mic,
  group: 'Session',
  // GPUI has no key for it.
  keys: 'Mod+Shift+Y',
  when: () => useAccount.getState().auth.status === 'signed-in' && button() !== null,
  run: () => button()?.click(),
})
