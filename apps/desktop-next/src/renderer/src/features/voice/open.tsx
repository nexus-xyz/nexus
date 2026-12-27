import { QueryClientProvider } from '@tanstack/react-query'
import { createRoot } from 'react-dom/client'
import { queryClient } from '@/services/query'
import { CallScreen } from './Pane'
import { start } from './run'
import type { Place } from './state'

// A call outlives the view it began in, so it is drawn beside the app and not in it. The first call makes the place.

let drawn = false

export function open(place: Place) {
  if (!drawn) {
    drawn = true
    const at = document.body.appendChild(document.createElement('div'))
    at.dataset.voice = ''
    createRoot(at).render(
      <QueryClientProvider client={queryClient}>
        <CallScreen />
      </QueryClientProvider>,
    )
  }
  start(place)
}
