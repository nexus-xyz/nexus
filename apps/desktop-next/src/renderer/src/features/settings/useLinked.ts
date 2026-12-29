import { useState } from 'react'
import { useNavigation } from '@/models/navigation'

/** A link to one thing of a list (`#<id>`) opens it, once the list is there. After Back the list stays, until another link comes. */
export function useLinked<T>(all: readonly T[] | undefined, idOf: (one: T) => string, open: (one: T) => void) {
  const row = useNavigation((s) => (s.route.name === 'settings' ? (s.route.params as { row?: string }).row : undefined))
  const [done, setDone] = useState<string>()
  const one = row === done ? undefined : all?.find((each) => idOf(each) === row)
  if (row !== done && (one || row === undefined)) {
    setDone(row)
    if (one) open(one)
  }
}
