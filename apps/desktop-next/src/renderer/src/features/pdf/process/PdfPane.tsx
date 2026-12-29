import { lazy, useLayoutEffect, useRef, useState } from 'react'
import { call } from '@/services/platform'
import { Button, Dialog } from '@/ui'
import { FirstPage } from '../components/FirstPage'
import type { ReaderProps } from '../components/Reader'
import { Pane, warmReader } from './host'

const Reader = lazy(() => import('../components/Reader').then(m => ({ default: m.Reader })))

const separate = () => typeof location !== 'undefined' && location.origin === 'app://nexus'

export function prepareReader() {
  if (separate()) warmReader()
  else void import('../components/Reader').catch(() => {})
}

export function PdfPane(props: ReaderProps) {
  if (!separate()) return <Reader {...props} />
  return <DesktopPane key={JSON.stringify([props.file, props.source.sha256])} {...props} />
}

function DesktopPane(props: ReaderProps) {
  const host = useRef<HTMLDivElement>(null)
  const pane = useRef<Pane>(undefined)
  const [fallback, setFallback] = useState(false)
  const [drawn, setDrawn] = useState(false)
  const [link, setLink] = useState<string>()
  const initial = useRef(props)
  useLayoutEffect(() => {
    if (fallback) return
    const current = pane.current = new Pane(host.current!, initial.current, {
      link: setLink, drawn: () => setDrawn(true), fallback: () => setFallback(true),
    })
    return () => { current.close(); pane.current = undefined }
  }, [fallback])
  useLayoutEffect(() => pane.current?.update(props))
  if (fallback) return <Reader {...props} />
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
