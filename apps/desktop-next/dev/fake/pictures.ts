// A real engine keeps a sent picture on the message's own event. The engine's fake takes the upload and drops it, so
// this puts it back on what the hub passes on.

interface Picture {
  mediaType: string
  data: string
  name?: string
}

export class Pictures {
  /** The chunks of each upload that runs, by the upload's id. */
  readonly #chunks = new Map<string, Buffer[]>()
  readonly #uploaded = new Map<string, Picture>()
  /** The pictures of each message, by its words. */
  readonly #sent = new Map<string, Picture[]>()

  /** A call on its way to the server. An upload's answer names it, so it comes back to `answered`. */
  asked(call: string, args: Record<string, unknown>): ((ok: unknown) => void) | undefined {
    const attachments = args.attachments as string[] | undefined
    const pictures = attachments?.flatMap((id) => this.#uploaded.get(id) ?? [])
    if (pictures?.length && (call === 'sendSessionMessage' || call === 'createSession')) this.#sent.set(String(args.text), pictures)
    const type = String(args.mediaType)
    if (call !== 'uploadAttachment' || !type.startsWith('image/')) return
    const upload = String(args.upload)
    const chunks = [...(this.#chunks.get(upload) ?? []), Buffer.from(String(args.data), 'base64')]
    this.#chunks.set(upload, chunks)
    if (!args.done) return
    return (ok) => {
      const { attachment } = ok as { attachment?: string }
      if (attachment) this.#uploaded.set(attachment, { mediaType: type, data: Buffer.concat(chunks).toString('base64'), name: String(args.name) })
      this.#chunks.delete(upload)
    }
  }

  /** A frame of the server, with each sent message's pictures on its event. */
  onto(frame: string): string {
    if (this.#sent.size === 0 || !frame.includes('"user"')) return frame
    return JSON.stringify(
      JSON.parse(frame, (_key, value: unknown) => {
        const event = value as { kind?: string; text?: string; images?: unknown[] } | null
        const pictures = event && typeof event === 'object' && event.kind === 'user' && !event.images?.length ? this.#sent.get(String(event.text)) : undefined
        return pictures ? { ...event, images: pictures } : value
      }),
    )
  }
}
