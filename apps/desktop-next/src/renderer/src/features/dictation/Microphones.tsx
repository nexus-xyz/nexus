import { Headphones, Laptop, Mic, MicOff, SlidersHorizontal, Usb } from 'lucide-react'
import { useEffect, useState } from 'react'
import { microphones, onMicrophones } from '@/models/ears'
import { type Device, keepSeen, seenBefore, useMicrophone } from '@/models/microphone'
import { platform } from '@/services/platform'
import { Icon, type IconType, MenuCheckItem, MenuContent, MenuItem, MenuLabel, MenuSeparator } from '@/ui'
import { choose, openSettings } from './run'

type List = Awaited<ReturnType<typeof microphones>>

/** What was found last. A Mac takes most of a second for the first list, and a menu that opens without it grows. */
let known: List | undefined
const look = () =>
  microphones().then(
    (found) => {
      if (found.list.length !== known?.list.length) keepSeen(found.list.length)
      return (known = found)
    },
    (): List => ({ list: [] }),
  )
let ahead = false
/** Read once while the app is idle, and again when one is connected or taken away. To list them asks the person nothing and
 *  turns no microphone on (`list` in src/main/microphone.ts). */
export function lookAhead() {
  if (ahead) return
  ahead = true
  void look()
  onMicrophones(() => void look())
}
/** A press gets its menu within this time, in ms, whatever the system does. */
const AT_ONCE = 100

/** What kind of microphone it is, by its name: the system says no more of it. */
export function iconOf(name: string): IconType {
  if (/airpods|headset|headphone|hands-free|bluetooth|buds/i.test(name)) return Headphones
  if (/usb|wave:|yeti|rode|shure|blue /i.test(name)) return Usb
  return /built-in|macbook|internal|array|realtek/i.test(name) ? Laptop : Mic
}

const mark = (icon: IconType) => <Icon icon={icon} size={15} />
/** The system or the browser does not always say which one it uses. The row keeps its second line. */
const UNKNOWN = () => (platform().has.desktop ? 'Set in your system' : 'Set in your browser')
/** As high as the row that waits for the list, so the menu keeps its size when this takes its place. */
const Quiet = ({ children }: { children: string }) => <div className="flex h-7 shrink-0 items-center px-2 text-xs text-faint">{children}</div>

/** The list of the button beside the microphone: the system's own choice, each microphone, and the sound settings. */
export function Microphones() {
  const chosen = useMicrophone((s) => s.chosen)
  const [found, setFound] = useState(known)
  const [slow, setSlow] = useState(false)
  useEffect(() => {
    const timer = setTimeout(() => setSlow(true), AT_ONCE)
    return () => clearTimeout(timer)
  }, [])
  useEffect(() => {
    let here = true
    const read = () => void look().then((list) => here && setFound(list))
    read()
    const stop = onMicrophones(read)
    return () => {
      here = false
      stop()
    }
  }, [])
  // Not here yet: the room of those that were there last time.
  const [rows] = useState(seenBefore)
  // Its id can change with the app's data, and its name stays.
  const picked = chosen && (found?.list.find(({ id }) => id === chosen.id) ?? found?.list.find(({ name }) => name === chosen.name))
  const row = (one: Device) => (
    <MenuCheckItem key={one.id} mark={mark(iconOf(one.name))} checked={one === picked} onSelect={() => choose(one)}>
      {one.name}
    </MenuCheckItem>
  )
  return (
    <MenuContent side="top" align="end" className="w-66">
      <MenuLabel>Microphone</MenuLabel>
      <MenuCheckItem mark={mark(Mic)} detail={found ? found.usual || UNKNOWN() : '…'} checked={!chosen} onSelect={() => choose(undefined)}>
        System default
      </MenuCheckItem>
      {!found && (slow ? Array.from({ length: Math.max(rows, 1) }, (_, at) => <div key={at} className="flex h-7 shrink-0 items-center px-2 text-xs text-faint">{at === 0 && 'Looking for microphones…'}</div>) : <i data-coming hidden />)}
      {found?.list.map(row)}
      {found && chosen && !picked && (
        <MenuCheckItem mark={mark(MicOff)} detail="Not connected" checked onSelect={() => choose(chosen)}>
          {chosen.name}
        </MenuCheckItem>
      )}
      {found?.list.length === 0 && <Quiet>{platform().has.desktop ? 'No other microphones found.' : 'Start dictating to see the others.'}</Quiet>}
      {platform().has.desktop && (
        <>
          <MenuSeparator />
          <MenuItem icon={SlidersHorizontal} onSelect={() => void openSettings('sound')}>
            Sound settings…
          </MenuItem>
        </>
      )}
    </MenuContent>
  )
}
