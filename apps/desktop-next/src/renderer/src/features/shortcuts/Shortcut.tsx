import { useEffect, useState } from 'react'
import { Row } from '@/features/settings'
import { refusal } from './refusals'
import { takenBy } from './taken'
import { plain, useDesktop } from '@/models/desktop'
import { keyCaps, keysLabel, keysOfGlobal, modifierNames } from '@/models/keys'
import { call, platform } from '@/services/platform'
import { Button, Keys } from '@/ui'
import { globalKeys } from './globalKeys'

const USUAL = 'Alt+Space'

/** The shortcut that opens Ask Nexus from every app. */
export function Shortcut({ value, problem }: { value: string | null; problem: string | null }) {
  const [recording, setRecording] = useState(false)
  const [error, setError] = useState<string>()

  const stop = () => {
    setError(undefined)
    setRecording(false)
  }
  const save = async (shortcut: string | null) => {
    try {
      useDesktop.setState({ state: await call('app.desktop.setPrefs', { shortcut }) })
      setError(undefined)
    } catch (refused) {
      setError(plain(refused).message)
    }
  }

  useEffect(() => {
    if (!recording) return
    // The old keys would open the panel, and never arrive here.
    void call('app.desktop.recordShortcut', { on: true })
    const press = (event: KeyboardEvent) => {
      event.preventDefault()
      event.stopPropagation()
      if (event.repeat || ['Shift', 'Control', 'Alt', 'Meta'].includes(event.key)) return
      if (event.key === 'Escape') return stop()
      const keys = globalKeys(event, platform().os === 'mac')
      if (!keys) return setError(`Press ${modifierNames()} together with another key.`)
      // It would take these keys from the app itself, or from every text box.
      const own = keysOfGlobal(keys).replace(/Space$/, ' ')
      const taken = takenBy(own)
      const why = refusal(own) ?? (taken && `“${taken}” already uses this shortcut.`)
      if (why) return setError(why)
      setRecording(false)
      void save(keys)
    }
    window.addEventListener('keydown', press, true)
    window.addEventListener('blur', stop)
    return () => {
      window.removeEventListener('keydown', press, true)
      window.removeEventListener('blur', stop)
      void call('app.desktop.recordShortcut', { on: false })
    }
  }, [recording])

  const wrong = error ?? (recording ? null : problem)
  return (
    <Row
      anchor="shortcut"
      label="Global shortcut"
      hint={wrong ? <span role="alert" className="text-destructive">{wrong}</span> : recording ? 'Press the new shortcut, or Esc to cancel.' : 'Opens a small Ask Nexus window on top of any app.'}
    >
      {value !== null && !recording && (
        <Button size="sm" variant="ghost" onClick={() => void save(null)}>
          Turn off
        </Button>
      )}
      {value !== USUAL && !recording && (
        <Button size="sm" variant="ghost" onClick={() => void save(USUAL)}>
          {value === null ? 'Turn on' : 'Reset'}
        </Button>
      )}
      <Button
        size="sm"
        variant={recording || value === null ? 'secondary' : 'ghost'}
        className="-mr-1.5 px-1.5!"
        aria-label={`Change the shortcut of Ask Nexus, ${recording ? 'press keys' : value ? keysLabel(keysOfGlobal(value)) : 'off'}`}
        onClick={() => {
          setError(undefined)
          setRecording(true)
        }}
        onBlur={() => recording && stop()}
      >
        {recording ? 'Press keys…' : value ? <Keys caps={keyCaps(keysOfGlobal(value))} /> : 'Off'}
      </Button>
    </Row>
  )
}
