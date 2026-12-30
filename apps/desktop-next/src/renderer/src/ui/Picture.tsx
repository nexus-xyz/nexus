import { type ComponentProps, useEffect, useState } from 'react'
import { ImageIcon } from 'lucide-react'
import { cn } from '@/lib/cn'
import { Icon } from './Icon'

// Pictures from the web. The page may not load them itself: `setPictures` says how it gets one (models/start.ts).

type Load = (url: string) => Promise<string | null>
let load: Load = () => Promise.resolve(null)
export const setPictures = (how: Load) => void (load = how)

const MOST = 200
const known = new Map<string, Promise<string | null>>()
/** Each address is asked once. One that failed can be tried again. */
function get(url: string): Promise<string | null> {
  const before = known.get(url)
  if (before) return before
  const picture = load(url).catch(() => null)
  known.set(url, picture)
  void picture.then((found) => found ?? known.delete(url))
  if (known.size > MOST) known.delete(known.keys().next().value!)
  return picture
}
/** Already in the page: it asks nobody. */
const isHere = (src: string) => /^(data:image\/|blob:)/i.test(src)

/** A picture that Nexus gave, such as an avatar or a logo. It loads by itself, so never for an address from a text. */
export function useOwnPicture(src: string | null | undefined): string | undefined {
  const [found, setFound] = useState<{ src: string; picture: string | null }>()
  useEffect(() => {
    if (!src || isHere(src)) return
    let gone = false
    void get(src).then((picture) => !gone && setFound({ src, picture }))
    return () => void (gone = true)
  }, [src])
  if (!src || isHere(src)) return src ?? undefined
  return found?.src === src ? (found.picture ?? undefined) : undefined
}

/** What the person pressed stays shown when its row leaves the screen and comes back. */
const pressed = new Map<string, string>()

/**
 * A picture in a text of an agent, a file or a person on GitHub. To load it tells its host the whole address, and an
 * agent can be talked into putting data there. So it is a button that names the host, and loads on a press.
 */
export function RemotePicture({ src = '', alt = '' }: ComponentProps<'img'> & { node?: unknown }) {
  const address = typeof src === 'string' ? src : ''
  const [state, setState] = useState<'' | 'loads' | 'failed'>('')
  const picture = isHere(address) ? address : pressed.get(address)
  if (picture) return <img src={picture} alt={alt} referrerPolicy="no-referrer" onError={() => (pressed.delete(address), setState('failed'))} className="my-1 inline-block max-h-[70vh] max-w-full rounded-sm" />
  const url = /^https?:\/\//i.test(address) && URL.canParse(address) ? new URL(address) : undefined
  if (!url) return <span className="text-muted-foreground">{alt || 'Picture'}</span>
  const show = () => {
    if (state === 'loads') return
    setState('loads')
    void get(address).then((found) => {
      if (found) pressed.set(address, found)
      if (pressed.size > MOST) pressed.delete(pressed.keys().next().value!)
      setState(found ? '' : 'failed')
    })
  }
  const action = state === 'loads' ? 'Loading from' : state === 'failed' ? "Couldn't load the image from" : 'Load image from'
  const suffix = state === 'loads' ? '…' : state === 'failed' ? '. Try again' : ''
  return (
    // Not a <button>: a picture can be inside a link, which is one.
    <span
      role="button"
      tabIndex={0}
      title={address}
      aria-label={action + ' ' + url.host + suffix}
      aria-description={alt || undefined}
      aria-busy={state === 'loads'}
      className={cn('focus-ring transition-state inline-flex max-w-full cursor-pointer items-center gap-1.5 rounded-sm bg-muted px-2 py-0.5 align-middle text-sm text-secondary hover:bg-hover', state === 'loads' && 'opacity-60')}
      onClick={(event) => {
        event.preventDefault()
        event.stopPropagation()
        show()
      }}
      onKeyDown={(event) => {
        if (event.key !== 'Enter' && event.key !== ' ') return
        event.preventDefault()
        event.stopPropagation()
        show()
      }}
    >
      <Icon icon={ImageIcon} size={14} className="shrink-0" />
      <span className="flex min-w-0 flex-wrap items-baseline gap-x-1 text-left" dir="ltr">
        <span>{action}</span>
        {/* Truncate from the left, but read the host itself from left to right. */}
        <span className="flex min-w-0 max-w-full">
          <span dir="rtl" className="truncate"><bdi dir="ltr">{url.host}</bdi></span>
          {suffix && <span className="shrink-0">{suffix}</span>}
        </span>
      </span>
      {alt && <span className="max-w-1/4 min-w-0 truncate text-muted-foreground">{alt}</span>}
    </span>
  )
}
