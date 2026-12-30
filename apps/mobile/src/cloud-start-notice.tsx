import type { CoreClient } from "@nexus/kit";
import { useEffect, useSyncExternalStore } from "react";
import { StyleSheet, Text, View } from "react-native";
import { cloudStartFiles, startFilesLost } from "./cloud-start-files";
import { lostFilesText, useStartRecord, useStartRecords } from "./cloud-start-record";
import { Row } from "./list";
import { font, text, useTheme } from "./theme";

const noDelivery = () => undefined;
const noSubscription = () => () => undefined;

/**
 * The files a person added to cloud session `id`'s start. `pending`: they are on their way, so a message waits. `lost`:
 * nothing sends them any more. `attached`: the person added files again, so that notice goes away.
 */
export function useCloudStartFiles(core: CoreClient, id: string, attached = false) {
  const start = cloudStartFiles(core, id);
  const snapshot = start?.snapshot ?? noDelivery;
  const delivery = useSyncExternalStore(start?.subscribe ?? noSubscription, snapshot, snapshot);
  const records = useStartRecords();
  const record = useStartRecord(records, id);
  const lost = record && startFilesLost(core, id) ? record : undefined;
  useEffect(() => { if (attached && lost) records.remove(id); }, [attached, lost, records, id]);
  return { lost, forget: () => records.remove(id), delivery, pending: delivery?.kind === "waiting" || delivery?.kind === "sending", retry: start?.retry };
}

/**
 * Says where the start's files are, and offers Retry when they did not reach the session. After the app closed there is
 * nothing left to retry: it names the files, and `onAttach` lets the person add them again.
 */
export function CloudStartNotice({ files: { delivery, retry, lost, forget }, disabled = false, onAttach }: { files: ReturnType<typeof useCloudStartFiles>; disabled?: boolean; onAttach: () => void }) {
  const theme = useTheme();
  const note = delivery?.kind === "waiting" ? "Your files go in once the machine is up."
    : delivery?.kind === "sending" ? "Sending your files…"
    : delivery?.kind === "failed" ? delivery.message : undefined;
  if (!note && lost) {
    const { title, body } = lostFilesText(lost);
    return <View>
      <View accessible accessibilityLiveRegion="polite">
        <Text style={[styles.title, { color: theme.foreground }]}>{title}</Text>
        <Text style={[styles.note, { color: theme.muted }]}>{body}</Text>
      </View>
      <Row label="Attach again" tone="primary" disabled={disabled} onPress={onAttach} />
      <Row label="Dismiss" onPress={forget} />
    </View>;
  }
  if (!note) return null;
  const failed = delivery?.kind === "failed";
  return <>
    <Text style={[styles.note, { color: failed ? theme.danger : theme.muted }]} accessibilityLiveRegion="polite">{note}</Text>
    {failed ? <Row label="Retry sending files" disabled={disabled} onPress={retry} /> : null}
  </>;
}

const styles = StyleSheet.create({
  title: { ...text.secondary, fontFamily: font.medium, textAlign: "center", paddingHorizontal: 24 },
  note: { ...text.caption, fontFamily: font.regular, textAlign: "center", paddingHorizontal: 24 },
});
