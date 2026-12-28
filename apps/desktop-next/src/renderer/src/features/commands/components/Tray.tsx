import { Suspense, useEffect, useRef, useState } from 'react'
import type { Terminal } from '@shared/nexus-kit/protocol/types'
import { failed } from '@/models/notices'
import { part } from '@/models/registry'
import { accepted, isShortcut, runSaved, useProjectCommands } from '@/models/workbench/commands'
import { offers } from '@/models/workbench/server'
import { isOpen, useTerminals } from '@/models/workbench/terminals'
import { platform } from '@/services/platform'

const Cards = part(() => import('./TrayCards').then((m) => m.TrayCards))

// Above the message box (GPUI shared_terminals): the commands that wait for the person, and for a few seconds those the
// person allowed and that have ended.

/** The most finished cards at once. */
const MOST = 3

export function Tray({ session }: { session: string }) {
  const list = useTerminals(session, { enabled: offers(session, 'terminals') })
  const all = list.data ?? []
  const waiting = all.filter((one) => one.state === 'awaitingUser').sort((a, b) => b.createdAt.localeCompare(a.createdAt))
  const [finished, dismiss] = useFinished(list.data)
  useSavedKeys(session)
  if (!waiting.length && !finished.length) return null
  return (
    <Suspense>
      <Cards session={session} waiting={waiting} finished={finished} dismiss={dismiss} />
    </Suspense>
  )
}

/** A saved command's own key runs it, while its session is on screen. */
function useSavedKeys(session: string) {
  const saved = useProjectCommands(session).data
  useEffect(() => {
    const press = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.repeat || document.querySelector('[role=dialog]')) return
      const one = saved?.find(({ shortcut }) => shortcut && isShortcut(shortcut, event, platform().os === 'mac'))
      if (!one) return
      event.preventDefault()
      void runSaved(session, one).catch(failed("The command didn't start"))
    }
    window.addEventListener('keydown', press)
    return () => window.removeEventListener('keydown', press)
  }, [session, saved])
}

/** The commands allowed here that were open at the last read and are not now. */
function useFinished(all: readonly Terminal[] | undefined) {
  const open = useRef(new Set<string>())
  const [cards, setCards] = useState<Terminal[]>([])
  useEffect(() => {
    if (!all) return
    const ended = all.filter((one) => open.current.has(one.id) && !isOpen(one) && accepted.delete(one.id) && one.state !== 'declined' && one.state !== 'denied')
    open.current = new Set(all.filter(isOpen).map((one) => one.id))
    if (ended.length) setCards((before) => [...ended, ...before.filter((one) => !ended.some(({ id }) => id === one.id))].slice(0, MOST))
  }, [all])
  return [cards, (id: string) => setCards((before) => before.filter((one) => one.id !== id))] as const
}
