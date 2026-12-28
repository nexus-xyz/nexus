import { askNexus, MODELS } from '../nexus'
import { EventStream, Refused, type Routes } from '../routes'

const frame = (event: string, data: unknown) => `event: ${event}\ndata: ${JSON.stringify(data)}\n\n`

// The agent API's `POST /agent/ask`, as Gateway forwards it. It is strict as the real one: it wants the stream, a
// question, and a key on the write.
export default {
  'POST /v1/agent/ask': ({ world, body, headers }) => {
    const { message, stream, conversation, surface, model, skill, context, texts } = body as { texts?: boolean; message?: string; stream?: boolean; conversation?: string; surface?: string; model?: string; skill?: string; context?: { kind: string; id: string }[] }
    if (!headers['idempotency-key']) throw new Refused(400, 'invalid_request', 'Send an Idempotency-Key.')
    if (!stream || !message?.trim() || message.length > 8000) throw new Refused(400, 'invalid_request', 'Send a question to stream.')
    // The service asks Gateway for exactly this model: "fast" is a saved setting (PUT /agent/model), not a model.
    if (model && !MODELS.some(({ id }) => id === model)) throw new Refused(400, 'model_not_found', `No model named ${model}.`)
    // A session with Nexus, and not the private question beside a channel.
    if ((surface === 'desktop' || surface === 'web') && conversation) return askNexus(world, conversation, message, { model, skill, context, texts, key: String(headers['idempotency-key']) })
    // Only what was quoted to it: a test can see which messages went.
    const quoted = [...message.matchAll(/"text":"((?:[^"\\]|\\.)*)"/g)].map((found) => found[1])
    const text = `Private answer about ${quoted.length} messages. The last one says: ${quoted.at(-1) ?? 'nothing'}`
    return new EventStream(frame('started', { conversation: 'c_private' }) + frame('text', { delta: text }) + frame('done', { conversation: 'c_private', messages: [{ kind: 'answer', text, model: 'fake-model' }] }))
  },
} satisfies Routes
