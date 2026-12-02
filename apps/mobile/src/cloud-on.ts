/**
 * Whether this build has cloud sessions: `EXPO_PUBLIC_NEXUS_CLOUD_SESSIONS=on`. Off, the app reads no cloud session,
 * lists none and starts none, and a link or a push to a cloud session opens the Inbox (App Review 5.6: a store build
 * has no feature that only a link or the server reaches). Store builds leave it off until cloud sessions ship on the
 * phone for everyone.
 */
export const CLOUD_ON = process.env.EXPO_PUBLIC_NEXUS_CLOUD_SESSIONS === "on";
