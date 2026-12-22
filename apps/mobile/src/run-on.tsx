import { router } from "expo-router";
import { useState } from "react";
import { Keyboard, Pressable, ScrollView, StyleSheet, Text } from "react-native";
import { useCore } from "./auth";
import type { CloudAttachment } from "./cloud-attachments";
import { RemoteChoice } from "./remote-settings-ui";
import { keepCloudDraft } from "./connection-intent";
import { haptic } from "./haptics";
import { Icon } from "./icon";
import { Sheet, SheetTitle } from "./sheet";
import { font, text, useTheme } from "./theme";
import { useCloud } from "./cloud-store";

/** Run on is available only before a session starts. Existing sessions keep their origin. */
export function RunOn({ draft = "", attachments, onLeaveChat, disabled = false }: {
  draft?: string;
  attachments?: () => readonly CloudAttachment[];
  onLeaveChat?: () => void;
  disabled?: boolean;
}) {
  const theme = useTheme();
  const core = useCore();
  const [open, setOpen] = useState(false);
  const cloud = useCloud(core, open);
  return <>
    <Pressable style={({ pressed }) => [styles.chip, { opacity: disabled ? 0.4 : pressed ? 0.65 : 1 }]} disabled={disabled} onPress={() => { haptic("tap"); Keyboard.dismiss(); setOpen(true); }} accessibilityRole="button" accessibilityState={{ disabled }} accessibilityLabel="Run on Chat">
      <Icon name="compose" size={15} color={theme.muted} />
      <Text style={[styles.label, { color: theme.foreground }]} numberOfLines={1}>Run on · Chat</Text>
      <Icon name="chevron" size={10} color={theme.muted} />
    </Pressable>
    <Sheet visible={open} onClose={() => setOpen(false)}>
      <SheetTitle>Run on</SheetTitle>
      <ScrollView style={styles.options} keyboardShouldPersistTaps="handled">
        <RemoteChoice icon="compose" label="Chat" detail="Ask Nexus here, on this phone" selected onPress={() => { if (!disabled) setOpen(false); }} />
        {cloud.availability === "ready" ? <RemoteChoice icon="globe" label="Cloud" detail="Run an agent in a cloud sandbox" opens onPress={() => {
          if (disabled) return;
          keepCloudDraft(core, { text: draft, attachments: attachments?.() ?? [], started: onLeaveChat });
          setOpen(false);
          haptic("selection");
          router.push("/cloud-sessions/new");
        }} /> : null}
        {cloud.availability === "error" ? <RemoteChoice icon="refresh" label="Cloud" detail="Couldn't check Cloud. Tap to try again." onPress={cloud.refresh} /> : null}
        {cloud.availability === "unknown" ? <RemoteChoice icon="globe" label="Cloud" detail="Checking availability…" disabled onPress={() => undefined} /> : null}
      </ScrollView>
    </Sheet>
  </>;
}
const styles = StyleSheet.create({ chip: { minHeight: 44, flexDirection: "row", alignItems: "center", gap: 7, alignSelf: "flex-start", paddingHorizontal: 16 }, label: { ...text.secondary, fontFamily: font.medium, flexShrink: 1 }, options: { maxHeight: 420 } });
