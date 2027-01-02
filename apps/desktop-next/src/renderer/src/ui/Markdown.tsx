import { type ComponentProps, createContext, memo, type ReactNode, useContext, useEffect, useState, useSyncExternalStore } from 'react'
import type { Root, RootContent } from 'mdast'
import { defaultRehypePlugins, defaultRemarkPlugins, type DefaultComponents, type PluginConfig, type StreamdownProps, Streamdown } from 'streamdown/core'
import { codeReference, type FileLink, fileReference } from '@/lib/fileLinks'
import { pageLink } from '@/lib/pageLinks'
import { richText, withoutMarks } from '@/lib/richText'
import { Button } from './Button'
import { CodeBlock } from './CodeBlock'
import { ContextMenu, ContextMenuItem } from './ContextMenu'
import { Dialog } from './Dialog'
import { direction } from './direction'
import { highlighter } from './highlighter'
import { HoverCard } from './HoverCard'
import { RemotePicture } from './Picture'
import { LANGUAGES } from './languages'
import { Diagram, Formula } from './RichBlock'

// Agent answers. Streamdown reads half-written Markdown while an answer streams. `streamdown/core` shows raw HTML as
// text, which is what an agent's words need.
//
// New words do not fade in. Streamdown can do that, with an element and an animation for each word: in a long answer a
// key then took 170 ms to show instead of 25 (`npm run perf`).

const controls: StreamdownProps['controls'] = { code: { copy: true, download: false }, table: { copy: true, download: false, fullscreen: false } }

// The first that has the language draws it.
const RICH = [
  { language: ['mermaid', 'mmd'], component: Diagram },
  { language: 'formula', component: Formula },
  { language: [...LANGUAGES], component: CodeBlock },
]

// Math is large, so it loads when the first answer that has some shows (diagrams load in their own block).
let loaded: PluginConfig = { code: highlighter, renderers: RICH }
const listeners = new Set<() => void>()
const subscribe = (listener: () => void) => (listeners.add(listener), () => void listeners.delete(listener))
function add(plugin: PluginConfig) {
  loaded = { ...loaded, ...plugin }
  listeners.forEach((listener) => listener())
}
const now = () => loaded
let loading = false

function usePlugins(text: string): PluginConfig {
  const math = text.includes('$$')
  useEffect(() => {
    if (!math || loading) return
    loading = true
    // It failed to load: the source shows as it is, and the next answer tries again.
    void Promise.all([import('@streamdown/math'), import('katex/dist/katex.min.css')]).then(
      ([m]) => add({ math: m.math }),
      () => void (loading = false),
    )
  }, [math])
  return useSyncExternalStore(subscribe, now, now)
}

/** Where a link of an answer can open, besides the system's browser. */
export interface LinkHost {
  /** A Nexus page, inside the app. */
  page(id: string): void
  /** The app's own Browser, or why it cannot be used. */
  browser?: ((address: string) => void) | string
}
export const Links = createContext<LinkHost | null>(null)

/**
 * Where a click on a file name goes. Provided around an answer or a file's preview: there, links and code that name a
 * file open it. `outside`: the person held Mod, for their editor.
 */
export const FileOpener = createContext<((file: FileLink, outside: boolean) => void) | null>(null)

/** What shows while the pointer rests on a file name. Without it only the name of the file does. */
export const FilePeek = createContext<((file: FileLink) => ReactNode) | null>(null)

/** Draws the links that the app itself put into an answer. Undefined for one it did not make. */
export const Marked = createContext<((href: string, children: ReactNode) => ReactNode | undefined) | null>(null)

const chip = 'selectable cursor-pointer text-left underline decoration-border underline-offset-2 hover:decoration-current'
const open = (go: (file: FileLink, outside: boolean) => void, file: FileLink) => (e: React.MouseEvent) => go(file, e.metaKey || e.ctrlKey)

/** A file that opens in Files. Outside a session it is only its words. */
export function FileChip({ file, children, className = chip, label }: { file: FileLink; children: ReactNode; /** In place of the underline. */ className?: string; /** Its name, when its words are not. */ label?: string }) {
  const go = useContext(FileOpener)
  const peek = useContext(FilePeek)
  if (!go) return children
  const button = (
    <button type="button" title={peek ? undefined : `Open ${file.path}`} aria-label={label} className={className} onClick={open(go, file)}>
      {children}
    </button>
  )
  if (!peek) return button
  return (
    <HoverCard inline className="w-105 p-0" card={() => peek(file)}>
      {button}
    </HoverCard>
  )
}

function Code({ children, node: _node, className, ...props }: ComponentProps<'code'> & { node?: unknown }) {
  const go = useContext(FileOpener)
  const file = go && typeof children === 'string' ? codeReference(children) : undefined
  const code = (
    <code data-streamdown="inline-code" className={`rounded bg-muted px-1.5 py-0.5 font-mono text-sm ${className ?? ''}`} {...props}>
      {children}
    </code>
  )
  if (!file) return code
  return <FileChip file={file}>{code}</FileChip>
}

// The parser names both ends of a footnote so.
const FOOTNOTE = /^#user-content-fn(ref)?-/

/** The number of a footnote, or the arrow back from it. The focus goes to the other end, and the text scrolls to it. */
function Footnote({ children, href, id, back }: { children: ReactNode; href: string; id?: string; back: boolean }) {
  return (
    <button
      type="button"
      id={id}
      data-streamdown="link"
      title={back ? 'Back to the text' : 'Go to the footnote'}
      // The arrow alone says nothing to a screen reader.
      aria-label={back ? 'Back to the text' : undefined}
      className={`${chip} text-info`}
      onClick={(e) => {
        const end = e.currentTarget.closest('.prose')?.querySelector<HTMLElement>('#' + CSS.escape(href.slice(1)))
        // The note itself is no control.
        if (end && !back) end.tabIndex = -1
        end?.focus()
      }}
    >
      {children}
    </button>
  )
}

function Link({ children, href, id }: ComponentProps<'a'> & { node?: unknown }) {
  const go = useContext(FileOpener)
  const mark = useContext(Marked)?.(href ?? '', children)
  const file = go && href ? fileReference(href) : undefined
  const [asked, setAsked] = useState(false)
  if (mark) return mark
  const footnote = href && FOOTNOTE.exec(href)
  if (footnote) return <Footnote href={href} id={id} back={!!footnote[1]}>{children}</Footnote>
  if (file) return <FileChip file={file}>{children}</FileChip>
  return (
    <External href={href ?? ''} asked={asked} setAsked={setAsked}>
      {children}
    </External>
  )
}

/** An address. A Nexus page opens in the app; any other shows where it goes before it opens. */
function External({ children, href, asked, setAsked }: { children: ReactNode; href: string; asked: boolean; setAsked(asked: boolean): void }) {
  const host = useContext(Links)
  const page = host && pageLink(href)
  const outside = () => window.open(href, '_blank', 'noopener,noreferrer')
  const copy = () => void navigator.clipboard.writeText(href)
  const web = /^https?:\/\/[^/@]+(\/|$)/i.test(href)
  const inside = typeof host?.browser === 'function' ? host.browser : undefined
  const why = !web ? 'Use HTTP or HTTPS without a username or password' : typeof host?.browser === 'string' ? host.browser : undefined
  const button = (
    <button
      type="button"
      data-streamdown="link"
      title={href}
      className={`${chip} text-info`}
      onClick={() => (page ? host.page(page) : setAsked(true))}
      // Shift, or words that are selected: the system's own menu.
      onContextMenu={(e) => (e.shiftKey || !getSelection()?.isCollapsed) && e.stopPropagation()}
    >
      {children}
    </button>
  )
  return (
    <>
      <ContextMenu
        content={
          <>
            {page && <ContextMenuItem onSelect={() => host.page(page)}>Open</ContextMenuItem>}
            <ContextMenuItem disabled={!inside || !!why} hint={why} onSelect={() => inside?.(href)}>
              Open in Nexus
            </ContextMenuItem>
            <ContextMenuItem disabled={!web} onSelect={outside}>
              Open in your browser
            </ContextMenuItem>
            <ContextMenuItem onSelect={copy}>Copy link</ContextMenuItem>
          </>
        }
      >
        {button}
      </ContextMenu>
      {asked && (
        <Dialog
          open
          onOpenChange={setAsked}
          returnFocusOnCancel
          title="Open this link?"
          cancel="Cancel"
          description={href}
          footer={
            <>
              <Button onClick={() => void navigator.clipboard.writeText(href).then(() => setAsked(false))}>Copy link</Button>
              <Button variant="primary" onClick={() => (setAsked(false), outside())}>
                Open link
              </Button>
            </>
          }
        />
      )}
    </>
  )
}

// `main.rs:12` and `file:` links read as unknown schemes, which the sanitizer drops.
const pathStart = String.raw`\]\((file:\/\/(?=\/)|(?=[\w.-]+\.\w+:\d))`
const pathStarts = new RegExp(pathStart, 'g')
const pathAtDestination = new RegExp('^' + pathStart)
const asPaths = (text: string) => text.replace(pathStarts, (_match, scheme: string) => scheme ? '](' : '](./')

// Normalize parsed notebook links before sanitizing. Code examples keep their literal text.
const notebookLinks: StreamdownProps['remarkPlugins'] = [...Object.values(defaultRemarkPlugins), () => (tree: Root, file) => {
  const source = String(file)
  const nodes: (Root | RootContent)[] = [tree]
  for (const node of nodes) {
    if ('children' in node) {
      for (const child of node.children) nodes.push(child)
    }
    if (node.type !== 'link') continue
    const labelEnd = node.children.at(-1)?.position?.end.offset
    if (labelEnd === undefined) continue
    const start = pathAtDestination.exec(source.slice(labelEnd, node.position?.end.offset))
    if (start) node.url = start[1] ? node.url.slice(start[1].length) : './' + node.url
  }
}]

// After the sanitizer, and before the math library turns formulas into elements.
const directed: StreamdownProps['rehypePlugins'] = [...Object.values(defaultRehypePlugins), direction]

// Only where files open: elsewhere Streamdown's own links and code are used.
const COMPONENTS: StreamdownProps['components'] = { a: Link, inlineCode: Code, img: RemotePicture }
const PLAIN: StreamdownProps['components'] = { img: RemotePicture }

// A tag that is still being written waits a moment: a line that starts with `<details` would move up when its name is
// complete. Only the last few letters wait, and never in code. The repair's own tag cutter is off, for it leaves out
// all that follows `i<b`.
function holdTag(text: string) {
  const line = text.slice(text.lastIndexOf('\n') + 1)
  const paragraph = text.slice(text.lastIndexOf('\n\n') + 1)
  const fences = text.match(/^[ \t>]*(?:(?:[-*+]|\d+\.) )?(?:```|~~~)/gm)?.length ?? 0
  const code = fences % 2 === 1 || paragraph.split('`').length % 2 === 0 || /^(?: {4}|\t)/.test(line)
  return code ? text : text.replace(/<\/?[A-Za-z]{0,10}$/, '')
}

// What gets closed for a half-written answer. In finished text, what follows a `](` that nothing closes would be lost,
// unless it is an address that was stopped halfway.
const COMING: StreamdownProps['remend'] = { htmlTags: false, handlers: [{ name: 'halfTag', handle: holdTag, priority: 5 }] }
const COME: StreamdownProps['remend'] = { htmlTags: false }
const NO_LINKS: StreamdownProps['remend'] = { htmlTags: false, links: false, images: false }
// A `)` that closes it. One behind a quote may belong to a title, so it does not count.
const CLOSED = /^(?:[^()"']|\([^()"']*\))*\)/
const HALF_ADDRESS = /^(?:(?:https?:|mailto:|file:|#|\.{0,2}\/|[\w.-]+\/)\S*)?$/
function repair(text: string, streaming: boolean) {
  if (streaming) return COMING
  const at = text.lastIndexOf('](')
  const rest = text.slice(at + 2).trimEnd()
  return at < 0 || CLOSED.test(rest) || HALF_ADDRESS.test(rest) ? COME : NO_LINKS
}

interface MarkdownProps {
  text: string
  streaming?: boolean
  /** Somebody wrote all of it: nothing is closed for them, and nothing that looks half-written is left out. Each block reads in
   *  the direction of its own words. */
  whole?: boolean
  code?: DefaultComponents['code']
}

export const Markdown = memo(function Markdown({ text, streaming = false, whole = false, code }: MarkdownProps) {
  const source = richText(text)
  const plugins = usePlugins(source)
  const files = useContext(FileOpener) !== null
  const components = files ? COMPONENTS : PLAIN
  const content = files && !code ? asPaths(source) : source
  return (
    <div className="prose selectable" data-streaming={streaming || undefined}>
      <Streamdown plugins={plugins} controls={controls} lineNumbers={false} isAnimating={streaming} parseIncompleteMarkdown={!whole} remend={repair(content, streaming)} animated={false} components={code ? { ...components, code } : components} remarkPlugins={files && code ? notebookLinks : undefined} rehypePlugins={whole ? directed : undefined}>
        {/* Until the math library is here, a formula reads as its words, not as dollar signs. */}
        {withoutMarks(content, !!plugins.math)}
      </Streamdown>
    </div>
  )
})
