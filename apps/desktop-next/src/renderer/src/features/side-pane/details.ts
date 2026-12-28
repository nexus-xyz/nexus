import { openTool, toolShown } from '@/models/pane'
import { scopedStore } from '@/models/scope'
import { tools } from '@/models/registry'

/** Sessions whose side pane shows its connection details in place of the tools. */
export const useDetails = scopedStore<Record<string, boolean | undefined>>(() => ({}))
export const hideConnection = (session: string) => useDetails.setState({ [session]: false })

/** "/status" and the title menu: the pane, opened on who the session runs as. */
export function showConnection(session: string) {
  const first = tools.all().find(({ when }) => when?.(session) !== false)
  if (!toolShown(session) && first) openTool(session, first.id)
  useDetails.setState({ [session]: true })
}
