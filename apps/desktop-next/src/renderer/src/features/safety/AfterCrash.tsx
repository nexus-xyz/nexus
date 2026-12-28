import { useEffect } from 'react'
import { reportSeen } from '@/models/errors'
import { useErrorReports } from '@/models/errors/choice'
import type { CrashSeen } from '@shared/contract'
import { CrashReport } from './CrashReport'

/** With error reports on the crash is sent, else the person decides. */
export function AfterCrash({ crash, onClose }: { crash: CrashSeen; onClose(): void }) {
  const { on } = useErrorReports()
  const sends = on && crash.seen
  useEffect(() => {
    if (!sends) return
    reportSeen([sends])
    onClose()
    // Closing takes this away with it.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sends])
  return on !== undefined && !sends && <CrashReport crash={crash} onClose={onClose} />
}
