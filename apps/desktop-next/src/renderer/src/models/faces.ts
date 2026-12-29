import { useEffect } from 'react'
import { kept } from './kept'

// The photos of the people of the organization. The list of members names each one's photo. The picture itself is kept
// on this device, small, so that it is there with the first frame of the next start. What fetches and changes a picture
// loads when it is used (./faceFiles.ts).

export const faces = kept<{ photo: string; picture: string }>('faces')

/** The photo of a member, by their id or email, as a picture. Undefined: they have none, or it is not here yet. */
export function useFace(person: string | null | undefined): string | undefined {
  useEffect(() => {
    // The kept picture shows at once, so asking whether it is still the one waits until the app is idle.
    if (person) window.requestIdleCallback?.(() => void import('./faceFiles').then((m) => m.refreshFace(person)))
  }, [person])
  return faces((all) => (person ? all[person]?.picture : undefined))
}
