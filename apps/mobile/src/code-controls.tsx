import type { CodeAction, SessionEvent } from "@nexus/kit";
import { useMemo, useState } from "react";
import { Pressable, ScrollView, StyleSheet, Text, View } from "react-native";
import { approvalPreview, type PreviewBody } from "./approval-preview";
import { answerReceipt, answerValues, codeAnswers, codeQuestions, type QuestionChoice } from "./code-questions";
import { TextInput } from "./controls";
import { haptic } from "./haptics";
import { Icon } from "./icon";
import { Markdown } from "./markdown";
import { SessionMark } from "./nav-row";
import { font, mono, text, useTheme, type Theme } from "./theme";

type Approval = Extract<SessionEvent, { kind: "approval" }>;

/** A cloud session's request card, with Allow, Deny with an optional note, and a question's choices. */
export function CodeApprovalCard({ approval, disabled, onSubmit }: { approval: Approval; disabled: boolean; onSubmit: (action: CodeAction) => void }) {
  const theme = useTheme();
  const questions = useMemo(() => codeQuestions(approval.input), [approval.input]);
  const [choices, setChoices] = useState<Record<string, QuestionChoice>>({});
  // A tool denial can say what to do instead; the runner passes it to the agent with the denial.
  const [note, setNote] = useState<string | null>(null);
  const question = approval.tool === "AskUserQuestion";
  const complete = questions.length > 0 && questions.every((item) => answerValues(item, choices[item.key]).length > 0);
  const instead = note?.trim() || null;
  const answer = (decision: "allow" | "allowSession" | "deny") => onSubmit({
    kind: "approve", requestId: approval.requestId, decision,
    message: question ? decision === "allow" ? answerReceipt(questions, choices) : "The person skipped the question." : decision === "deny" ? instead : null,
    answers: question && decision === "allow" ? codeAnswers(questions, choices) : null,
  });
  const preview = useMemo(() => (question ? null : approvalPreview(approval.tool, approval.input)), [question, approval.tool, approval.input]);
  const heading = question ? "The agent has a question" : preview?.verb ?? approval.tool;
  return (
    <View style={[styles.approval, { backgroundColor: theme.card, borderColor: theme.border }]} testID={`code-approval-${approval.requestId}`}>
      <View style={styles.approvalHead} accessible accessibilityRole="header" accessibilityLabel={[heading, preview?.detail, preview?.extra].filter(Boolean).join(", ")}>
        <SessionMark state="needsYou" />
        <Text style={[styles.heading, { color: theme.foreground }]} numberOfLines={2}>
          {heading}
          {preview?.detail ? <Text style={preview.code ? styles.headingCode : undefined}>{` ${preview.detail}`}</Text> : null}
        </Text>
        {preview?.extra ? <Text style={[styles.extra, { color: theme.tertiary }]}>{preview.extra}</Text> : null}
      </View>
      {approval.description ? <Text style={[styles.description, { color: theme.muted }]}>{approval.description}</Text> : null}
      {question ? questions.map((item) => {
        const choice = choices[item.key] ?? { selected: [], own: "" };
        return (
          <View key={item.key} style={styles.question}>
            <Text style={[styles.description, { color: theme.foreground }]}>{item.question}</Text>
            {item.options.map((option) => {
              const selected = choice.selected.includes(option.label) && (item.multiSelect || !choice.own.trim());
              return (
                <Pressable
                  key={option.label}
                  onPress={() => {
                    haptic("selection");
                    const values = item.multiSelect ? selected ? choice.selected.filter((label) => label !== option.label) : [...choice.selected, option.label] : [option.label];
                    setChoices((current) => ({ ...current, [item.key]: { selected: values, own: item.multiSelect ? choice.own : "" } }));
                  }}
                  disabled={disabled}
                  style={[styles.option, { borderColor: selected ? theme.foreground : theme.border }]}
                  accessibilityRole={item.multiSelect ? "checkbox" : "radio"}
                  accessibilityState={{ checked: selected, disabled }}
                  accessibilityLabel={[option.label, option.description].filter(Boolean).join(". ")}
                >
                  <Icon name={selected ? "picked" : "unpicked"} size={18} color={theme.foreground} />
                  <View style={styles.optionWords}>
                    <Text style={[styles.description, { color: theme.foreground }]}>{option.label}</Text>
                    {option.description ? <Text style={[styles.note, { color: theme.muted }, styles.left]}>{option.description}</Text> : null}
                  </View>
                </Pressable>
              );
            })}
            <TextInput
              value={choice.own}
              onChangeText={(own) => setChoices((current) => ({ ...current, [item.key]: { ...choice, own } }))}
              placeholder="Write your answer…"
              placeholderTextColor={theme.tertiary}
              editable={!disabled}
              secureTextEntry={item.isSecret}
              autoCorrect={!item.isSecret}
              autoCapitalize={item.isSecret ? "none" : "sentences"}
              maxLength={8000}
              style={[styles.answer, { color: theme.foreground, borderColor: theme.border }]}
              accessibilityLabel={`Your answer to: ${item.question}`}
            />
          </View>
        );
      }) : preview?.body ? (
        <PreviewView body={preview.body} theme={theme} />
      ) : null}
      {question && !questions.length ? <Text style={[styles.description, { color: theme.muted }]}>This question couldn't be displayed. Skip it to ask the agent to try again.</Text> : null}
      {!question && note === null ? (
        <Pressable onPress={() => { haptic("tap"); setNote(""); }} disabled={disabled} style={styles.noteToggle} accessibilityRole="button" accessibilityHint="Adds a note that is sent to the agent when you deny" testID={`code-approval-note-${approval.requestId}`}>
          <Text style={[styles.description, { color: theme.muted }]}>Tell the agent what to do instead</Text>
        </Pressable>
      ) : null}
      {!question && note !== null ? (
        <TextInput
          value={note}
          onChangeText={setNote}
          autoFocus
          placeholder="Tell the agent what to do instead"
          placeholderTextColor={theme.tertiary}
          editable={!disabled}
          multiline
          maxLength={8000}
          style={[styles.answer, styles.noteInput, { color: theme.foreground, borderColor: theme.border }]}
          accessibilityLabel="What the agent should do instead. Sent when you deny."
        />
      ) : null}
      <View style={styles.buttons}>
        <Pressable onPress={() => answer("deny")} disabled={disabled} style={[styles.button, { borderColor: theme.border }, disabled && styles.dim]} accessibilityRole="button" accessibilityState={{ disabled }}>
          <Text style={[styles.buttonText, { color: theme.foreground }]}>{question ? "Skip" : instead ? "Deny with note" : preview?.choices.deny ?? "Deny"}</Text>
        </Pressable>
        {preview?.choices.always ? (
          <Pressable onPress={() => answer("allowSession")} disabled={disabled} style={[styles.button, { borderColor: theme.border }, disabled && styles.dim]} accessibilityRole="button" accessibilityState={{ disabled }} accessibilityHint="Allows this kind of request for the rest of the session" testID={`code-approval-always-${approval.requestId}`}>
            <Text style={[styles.buttonText, { color: theme.foreground }]}>{preview.choices.always}</Text>
          </Pressable>
        ) : null}
        <Pressable onPress={() => answer("allow")} disabled={disabled || (question && !complete)} style={[styles.button, { backgroundColor: theme.primary, borderColor: theme.primary }, (disabled || (question && !complete)) && styles.dim]} accessibilityRole="button" accessibilityState={{ disabled: disabled || (question && !complete) }}>
          <Text style={[styles.buttonText, { color: theme.onPrimary }]}>{question ? "Submit answer" : preview?.choices.allow ?? "Allow once"}</Text>
        </Pressable>
      </View>
    </View>
  );
}

/**
 * What the request would do, as the desktop's dock previews it: a command or the tool's input in a code box, an edit
 * as its lines (added ones filled), a plan as Markdown. Code keeps its lines and scrolls sideways in its own box.
 */
function PreviewView({ body, theme }: { body: PreviewBody; theme: Theme }) {
  if (body.kind === "plan") {
    return (
      <ScrollView style={[styles.preview, styles.plan, { backgroundColor: theme.grouped }]} nestedScrollEnabled>
        <Markdown source={body.text} />
      </ScrollView>
    );
  }
  return (
    <ScrollView style={[styles.preview, { backgroundColor: theme.grouped }]} nestedScrollEnabled>
      <ScrollView horizontal contentContainerStyle={styles.previewInner} showsHorizontalScrollIndicator={false}>
        {body.kind === "diff" ? (
          <View>
            {body.rows.map((row, i) => (
              <Text key={i} selectable style={[styles.code, { color: row.sign === "+" ? theme.foreground : theme.tertiary, backgroundColor: row.sign === "+" ? theme.fill : undefined }]}>
                {`${row.sign === "-" ? "−" : row.sign} ${row.text}`}
              </Text>
            ))}
          </View>
        ) : (
          <Text selectable style={[styles.code, { color: theme.foreground }]}>
            {body.kind === "command" ? `$ ${body.text}` : body.text}
          </Text>
        )}
      </ScrollView>
    </ScrollView>
  );
}

const styles = StyleSheet.create({
  approvalHead: { flexDirection: "row", alignItems: "center", gap: 6, marginLeft: -4 },
  headingCode: { fontFamily: mono, fontSize: 14 },
  extra: { ...text.caption, fontFamily: font.regular, fontVariant: ["tabular-nums"] },
  preview: { maxHeight: 180, borderRadius: 10, borderCurve: "continuous" },
  plan: { paddingHorizontal: 12, paddingVertical: 4 },
  previewInner: { padding: 10 },
  approval: { borderWidth: StyleSheet.hairlineWidth, borderRadius: 16, padding: 14, gap: 10 },
  heading: { ...text.body, fontFamily: font.medium, flex: 1 },
  description: { ...text.sm, fontFamily: font.regular },
  question: { gap: 8 },
  option: { minHeight: 44, borderWidth: 1, borderRadius: 12, padding: 10, flexDirection: "row", alignItems: "center", gap: 9 },
  optionWords: { flex: 1, gap: 2 },
  answer: { minHeight: 44, borderWidth: StyleSheet.hairlineWidth, borderRadius: 12, paddingHorizontal: 12, ...text.base, fontFamily: font.regular },
  code: { fontFamily: mono, fontSize: 12, lineHeight: 18 },
  buttons: { flexDirection: "row", flexWrap: "wrap", justifyContent: "flex-end", gap: 12, paddingTop: 4 },
  button: { minHeight: 44, borderWidth: 1, borderRadius: 22, paddingHorizontal: 18, alignItems: "center", justifyContent: "center" },
  buttonText: { ...text.sm, fontFamily: font.medium },
  dim: { opacity: 0.4 },
  note: { ...text.caption, fontFamily: font.regular, textAlign: "center" },
  left: { textAlign: "left" },
  noteToggle: { minHeight: 44, justifyContent: "center" },
  noteInput: { paddingVertical: 10, maxHeight: 120 },
});
