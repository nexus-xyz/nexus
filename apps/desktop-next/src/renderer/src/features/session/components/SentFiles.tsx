import { Copy, Ellipsis, ExternalLink, FileText, FolderOpen, PanelRight, Sheet } from 'lucide-react'
import { Suspense, useContext, useState } from 'react'
import { cn } from '@/lib/cn'
import { isTable } from '@/lib/table'
import { failed, notify } from '@/models/notices'
import { type Picture, startFiles, useServerOf } from '@/models/sessions'
import { useFiles } from '@/features/composer'
import { openFile, readFile } from '@/models/workbench/files'
import { openTool } from '@/models/pane'
import { part } from '@/models/registry'
import { call, platform } from '@/services/platform'
import { Icon, IconButton, Menu, MenuContent, MenuItem, MenuTrigger } from '@/ui'
import { named, source } from '../picture'
import type { SentFile } from '../sent'
import { Beside } from '../stored'
import type { Shown } from './PictureViewer'

const PictureViewer = part<Shown>(() => import('./PictureViewer').then((m) => m.PictureViewer))

/** What a system app shows, as main checks again before it opens one. */
const DOCUMENT = /\.(pdf|png|jpe?g|gif|webp|avif|svg|mp4|webm|mov|txt|md|markdown|html?|csv|tsv|json|docx?|odt|rtf|xlsx?|ods|pptx?|odp)$/i
const kind = (name: string) => (name.includes('.') ? `${name.slice(name.lastIndexOf('.') + 1).toUpperCase()} file` : 'File')

const copyText = (text: string) => void navigator.clipboard.writeText(text).then(() => notify('Copied the path'), failed("Couldn't copy"))

/** What went with a message, over its bubble: pictures that open full size, and a card for each file. `sending`: the session does not have them yet. */
export function SentFiles({ session, images, files, start, sending }: { session?: string; images: readonly Picture[]; files: readonly SentFile[]; start?: boolean; sending?: boolean }) {
  const [shown, setShown] = useState<number>()
  if (!images.length && !files.length) return null
  const pictures = images.filter((one) => one.data)
  return (
    <div className={cn('flex max-w-[80%] flex-wrap gap-2', !start && 'justify-end')}>
      {images.map((one, at) =>
        one.data ? (
          <button key={at} type="button" aria-label={`Open ${named(one, at)}`} onClick={() => setShown(pictures.indexOf(one))} className="overflow-hidden rounded-md ring-1 ring-ring-panel">
            <img src={source(one)} alt={named(one, at)} className="block h-24 max-w-60 min-w-16 object-cover" />
          </button>
        ) : (
          <Card key={at} name={named(one, at)} line={sending ? kind(one.name ?? '') : 'Unavailable'} />
        ),
      )}
      {files.map((file) => (
        <Card key={file.path} session={session} name={file.name} line={kind(file.name)} path={file.path} />
      ))}
      {shown !== undefined && (
        <Suspense>
          <PictureViewer pictures={pictures} at={shown} move={setShown} close={() => setShown(undefined)} />
        </Suspense>
      )}
    </div>
  )
}

/** The same from this device, before the session has them. */
export function StartFiles({ session }: { session: string }) {
  const files = useFiles(startFiles(session))
  if (!files.length) return null
  return (
    <div className="flex max-w-[80%] flex-wrap justify-end gap-2">
      {files.map(({ id, name, preview }) => (preview ? <img key={id} src={preview} alt={name} className="block h-24 max-w-60 min-w-16 rounded-md object-cover ring-1 ring-ring-panel" /> : <Card key={id} name={name} line={kind(name)} />))}
    </div>
  )
}

function Card({ session, name, line, path }: { session?: string; name: string; line: string; path?: string }) {
  const local = useServerOf(session ?? '') === 'local'
  const at = useContext(Beside) ?? session
  const onThisComputer = local && platform().has.revealInFolder
  return (
    <div className="group/file flex h-12 w-56 items-center gap-2 rounded-md bg-card px-3 ring-1 ring-ring-panel">
      <Icon icon={FileText} className="text-icon" />
      <div className="min-w-0 flex-1">
        <div className="truncate text-sm text-foreground">{name}</div>
        <div className="text-xs text-faint">{line}</div>
      </div>
      {path && (
        <Menu>
          <MenuTrigger asChild>
            <IconButton icon={Ellipsis} label={`More for ${name}`} tooltip={false} className="opacity-0 group-hover/file:opacity-100 focus-visible:opacity-100 data-[state=open]:opacity-100" />
          </MenuTrigger>
          <MenuContent align="end">
            {at && (
              <MenuItem icon={PanelRight} onSelect={() => (openFile(at, path, { pin: true }), openTool(at, 'files'))}>
                Open in Files
              </MenuItem>
            )}
            {at && isTable(path) && (
              <MenuItem icon={Sheet} onSelect={() => void import('@/features/library').then(({ importTable }) => importTable(name, async () => (await readFile(at, path)).bytes))}>
                Make a sheet from it
              </MenuItem>
            )}
            {onThisComputer && DOCUMENT.test(path) && (
              <MenuItem icon={ExternalLink} onSelect={() => void call('app.openFile', { path }).catch(failed("Couldn't open the file"))}>
                Open in default app
              </MenuItem>
            )}
            {onThisComputer && (
              <MenuItem icon={FolderOpen} onSelect={() => void call('app.showInFolder', { path }).catch(failed("Couldn't show the file"))}>
                Show in folder
              </MenuItem>
            )}
            <MenuItem icon={Copy} onSelect={() => copyText(path)}>
              Copy path
            </MenuItem>
          </MenuContent>
        </Menu>
      )}
    </div>
  )
}
