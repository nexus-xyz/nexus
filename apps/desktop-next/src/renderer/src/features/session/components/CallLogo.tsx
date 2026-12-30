import { Suspense } from 'react'
import { AppWindow, Bot, Brain, Clock, FilePen, FileText, Globe, ListChecks, type LucideIcon, MessageCircleQuestion, MessagesSquare, Search, SquareTerminal, Wrench } from 'lucide-react'
import { part } from '@/models/registry'
import type { Picture } from '@/lib/toolWords'
import { Icon } from '@/ui'

const Logo = part(() => import('./ServiceLogo').then((m) => m.ToolLogo))

/** The logo of the service that a call goes to, before its words. It loads late, so its place is there from the start. */
export const CallLogo = ({ service }: { service: string }) => (
  <span aria-hidden className="flex size-4 shrink-0 items-center justify-center">
    <Suspense>
      <Logo service={service} />
    </Suspense>
  </span>
)

const PICTURES: Record<Picture | 'thought', LucideIcon> = {
  command: SquareTerminal, setup: SquareTerminal, read: FileText, edit: FilePen, write: FilePen, search: Search, find: Search, web: Globe, todo: ListChecks, plan: ListChecks,
  question: MessageCircleQuestion, agent: Bot, mcp: Wrench, other: Wrench, thought: Brain, sessions: MessagesSquare, schedule: Clock, memory: Brain, browser: Globe, page: FileText, app: AppWindow,
}
/** What stands before a call: the logo of its service (`@Linear`), or the picture of its kind of work. */
export const CallPicture = ({ of, size = 15 }: { of: string; size?: number }) => (of.startsWith('@') ? <CallLogo service={of.slice(1)} /> : <span aria-hidden className="flex size-4 shrink-0 items-center justify-center"><Icon icon={PICTURES[of as Picture] ?? Wrench} size={size} className="text-icon" /></span>)
