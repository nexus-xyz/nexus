import { useState } from 'react'
import { cn } from '@/lib/cn'
import type { LibraryRow } from '@shared/rest/library'
import { Art } from './Art'
import { kindOf } from './items'
import type { Canvas } from './opened'
import { placeOn } from './picture'
import { type Paper, type Picture, usePicture } from './previews'

// What stands on a card. The server's own picture of a page, or one of its first words, cells and shapes that is made
// here in the app's theme (picture.ts). A page that the server has no picture of draws its own (selfPicture.ts). What has
// none of them gets a drawing of its kind.

/** A session is its question, with the answer under it. Its text is not read for this: that counts as a view. */
const Session = ({ title }: { title: string }) => (
  <span className="absolute inset-x-[9%] top-[16%] flex flex-col gap-3.5">
    <span dir="auto" className="line-clamp-3 max-w-[82%] self-end rounded-md bg-card px-3 py-2 text-xs text-foreground shadow-sm">
      {title}
    </span>
    <span className="flex flex-col gap-2">
      {['w-11/12', 'w-full', 'w-10/12', 'w-3/5'].map((wide) => (
        <span key={wide} className={cn('h-1.5 rounded-full bg-selected', wide)} />
      ))}
    </span>
  </span>
)

function Drawn({ picture: { kind, src }, card }: { picture: Picture; card: Paper['card'] }) {
  // One that was drawn here is as large as its place, to the pixel. While the window changes its size it is a little off.
  const image = <img src={src} alt="" decoding={kind === 'picture' ? 'async' : 'sync'} draggable={false} className={cn('block size-full object-cover', kind === 'picture' ? 'object-top' : 'object-left-top')} />
  return (
    <span className={cn('absolute block overflow-hidden', kind !== 'board' && 'rounded-t-control shadow-panel', kind === 'picture' ? 'bg-paper' : kind !== 'board' && 'bg-card')} style={placeOn(card, kind)}>
      {image}
    </span>
  )
}

export function Cover({ row, canvas, paper }: { row: LibraryRow; canvas?: Canvas; paper: Paper }) {
  const picture = usePicture(row, paper)
  // One that was there already does not come in again.
  const [awaited] = useState(picture === undefined)
  const kind = kindOf(row)
  // After a change of theme the old picture keeps its own ground and paper under it until the new one is there.
  const before = picture?.old && picture.dark !== paper.dark
  return (
    <span aria-hidden data-cover={picture === undefined ? 'waits' : picture?.old ? 'old' : 'there'} className={cn('relative block size-full overflow-hidden rounded-md contain-strict select-none', before && 'bg-well', row.revoked && 'opacity-50')} style={before ? { colorScheme: picture.dark ? 'dark' : 'light' } : undefined}>
      {kind === 'chat' ? (
        <Session title={row.title} />
      ) : (
        // An empty sheet would look like a page that is white. The ground alone waits.
        picture !== undefined && <span className={cn('absolute inset-0 block', awaited && 'animate-fade')}>{picture ? <Drawn picture={picture} card={paper.card} /> : <Art made={kind === 'site' ? (canvas ?? 'site') : kind} />}</span>
      )}
    </span>
  )
}
