import * as SecureStore from "expo-secure-store";
import { DEVELOPMENT_NAMESPACE } from "./development";

/**
 * What an earlier build kept in the Keychain or the Android Keystore to read and control sessions on a computer: this
 * phone's device key, and the person's Remote control answers. Nothing reads them now; signing out removes them.
 */
const OLD_KEYS = ["nexus.device-key.v1", "nexus.remote-control-consent.v2", "nexus.remote-control-consent.v1"].map((key) => key + DEVELOPMENT_NAMESPACE);
const STORE = { keychainAccessible: SecureStore.AFTER_FIRST_UNLOCK_THIS_DEVICE_ONLY };

/** Removes them. Never rejects: a sign-out does not wait on, or show, a Keychain that refuses. */
export async function forgetOldSessionKeys(): Promise<void> {
  await Promise.all(OLD_KEYS.map(async (key) => SecureStore.deleteItemAsync(key, STORE).catch(() => undefined)));
}
