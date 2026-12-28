import { AudioLines } from 'lucide-react'
import { memo } from 'react'
import { defineCommand, defineSlot } from '@/models/registry'
import { Talk } from './Talk'
import { useVoice } from './state'

defineSlot({ id: 'voice', slot: 'composer.tools', order: 20, component: memo(Talk) })
const button = () => document.querySelector<HTMLElement>('[data-view]:not([inert]) [aria-label="Talk to Nexus"]:not(:disabled)')
defineCommand({ id: 'voice.start', label: 'Talk to Nexus', icon: AudioLines, group: 'Session', when: () => !useVoice.getState().place && button() !== null, run: () => button()?.click() })
