import { lazy, useLayoutEffect, useRef, useState } from 'react'
import { call, platform } from '@/services/platform'
import { Button, Dialog, EmptyState } from '@/ui'
import { FirstPage } from '../components/FirstPage'
import type { ReaderProps } from '../components/Reader'
import { Pane, warmReader } from './host'

const Reader = lazy(() => import('../components/Reader').then(m => ({ default: m.Reader })))

/** A browser has no frame to isolate. The dev server's page may not frame `app://pdf`, and its build flag is false in a built app. */
const inPage = () => import.meta.env.DEV || platform().kind === 'browser'

export function prepareReader() {
  if (inPage()) void import('../components/Reader').catch(() => {})
  else if (location.origin === 'app://nexus') warmReader()
}

export function PdfPane(props: ReaderProps) {
  if (inPage()) return <Reader {...props} />
  return <DesktopPane key={JSON.stringify([props.file, props.source.sha256])} {...props} />
}

function DesktopPane(props: ReaderProps) {
  const [failed, setFailed] = useState(false)
  if (failed) return (
    <EmptyState
      className="h-full"
      title="Couldn't start the PDF reader"
      action={<div className="flex flex-wrap justify-center gap-2">
        <Button onClick={() => setFailed(false)}>Try again</Button>
        {props.openOutside && <Button onClick={props.openOutside}>Open in default app</Button>}
      </div>}
    />
  )
  return <ReaderFrame props={props} onFailure={() => setFailed(true)} />
}

function ReaderFrame({ props, onFailure }: { props: ReaderProps; onFailure(): void }) {
  const host = useRef<HTMLDivElement>(null)
  const pane = useRef<Pane>(undefined)
  const [drawn, setDrawn] = useState(false)
  const [link, setLink] = useState<string>()
  const initial = useRef({ props, onFailure })
  useLayoutEffect(() => {
    const current = pane.current = new Pane(host.current!, initial.current.props, {
      link: setLink, drawn: () => setDrawn(true), failed: initial.current.onFailure,
    })
    return () => { current.close(); pane.current = undefined }
  }, [])
  useLayoutEffect(() => pane.current?.update(props))
  return (
    <div className="relative h-full min-h-0">
      <div ref={host} data-pdf-frame className="absolute inset-0 overflow-hidden" />
      {!drawn && !props.quote && <div className="pointer-events-none absolute inset-x-0 top-9 bottom-0 overflow-hidden">
        <FirstPage path={props.path} file={props.file} sha256={props.source.sha256} host={host} />
      </div>}
      {link && <Dialog open onOpenChange={() => setLink(undefined)} title="Open this link?" description={link} footer={<>
        <Button onClick={() => setLink(undefined)}>Cancel</Button>
        <Button variant="primary" onClick={() => { setLink(undefined); void call('app.openExternal', { url: link }) }}>Open link</Button>
      </>} />}
    </div>
  )
}
