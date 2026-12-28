/**
 * Bots' build switch, off by default. A build turns it on with `EXPO_PUBLIC_NEXUS_BOTS=on` (Metro inlines the value at
 * bundle time); off, `scripts/route-blocklist.js` leaves the bot screens out of the bundle. On, bots still show only
 * for a sign-in whose Gateway serves them (`features.bots`), as the desktop's `NEXUS_UI_BOTS` does.
 */
export const botsBuildOn = (value: string | undefined): boolean => value?.trim().toLowerCase() === "on";

export const BOTS = botsBuildOn(process.env.EXPO_PUBLIC_NEXUS_BOTS);
