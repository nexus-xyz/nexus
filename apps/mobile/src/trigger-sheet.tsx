import { BOT_MESSAGE_MAX } from "@nexus/kit";
import { useState } from "react";
import { Pressable, StyleSheet, Text, View } from "react-native";
import {
  EVERY_MINUTES, GITHUB_EVENTS, LINEAR_EVENTS, TRIGGER_KINDS, WEEKDAYS, emptyTrigger, triggerRequestOf,
  type ScheduleMode, type TriggerAddKind, type TriggerDraft,
} from "@/bot-triggers";
import { haptic } from "@/haptics";
import { SheetField, SheetForm, SheetSwitch } from "@/people-controls";
import { Segmented } from "@/segmented";
import { Sheet } from "@/sheet";
import { font, text, useTheme } from "@/theme";
import { useToast } from "@/toast";
import { useBotsClient } from "@/use-bots";

const zone = () => Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
const every = (minutes: number) => (minutes < 60 ? `${minutes} min` : `${minutes / 60} h`);

/**
 * A new trigger for `botId`, in a sheet: what wakes the bot (a schedule, a GitHub event, a Slack channel or a Linear
 * event) and what it does then. The filters are the desktop's (`bot-triggers.ts`).
 */
export function TriggerSheet({ botId, visible, onClose, onAdded }: { botId: string; visible: boolean; onClose: () => void; onAdded: () => void }) {
  const bots = useBotsClient();
  const toast = useToast();
  const [draft, setDraft] = useState<TriggerDraft>(() => emptyTrigger("schedule", zone()));
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const set = (change: Partial<TriggerDraft>) => {
    setDraft((now) => ({ ...now, ...change }));
    setError(null);
  };

  const add = () => {
    const checked = triggerRequestOf(draft);
    if ("error" in checked) return setError(checked.error);
    setBusy(true);
    bots
      .addTrigger(botId, checked.request)
      .then(() => {
        toast({ text: "Trigger added" });
        setDraft(emptyTrigger(draft.kind, zone()));
        onAdded();
        onClose();
      })
      .catch((e: Error) => setError(e.message))
      .finally(() => setBusy(false));
  };

  return (
    <Sheet visible={visible} onClose={onClose}>
      <SheetForm title="New trigger" action="Add trigger" onSubmit={add} disabled={!draft.prompt.trim()} busy={busy} error={error}>
        <Segmented<TriggerAddKind> label="What wakes it" options={TRIGGER_KINDS} value={draft.kind} onChange={(kind) => set({ kind })} />
        {draft.kind === "schedule" ? <ScheduleFields draft={draft} set={set} /> : null}
        {draft.kind === "github" ? (
          <>
            <Chips label="Event" options={GITHUB_EVENTS} picked={(id) => id === draft.githubEvent} onPress={(githubEvent) => set({ githubEvent })} />
            {draft.githubEvent === "ci_failed" || draft.githubEvent === "push" ? (
              <SheetField value={draft.branch} onChangeText={(branch) => set({ branch })} placeholder="Branch, e.g. main" autoCapitalize="none" autoCorrect={false} accessibilityLabel="Branch" />
            ) : null}
            <SheetField value={draft.repo} onChangeText={(repo) => set({ repo })} placeholder="Repository, e.g. acme/api (any if empty)" autoCapitalize="none" autoCorrect={false} accessibilityLabel="Repository" />
          </>
        ) : null}
        {draft.kind === "slack" ? (
          <>
            <SheetField value={draft.channel} onChangeText={(channel) => set({ channel: channel.replace(/^#/, "") })} placeholder="Channel, e.g. support" autoCapitalize="none" autoCorrect={false} accessibilityLabel="Slack channel" />
            <SheetSwitch label="Only when someone @-mentions it" value={draft.mentions} onChange={(mentions) => set({ mentions })} />
          </>
        ) : null}
        {draft.kind === "linear" ? (
          <>
            <Chips label="Event" options={LINEAR_EVENTS} picked={(id) => id === draft.linearEvent} onPress={(linearEvent) => set({ linearEvent })} />
            {draft.linearEvent !== "comment" ? (
              <SheetField value={draft.team} onChangeText={(team) => set({ team })} placeholder="Team id (any if empty)" autoCapitalize="none" autoCorrect={false} accessibilityLabel="Linear team" />
            ) : null}
          </>
        ) : null}
        <SheetField
          value={draft.prompt}
          onChangeText={(prompt) => set({ prompt })}
          placeholder="What it does then, e.g. Summarize what changed"
          multiline
          maxLength={BOT_MESSAGE_MAX}
          accessibilityLabel="What the bot does"
        />
      </SheetForm>
    </Sheet>
  );
}

function ScheduleFields({ draft, set }: { draft: TriggerDraft; set: (change: Partial<TriggerDraft>) => void }) {
  return (
    <>
      <Segmented<ScheduleMode>
        label="How often"
        options={[{ id: "days", label: "On days" }, { id: "hourly", label: "Every" }, { id: "cron", label: "Cron" }]}
        value={draft.mode}
        onChange={(mode) => set({ mode })}
      />
      {draft.mode === "hourly" ? (
        <Chips label="Every" options={EVERY_MINUTES.map((minutes) => ({ id: minutes, label: every(minutes) }))} picked={(minutes) => minutes === draft.every} onPress={(minutes) => set({ every: minutes })} />
      ) : null}
      {draft.mode === "days" ? (
        <>
          <Chips
            label="Days"
            options={WEEKDAYS.map((day, index) => ({ id: index, label: day }))}
            picked={(index) => draft.days[index]}
            onPress={(index) => set({ days: draft.days.map((on, day) => (day === index ? !on : on)) })}
          />
          <SheetField value={draft.at} onChangeText={(at) => set({ at })} placeholder="09:00" keyboardType="numbers-and-punctuation" accessibilityLabel={`Time, in ${draft.timezone}`} />
        </>
      ) : null}
      {draft.mode === "cron" ? (
        <SheetField value={draft.cron} onChangeText={(cron) => set({ cron })} placeholder="0 9 * * 1-5" monoText autoCapitalize="none" autoCorrect={false} accessibilityLabel="Cron line" />
      ) : null}
    </>
  );
}

/** A row of choices that wraps: one picked, or (days) several. */
function Chips<T extends string | number>({ label, options, picked, onPress }: {
  label: string;
  options: readonly { id: T; label: string }[];
  picked: (id: T) => boolean;
  onPress: (id: T) => void;
}) {
  const theme = useTheme();
  return (
    <View style={styles.chips} accessibilityLabel={label}>
      {options.map((option) => {
        const on = picked(option.id);
        return (
          <Pressable
            key={String(option.id)}
            onPress={() => {
              haptic("tap");
              onPress(option.id);
            }}
            accessibilityRole="button"
            accessibilityState={{ selected: on }}
            style={({ pressed }) => [styles.chip, { backgroundColor: on ? theme.primary : theme.fill }, pressed && styles.pressed]}
          >
            <Text style={[styles.chipText, { color: on ? theme.onPrimary : theme.foreground }]}>{option.label}</Text>
          </Pressable>
        );
      })}
    </View>
  );
}

const styles = StyleSheet.create({
  chips: { flexDirection: "row", flexWrap: "wrap", gap: 8 },
  chip: { minHeight: 36, justifyContent: "center", paddingHorizontal: 14, borderRadius: 999 },
  chipText: { ...text.sm, fontFamily: font.medium },
  pressed: { opacity: 0.6 },
});
