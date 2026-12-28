import { type ComponentProps, createElement } from 'react'
import { loadPart, part } from '@/models/registry'
import { Comes } from '@/ui'
import type { NeedsAccount as Card } from './NeedsAccount'

type Props = ComponentProps<typeof Card>
// Only somebody without an account sees it, so it comes after the first load. The view around it stays meanwhile,
// and a box that opens with it waits for it.
const Later = part<Props>(() => import('./NeedsAccount').then((m) => m.NeedsAccount))
export const NeedsAccount = Object.assign((props: Props) => createElement(Comes, null, createElement(Later, props)), { load: () => loadPart(Later) })
