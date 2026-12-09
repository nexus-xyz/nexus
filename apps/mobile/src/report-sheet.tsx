import type { AnswerReportReason, Feedback } from "@nexus/kit";
import { useCallback, useState } from "react";
import { StyleSheet, Text, View } from "react-native";
import { useCore } from "@/auth";
import type { HiddenAuthor } from "@/hidden-authors";
import { REASONS, contentReportBody, reportFailure, type ReportTarget } from "@/report";
import { device } from "@/reporting";
import { SheetRow } from "@/sheet";
import { font, text, useTheme } from "@/theme";
import { useHiddenAuthors } from "@/use-hidden-authors";

/**
 * A report's step inside a sheet (App Review 1.2): why, what goes with it, a row per reason. The answer menu, the share
 * sheet and the comments sheet show it in place, as iOS drops a sheet presented over one that is closing.
 */
export function ReportChoices({ heading, what, busy, problem, onPick, onCancel }: {
  heading: string;
  what: string;
  busy: boolean;
  problem?: string;
  onPick: (reason: AnswerReportReason) => void;
  onCancel: () => void;
}) {
  const theme = useTheme();
  return (
    <>
      <View style={styles.body}>
        <Text style={[styles.title, { color: theme.foreground }]} accessibilityRole="header">
          {heading}
        </Text>
        <Text style={[styles.text, { color: problem ? theme.danger : theme.muted }]} accessibilityLiveRegion="polite">
          {busy ? "Sending…" : (problem ?? `Why are you reporting it? ${what}`)}
        </Text>
      </View>
      {REASONS.map((reason) => (
        <SheetRow key={reason.id} label={reason.label} tone={busy ? "muted" : "normal"} onPress={() => onPick(reason.id)} />
      ))}
      <SheetRow label="Cancel" tone="muted" onPress={onCancel} />
    </>
  );
}

/** Sends one report at a time; a failure stays, in words, to show and try again. */
export function useReportSender() {
  const core = useCore();
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string>();
  const send = useCallback(
    (body: Feedback, onSent: () => void) => {
      if (busy) return;
      setBusy(true);
      setProblem(undefined);
      core
        .sendFeedback(body)
        .then(onSent)
        .catch((error: unknown) => setProblem(reportFailure(error)))
        .finally(() => setBusy(false));
    },
    [busy, core],
  );
  const reset = useCallback(() => {
    setBusy(false);
    setProblem(undefined);
  }, []);
  return { busy, problem, send, reset };
}

/**
 * Report and hide for shared content. `report` sends the reason; `hide` hides the author on this phone at once and tells
 * Nexus's team with the reason `blocked`. A failed notice doesn't bring the content back.
 */
export function useContentReport() {
  const core = useCore();
  const sender = useReportSender();
  const { hide, unhide } = useHiddenAuthors();
  const report = (target: ReportTarget, reason: AnswerReportReason, onSent: () => void) => sender.send(contentReportBody(target, reason, device), onSent);
  const block = (target: ReportTarget, entry: HiddenAuthor) => {
    hide(entry);
    void core.sendFeedback(contentReportBody(target, "blocked", device)).catch(() => undefined);
  };
  return { ...sender, report, block, unhide };
}

const styles = StyleSheet.create({
  body: { gap: 8, paddingHorizontal: 20, paddingTop: 12, paddingBottom: 8 },
  title: { ...text.lg, fontFamily: font.medium },
  text: { ...text.sm, fontFamily: font.regular },
});
