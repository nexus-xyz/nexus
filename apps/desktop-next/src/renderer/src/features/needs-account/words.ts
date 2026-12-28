import { AudioLines, Cloud, Coins, FileText, KeyRound, type LucideIcon, MessageCircle, UserRound } from 'lucide-react'
import type { Need } from '@/models/need'

/** What an account gives, in the place where somebody without one reached for it. */
export const NEEDS: Record<Need, { icon: LucideIcon; title: string; body: string }> = {
  account: { icon: UserRound, title: 'You use Nexus without an account', body: 'Your sessions and projects are on this computer, and they stay here. An account adds cloud machines, Nexus credits, and channels with your team.' },
  cloud: { icon: Cloud, title: 'Sign up to use cloud', body: 'Your session runs on its own cloud machine and keeps going when you close your laptop.' },
  models: { icon: Coins, title: 'Sign up to use Nexus credits', body: 'Use models from every provider with one balance and no other subscription.' },
  channels: { icon: MessageCircle, title: 'Sign up to use channels', body: 'Chat with your team and ask Nexus in the same place.' },
  artifacts: { icon: FileText, title: 'Sign up to keep artifacts', body: 'Open pages, documents and images from your sessions anywhere, and share them.' },
  voice: { icon: AudioLines, title: 'Sign up to dictate', body: 'Speak, and your words appear in the message box.' },
  setting: { icon: KeyRound, title: 'This needs a Nexus account', body: 'Sessions on this computer work without one.' },
}
