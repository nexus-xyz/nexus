import { Platform } from "react-native";
import { isSignInReturn } from "@/app-sign-in";

/**
 * Links the system hands the app, before the router sees them. The authentication session handles sign-in returns
 * so the app stays on the current screen.
 */
export function redirectSystemPath({ path }: { path: string; initial: boolean }) {
  if (isSignInReturn(path)) return null;
  if (Platform.OS === "android" && /^[a-z][a-z0-9+.-]*:\/\/expo-sharing\/?(?:[?#]|$)/i.test(path)) {
    return `/incoming-share?share=${Date.now()}`;
  }
  // A computer's pairing link only opens the app: the phone does not connect to computers. Its secret stays out of
  // navigation state.
  if (/^(?:(?:nexus|xyz\.nexus\.app):\/\/connect|exps?:\/\/[^/?#]+\/(?:[^?#]*\/)?connect|\/?connect)\/?#invite=/i.test(path)) return "/";
  return path;
}
