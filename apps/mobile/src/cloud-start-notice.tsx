import type { CoreClient } from "@nexus/kit";
import { useSyncExternalStore } from "react";
import { StyleSheet, Text } from "react-native";
import { cloudStartFiles } from "./cloud-start-files";
import { Row } from "./list";
import { font, text, useTheme } from "./theme";

const noDelivery = () => undefined;
const noSubscription = () => () => undefined;

/** The files a person added to cloud session `id`'s start. `pending`: they are on their way, so a message waits. */
export function useCloudStartFiles(core: CoreClient, id: string) {
  const start = cloudStartFiles(core, id);
  const snapshot = start?.snapshot ?? noDelivery;
  const delivery = useSyncExternalStore(start?.subscribe ?? noSubscription, snapshot, snapshot);
  return { delivery, pending: delivery?.kind === "waiting" || delivery?.kind === "sending", retry: start?.retry };
}

/** Says where the start's files are, and offers Retry when they did not reach the session. */
export function CloudStartNotice({ files: { delivery, retry }, disabled = false }: { files: ReturnType<typeof useCloudStartFiles>; disabled?: boolean }) {
  const theme = useTheme();
  const note = delivery?.kind === "waiting" ? "Your files go in once the machine is up."
    : delivery?.kind === "sending" ? "Sending your files…"
    : delivery?.kind === "failed" ? delivery.message : undefined;
  if (!note) return null;
  const failed = delivery?.kind === "failed";
  return <>
    <Text style={[styles.note, { color: failed ? theme.danger : theme.muted }]} accessibilityLiveRegion="polite">{note}</Text>
    {failed ? <Row label="Retry sending files" disabled={disabled} onPress={retry} /> : null}
  </>;
}

const styles = StyleSheet.create({
  note: { ...text.caption, fontFamily: font.regular, textAlign: "center", paddingHorizontal: 24 },
});
