import { Component, type ReactNode } from 'react'
import { addressBar } from '@/services/address'
import { Button, EmptyState } from '@/ui'

/** The last stop for an error outside every view. The sessions run elsewhere, so a fresh page brings everything back. */
export class Broken extends Component<{ children: ReactNode }, { error?: Error }> {
  override state: { error?: Error } = {}
  static getDerivedStateFromError(error: Error) {
    return { error }
  }
  override render() {
    const { error } = this.state
    if (!error) return this.props.children
    return (
      <main role="alert" className="drag flex h-full flex-col bg-background">
        <EmptyState
          className="no-drag flex-1"
          title="Nexus stopped working in this window"
          description={`Your sessions are safe and keep running. ${error.message}`}
          action={
            <div className="flex gap-2">
              <Button
                onClick={() => {
                  // The view that was open may be what breaks it.
                  addressBar.say('/', 'same')
                  location.reload()
                }}
              >
                Open an empty window
              </Button>
              <Button variant="primary" onClick={() => location.reload()}>
                Reload
              </Button>
            </div>
          }
        />
      </main>
    )
  }
}
