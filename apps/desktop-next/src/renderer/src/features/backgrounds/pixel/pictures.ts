import { kept } from '@/models/kept'

/**
 * The pictures of the person's own scenes that this device holds, by the hash in their reference: the PNG in base64,
 * and `sent` once Gateway has it. A scene is drawn from here first, and published from here (the app uploads what
 * Gateway doesn't have yet).
 */
export const scenePictures = kept<{ png: string; sent?: boolean }>('scene-pictures', { stays: true })
