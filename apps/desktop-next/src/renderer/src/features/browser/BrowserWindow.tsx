import { useEffect } from 'react'
import { useSessionRow } from '@/models/sessions'
import { useWeb } from '@/models/web'
import { Browser } from './Browser'

const session = new URLSearchParams(location.search).get('session') ?? ''

/** The Browser in a window of its own (`?surface=browser`). */
export function BrowserWindow() {
  const row = useSessionRow(session)
  const web = useWeb(session)
  const page = web?.tabs.find(({ id }) => id === web.active)?.title
  useEffect(() => {
    document.title = [page || 'Browser', row && (row.name || row.title)].filter(Boolean).join(' · ')
  }, [page, row])
  return (
    <main className="h-full bg-background text-foreground">
      <Browser session={session} />
    </main>
  )
}
