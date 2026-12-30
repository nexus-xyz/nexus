import { keepPreviousData, useQuery } from '@tanstack/react-query'
import { call } from '@/services/platform'
import type { LibraryRow, Preview } from '@shared/rest/library'
import { drawsItself } from './items'
import { drawInTurn } from './picture'
import { selfPicture } from './selfPicture'

// The pictures on the cards. Only for the cards in view, a few at a time, and none for a card that a fast scroll passes.

const REST = 120

/** Waits until the card has stood still for a moment, and then for its turn. */
function lineOf(atOnce: number) {
  let busy = 0
  const line: (() => void)[] = []
  return async function inTurn<T>(signal: AbortSignal, work: () => Promise<T>, rest = REST): Promise<T> {
    await new Promise<void>((go, stop) => {
      const timer = setTimeout(go, rest)
      signal.addEventListener('abort', () => (clearTimeout(timer), stop(signal.reason as Error)), { once: true })
    })
    if (busy >= atOnce) await new Promise<void>((go) => line.push(go))
    else busy++
    try {
      signal.throwIfAborted()
      return await work()
    } finally {
      // Its place goes to the next one, or is free.
      const next = line.shift()
      if (next) next()
      else busy--
    }
  }
}
export const inTurn = lineOf(4)
/** For pages that draw themselves: each one runs, in a process of its own. */
const inPagesTurn = lineOf(2)

async function previewOf(row: LibraryRow, signal: AbortSignal): Promise<Preview | null> {
  const preview = await inTurn(signal, () => call('library.preview', { page: row.pageId, version: row.version, format: row.format, outside: row.outside && !row.mine }))
  if (preview || !drawsItself(row)) return preview
  const src = await inPagesTurn(signal, () => selfPicture(row, signal), 0)
  return src ? { kind: 'picture', src } : null
}

const KEPT = { staleTime: Infinity, gcTime: 5 * 60_000, refetchOnReconnect: false } as const

/** What the picture of a card depends on, beside what is in it. */
export interface Paper {
  /** The card's ground, in whole pixels. */
  card: readonly [wide: number, high: number]
  /** The same when the window last rested: pictures are made for this one. */
  size: readonly [wide: number, high: number]
  /** Pixels of the screen for each of ours. */
  sharp: number
  dark: boolean
}
export interface Picture {
  kind: Preview['kind']
  src: string
  /** The theme it was made in. The server's own picture has none. */
  dark?: boolean
  /** It stands there until the one for this version, size, screen and theme is ready. */
  old?: boolean
}

/** Undefined while it is on its way, null when there is none. A session has none: to read it counts as a view. */
export function usePicture(row: LibraryRow, { size, sharp, dark }: Paper): Picture | null | undefined {
  const page = row.revoked ? '' : row.pageId
  /** The one before stays until the new one is there, and only on the same card. */
  const stays = <T,>(was: T | undefined, query?: { queryKey: readonly unknown[] }) => (query?.queryKey[1] === page ? keepPreviousData(was) : undefined)
  // Not under `library`: a change to the lists changes no picture.
  const { data: preview, isError, isPlaceholderData } = useQuery<Preview | null>({
    ...KEPT,
    queryKey: ['artifact-preview', page, row.version],
    enabled: !!page,
    placeholderData: stays,
    queryFn: ({ signal }) => previewOf(row, signal),
    gcTime: 30 * 60_000,
  })
  const drawn = useQuery<Picture>({
    ...KEPT,
    queryKey: ['artifact-picture', page, row.version, size.join('x'), sharp, dark],
    enabled: !!preview && preview.kind !== 'picture' && !isPlaceholderData,
    placeholderData: stays,
    queryFn: async ({ signal }) => ({ kind: preview!.kind, dark, src: await drawInTurn(preview as Exclude<Preview, { kind: 'picture' }>, size, sharp, signal) }),
    retry: false,
  })
  if (!page || isError || drawn.isError) return null
  if (!preview || preview.kind === 'picture') return preview
  return drawn.data && drawn.isPlaceholderData ? { ...drawn.data, old: true } : drawn.data
}
