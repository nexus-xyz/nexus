import { Cpu } from 'lucide-react'
import { defineCommand } from '@/models/registry'
import { setOpen, usePicker } from './active'

const active = () => usePicker.getState().active
const when = () => !!active()
const more = { icon: Cpu, group: 'Session', when }

defineCommand({ id: 'model.pick', label: 'Choose a model', keys: 'Mod+/', ...more, run: () => setOpen(!usePicker.getState().open) })
defineCommand({ id: 'model.next', label: 'Next model', keys: 'Mod+Shift+M', ...more, run: () => active()?.nextModel() })
defineCommand({ id: 'model.next-effort', label: 'Next effort', keys: 'Mod+Shift+E', ...more, run: () => active()?.nextEffort() })
defineCommand({ id: 'model.next-mode', label: 'Next permission mode', words: 'auto-approve auto mode ask first edit files plan only', keys: 'Alt+Shift+A', ...more, run: () => active()?.nextMode() })
