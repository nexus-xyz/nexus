import { CoreError, type MissionList, missionRows, missionsCount, missionsDiscountText, type ReferralList, type ReferredPerson, referralInvitations, referralProgram, referredMissionsText } from "@nexus/kit";
import * as Clipboard from "expo-clipboard";
import { useCallback, useEffect, useRef, useState, type ComponentProps, type ReactNode } from "react";
import { Platform, Share, StyleSheet, Text, View } from "react-native";
import Reanimated, { FadeInDown, ReduceMotion } from "react-native-reanimated";
import { referralOffer, joinedLine, referredEmail } from "@/account";
import { useAuth, useCore } from "@/auth";
import { haptic } from "@/haptics";
import { Icon } from "@/icon";
import { invite } from "@/invite";
import { Blank, Footnote, Initial, Loading, Page, Row, Section } from "@/list";
import { Meter } from "@/meter";
import { DURATION, EASE } from "@/motion";
import { NexusMark } from "@/nexus-mark";
import { PressScale } from "@/press-scale";
import { canText, composeText } from "@/text-message";
import { swapIn } from "@/thinking";
import { font, mono, text, useTheme, type Theme } from "@/theme";
import { useToast } from "@/toast";

/**
 * Whether the page shows the program's offer and amounts. Not on iOS: App Review can read a referral reward as
 * manipulating referrals (5.6.3). iOS keeps the link, who joined, and the missions. No platform shows a purchase link
 * or a button that pays (3.1.1).
 */
const REWARDS = Platform.OS !== "ios";

/** How long the link's copy button shows its check. */
const COPIED_MS = 1600;

const day = (iso: string) => new Date(iso).toLocaleDateString("en-GB", { day: "numeric", month: "short" });

// The page rises in once, top to bottom, each block a beat after the one above; Reduce Motion keeps it still.
const rise = (beat: number) =>
  FadeInDown.duration(DURATION.base).delay(beat * 60).easing(EASE).withInitialValues({ transform: [{ translateY: 8 }] }).reduceMotion(ReduceMotion.System);

/**
 * Referrals, in Account (Nexus UI's `/referrals`). From the top: the offer under the Nexus mark, your link in a field
 * that copies it on a tap, Message (the phone's Messages, where the person picks the contacts) and Share (the system's
 * share sheet), then two figures (who joined, and the invitations left while sign-up is invite-only, in the danger
 * tone once none is left), how the link works, and the people who joined through it, oldest first as the Gateway sends
 * them, masked, with each person's missions. Your own missions follow, from `GET /v1/missions`. The Gateway supplies the
 * program, its amounts and your progress; the offer and sharing follow those values (`referralOffer`). A Gateway with
 * no program shows no offer, and one with no missions route shows no missions.
 */
export default function Referrals() {
  const core = useCore();
  const { ui } = useAuth();
  const theme = useTheme();
  const toast = useToast();
  const [first, setFirst] = useState<ReferralList | null>(null);
  const [people, setPeople] = useState<ReferredPerson[]>([]);
  const [cursor, setCursor] = useState<string | undefined>();
  const [error, setError] = useState<{ text: string; missing?: boolean } | null>(null);
  const [paging, setPaging] = useState(false);
  const [texts, setTexts] = useState(false);
  const [copied, setCopied] = useState(false);
  const copiedTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  useEffect(() => {
    canText().then(setTexts);
    return () => clearTimeout(copiedTimer.current);
  }, []);

  const [missions, setMissions] = useState<MissionList | null>(null);

  const load = useCallback(() => {
    // An older Gateway has no missions route: the page then shows no missions, and says nothing.
    core.missions().then(setMissions, () => setMissions(null));
    core.referrals().then(
      (list) => {
        setFirst(list);
        setPeople(list.referred);
        setCursor(list.nextCursor);
        setError(null);
      },
      (e: Error) => setError({ text: e.message, missing: e instanceof CoreError && e.status === 404 }),
    );
  }, [core]);
  useEffect(load, [load]);
  const more = () => {
    if (!cursor || paging) return;
    setPaging(true);
    core
      .referrals(cursor)
      .then((page) => {
        setFirst(page);
        setPeople((now) => [...now, ...page.referred]);
        setCursor(page.nextCursor);
      }, (e: Error) => setError({ text: e.message }))
      .finally(() => setPaging(false));
  };

  if (!first) {
    if (error?.missing) return <Blank title="Referrals are not available yet" body="This Gateway does not have referrals. Check back after it updates." />;
    return error ? <Blank title="Couldn't load your referrals" body={error.text} tone="danger" action={{ label: "Try again", onPress: load }} /> : <Loading alone />;
  }
  const offer = referralOffer(first, ui, REWARDS);
  const program = referralProgram(first);
  const myMissions = missions ? missionRows(missions) : [];
  const discount = REWARDS && missions ? missionsDiscountText(missions) : null;
  const invites = referralInvitations(first);
  const link = offer.link;
  const invitation = invite(link, texts);
  // The message alone: iOS would add `url` to it, and the link would go twice.
  const share = () => {
    if (!invitation) return;
    haptic("tap");
    void Share.share({ message: invitation.message });
  };
  // Messages opens with no recipient: the person picks the contacts there. If it fails to open, the share sheet does.
  const textFriend = () => {
    if (!invitation) return;
    haptic("tap");
    composeText(invitation.message).catch(share);
  };
  const copy = () => {
    if (!link) return;
    void Clipboard.setStringAsync(link).then(() => {
      setCopied(true);
      clearTimeout(copiedTimer.current);
      copiedTimer.current = setTimeout(() => setCopied(false), COPIED_MS);
      toast({ text: "Link copied", icon: "copy", haptic: "success" });
    });
  };

  // The second figure: the invitations left while sign-up is invite-only, else nothing.
  const left = invites.kind === "approved" ? invites.left : invites.kind === "used_up" ? 0 : null;
  const allowed = invites.kind === "approved" ? invites.allowed : invites.kind === "used_up" ? invites.allowed : undefined;

  return (
    <Page onRefresh={load}>
      {/* The offer: the mark on a raised disc, the title, and what the link does. */}
      <Reanimated.View entering={rise(0)} style={styles.hero}>
        <View style={[styles.disc, { backgroundColor: theme.card, borderColor: theme.separator }, Platform.OS === "ios" && styles.discShadow]}>
          <NexusMark size={34} />
        </View>
        {offer.program ? <Text style={[styles.heroTier, { color: theme.tertiary }]}>{offer.program.tier}</Text> : null}
        <Text style={[styles.heroTitle, { color: offer.usedUp ? theme.danger : theme.foreground }]} accessibilityRole="header">
          {offer.title}
        </Text>
        <Text style={[styles.heroBody, { color: theme.muted }]} lineBreakStrategyIOS="standard">
          {offer.body}
        </Text>
      </Reanimated.View>

      {link && invitation ? (
        <Reanimated.View entering={rise(1)} style={styles.shareBlock}>
          {/* The link, whole as far as it fits, and a tap anywhere on it copies it. */}
          <PressScale
            onPress={copy}
            style={[styles.linkField, { backgroundColor: theme.card }]}
            accessibilityRole="button"
            accessibilityLabel={`Your link, ${link.replace(/^https?:\/\//, "")}`}
            accessibilityHint="Copies your link."
          >
            <Icon name="link" size={16} color={theme.tertiary} />
            <Text style={[styles.linkText, { color: theme.foreground }]} numberOfLines={1} ellipsizeMode="middle">
              {link.replace(/^https?:\/\//, "")}
            </Text>
            <View style={[styles.copyChip, { backgroundColor: theme.fill }]}>
              <Reanimated.View key={copied ? "copied" : "copy"} entering={swapIn}>
                <Icon name={copied ? "check" : "copy"} size={14} color={theme.foreground} />
              </Reanimated.View>
              <Text style={[styles.copyText, { color: theme.foreground }]}>{copied ? "Copied" : "Copy"}</Text>
            </View>
          </PressScale>
          <View style={styles.actions}>
            {invitation.text ? (
              <Button theme={theme} icon="comment" label="Message" onPress={textFriend} hint="Opens Messages with your link. You pick who gets it." />
            ) : null}
            <Button theme={theme} icon="share" label={invitation.text ? "Share" : "Share link"} onPress={share} primary />
          </View>
        </Reanimated.View>
      ) : null}

      {/* The figures: who joined, and the invitations left while sign-up is invite-only. */}
      <Reanimated.View entering={rise(2)} style={styles.figures}>
        <Figure theme={theme} label="Joined" value={cursor ? `${people.length}+` : String(people.length)} note={people.length === 1 ? "person" : "people"} />
        {left !== null ? (
          <Figure theme={theme} label="Invitations left" value={String(left)} note={allowed ? `of ${allowed}` : undefined} danger={offer.usedUp}>
            {offer.invites?.share != null ? (
              <Meter theme={theme} spent={offer.invites.share} reserved={0} label="Invitations used" text={offer.invites.text} danger={offer.usedUp} />
            ) : null}
          </Figure>
        ) : null}
      </Reanimated.View>
      {/* Your progress in the program: the credit earned, and the people toward the next free month. */}
      {offer.program ? (
        <Reanimated.View entering={rise(2)} style={styles.figures}>
          <Figure theme={theme} label="Credit earned" value={offer.program.creditEarned} />
          <Figure theme={theme} label="Next free month" value={offer.program.nextFreeMonth} note="people" />
        </Reanimated.View>
      ) : null}

      {link ? (
        <Reanimated.View entering={rise(3)}>
          <Section title="How it works">
            <Step theme={theme} n={1} title="Share your link" body="Send it in a message, or anywhere you talk." />
            <Step
              theme={theme}
              n={2}
              title="They join Nexus"
              body={left !== null ? "They sign up through your link. Each one uses an invitation." : "They sign up through your link."}
            />
            {offer.program ? (
              offer.program.facts.map((fact, n) => <Step key={fact} theme={theme} n={3 + n} title={n === 0 ? "You get credit" : "You get free months"} body={fact} />)
            ) : (
              <Step theme={theme} n={3} title="They show up here" body="With the day they joined." />
            )}
          </Section>
        </Reanimated.View>
      ) : null}

      {/* Your own missions, as the Gateway counts them. */}
      {missions && myMissions.length ? (
        <Reanimated.View entering={rise(3)}>
          <Section title={`Your missions · ${missionsCount(missions)}`} footer={discount ?? undefined}>
            {myMissions.map((mission) => (
              <Row
                key={mission.key}
                leading={<Icon name={mission.done ? "picked" : "unpicked"} size={20} color={mission.done ? theme.foreground : theme.tertiary} />}
                label={mission.label}
                tone={mission.done ? undefined : "muted"}
              />
            ))}
          </Section>
        </Reanimated.View>
      ) : null}

      {error ? <Footnote tone="danger">{error.text}</Footnote> : null}

      <Reanimated.View entering={rise(4)}>
        <Section title={people.length ? joinedLine(people.length, !!cursor) : "People who joined"}>
          {people.length === 0 ? (
            <View style={styles.empty}>
              <View style={[styles.emptyDisc, { backgroundColor: theme.fill }]}>
                <Icon name="members" size={20} color={theme.muted} />
              </View>
              <Text style={[styles.emptyTitle, { color: theme.foreground }]}>No one yet</Text>
              <Text style={[styles.emptyBody, { color: theme.muted }]}>People who join through your link show up here.</Text>
            </View>
          ) : null}
          {people.map((person, n) => {
            const email = referredEmail(person);
            return (
              <Row
                key={`${person.joinedAt}-${n}`}
                leading={<Initial name={person.email ? email : "?"} size={32} round />}
                label={email}
                tone={person.email ? undefined : "muted"}
                value={day(person.joinedAt)}
                detail={referredMissionsText(person, program) ?? undefined}
              />
            );
          })}
          {cursor ? <Row label={paging ? "Loading…" : "Show more"} tone="primary" center onPress={more} disabled={paging} /> : null}
        </Section>
      </Reanimated.View>
    </Page>
  );
}

/** A pill button, 50 pt: the primary in Black (White in dark), the other on the fill. Side by side, they share the row. */
function Button({ theme, icon, label, onPress, primary, hint }: {
  theme: Theme;
  icon: ComponentProps<typeof Icon>["name"];
  label: string;
  onPress: () => void;
  primary?: boolean;
  hint?: string;
}) {
  const ink = primary ? theme.onPrimary : theme.foreground;
  return (
    <PressScale
      hostStyle={styles.buttonHost}
      style={[styles.button, { backgroundColor: primary ? theme.primary : theme.card }]}
      onPress={onPress}
      accessibilityRole="button"
      accessibilityLabel={label}
      accessibilityHint={hint}
    >
      <Icon name={icon} size={17} color={ink} />
      <Text style={[styles.buttonText, { color: ink }]}>{label}</Text>
    </PressScale>
  );
}

/** One figure on its own card: what it counts, the number in mono, and what it is out of. */
function Figure({ theme, label, value, note, danger, children }: {
  theme: Theme;
  label: string;
  value: string;
  note?: string;
  danger?: boolean;
  children?: ReactNode;
}) {
  return (
    <View style={[styles.figure, { backgroundColor: theme.card }]} accessible accessibilityLabel={`${label}: ${value}${note ? ` ${note}` : ""}`}>
      <Text style={[styles.figureLabel, { color: theme.tertiary }]}>{label}</Text>
      <View style={styles.figureLine}>
        <Text style={[styles.figureValue, { color: danger ? theme.danger : theme.foreground }]} numberOfLines={1} adjustsFontSizeToFit>
          {value}
        </Text>
        {note ? <Text style={[styles.figureNote, { color: theme.tertiary }]}>{note}</Text> : null}
      </View>
      {children}
    </View>
  );
}

/** A step of How it works: its number on a small disc, what happens, and one line on it. */
function Step({ theme, n, title, body }: { theme: Theme; n: number; title: string; body: string }) {
  return (
    <View style={styles.step} accessible accessibilityLabel={`Step ${n}. ${title}. ${body}`}>
      <View style={[styles.stepDisc, { backgroundColor: theme.fill }]}>
        <Text style={[styles.stepNumber, { color: theme.foreground }]}>{n}</Text>
      </View>
      <View style={styles.stepText}>
        <Text style={[styles.stepTitle, { color: theme.foreground }]}>{title}</Text>
        <Text style={[styles.stepBody, { color: theme.muted }]}>{body}</Text>
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  // The offer sits on the ground, centred, with room above it under the bar.
  hero: { alignItems: "center", gap: 8, paddingTop: 12, paddingHorizontal: 12 },
  disc: {
    width: 72,
    height: 72,
    borderRadius: 36,
    borderWidth: StyleSheet.hairlineWidth,
    alignItems: "center",
    justifyContent: "center",
    marginBottom: 8,
  },
  // A soft lift, so the disc reads as an object on the ground. Android keeps it flat, as Material's surfaces.
  discShadow: { shadowColor: "#000000", shadowOpacity: 0.08, shadowRadius: 12, shadowOffset: { width: 0, height: 4 } },
  heroTier: { ...text.caption, fontFamily: font.medium },
  heroTitle: { ...text.xxl, fontFamily: font.display, textAlign: "center", letterSpacing: -0.4 },
  heroBody: { ...text.secondary, fontFamily: font.regular, textAlign: "center", maxWidth: 320 },
  shareBlock: { gap: 10 },
  linkField: {
    minHeight: 52,
    borderRadius: 16,
    borderCurve: "continuous",
    paddingLeft: 16,
    paddingRight: 8,
    flexDirection: "row",
    alignItems: "center",
    gap: 10,
  },
  linkText: { flex: 1, fontFamily: mono, fontSize: 14, lineHeight: 20 },
  copyChip: { flexDirection: "row", alignItems: "center", gap: 6, minHeight: 36, paddingHorizontal: 12, borderRadius: 18 },
  copyText: { ...text.sm, fontFamily: font.medium },
  actions: { flexDirection: "row", gap: 10 },
  buttonHost: { flex: 1 },
  button: { minHeight: 50, borderRadius: 25, flexDirection: "row", alignItems: "center", justifyContent: "center", gap: 8 },
  buttonText: { ...text.body, fontFamily: font.medium },
  figures: { flexDirection: "row", gap: 10 },
  figure: { flex: 1, borderRadius: 16, borderCurve: "continuous", padding: 16, gap: 6 },
  figureLabel: { ...text.caption, fontFamily: font.regular },
  figureLine: { flexDirection: "row", alignItems: "baseline", gap: 6 },
  figureValue: { fontFamily: mono, fontSize: 30, lineHeight: 36, fontVariant: ["tabular-nums"], flexShrink: 1 },
  figureNote: { ...text.caption, fontFamily: font.regular },
  step: { flexDirection: "row", alignItems: "flex-start", gap: 12, paddingHorizontal: 16, paddingVertical: 12 },
  stepDisc: { width: 28, height: 28, borderRadius: 14, alignItems: "center", justifyContent: "center", marginTop: 1 },
  stepNumber: { fontFamily: mono, fontSize: 13, lineHeight: 16 },
  stepText: { flex: 1, gap: 2 },
  stepTitle: { ...text.body, fontFamily: font.medium },
  stepBody: { ...text.caption, fontFamily: font.regular },
  empty: { alignItems: "center", paddingVertical: 24, paddingHorizontal: 24, gap: 6 },
  emptyDisc: { width: 44, height: 44, borderRadius: 22, alignItems: "center", justifyContent: "center", marginBottom: 4 },
  emptyTitle: { ...text.body, fontFamily: font.medium },
  emptyBody: { ...text.caption, fontFamily: font.regular, textAlign: "center" },
});
