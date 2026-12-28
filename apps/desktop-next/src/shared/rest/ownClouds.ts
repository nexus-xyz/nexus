import { defineLater } from './api'

// The clouds of its own that an organization can run its cloud sessions on: boat.dev and Daytona. Each one bills the
// organization itself. Only those who may change the organization's settings reach these calls.

export interface BoatCloud {
  /** Null: not connected. */
  connection: { orgName: string } | null
  /** Connected, but boat.dev no longer takes the connection. */
  broken: boolean
}

export interface DaytonaCloud {
  connected: boolean
  image: string
  region: string
}

export interface DaytonaConnect {
  apiKey: string
  image: string
  region?: string
}

declare module './api' {
  interface RestApi {
    /** Null: this Gateway has no boat.dev, or the person may not see it. */
    'ownClouds.boat': { params: void; result: BoatCloud | null }
    /** The address at boat.dev where the person approves the connection. */
    'ownClouds.connectBoat': { params: void; result: { url: string } }
    'ownClouds.disconnectBoat': { params: void; result: void }
    /** Null: this Gateway has no Daytona, or the person may not see it. */
    'ownClouds.daytona': { params: void; result: DaytonaCloud | null }
    'ownClouds.connectDaytona': { params: DaytonaConnect; result: DaytonaCloud }
    'ownClouds.disconnectDaytona': { params: void; result: void }
  }
}

export default defineLater<'ownClouds'>(
  { 'ownClouds.boat': true, 'ownClouds.connectBoat': true, 'ownClouds.disconnectBoat': true, 'ownClouds.daytona': true, 'ownClouds.connectDaytona': true, 'ownClouds.disconnectDaytona': true },
  // Only the Cloud machines page needs these, and only for those who may change the organization's settings.
  async () => (await import('./ownClouds/calls')).default,
)
