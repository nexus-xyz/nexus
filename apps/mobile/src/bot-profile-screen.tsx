import { useEffect, useState, type ReactNode } from "react";
import { ActivityIndicator, Alert, Pressable, StyleSheet, Text, View } from "react-native";
import {
  CoreError,
  type BotDetail,
  type BotRunItem,
  type BotTriggerItem,
  type Connection,
  type ConnectorSummary,
  type SkillLibraryEntry,
  type SkillSummary,
} from "@nexus/kit";
import { useArtifacts, useCore } from "@/auth";
import { ago } from "@/ago";
import { LOOKS, LOOK_LABELS, lookOf, type LookKey } from "@/bot-look";
import { BotMark } from "@/bot-mark";
import {
  ACTIVITY_EMPTY,
  BOT_CONNECTORS_EMPTY,
  BOT_SKILLS_EMPTY,
  CATEGORY_EMPTY,
  LIBRARY_EMPTY,
  NOTIFICATIONS_CAPTION,
  PAGE_TITLES,
  SUGGESTIONS,
  activityRows,
  botConnectorItems,
  botSkillItems,
  canDelete,
  computerState,
  connectorCategory,
  connectorsValue,
  deleteDone,
  deleteText,
  deleteTitle,
  editBody,
  editProblem,
  offeredConnectors,
  pauseControl,
  profileErrorLine,
  profileFacts,
  routinesValue,
  runsOnWords,
  skillCategories,
  skillsValue,
  toggleWord,
  triggerRows,
  visibilityLine,
  type EditDraft,
  type KnowledgeCategoryId,
  type KnowledgeItem,
  type ProfileAction,
  type ProfileBot,
  type ProfilePage,
  type Suggestion,
  type SuggestionStep,
} from "@/bot-profile";
import { Switch, TextInput } from "@/controls";
import { shownError } from "@/shown-error";
import { haptic } from "@/haptics";
import { Icon, type IconName } from "@/icon";
import { font, text, useTheme } from "@/theme";
import type { BotRow } from "@/bot-rows";

/**
 * One bot's profile on the phone, laid out like a settings page: a round back button and a "more" menu, the bot's
 * look, name and job, an Edit pill, then rows that open sub-screens: Library and Computer; under "Configure bot",
 * Connectors, Routines and Skills; and Notifications. The menu holds Pause or Resume and Delete. Read-only apart from
 * Edit, Pause or Resume and Delete. Delete asks first, with desktop's confirm words.
 */
export function BotProfile({ row, newestRun, onBack, onChanged, onDeleted, onAsk }: {
  row: BotRow;
  /** The newest run's status when the chat was read, for the delete confirm. */
  newestRun: string | null;
  /** Leave the profile, back to where it was opened. */
  onBack: () => void;
  /** Pause, Resume or Edit answered: the list should take the bot again. */
  onChanged: (bot: BotDetail | null) => void;
  onDeleted: () => void;
  /** Open this bot's chat with `draft` written in the message box, not sent. */
  onAsk: (draft: string) => void;
}) {
  const core = useCore();
  const artifacts = useArtifacts();
  const theme = useTheme();
  const [detail, setDetail] = useState<BotDetail | null>(null);
  const [busy, setBusy] = useState<ProfileAction | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [page, setPage] = useState<ProfilePage>("main");
  const [menu, setMenu] = useState(false);
  const [runs, setRuns] = useState<BotRunItem[] | null>(null);
  const [runsFailed, setRunsFailed] = useState(false);
  const [triggers, setTriggers] = useState<BotTriggerItem[] | null>(null);
  const [triggersFailed, setTriggersFailed] = useState(false);
  const [suggestionNotice, setSuggestionNotice] = useState<string | null>(null);
  const [yours, setYours] = useState<SkillSummary[] | null>(null);
  const [librarySkills, setLibrarySkills] = useState<SkillLibraryEntry[] | null>(null);
  const [connectors, setConnectors] = useState<ConnectorSummary[] | null>(null);
  const [connections, setConnections] = useState<Connection[] | null>(null);
  const [open, setOpen] = useState<readonly KnowledgeCategoryId[]>([]);
  const [draft, setDraft] = useState<EditDraft | null>(null);
  const [saving, setSaving] = useState(false);
  const [editNotice, setEditNotice] = useState<string | null>(null);
  const [revision, setRevision] = useState(0);

  useEffect(() => {
    const state = { live: true };
    artifacts.skills().then(
      (list) => { if (state.live) setYours(list.skills); },
      () => undefined,
    );
    artifacts.skillLibrary().then(
      (list) => { if (state.live) setLibrarySkills(list.skills); },
      () => undefined,
    );
    core.connectors().then(
      (list) => { if (state.live) setConnectors(list.connectors); },
      () => undefined,
    );
    core.connections().then(
      (list) => { if (state.live) setConnections(list.connections); },
      () => undefined,
    );
    return () => { state.live = false; };
  }, [artifacts, core]);

  useEffect(() => {
    const state = { live: true };
    core.bot(row.id).then(
      (bot) => { if (state.live) setDetail(bot); },
      () => undefined,
    );
    core.botRuns(row.id).then(
      (list) => { if (state.live) setRuns(list); },
      () => { if (state.live) setRunsFailed(true); },
    );
    core.botTriggers(row.id).then(
      (list) => { if (state.live) setTriggers(list); },
      () => { if (state.live) setTriggersFailed(true); },
    );
    return () => { state.live = false; };
  }, [core, row.id, row.paused, row.pausedReason, row.name, revision]);

  const bot: ProfileBot = detail && detail.id === row.id ? { ...detail, paused: row.paused, pausedReason: row.pausedReason } : row;
  const look = lookOf(bot.avatar, bot.id);
  const control = pauseControl(bot);
  const facts = profileFacts(bot);
  const activity = activityRows(bot, runs ?? [], Date.now());
  const visibility = visibilityLine(bot);
  const knownSkills: readonly { name: string; description: string | null }[] = [...(yours ?? []), ...(librarySkills ?? [])];
  const ownSkills = botSkillItems(bot.skills ?? [], knownSkills);
  const ownConnectors = botConnectorItems(bot.connectors ?? [], connectors);
  const skillCats = skillCategories(yours, librarySkills);
  const connectorCats = connectorCategory(offeredConnectors(connectors));
  const connectedNames = new Set((connections ?? []).filter((item) => item.status === "active").map((item) => item.connector));
  const routines = triggerRows(triggers ?? []);
  const before: EditDraft = { name: bot.name, job: bot.job, look };
  const editing = draft ?? before;
  const problem = editProblem(editing);
  const body = editBody(before, editing);

  const go = (next: ProfilePage) => {
    haptic("tap");
    setMenu(false);
    setNotice(null);
    setPage(next);
  };
  const back = () => {
    haptic("tap");
    if (page === "main") {
      onBack();
      return;
    }
    setPage("main");
    setDraft(null);
    setEditNotice(null);
  };

  const toggle = async () => {
    if (busy || control.blocked) return;
    haptic("tap");
    setMenu(false);
    setBusy(control.action);
    setNotice(null);
    try {
      const answered = control.action === "pause" ? await core.pauseBot(row.id) : await core.resumeBot(row.id);
      setDetail(null);
      onChanged(answered ? { skills: [], connectors: [], audience: null, ...detail, ...answered, pausedAt: null, resumesAt: null } : null);
    } catch (error) {
      const status = error instanceof CoreError ? error.status : 0;
      setNotice(profileErrorLine(control.action, status, false, shownError(error)));
    } finally {
      setBusy(null);
    }
  };

  const remove = async () => {
    setBusy("delete");
    setNotice(null);
    try {
      await core.deleteBot(row.id);
      onDeleted();
    } catch (error) {
      const status = error instanceof CoreError ? error.status : 0;
      if (deleteDone(status)) onDeleted();
      else setNotice(profileErrorLine("delete", status, false, shownError(error)));
    } finally {
      setBusy(null);
    }
  };

  const confirmDelete = () => {
    haptic("tap");
    setMenu(false);
    Alert.alert(deleteTitle(bot.name), deleteText(bot, newestRun), [
      { text: "Cancel", style: "cancel" },
      { text: "Delete", style: "destructive", onPress: () => { void remove(); } },
    ]);
  };

  const steps: Readonly<Record<SuggestionStep["kind"], (step: SuggestionStep) => void>> = {
    ask: (step) => { if (step.kind === "ask") onAsk(step.draft); },
    unavailable: (step) => { if (step.kind === "unavailable") setSuggestionNotice(step.line); },
  };
  const pickSuggestion = (suggestion: Suggestion) => {
    haptic("tap");
    setSuggestionNotice(null);
    steps[suggestion.step.kind](suggestion.step);
  };
  const toggleCategory = (id: KnowledgeCategoryId) => {
    haptic("selection");
    setOpen((shown) => (shown.includes(id) ? shown.filter((item) => item !== id) : [...shown, id]));
  };

  const startEdit = () => {
    setDraft(before);
    setEditNotice(null);
    go("edit");
  };
  const saveEdit = async () => {
    if (saving || problem || !body) return;
    haptic("tap");
    setSaving(true);
    setEditNotice(null);
    try {
      const answered = await core.updateBot(row.id, body);
      setDetail(answered);
      onChanged(answered);
      setDraft(null);
      setPage("main");
      setRevision((n) => n + 1);
    } catch (error) {
      const status = error instanceof CoreError ? error.status : 0;
      setEditNotice(profileErrorLine("pause", status, false, shownError(error)));
    } finally {
      setSaving(false);
    }
  };

  const itemsList = (items: readonly KnowledgeItem[], empty: string) => (
    <View style={styles.categoryList}>
      {items.length === 0 ? <Text style={[styles.ownEmpty, { color: theme.muted }]}>{empty}</Text> : null}
      {items.map((item) => (
        <View key={item.key} style={styles.item}>
          <Text style={[styles.itemName, { color: theme.foreground }]}>{item.name}</Text>
          {item.detail ? <Text style={[styles.itemDetail, { color: theme.muted }]} numberOfLines={2}>{item.detail}</Text> : null}
        </View>
      ))}
    </View>
  );

  const categoryRow = (category: { id: KnowledgeCategoryId; label: string; items: KnowledgeItem[] }, index: number) => {
    const shown = open.includes(category.id);
    return (
      <View key={category.id} style={index >= 0 && { borderTopColor: theme.separator, borderTopWidth: StyleSheet.hairlineWidth }}>
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={category.label + ", " + category.items.length}
          accessibilityState={{ expanded: shown }}
          onPress={() => toggleCategory(category.id)}
          style={({ pressed }) => [styles.category, pressed && { backgroundColor: theme.rowPressed }]}
        >
          <Text style={[styles.categoryLabel, { color: theme.foreground }]}>{category.label} <Text style={{ color: theme.muted }}>{category.items.length}</Text></Text>
          <Text style={[styles.linkText, { color: theme.muted }]}>{toggleWord(shown)}</Text>
        </Pressable>
        {shown ? itemsList(category.items, CATEGORY_EMPTY) : null}
      </View>
    );
  };

  const navRow = (icon: IconName, label: string, value: string, target: ProfilePage, first: boolean) => (
    <Pressable
      key={label}
      accessibilityRole="button"
      accessibilityLabel={[label, value].filter(Boolean).join(", ")}
      onPress={() => go(target)}
      style={({ pressed }) => [styles.navRow, !first && { borderTopColor: theme.separator, borderTopWidth: StyleSheet.hairlineWidth }, pressed && { backgroundColor: theme.rowPressed }]}
    >
      <Icon name={icon} size={20} color={theme.foreground} />
      <Text style={[styles.navLabel, { color: theme.foreground }]}>{label}</Text>
      {value ? <Text style={[styles.navValue, { color: theme.muted }]} numberOfLines={1}>{value}</Text> : null}
      <Icon name="forward" size={16} color={theme.tertiary} />
    </Pressable>
  );

  const topBar = (
    <View style={styles.topBar}>
      <Pressable accessibilityRole="button" accessibilityLabel={page === "main" ? "Back" : "Profile"} onPress={back} style={[styles.round, { backgroundColor: theme.fill }]} hitSlop={8}>
        <Icon name="back" size={18} color={theme.foreground} />
      </Pressable>
      <Text style={[styles.topTitle, { color: theme.foreground }]} numberOfLines={1}>{PAGE_TITLES[page]}</Text>
      {page === "main" ? (
        <Pressable accessibilityRole="button" accessibilityLabel="More" accessibilityState={{ expanded: menu, busy: busy !== null }} onPress={() => { haptic("tap"); setMenu((shown) => !shown); }} style={[styles.round, { backgroundColor: theme.fill }]} hitSlop={8}>
          {busy !== null ? <ActivityIndicator color={theme.foreground} /> : <Icon name="more" size={18} color={theme.foreground} />}
        </Pressable>
      ) : page === "edit" ? (
        <Pressable accessibilityRole="button" accessibilityLabel="Save" accessibilityState={{ disabled: saving || !!problem || !body, busy: saving }} disabled={saving || !!problem || !body} onPress={() => { void saveEdit(); }} style={[styles.savePill, { backgroundColor: theme.primary }, (saving || !!problem || !body) && styles.off]}>
          {saving ? <ActivityIndicator color={theme.onPrimary} /> : <Text style={[styles.saveText, { color: theme.onPrimary }]}>Save</Text>}
        </Pressable>
      ) : <View style={styles.round} />}
    </View>
  );

  const menuView = menu && page === "main" ? (
    <View style={[styles.menu, { backgroundColor: theme.card, borderColor: theme.border }]}>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={control.label}
        accessibilityState={{ disabled: busy !== null || control.blocked !== null }}
        accessibilityHint={control.blocked ?? undefined}
        disabled={busy !== null || control.blocked !== null}
        onPress={() => { void toggle(); }}
        style={({ pressed }) => [styles.menuRow, pressed && { backgroundColor: theme.rowPressed }, control.blocked !== null && styles.off]}
      >
        <Text style={[styles.menuText, { color: theme.foreground }]}>{control.label}</Text>
        <Icon name={control.action === "pause" ? "stop" : "refresh"} size={18} color={theme.foreground} />
      </Pressable>
      {control.blocked ? <Text style={[styles.menuHint, { color: theme.tertiary }]}>{control.blocked}</Text> : null}
      {canDelete(bot) ? (
        <Pressable accessibilityRole="button" accessibilityLabel="Delete" onPress={confirmDelete} style={({ pressed }) => [styles.menuRow, { borderTopColor: theme.separator, borderTopWidth: StyleSheet.hairlineWidth }, pressed && { backgroundColor: theme.rowPressed }]}>
          <Text style={[styles.menuText, { color: theme.danger }]}>Delete</Text>
        </Pressable>
      ) : null}
    </View>
  ) : null;

  const noticeView = notice ? (
    <View style={[styles.notice, { backgroundColor: theme.dangerFaint }]} accessibilityLiveRegion="polite">
      <Text style={[styles.noticeText, { color: theme.danger }]}>{notice}</Text>
    </View>
  ) : null;

  const main = (
    <View style={styles.page}>
      <View style={styles.hero}>
        <View style={[styles.tile, { backgroundColor: theme.fill }]}>
          <BotMark look={look} size={72} color={bot.paused ? theme.tertiary : theme.foreground} />
        </View>
        <Text style={[styles.name, { color: theme.foreground }]} accessibilityRole="header">{bot.name}</Text>
        {bot.job ? <Text style={[styles.job, { color: theme.muted }]}>{bot.job}</Text> : null}
        <View style={styles.badges}>
          {row.label ? (
            <View style={[styles.badge, { backgroundColor: theme.fill }]}>
              <Text style={[styles.badgeText, { color: theme.muted }]}>{row.label}</Text>
            </View>
          ) : null}
          {bot.paused ? (
            <View style={[styles.badge, { backgroundColor: theme.fill }]}>
              <Text style={[styles.badgeText, { color: theme.muted }]}>Paused</Text>
            </View>
          ) : null}
        </View>
        {visibility ? (
          <View style={styles.visibility}>
            <Icon name={visibility.icon} size={13} color={theme.muted} />
            <Text style={[styles.visibilityText, { color: theme.muted }]}>{visibility.line}</Text>
          </View>
        ) : null}
        <Pressable accessibilityRole="button" accessibilityLabel="Edit" onPress={startEdit} style={({ pressed }) => [styles.editPill, { backgroundColor: theme.fill }, pressed && styles.off]}>
          <Text style={[styles.editText, { color: theme.foreground }]}>Edit</Text>
        </Pressable>
      </View>
      {noticeView}

      <View style={[styles.group, { backgroundColor: theme.card, borderColor: theme.border }]}>
        {navRow("repositories", "Library", "", "library", true)}
        {navRow("computer", "Computer", [runsOnWords(bot.runsOn), computerState(bot, runs)].filter(Boolean).join(" · "), "computer", false)}
      </View>

      <View style={styles.section}>
        <Text style={[styles.sectionTitle, styles.sectionInset, { color: theme.muted }]}>Configure bot</Text>
        <View style={[styles.group, { backgroundColor: theme.card, borderColor: theme.border }]}>
          {navRow("connector", "Connectors", bot.connectors ? connectorsValue(bot.connectors.length) : "", "connectors", true)}
          {navRow("clock", "Routines", routinesValue(triggers), "routines", false)}
          {navRow("skill", "Skills", bot.skills ? skillsValue(bot.skills.length) : "", "skills", false)}
        </View>
      </View>

      <View style={styles.section}>
        <View style={[styles.group, { backgroundColor: theme.card, borderColor: theme.border }]}>
          <View style={styles.navRow}>
            <Text style={[styles.navLabel, { color: theme.muted }]}>Notifications</Text>
            <Switch value={false} disabled accessibilityLabel="Notifications" />
          </View>
        </View>
        <Text style={[styles.caption, styles.sectionInset, { color: theme.tertiary }]}>{NOTIFICATIONS_CAPTION}</Text>
      </View>

      <View style={[styles.group, { backgroundColor: theme.card, borderColor: theme.border }]}>
        {facts.filter((fact) => fact.label !== "Runs on").map((fact, index) => (
          <View key={fact.label} style={[styles.fact, index > 0 && { borderTopColor: theme.separator, borderTopWidth: StyleSheet.hairlineWidth }]}>
            <Text style={[styles.factLabel, { color: theme.muted }]}>{fact.label}</Text>
            <Text style={[styles.factValue, { color: theme.foreground }]} numberOfLines={2}>{fact.value}</Text>
          </View>
        ))}
      </View>
    </View>
  );

  const library = (
    <View style={[styles.empty, { backgroundColor: theme.card, borderColor: theme.border }]}>
      <Icon name="artifacts" size={28} color={theme.tertiary} />
      <Text style={[styles.emptyTitle, { color: theme.foreground }]}>{LIBRARY_EMPTY.title}</Text>
      <Text style={[styles.emptyLine, styles.center, { color: theme.muted }]}>{LIBRARY_EMPTY.line}</Text>
    </View>
  );

  const computer = (
    <View style={styles.page}>
      <View style={[styles.group, { backgroundColor: theme.card, borderColor: theme.border }]}>
        {[
          { label: "Runs on", value: runsOnWords(bot.runsOn) },
          { label: "State", value: computerState(bot, runs) },
          { label: "Coding agent", value: facts.find((fact) => fact.label === "Coding agent")?.value ?? "" },
        ].filter((fact) => fact.value !== "").map((fact, index) => (
          <View key={fact.label} style={[styles.fact, index > 0 && { borderTopColor: theme.separator, borderTopWidth: StyleSheet.hairlineWidth }]}>
            <Text style={[styles.factLabel, { color: theme.muted }]}>{fact.label}</Text>
            <Text style={[styles.factValue, { color: theme.foreground }]} numberOfLines={2}>{fact.value}</Text>
          </View>
        ))}
      </View>
      <View style={styles.section}>
        <Text style={[styles.sectionTitle, styles.sectionInset, { color: theme.muted }]}>Recent activity</Text>
        {runs === null && !runsFailed ? <ActivityIndicator color={theme.muted} style={styles.loading} /> : null}
        {runsFailed ? <Text style={[styles.emptyLine, { color: theme.muted }]}>Couldn’t load this bot’s activity.</Text> : null}
        {runs !== null && activity.length === 0 ? <Text style={[styles.emptyLine, { color: theme.muted }]}>{ACTIVITY_EMPTY}</Text> : null}
        {activity.length > 0 ? (
          <View style={[styles.group, { backgroundColor: theme.card, borderColor: theme.border }]}>
            {activity.map((item, index) => (
              <View key={item.id} style={[styles.run, index > 0 && { borderTopColor: theme.separator, borderTopWidth: StyleSheet.hairlineWidth }]}>
                <View style={styles.runText}>
                  <Text style={[styles.runTitle, { color: theme.foreground }]} numberOfLines={2}>{item.title}</Text>
                  <Text style={[styles.runState, { color: theme.muted }]} numberOfLines={2}>{[item.state, item.detail].filter(Boolean).join(" · ")}</Text>
                </View>
                <Text style={[styles.runAt, { color: theme.tertiary }]}>{ago(item.at)}</Text>
              </View>
            ))}
          </View>
        ) : null}
      </View>
    </View>
  );

  const routinesPage = (
    <View style={styles.page}>
      <View style={styles.section}>
        <Text style={[styles.sectionTitle, styles.sectionInset, { color: theme.muted }]}>{triggers === null ? "Routines" : "Routines · " + routinesValue(triggers)}</Text>
        {triggers === null && !triggersFailed ? <ActivityIndicator color={theme.muted} style={styles.loading} /> : null}
        {triggersFailed ? <Text style={[styles.emptyLine, styles.sectionInset, { color: theme.muted }]}>Couldn’t load this bot’s routines.</Text> : null}
        {triggers !== null && routines.length === 0 ? <Text style={[styles.emptyLine, styles.sectionInset, { color: theme.muted }]}>No routines yet. Messaging the bot always works.</Text> : null}
        {routines.length > 0 ? (
          <View style={[styles.group, { backgroundColor: theme.card, borderColor: theme.border }]}>
            {routines.map((item, index) => (
              <View key={item.id} style={[styles.run, index > 0 && { borderTopColor: theme.separator, borderTopWidth: StyleSheet.hairlineWidth }]}>
                <View style={styles.runText}>
                  <Text style={[styles.runTitle, { color: theme.foreground }]} numberOfLines={2}>{item.title}</Text>
                  {item.detail ? <Text style={[styles.runState, { color: theme.muted }]} numberOfLines={3}>{item.detail}</Text> : null}
                </View>
                <Text style={[styles.runAt, { color: item.state === "On" ? theme.foreground : theme.tertiary }]}>{item.state}</Text>
              </View>
            ))}
          </View>
        ) : null}
      </View>
      <View style={styles.section}>
        <Text style={[styles.sectionTitle, styles.sectionInset, { color: theme.muted }]}>Suggestions</Text>
        <View style={[styles.group, { backgroundColor: theme.card, borderColor: theme.border }]}>
          {SUGGESTIONS.map((suggestion, index) => (
            <Pressable
              key={suggestion.id}
              accessibilityRole="button"
              accessibilityLabel={suggestion.label}
              onPress={() => pickSuggestion(suggestion)}
              style={({ pressed }) => [styles.navRow, index > 0 && { borderTopColor: theme.separator, borderTopWidth: StyleSheet.hairlineWidth }, pressed && { backgroundColor: theme.rowPressed }]}
            >
              <Icon name={suggestion.icon} size={20} color={theme.foreground} />
              <Text style={[styles.navLabel, { color: theme.foreground }]}>{suggestion.label}</Text>
              <Icon name="forward" size={16} color={theme.tertiary} />
            </Pressable>
          ))}
        </View>
        {suggestionNotice ? <Text style={[styles.caption, styles.sectionInset, { color: theme.muted }]} accessibilityLiveRegion="polite">{suggestionNotice}</Text> : null}
      </View>
    </View>
  );

  const skillsPage = (
    <View style={styles.page}>
      <View style={[styles.group, { backgroundColor: theme.card, borderColor: theme.border }]}>
        <View style={styles.own}>
          <Text style={[styles.ownName, { color: theme.foreground }]}>{bot.name}</Text>
          {detail === null ? null : ownSkills.length === 0 ? (
            <Text style={[styles.ownEmpty, { color: theme.muted }]}>{BOT_SKILLS_EMPTY}</Text>
          ) : ownSkills.map((item) => (
            <View key={item.key} style={styles.item}>
              <Text style={[styles.itemName, { color: theme.foreground }]}>{item.name}</Text>
              {item.detail ? <Text style={[styles.itemDetail, { color: theme.muted }]} numberOfLines={2}>{item.detail}</Text> : null}
            </View>
          ))}
        </View>
        {skillCats.map((category) => categoryRow(category, 1))}
      </View>
      <Text style={[styles.caption, styles.sectionInset, { color: theme.tertiary }]}>To add a skill, ask the bot in its chat.</Text>
    </View>
  );

  const connectorsPage = (
    <View style={styles.page}>
      <View style={[styles.group, { backgroundColor: theme.card, borderColor: theme.border }]}>
        <View style={styles.own}>
          <Text style={[styles.ownName, { color: theme.foreground }]}>{bot.name}</Text>
          {detail === null ? null : ownConnectors.length === 0 ? (
            <Text style={[styles.ownEmpty, { color: theme.muted }]}>{BOT_CONNECTORS_EMPTY}</Text>
          ) : ownConnectors.map((item) => (
            <View key={item.key} style={styles.item}>
              <Text style={[styles.itemName, { color: theme.foreground }]}>{item.name}</Text>
              {item.detail ? <Text style={[styles.itemDetail, { color: theme.muted }]} numberOfLines={2}>{item.detail}</Text> : null}
            </View>
          ))}
        </View>
        {connectorCats.map((category) => {
          const shown = open.includes(category.id);
          return (
            <View key={category.id} style={{ borderTopColor: theme.separator, borderTopWidth: StyleSheet.hairlineWidth }}>
              <Pressable
                accessibilityRole="button"
                accessibilityLabel={"Available connectors, " + category.items.length}
                accessibilityState={{ expanded: shown }}
                onPress={() => toggleCategory(category.id)}
                style={({ pressed }) => [styles.category, pressed && { backgroundColor: theme.rowPressed }]}
              >
                <Text style={[styles.categoryLabel, { color: theme.foreground }]}>Available connectors <Text style={{ color: theme.muted }}>{category.items.length}</Text></Text>
                <Text style={[styles.linkText, { color: theme.muted }]}>{toggleWord(shown)}</Text>
              </Pressable>
              {shown ? (
                <View style={styles.categoryList}>
                  {category.items.length === 0 ? <Text style={[styles.ownEmpty, { color: theme.muted }]}>{CATEGORY_EMPTY}</Text> : null}
                  {category.items.map((item) => (
                    <View key={item.key} style={styles.connectorItem}>
                      <View style={styles.item}>
                        <Text style={[styles.itemName, { color: theme.foreground }]}>{item.name}</Text>
                        {item.detail ? <Text style={[styles.itemDetail, { color: theme.muted }]} numberOfLines={2}>{item.detail}</Text> : null}
                      </View>
                      {connectedNames.has(item.key) ? <Text style={[styles.itemDetail, { color: theme.muted }]}>Connected</Text> : null}
                    </View>
                  ))}
                </View>
              ) : null}
            </View>
          );
        })}
      </View>
      <Text style={[styles.caption, styles.sectionInset, { color: theme.tertiary }]}>Available connectors are the ones this Gateway offers. Connected marks the ones you have connected.</Text>
    </View>
  );

  const editPage = (
    <View style={styles.page}>
      <View style={styles.hero}>
        <View style={[styles.tile, { backgroundColor: theme.fill }]}>
          <BotMark look={lookOf(editing.look, bot.id)} size={72} color={theme.foreground} />
        </View>
      </View>
      <View style={styles.looks}>
        {LOOKS.map((key: LookKey) => (
          <Pressable
            key={key}
            accessibilityRole="button"
            accessibilityLabel={"Look: " + LOOK_LABELS[key]}
            accessibilityState={{ selected: editing.look === key }}
            onPress={() => { haptic("selection"); setDraft({ ...editing, look: key }); }}
            style={[styles.lookChoice, { backgroundColor: theme.fill, borderColor: editing.look === key ? theme.foreground : "transparent" }]}
          >
            <BotMark look={key} size={28} color={theme.foreground} />
          </Pressable>
        ))}
      </View>
      <View style={styles.section}>
        <Text style={[styles.sectionTitle, styles.sectionInset, { color: theme.muted }]}>Name</Text>
        <TextInput
          accessibilityLabel="Name"
          value={editing.name}
          onChangeText={(name: string) => setDraft({ ...editing, name })}
          style={[styles.field, { backgroundColor: theme.card, borderColor: theme.border, color: theme.foreground }]}
        />
      </View>
      <View style={styles.section}>
        <Text style={[styles.sectionTitle, styles.sectionInset, { color: theme.muted }]}>Job</Text>
        <TextInput
          accessibilityLabel="Job"
          value={editing.job}
          onChangeText={(job: string) => setDraft({ ...editing, job })}
          multiline
          style={[styles.field, styles.jobField, { backgroundColor: theme.card, borderColor: theme.border, color: theme.foreground }]}
        />
      </View>
      {problem && draft ? <Text style={[styles.caption, styles.sectionInset, { color: theme.danger }]}>{problem}</Text> : null}
      {editNotice ? (
        <View style={[styles.notice, { backgroundColor: theme.dangerFaint }]} accessibilityLiveRegion="polite">
          <Text style={[styles.noticeText, { color: theme.danger }]}>{editNotice}</Text>
        </View>
      ) : null}
    </View>
  );

  const pages: Readonly<Record<ProfilePage, ReactNode>> = {
    main,
    library,
    computer,
    routines: routinesPage,
    skills: skillsPage,
    connectors: connectorsPage,
    edit: editPage,
  };

  return (
    <View style={styles.profile}>
      {topBar}
      {menuView}
      {pages[page]}
    </View>
  );
}

const styles = StyleSheet.create({
  profile: { gap: 12, paddingTop: 4 },
  page: { gap: 20, paddingTop: 4 },
  topBar: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", minHeight: 44 },
  round: { width: 40, height: 40, borderRadius: 20, alignItems: "center", justifyContent: "center" },
  topTitle: { flex: 1, textAlign: "center", fontFamily: font.medium, fontSize: 17, lineHeight: 22 },
  savePill: { minWidth: 64, height: 36, borderRadius: 18, paddingHorizontal: 14, alignItems: "center", justifyContent: "center" },
  saveText: { fontFamily: font.medium, fontSize: 15, lineHeight: 20 },
  menu: { position: "absolute", top: 50, right: 0, zIndex: 10, minWidth: 200, borderRadius: 14, borderWidth: StyleSheet.hairlineWidth, overflow: "hidden", elevation: 6 },
  menuRow: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", minHeight: 46, paddingHorizontal: 14 },
  menuText: { fontFamily: font.regular, ...text.base },
  menuHint: { fontFamily: font.regular, ...text.caption, paddingHorizontal: 14, paddingBottom: 8 },
  hero: { alignItems: "center", gap: 8, paddingVertical: 8 },
  tile: { width: 112, height: 112, borderRadius: 32, alignItems: "center", justifyContent: "center" },
  name: { fontFamily: font.display, ...text.xxl, letterSpacing: -0.4, textAlign: "center" },
  job: { fontFamily: font.regular, ...text.sm, textAlign: "center", paddingHorizontal: 16 },
  badges: { flexDirection: "row", gap: 6 },
  badge: { borderRadius: 6, paddingHorizontal: 6, paddingVertical: 1 },
  badgeText: { fontFamily: font.medium, fontSize: 11, lineHeight: 15 },
  visibility: { flexDirection: "row", alignItems: "center", gap: 5 },
  visibilityText: { fontFamily: font.regular, ...text.sm },
  editPill: { marginTop: 4, height: 34, borderRadius: 17, paddingHorizontal: 18, alignItems: "center", justifyContent: "center" },
  editText: { fontFamily: font.medium, fontSize: 15, lineHeight: 20 },
  off: { opacity: 0.45 },
  notice: { borderRadius: 10, paddingHorizontal: 12, paddingVertical: 8 },
  noticeText: { fontFamily: font.regular, ...text.sm },
  group: { borderRadius: 14, borderWidth: StyleSheet.hairlineWidth, overflow: "hidden" },
  section: { gap: 8 },
  sectionTitle: { fontFamily: font.medium, ...text.sm },
  sectionInset: { paddingHorizontal: 4 },
  caption: { fontFamily: font.regular, ...text.caption },
  navRow: { flexDirection: "row", alignItems: "center", gap: 12, minHeight: 52, paddingHorizontal: 14, paddingVertical: 8 },
  navLabel: { flex: 1, fontFamily: font.regular, ...text.base },
  navValue: { flexShrink: 1, fontFamily: font.regular, ...text.sm },
  fact: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", gap: 12, minHeight: 46, paddingHorizontal: 14, paddingVertical: 10 },
  factLabel: { fontFamily: font.regular, ...text.sm },
  factValue: { flexShrink: 1, fontFamily: font.medium, ...text.sm, textAlign: "right" },
  loading: { alignSelf: "flex-start", marginLeft: 4 },
  run: { flexDirection: "row", alignItems: "center", gap: 12, minHeight: 56, paddingHorizontal: 14, paddingVertical: 10 },
  runText: { flex: 1, gap: 2 },
  runTitle: { fontFamily: font.medium, ...text.sm },
  runState: { fontFamily: font.regular, ...text.caption },
  runAt: { fontFamily: font.regular, ...text.caption },
  empty: { alignItems: "center", gap: 6, borderRadius: 14, borderWidth: StyleSheet.hairlineWidth, paddingVertical: 32, paddingHorizontal: 20, marginTop: 4 },
  emptyTitle: { fontFamily: font.medium, ...text.base, marginTop: 4 },
  emptyLine: { fontFamily: font.regular, ...text.sm, paddingHorizontal: 4 },
  center: { textAlign: "center" },
  linkText: { fontFamily: font.medium, ...text.sm },
  own: { gap: 4, paddingHorizontal: 14, paddingVertical: 12 },
  ownName: { fontFamily: font.medium, ...text.sm },
  ownEmpty: { fontFamily: font.regular, ...text.sm },
  category: { flexDirection: "row", alignItems: "center", justifyContent: "space-between", minHeight: 50, paddingHorizontal: 14, paddingVertical: 10 },
  categoryLabel: { fontFamily: font.regular, ...text.base },
  categoryList: { gap: 10, paddingHorizontal: 14, paddingBottom: 12 },
  item: { flex: 1, gap: 1, paddingVertical: 2 },
  connectorItem: { flexDirection: "row", alignItems: "center", gap: 8 },
  itemName: { fontFamily: font.medium, ...text.sm },
  itemDetail: { fontFamily: font.regular, ...text.caption },
  looks: { flexDirection: "row", flexWrap: "wrap", justifyContent: "center", gap: 10 },
  lookChoice: { width: 52, height: 52, borderRadius: 16, borderWidth: 2, alignItems: "center", justifyContent: "center" },
  field: { borderRadius: 12, borderWidth: StyleSheet.hairlineWidth, paddingHorizontal: 14, paddingVertical: 12, fontFamily: font.regular, ...text.base },
  jobField: { minHeight: 96, textAlignVertical: "top" },
});
