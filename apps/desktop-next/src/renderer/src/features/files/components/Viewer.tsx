import { Suspense, useCallback, useEffect, useMemo, useState, type ReactNode } from 'react'
import { createPortal } from 'react-dom'
import { AppWindow, ArrowLeft, Code, Copy, Eye, FolderSearch, RotateCw, Save, SquarePen, Trash2 } from 'lucide-react'
import { meant, warn, type Warned } from '@/lib/again'
import { openSideChat } from '@/models/beside'
import { messageBox } from '@/models/box'
import { addToDraft, writeDraft } from '@/models/drafts'
import { failed, notify } from '@/models/notices'
import { leaveQuote, useFollowed } from '@/models/pdf'
import { keepFilePlace, placeOf } from '@/models/places'
import { closeFile, type Draft, openFile, isNotebookPath, TEXT_LIMIT, PDF_LIMIT, setDraft, setFilesView, isPdfPath, usePdfSource, useFile, useFilesView, VIDEO, saveDraft } from '@/models/workbench/files'
import { useServerOf } from '@/models/sessions'
import { isProjectPlace } from '@/models/workbench/place'
import { codeOf, sayError } from '@/models/workbench/server'
import { useGit } from '@/models/workbench/changes'
import { Notebook } from '@/features/notebook'
import { PdfReader } from '@/features/pdf'
import { Button, EmptyState, IconButton, Skeleton } from '@/ui'
import { FileOpener } from '@/ui/Markdown'
import { CodeView } from './CodeView'
import { Editor } from './Editor'
import { merge } from '../merge'
import type { Outside } from '../outside'
import { HtmlPreview, ImagePreview, imageType, linked, MarkdownPreview, VideoPreview } from './Previews'

const size = (bytes: number) => (bytes < 1024 ? `${bytes} B` : bytes < 1024 * 1024 ? `${Math.round(bytes / 1024)} KB` : `${(bytes / 1024 / 1024).toFixed(1)} MB`)

export interface ViewerProps {
  session: string
  path: string
  /** Shown when the tree is not beside the file. */
  onBack?(): void
  /** What this computer can do with the file. Absent when it cannot, such as in a browser. */
  outside?: Outside
}

const Warning = ({ words, children }: { words: string; children?: ReactNode }) => (
  <div role="alert" className="flex shrink-0 flex-wrap items-center gap-2 bg-warning/14 px-3 py-1.5 text-xs">
    <span className="min-w-48 flex-1">{words}</span>
    {children}
  </div>
)

// In a narrow pane the tree disappears. Keep focus here while the file and notebook code load.
function holdNotebookFocus(view: HTMLDivElement | null) {
  const active = document.activeElement
  if (active === document.body || active?.closest('[role=tree]')) view?.focus({ preventScroll: true })
}

/** One file: its preview or its text, with saving. */
export function Viewer(props: ViewerProps) {
  return isPdfPath(props.path) ? <PdfFile {...props} /> : <OtherFile {...props} />
}

function PdfFile(props: ViewerProps) {
  const file = usePdfSource(props.session, props.path)
  return <Preview {...props} file={file} />
}

function OtherFile(props: ViewerProps) {
  const file = useFile(props.session, props.path, 'open')
  return <Preview {...props} file={file} />
}

function Preview({ session, path, onBack, outside, file }: ViewerProps & { file: ReturnType<typeof useFile> | ReturnType<typeof usePdfSource> }) {
  const { drafts, preview, line, discard } = useFilesView(session)
  const draft = drafts[path]
  const data = file.data
  /** Where the editor puts its own buttons. */
  const [bar, setBar] = useState<HTMLElement | null>(null)
  const remote = useServerOf(session) !== 'local'
  const folder = useGit(session).data?.folder
  const whole = folder && !path.startsWith('/') ? `${folder}/${path}` : path
  const quote = useFollowed((all) => all[session])
  useEffect(() => () => leaveQuote(session, quote), [session, path, quote])
  /** Beside the session, or in the box for a new one. */
  const onAsk = (words: string) => {
    if (!isProjectPlace(session)) return void openSideChat(session, undefined, (chat) => writeDraft(chat, words))
    addToDraft('home', words)
    messageBox()?.focus()
  }
  // Read again drops unsaved words: it takes a second press (lib/again).
  // The warning is about the words as they were: typing more, or saving, takes the second press back.
  const [armed, setArmed] = useState<Warned>()
  const rereading = armed !== undefined && armed.what === draft?.text

  const [source, setSource] = useState(false)
  const image = useCallback((href: string) => {
    const to = linked(path, href)
    const type = to && imageType(to)
    return to && type ? { path: to, type } : undefined
  }, [path])
  const kind = isNotebookPath(path) ? 'notebook' : VIDEO.test(path) ? 'video' : imageType(path) && !path.endsWith('.svg') ? 'image' : /\.pdf$/i.test(path) ? 'pdf' : /\.(md|markdown)$/i.test(path) ? 'markdown' : /\.html?$/i.test(path) ? 'html' : /\.svg$/i.test(path) ? 'svg' : 'text'
  const rendered = kind === 'notebook' ? !source && !line : kind === 'image' || kind === 'video' || kind === 'pdf' || (kind !== 'text' && preview && !line)
  const toggle = () => {
    if (kind === 'notebook') {
      setSource(rendered)
      if (line) setFilesView(session, () => ({ line: undefined }))
    } else setFilesView(session, () => ({ preview: !rendered, line: undefined }))
  }
  const large = kind === 'notebook' && !!data && data.size > TEXT_LIMIT
  const prefix = useMemo(() => {
    if (!data || !large || rendered) return
    const bytes = data.bytes.subarray(0, TEXT_LIMIT)
    const text = new TextDecoder('utf-8', { ignoreBOM: true }).decode(bytes, { stream: true })
    return { ...data, bytes, text, cut: true }
  }, [data, large, rendered])
  // Only a session can write to its folder.
  const early = isProjectPlace(session)
  const editable = !!data && data.text !== undefined && !data.cut && !large && !early
  // The words are held, but the file cannot take them now.
  const lost = !draft ? undefined : file.error ? 'The file is no longer on disk.' : data && !editable ? 'The file on disk can no longer be edited here.' : undefined
  // The file changed on disk under the person's words. Changes to other lines come in by themselves.
  const theirs = draft && editable && data.sha256 !== draft.baseSha256 && data.text !== draft.text ? data : undefined
  const merged = useMemo(() => (theirs && draft ? merge(draft.base, draft.text, theirs.text!) : undefined), [theirs, draft])
  const clash = !!merged?.clash
  const rebase = (text: string) => theirs && setDraft(session, path, { text, base: theirs.text!, baseSha256: theirs.sha256 })
  useEffect(() => {
    if (merged && !merged.clash) rebase(merged.text)
  })

  // Words that are on disk already are no draft.
  useEffect(() => {
    if (draft && data?.text === draft.text) setDraft(session, path, undefined)
  }, [session, path, draft, data])

  const change = (text: string) => {
    if (!data || data.text === undefined) return
    const next: Draft = { text, base: draft?.base ?? data.text, baseSha256: draft?.baseSha256 ?? data.sha256 }
    setDraft(session, path, text === next.base ? undefined : next)
  }
  const save = async (over?: string) => {
    if (!draft) return
    try {
      await saveDraft(session, path, over)
    } catch (error) {
      if (codeOf(error) === 'file_changed') void file.refetch()
      else failed("The file wasn't saved")(error)
    }
  }
  const copy = (text: string, done: string) =>
    navigator.clipboard.writeText(text).then(
      () => notify(done),
      failed("Couldn't copy"),
    )

  const readAgain = () => {
    if (draft) {
      if (!rereading) return setArmed(warn(draft.text))
      if (!meant(armed, draft.text)) return
    }
    setArmed(undefined)
    setDraft(session, path, undefined)
    void file.refetch()
  }

  const notebook = kind === 'notebook' && rendered
  const body = () => {
    if (lost) return <Editor place={session} path={path} value={draft!.text} onChange={change} onSave={() => void save()} />
    if (file.isPending)
      return (
        <div className="flex flex-col gap-2 p-4" aria-busy aria-label="Loading the file">
          <Skeleton width="70%" />
          <Skeleton width="50%" />
          <Skeleton width="60%" />
        </div>
      )
    if (file.error || !data)
      return (
        <EmptyState
          className="h-full"
          title={codeOf(file.error) === 'file_not_found' ? 'File not found' : "Couldn't open this file"}
          description={sayError(file.error)}
          action={
            <div className="flex gap-2">
              <Button onClick={() => void file.refetch()}>Try again</Button>
              <Button onClick={() => setFilesView(session, () => ({ path: undefined }))}>Back to Files</Button>
            </div>
          }
        />
      )
    if (kind === 'image' || kind === 'pdf' || kind === 'video') {
      if (data.cut) {
        const limit = kind === 'pdf' ? `${Math.round(PDF_LIMIT / 2 ** 30)} GB` : kind === 'video' ? '50 MB' : '16 MB'
        return <EmptyState className="h-full" title="Too large to preview" description={`This file exceeds the ${limit} preview limit. ${outside ? 'Use Open in default app to view the full file.' : 'Open it on the computer that has it.'}`} />
      }
      if (kind === 'video') return <VideoPreview path={path} bytes={data.bytes} />
      if (kind === 'image') return <ImagePreview path={path} bytes={data.bytes} />
      if (!('block' in data)) return null
      return (
        <Suspense fallback={<Skeleton className="m-4 h-64" />}>
          <PdfReader openOutside={outside?.open(path)} source={data} path={path} file={remote || !folder ? `${session}/${path}` : whole} forAgent={whole} onAsk={onAsk} quote={quote?.path === path ? quote : undefined} />
        </Suspense>
      )
    }
    if (data.text === undefined) return <EmptyState className="h-full" title="No preview for this file" description="This isn't a text file. Open it on the computer that has it." />
    const text = draft?.text ?? data.text
    if (notebook) {
      return (
        <Suspense fallback={<Skeleton className="m-4 h-64" />}>
          <FileOpener value={(file) => {
            const to = linked(path, file.path)
            if (to) openFile(session, to, { line: file.line })
          }}>
            <Notebook session={session} path={path} forAgent={whole} onAsk={onAsk} text={text} cut={data.cut} showSource={toggle} image={image} />
          </FileOpener>
        </Suspense>
      )
    }
    if (rendered && kind === 'markdown') return <MarkdownPreview path={path} text={text} onOpen={(to) => openFile(session, to)} />
    if (rendered && kind === 'html') return <HtmlPreview path={path} text={text} />
    if (rendered && kind === 'svg') return <ImagePreview path={path} bytes={new TextEncoder().encode(text)} />
    return <CodeView key={path} file={prefix ?? data} tools={(buttons) => bar && createPortal(buttons, bar)} place={session} path={path} value={prefix?.text ?? text} line={line} readOnly={!editable} onChange={change} onSave={() => void save()} top={placeOf(session).files?.[path]} onScroll={(top) => keepFilePlace(session, path, top)} />
  }

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex h-9 shrink-0 items-center gap-0.5 border-b border-border px-2">
        {onBack && <IconButton size="sm" icon={ArrowLeft} label="Back to files" onClick={onBack} />}
        <div className="min-w-0 flex-1 truncate px-1 text-xs" title={path}>
          <span className="selectable font-mono">{path}</span>
          {(remote || path.startsWith('/')) && <span className="ml-2 text-muted-foreground">{[remote && 'Remote', path.startsWith('/') && 'Outside project'].filter(Boolean).join(' · ')}</span>}
          {data && <span className="ml-2 text-muted-foreground">{size(data.size)}</span>}
          {early && <span className="ml-2 text-muted-foreground">You can edit after the session starts</span>}
        </div>
        <span ref={setBar} className="flex shrink-0 items-center gap-0.5" />
        {draft && (
          <Button size="sm" variant="primary" icon={Save} onClick={() => void save()} disabled={clash}>
            Save
          </Button>
        )}
        {(kind === 'notebook' || kind === 'markdown' || kind === 'html' || kind === 'svg') && (
          <IconButton size="sm" icon={rendered ? Code : Eye} label={rendered ? 'Show source' : 'Show preview'} onClick={toggle} />
        )}
        <IconButton size="sm" icon={Copy} label="Copy file path" onClick={() => void copy(path, 'Path copied.')} />
        <IconButton size="sm" icon={rereading ? Trash2 : RotateCw} label={rereading ? 'Discard changes and reload' : 'Reload'} className={rereading ? 'bg-destructive/14 text-destructive' : undefined} onClick={readAgain} />
        {outside && (
          <>
            <IconButton size="sm" icon={SquarePen} label="Open in editor" onClick={() => outside.editor(path)} />
            {outside.open(path) && <IconButton size="sm" icon={AppWindow} label="Open in default app" onClick={outside.open(path)} />}
            <IconButton size="sm" icon={FolderSearch} label="Show in folder" onClick={() => outside.reveal(path)} />
          </>
        )}
      </div>
      {clash && (
        <Warning words="The file changed on disk in lines you're editing. Your text is kept.">
          <Button size="sm" onClick={() => void save(theirs!.sha256)}>
            Keep my version
          </Button>
          <Button size="sm" onClick={() => setDraft(session, path, undefined)}>
            Use the version on disk
          </Button>
          <Button size="sm" onClick={() => rebase(merged!.text)}>
            Keep both
          </Button>
          <Button size="sm" onClick={() => void file.refetch()}>
            Check again
          </Button>
          <Button size="sm" onClick={() => void copy(draft!.text, 'Draft copied.')}>
            Copy draft
          </Button>
        </Warning>
      )}
      {lost && (
        <Warning words={`${lost} Your text is kept.`}>
          <Button size="sm" onClick={() => void file.refetch()}>
            Check again
          </Button>
          <Button size="sm" onClick={() => void copy(draft!.text, 'Draft copied.')}>
            Copy draft
          </Button>
        </Warning>
      )}
      {rereading && draft && <Warning words="You have unsaved changes. Press the red button again to discard them and reload the file." />}
      {discard?.what === path && (
        <div role="alert" className="flex shrink-0 items-center gap-2 bg-warning/14 px-3 py-1.5 text-xs">
          <span className="min-w-0 flex-1">You have unsaved changes. If you close the tab now, they&apos;re lost.</span>
          <Button size="sm" onClick={() => closeFile(session, path)}>
            Discard
          </Button>
        </div>
      )}
      {(kind === 'notebook' ? large && !rendered : data?.cut) && kind !== 'image' && kind !== 'pdf' && kind !== 'video' && <p className="shrink-0 border-b border-border px-3 py-1 text-xs text-muted-foreground">Only the first 1 MB is shown, and you can&apos;t edit it here.</p>}
      <div className="min-h-0 flex-1" ref={notebook ? holdNotebookFocus : undefined} tabIndex={notebook ? -1 : undefined}>{body()}</div>
    </div>
  )
}
