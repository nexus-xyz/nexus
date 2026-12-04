/**
 * Whether this build has cloud sessions: `EXPO_PUBLIC_NEXUS_CLOUD_SESSIONS=on`. Store builds set it for everyone
 * (`.github/workflows/mobile-release.yml`), and the App Review notes in the README show the reviewer where to find them.
 * The switch stays as a kill switch for a store build, and for a local build without them. Off, the app reads no cloud
 * session, lists none and starts none, and a link or a push to a cloud session opens the Inbox (App Review 5.6: a store
 * build has no feature that only a link or the server reaches).
 */
export const CLOUD_ON = process.env.EXPO_PUBLIC_NEXUS_CLOUD_SESSIONS === "on";
