import type { ComponentProps } from 'react'
import { useFace } from '@/models/faces'
import { Avatar } from '@/ui'

/** A person's circle: their photo, else what `src` gives, else their initials. `person` is their id at Nexus. */
export function PersonAvatar({ person, src, ...rest }: ComponentProps<typeof Avatar> & { person: string | null | undefined }) {
  return <Avatar {...rest} src={useFace(person) ?? src} />
}
