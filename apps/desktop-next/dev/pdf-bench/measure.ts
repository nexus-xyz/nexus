export function footprintMB(text: string) {
  const match = /Footprint:\s*([\d.]+)\s*(KB|MB|GB)/i.exec(text)
  if (!match) return null
  const unit = match[2]!.toUpperCase()
  return Number(match[1]) * (unit === 'GB' ? 1024 : unit === 'KB' ? 1 / 1024 : 1)
}

export function overlap(start: number, end: number, from: number, to: number) {
  return Math.max(0, Math.min(end, to) - Math.max(start, from))
}
