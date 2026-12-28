import { createRoot } from 'react-dom/client'
import { idle } from '@/models/registry'
import { readLikely } from '@/models/sessions/readLikely'
import { Markdown } from '@/ui/Markdown'

// Code that runs for the first time takes three times as long as later: the first session of the day would pay for all
// of it. So while the app is idle, answers with what most of them have are drawn where nobody sees them.

const ANSWERS = [
  'The tests pass now. The cause was a **wrong address** in `src/config.ts:12`, and [the log](https://example.com/log) says the same.',
  '## What changed\n\n- The first step reads the file once\n- The second one keeps what it `read`\n\n1. Run it again\n2. Look at the *numbers*',
  'Three files are left.\n\n| File | Lines |\n| --- | --- |\n| `a.ts` | 12 |\n| `b.ts` | 40 |\n\nI go on with the first one.',
]
/** Each a little later than the one before, so that a key or a click between two of them never waits for all. */
const TIMES = 4

export async function warm() {
  // Loaded with this, after the first draw, which does not wait for it.
  readLikely()
  const root = createRoot(document.createElement('div'))
  for (let n = 0; n < TIMES * ANSWERS.length; n++) {
    await idle()
    root.render(<Markdown key={n} text={ANSWERS[n % ANSWERS.length]!} />)
  }
  await idle()
  root.unmount()
}
