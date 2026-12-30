import { MAX_FILE, type BoardMessage } from '@shared/rest/board'

export type Attachment = BoardMessage['attachments'][number]

const types = {
  png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', gif: 'image/gif', webp: 'image/webp',
  mp4: 'video/mp4', m4v: 'video/mp4', mov: 'video/quicktime', webm: 'video/webm',
} as const
type Media = (typeof types)[keyof typeof types]
const known = new Set<string>(Object.values(types))

const mime = (value: string) => {
  const raw = value.split(';')[0]!.trim().toLowerCase()
  if (raw === 'video/x-m4v') return 'video/mp4'
  if (raw === 'image/jpg') return 'image/jpeg'
  return raw === 'application/octet-stream' ? '' : raw
}

/** File names can fill in a missing type. Never use them to override a declared type. */
export function mediaType(file: Attachment): Media | undefined {
  if (!file.id || !Number.isSafeInteger(file.size) || file.size > MAX_FILE || file.size < 0) return
  const extension = /\.([a-z0-9]+)$/i.exec(file.name)?.[1]?.toLowerCase()
  const type = mime(file.type) || (extension && types[extension as keyof typeof types])
  if (type && known.has(type)) return type as Media
}

/** Only raster images and video containers. The browser still has to decode each one. */
function matches(type: Media, data: string) {
  switch (type) {
    case 'image/png': return data.startsWith('\x89PNG\r\n\x1a\n')
    case 'image/jpeg': return data.startsWith('\xff\xd8\xff')
    case 'image/gif': return data.startsWith('GIF89a') || data.startsWith('GIF87a')
    case 'image/webp': return data.startsWith('RIFF') && data.slice(8, 12) === 'WEBP'
    case 'video/webm': return data.startsWith('\x1a\x45\xdf\xa3')
    case 'video/mp4':
    case 'video/quicktime': return data.length >= 12 && data.slice(4, 8) === 'ftyp'
  }
}

export function previewBlob(type: Media, answer: { type: string; data: string }) {
  const actual = mime(answer.type)
  if ((!actual || actual === type) && answer.data.length <= 4 * Math.ceil(MAX_FILE / 3)) {
    const data = atob(answer.data)
    if (data.length <= MAX_FILE && matches(type, data)) {
      return new Blob([Uint8Array.from(data, (char) => char.charCodeAt(0))], { type })
    }
  }
  throw new Error("Can't preview this file.")
}

export function fileSize(size: number) {
  if (size >= 1024 * 1024) return `${(size / (1024 * 1024)).toFixed(1)} MB`
  if (size >= 1024) return `${Math.ceil(size / 1024)} KB`
  return `${size} B`
}
