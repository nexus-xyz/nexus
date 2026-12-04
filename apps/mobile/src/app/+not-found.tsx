import { Redirect } from "expo-router";

/**
 * A link to no screen opens the app's start, not Expo Router's "Unmatched Route" page, whose Sitemap lists every
 * screen file (App Review 5.6). `app.json` turns the Sitemap itself off.
 */
export default function NotFound() {
  return <Redirect href="/" />;
}
