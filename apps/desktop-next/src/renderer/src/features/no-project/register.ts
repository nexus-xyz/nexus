import { toolsOnlyWhere } from '@/models/registry'
import { hasMachine, knownSession } from '@/models/sessions'

// The server's own kind for a session with no project in the cloud (`kind: 'chat'`) has no folder and no computer, so
// none of the side pane's tools. Nor does the engine show those of a session on an agent of the person's own.
toolsOnlyWhere((session) => hasMachine(session) && !knownSession(session)?.row.customAgent)
