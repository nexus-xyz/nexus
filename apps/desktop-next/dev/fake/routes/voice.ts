import { Refused, type Routes } from '../routes'
import { SPEECH_TOKEN, speechOf, spoken } from '../speech'

export default {
  // The address is made in the server, which knows its own.
  'POST /v1/chat/voice-token': ({ world, headers }) => {
    if (speechOf(world).none) throw new Refused(503, 'not_configured', 'No speech service here.')
    if (speechOf(world).spent) throw new Refused(429, 'voice_time_used_up', 'The speech time is used up.')
    return { url: `ws://${String(headers.host)}/speech?sample_rate=16000&encoding=pcm_s16le&format_turns=true&token=${SPEECH_TOKEN}&world=${encodeURIComponent(String(headers['x-fake-world']))}` }
  },
  'POST /v1/chat/voice-speech': ({ world, body }) => {
    const speech = speechOf(world)
    if (speech.mute) throw new Refused(503, 'not_configured', 'No voice here.')
    const { text } = body as { text: string }
    speech.said.push(text)
    return spoken(text)
  },
  'GET /test/speech': ({ world }) => speechOf(world),
  'POST /test/speech': ({ world, body }) => Object.assign(speechOf(world), body),
} satisfies Routes
