import type { BoardDirectory } from '@shared/rest/board'

/** The channel to open when none was open before: the first with something unread, else the first, as the list shows them. */
export function firstToOpen({ channels, rooms }: BoardDirectory, groups: readonly { paths: readonly string[] }[], unread: readonly string[]): string | undefined {
  const grouped = groups.flatMap(({ paths }) => paths.filter((path) => channels.includes(path)))
  const listed = [...channels.filter((path) => !grouped.includes(path)), ...grouped, ...(rooms ?? []).map(({ path }) => path)]
  return listed.find((path) => unread.includes(path)) ?? listed[0]
}
