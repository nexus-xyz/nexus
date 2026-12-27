// What of a recording of the app's speed goes to the file (./recording.ts). What Chromium tells has the addresses of pages, the
// folders of this computer and more. So nothing is taken out here: only what is on these lists goes in. That is when each
// piece of work began, how long it took, and the names of functions in our own code.

interface Traced {
  name?: unknown
  cat?: unknown
  ph?: unknown
  id?: unknown
  args?: unknown
  [key: string]: unknown
}
type Fields = Record<string, unknown>

const fields = (value: unknown): Fields => (typeof value === 'object' && value !== null && !Array.isArray(value) ? (value as Fields) : {})
/** As Chromium and Electron name their work, such as `ThreadControllerImpl::RunTask`. No address and no path fits. */
const word = (value: unknown) => (typeof value === 'string' && /^[\w:.,()<>~*&= -]{1,120}$/.test(value) && !/:\/\/|\.\./.test(value) ? value : undefined)
const TIMES = ['ts', 'dur', 'tts', 'tdur', 'pid', 'tid'] as const
/** Numbers that say how much work it was. */
const COUNTS = ['elementCount', 'dirtyObjects', 'totalObjects', 'partialLayout', 'usedHeapSizeBefore', 'usedHeapSizeAfter'] as const

const numbers = (value: unknown) => (Array.isArray(value) ? value.filter((one) => typeof one === 'number') : undefined)

/** Where a function is: the file's own name, for our own files alone. A website in the Browser has functions too. */
export function placeOf(url: unknown, own: readonly string[]): string | undefined {
  if (typeof url !== 'string' || !own.some((from) => url.startsWith(from))) return undefined
  return word(url.replace(/[?#].*$/, '').split(/[/\\]/).at(-1))
}

function chunk(data: Fields, own: readonly string[]): Fields {
  const { nodes, samples } = fields(data.cpuProfile)
  return {
    timeDeltas: numbers(data.timeDeltas),
    cpuProfile: {
      samples: numbers(samples),
      nodes:
        Array.isArray(nodes)
          ? nodes.map((node) => {
              const { id, parent, callFrame } = fields(node)
              const { functionName, url, lineNumber, columnNumber } = fields(callFrame)
              const place = placeOf(url, own)
              // "(garbage collector)" and the like have no file.
              const known = place !== undefined || (typeof functionName === 'string' && /^\([a-z ]+\)$/.test(functionName))
              return { id: Number(id), ...(typeof parent === 'number' && { parent }), callFrame: { functionName: known ? (word(functionName) ?? '') : 'elsewhere', url: place ?? '', scriptId: 0, ...(place && { lineNumber: Number(lineNumber), columnNumber: Number(columnNumber) }) } }
            })
          : undefined,
    },
  }
}

/** One event as it goes to the file. Undefined: it says nothing that is on the lists. `own`: how the addresses of our own files begin. */
export function cleaned(event: Traced, own: readonly string[]): Fields | undefined {
  const name = word(event.name)
  const ph = word(event.ph)
  if (!name || !ph) return undefined
  const args = fields(event.args)
  const data = fields(args.data)
  const kept: Fields = {}
  if (ph === 'M') {
    // The names of processes and threads.
    if (name !== 'process_name' && name !== 'thread_name') return undefined
    kept.name = word(args.name)
  } else if (name === 'Profile') kept.data = { startTime: Number(data.startTime) }
  else if (name === 'ProfileChunk') kept.data = chunk(data, own)
  else {
    kept.src_func = word(args.src_func)
    for (const from of [args, data, fields(args.beginData)]) for (const key of COUNTS) if (typeof from[key] === 'number' || typeof from[key] === 'boolean') kept[key] = from[key]
  }
  return { name, ph, cat: word(event.cat), ...(event.id !== undefined && { id: word(event.id) }), ...Object.fromEntries(TIMES.flatMap((key) => (typeof event[key] === 'number' ? [[key, event[key]]] : []))), args: kept }
}
