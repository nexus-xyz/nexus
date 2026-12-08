import { Pressable, ScrollView, StyleSheet } from "react-native";
import { Icon } from "@/icon";
import { Busy, Footnote } from "@/list";
import { pressedFill, ripple } from "@/press";
import { Sheet, SheetRow, SheetTitle } from "@/sheet";
import { useTheme } from "@/theme";

export type EndAction = "archive" | "delete";
export type CloudSessionMenuStep = { kind: "menu" } | { kind: "warning"; action: EndAction; machineId: string; worktrees: string[] };

export function CloudSessionMenuButton({ disabled, loading, onPress }: { disabled: boolean; loading: boolean; onPress: () => void }) {
  const theme = useTheme();
  return (
    <Pressable accessibilityRole="button" accessibilityLabel="Cloud session actions" accessibilityState={{ disabled, busy: loading }}
      disabled={disabled} onPress={onPress} android_ripple={ripple(theme)}
      style={({ pressed }) => [styles.button, pressed && pressedFill(theme)]}>
      {loading ? <Busy /> : <Icon name="more" size={18} color={theme.foreground} />}
    </Pressable>
  );
}

export function CloudSessionMenu({ step, title, canSleep, onClose, onSleep, onEnd }: {
  step: CloudSessionMenuStep | null;
  title: string;
  canSleep: boolean;
  onClose: () => void;
  onSleep: () => void;
  onEnd: (action: EndAction, force: boolean) => void;
}) {
  return <Sheet visible={step !== null} onClose={onClose}>
    {step?.kind === "warning" ? (
      <>
        {step.worktrees.length ? <>
          <SheetTitle>These worktrees have commits that aren't on GitHub:</SheetTitle>
          <ScrollView style={styles.worktrees}>
            {step.worktrees.map((path) => <Footnote key={path}>{path}</Footnote>)}
          </ScrollView>
        </> : <>
          <SheetTitle>The phone can't check this machine for commits that aren't on GitHub.</SheetTitle>
          <Footnote>To keep unpushed work, push it from the desktop first.</Footnote>
        </>}
        <Footnote>This permanently deletes the cloud machine and its files.</Footnote>
        <SheetRow label="Keep the session" onPress={onClose} />
        <SheetRow label={step.action === "archive" ? "Archive anyway" : "Delete anyway"} tone="danger" onPress={() => onEnd(step.action, true)} />
      </>
    ) : (
      <>
        <SheetTitle>{title}</SheetTitle>
        {canSleep ? <SheetRow label="Put to sleep" onPress={onSleep} /> : null}
        <SheetRow label="Archive" onPress={() => onEnd("archive", false)} />
        <SheetRow label="Delete" tone="danger" onPress={() => onEnd("delete", false)} />
        <Footnote>Archive and Delete permanently remove the cloud machine and its files.</Footnote>
      </>
    )}
  </Sheet>;
}

const styles = StyleSheet.create({
  button: { width: 44, height: 44, borderRadius: 22, alignItems: "center", justifyContent: "center", overflow: "hidden" },
  worktrees: { maxHeight: 180 },
});
