/* global AudioWorkletProcessor, registerProcessor, sampleRate */
// Runs on the browser's own audio thread: cuts the microphone's sound into pieces of 100 ms, as the speech service takes
// them (src/shared/speech.ts): 16 kHz, one channel, 16-bit. The first message says the numbers.

class Pieces extends AudioWorkletProcessor {
  constructor({ processorOptions: { rate, size, parts } }) {
    super()
    /** Samples of the microphone for each one that goes out. 1, but where the browser cannot give 16 kHz. */
    this.step = sampleRate / rate
    this.size = size
    this.piece = new Int16Array(size)
    this.at = 0
    this.power = 0
    /** The same, for each part of the piece: a picture of the voice needs more than ten a second. */
    this.part = size / parts
    this.partPower = 0
    this.levels = []
    /** The samples that become the next one: their sum, and how many. */
    this.sum = 0
    this.count = 0
    this.over = 0
  }

  process([input]) {
    const channels = input?.length ? input : undefined
    const length = channels?.[0].length ?? 0
    for (let i = 0; i < length; i++) {
      let sample = 0
      for (const channel of channels) sample += channel[i]
      this.sum += sample / channels.length
      this.count++
      this.over++
      if (this.over < this.step) continue
      this.over -= this.step
      this.put(this.sum / this.count)
      this.sum = this.count = 0
    }
    return true
  }

  put(sample) {
    const value = Math.max(-1, Math.min(1, sample))
    this.power += value * value
    this.partPower += value * value
    // Every computer this runs on has the low byte first, as the service wants it.
    this.piece[this.at++] = value < 0 ? value * 0x8000 : value * 0x7fff
    if (this.at % this.part === 0) {
      this.levels.push(Math.sqrt(this.partPower / this.part))
      this.partPower = 0
    }
    if (this.at < this.size) return
    const sound = this.piece.buffer
    this.port.postMessage({ sound, level: Math.sqrt(this.power / this.size), levels: this.levels }, [sound])
    this.piece = new Int16Array(this.size)
    this.levels = []
    this.at = this.power = 0
  }
}

registerProcessor('pieces', Pieces)
