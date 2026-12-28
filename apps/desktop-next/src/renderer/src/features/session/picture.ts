import type { Picture } from '@/models/sessions'

export const source = (one: Picture) => `data:${one.type};base64,${one.data}`
/** Only what is known to be a picture is called one. */
export const named = (one: Picture, at: number) => one.name || `${one.type.startsWith('image/') ? 'Picture' : 'File'} ${at + 1}`
