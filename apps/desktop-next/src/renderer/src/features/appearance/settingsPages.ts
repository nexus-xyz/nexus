import { defineSettingsSection, part } from '@/models/registry'

const APPEARANCE = [
  { anchor: 'colours', label: 'Color themes', words: 'import preview publish' },
  { anchor: 'work-mode', label: 'Work mode', words: 'layout preset research chat review focus hide tools workspace' },
  { anchor: 'agent-logos', label: 'Agent logos', words: 'marks icons', minor: true },
  { anchor: 'theme', label: 'Theme', words: 'dark mode light mode night black white system colors colours' },
  { anchor: 'transparency', label: 'Transparency', words: 'opaque solid frost glass blur see-through translucent window background' },
  { anchor: 'text-size', label: 'Text size', words: 'zoom font size larger bigger smaller scale' },
  { anchor: 'motion', label: 'Reduce motion', words: 'animations effects accessibility disable' },
  { anchor: 'sounds', label: 'Sounds', words: 'sound audio silent noise effects send reply channels direct messages dm mentions' },
  { anchor: 'pin-prompt', label: 'Pin the prompt while scrolling', words: 'sticky my message stays on top' },
  { anchor: 'team', label: 'Show team in sidebar', words: 'online teammates' },
  { anchor: 'replies', label: 'Reply streaming', words: 'show replies word paragraph' },
  { anchor: 'width', label: 'Conversation width', words: 'wide narrow full width column characters line length' },
  { anchor: 'default-interface', label: 'Default interface', words: 'restore reset safe mode layout background theme colors broken' },
]
defineSettingsSection({ id: 'appearance', label: 'Appearance', row: 'appearance', order: 10, words: 'preferences look display', rows: APPEARANCE, component: part(() => import('./Appearance').then((m) => m.Appearance)) })
