import type { Member } from '@shared/rest/members'
import { call } from '@/services/platform'
import { queryClient } from '@/services/query'
import { scopeKey } from './account'
import { faces } from './faces'

const asked = new Set<string>()

/** Twice the widest circle of a list, the profile card's 48. */
const SIDE = 96

async function small(picture: string): Promise<string> {
  const image = new Image()
  image.src = picture
  await image.decode()
  const canvas = document.createElement('canvas')
  canvas.width = canvas.height = SIDE
  const side = Math.min(image.naturalWidth, image.naturalHeight)
  canvas.getContext('2d')!.drawImage(image, (image.naturalWidth - side) / 2, (image.naturalHeight - side) / 2, side, side, 0, 0, SIDE, SIDE)
  return canvas.toDataURL('image/jpeg', 0.9)
}

async function fetchFace(person: string, photo: string) {
  const one = `${person} ${photo}`
  if (asked.has(one)) return
  asked.add(one)
  const scope = scopeKey()
  try {
    const picture = await call('members.photo', { photo })
    // Meanwhile the person or the organization may be another: what is kept is theirs.
    const kept = picture ? await small(picture) : undefined
    if (scopeKey() === scope) faces.put(person, kept ? { photo, picture: kept } : undefined)
  } catch {
    // Initials until it loads: it is asked again when the list is read again.
  } finally {
    asked.delete(one)
  }
}

/** Takes a member's photo as the list of members names it now. */
export async function refreshFace(person: string): Promise<void> {
  const scope = scopeKey()
  const members = await queryClient.fetchQuery({ queryKey: ['members'], queryFn: () => call('members.list'), staleTime: 5 * 60_000 }).catch(() => undefined)
  if (!members || scopeKey() !== scope) return
  const photo = members.find(({ userId, email }) => userId === person || email === person)?.photo
  const face = faces.getState()[person]
  if (photo && face?.photo !== photo) await fetchFace(person, photo)
  else if (!photo && face) faces.put(person, undefined)
}

const nameIn = (person: string, photo: string | null) => queryClient.setQueryData<Member[]>(['members'], (all) => all?.map((one) => (one.userId === person ? { ...one, photo } : one)))

/** The person's own photo, at once everywhere. `data` is a square JPEG in base64. */
export async function setOwnPhoto(person: string, data: string): Promise<void> {
  // Before the upload: a picture that cannot be read is refused while nothing is saved.
  const picture = await small(`data:image/jpeg;base64,${data}`)
  const { photoUrl } = await call('profile.photo', { data })
  const photo = photoUrl.slice(photoUrl.lastIndexOf('/') + 1)
  faces.put(person, { photo, picture })
  nameIn(person, photo)
  void queryClient.invalidateQueries({ queryKey: ['public-profile'] })
}

export async function removeOwnPhoto(person: string): Promise<void> {
  await call('profile.update', { photoUrl: null })
  faces.put(person, undefined)
  nameIn(person, null)
  void queryClient.invalidateQueries({ queryKey: ['public-profile'] })
}
