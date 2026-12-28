import { AllowDevice } from '@/features/plans'
import { Pill } from '@/ui'

/** The session runs on a plan that this device may not use yet. */
export function AllowPlan() {
  return (
    <AllowDevice>
      {({ label }, button) => (
        <Pill role="status">
          <span className="min-w-0 flex-1 text-pretty">
            <span className="text-foreground">{label}</span> to continue this session. It runs on your plan.
          </span>
          {button}
        </Pill>
      )}
    </AllowDevice>
  )
}
