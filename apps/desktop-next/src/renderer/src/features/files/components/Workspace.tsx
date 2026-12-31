import { Suspense, useEffect, useRef, useState } from 'react'
import { FileCode2, FolderTree } from 'lucide-react'
import { FILES_MIN, filesWidth, setIdeSizes, useIdeFocus, useIdeSizes } from '@/models/ide'
import { keysLabel } from '@/models/keys'
import { ArrivalIndex } from '@/features/pdf'
import { usePhone } from '@/models/settings'
import { useServerOf } from '@/models/sessions'
import { recallDrafts, useFilesView, useFileWatch } from '@/models/workbench/files'
import { offers } from '@/models/workbench/server'
import { EmptyState, Splitter } from '@/ui'
import { useOpenOutside } from '../outside'
import { Browse } from './Browse'
import { Files } from './Files'
import { Tabs } from './Tabs'
import { Viewer } from './Viewer'

/** The IDE's own part of the page: the files in a card of their own, and the editor beside them. */
export function Workspace({ place }: { place: string }) {
  const phone = usePhone()
  if (!useServerOf(place) || !offers(place, 'workspace'))
    return <EmptyState className="flex-1" icon={FolderTree} title="No files here" description="To see files here, update Nexus on the computer that runs this session." />
  return phone ? (
    // The list or one file, as in the side pane.
    <div key={place} data-ide-files className="min-h-0 flex-1">
      <Files session={place} />
    </div>
  ) : (
    <Folder key={place} place={place} />
  )
}

function Folder({ place }: { place: string }) {
  const { path } = useFilesView(place)
  const sizes = useIdeSizes()
  const box = useRef<HTMLDivElement>(null)
  const [room, setRoom] = useState(0)
  const outside = useOpenOutside(place)
  useFileWatch(place)
  useEffect(() => recallDrafts(place), [place])
  useEffect(() => {
    const watch = new ResizeObserver(([entry]) => setRoom(entry!.contentRect.width))
    watch.observe(box.current!)
    return () => watch.disconnect()
  }, [])
  // The cursor goes to the editor once the file is drawn, if it is soon.
  const asked = useIdeFocus((s) => s.asked)
  useEffect(() => {
    if (performance.now() - asked > 2_000) return
    let frame = 0
    const look = () => {
      const editor = box.current?.querySelector<HTMLElement>('.cm-content')
      if (editor) editor.focus()
      else if (performance.now() - asked < 2_000) frame = requestAnimationFrame(look)
    }
    look()
    return () => cancelAnimationFrame(frame)
  }, [asked])

  const width = filesWidth(room, sizes.filesWidth)
  return (
    <div ref={box} data-files-pane data-ide-files className="flex min-h-0 min-w-0 flex-1">
      <Suspense fallback={null}>
        <ArrivalIndex session={place} />
      </Suspense>
      {sizes.files && (
        <>
          <section aria-label="Files" className="flex min-h-0 shrink-0 flex-col border-r border-border" style={{ width }}>
            <Browse session={place} title="Files" />
          </section>
          <Splitter value={width} min={Math.round(Math.min(FILES_MIN, room * 0.4))} max={Math.round(room * 0.4)} step={16} onChange={(filesWidth) => setIdeSizes({ filesWidth })} onReset={() => setIdeSizes({ filesWidth: undefined })} label="Resize the files" className="relative z-10 -mx-[3px]" />
        </>
      )}
      <section data-file-view aria-label="Editor" className="flex min-h-0 min-w-0 flex-1 flex-col">
        <Tabs session={place} tall />
        <div className="min-h-0 flex-1">
          {path ? <Viewer key={path} session={place} path={path} outside={outside} /> : <EmptyState className="h-full" icon={FileCode2} title="Open a file" description={`Pick one from the list, or press ${keysLabel('Mod+P')} to search by name.`} />}
        </div>
      </section>
    </div>
  )
}
