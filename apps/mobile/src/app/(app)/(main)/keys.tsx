import type { CurrentTenantResponse, MemberSummary, TokenSummary } from "@nexus/kit";
import { useCallback, useEffect, useRef, useState } from "react";
import * as Clipboard from "expo-clipboard";
import { ActivityIndicator, Alert, Platform, Pressable, StyleSheet, Text, View } from "react-native";
import { keyLine, keysByPerson } from "@/account";
import { useCore } from "@/auth";
import { Empty, Field, Footnote, Loading, Page, Row, Section, Segmented } from "@/list";
import { RowMenu, type RowAction } from "@/row-menu";
import { Sheet } from "@/sheet";
import { SwipeActions } from "@/swipe-actions";
import { font, mono, text, useTheme } from "@/theme";
import { useToast } from "@/toast";

// `cli` covers every app and CLI that signed in (Nexus for desktop, Nexus for iPhone, `nexus login`).
const KIND: Record<TokenSummary["kind"], string> = { api: "API key", cli: "Sign-in", ui: "Nexus UI" };

type Scope = "mine" | "everyone";

/**
 * API keys (brand v5's P68·K): your keys, each saying what it is, its start and when it expires, Create key in a sheet
 * that shows the new key once with Copy key, and Revoke by a swipe on iPhone or a long press on either phone, after
 * asking. Owners and admins switch to Everyone's, grouped by person, to revoke a key that leaked or outlived its
 * person; the page says that they see only each key's start. The organization's provider keys are Providers' (P26·D),
 * linked under them.
 */
export default function Keys() {
  const [attempt, setAttempt] = useState(0);
  return (
    <Page onRefresh={() => setAttempt((n) => n + 1)}>
      <ApiKeys attempt={attempt} />
      <Section footer="Your organization's own keys with the model makers, which serve its model calls.">
        <Row label="Provider keys" href="/providers" />
      </Section>
    </Page>
  );
}

function ApiKeys({ attempt }: { attempt: number }) {
  const core = useCore();
  const theme = useTheme();
  const toast = useToast();
  const [me, setMe] = useState<CurrentTenantResponse | null>(null);
  useEffect(() => {
    core.me().then(setMe, () => undefined);
  }, [core]);
  const admin = !!me?.permissions?.includes("keys.manage_all");
  const [scope, setScope] = useState<Scope>("mine");
  const everyone = admin && scope === "everyone";
  // The answer keeps the scope it was asked for, so a switch never shows one list's keys under the other's headings.
  const [list, setList] = useState<{ everyone: boolean; tokens: TokenSummary[] } | null>(null);
  const [members, setMembers] = useState<MemberSummary[] | null>(null);
  const [creating, setCreating] = useState(false);
  const [label, setLabel] = useState("");
  const [created, setCreated] = useState<{ label: string; token: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<{ text: string; error?: boolean } | null>(null);

  // Only the newest load's answers land: switching Yours → Everyone's → Yours fast must not let the Everyone's answer,
  // arriving last, replace the list you are on and leave the loader up until a pull.
  const latest = useRef(0);
  const load = useCallback(() => {
    const ask = ++latest.current;
    const current = () => ask === latest.current;
    core.tokens(everyone).then(
      (r) => {
        if (!current()) return;
        setList({ everyone, tokens: r.tokens });
        setMessage(null);
      },
      (e: Error) => current() && setMessage({ text: e.message, error: true }),
    );
    // Names for the headings; without them each person is "Another member".
    if (everyone) core.members().then((r) => current() && setMembers(r.members), () => current() && setMembers([]));
  }, [core, everyone]);
  useEffect(load, [load, attempt]);

  const open = () => {
    setLabel("");
    setCreated(null);
    setMessage(null);
    setCreating(true);
  };
  const create = () => {
    const name = label.trim();
    if (!name || busy) return;
    setBusy(true);
    setMessage(null);
    core
      .createToken(name)
      .then((r) => {
        setCreated({ label: name, token: r.token });
        load();
      })
      .catch((e: Error) => setMessage({ text: e.message, error: true }))
      .finally(() => setBusy(false));
  };
  const copy = async () => {
    if (!created) return;
    await Clipboard.setStringAsync(created.token);
    toast({ text: "Key copied", icon: "copy" });
  };
  const revoke = (token: TokenSummary, owner?: string) => {
    const name = token.label ?? KIND[token.kind];
    const why = token.current
      ? "It's how this device is signed in. Revoking it signs you out here."
      : owner
        ? `It's ${owner}'s. Anything using it stops working now.`
        : "Anything using it stops working now.";
    Alert.alert(`Revoke ${name}?`, why, [
      { text: "Keep", style: "cancel" },
      {
        text: "Revoke",
        style: "destructive",
        onPress: () =>
          core.revokeToken(token.id).then(
            () => {
              toast({ text: `Revoked ${name}` });
              load();
            },
            (e: Error) => setMessage({ text: e.message, error: true }),
          ),
      },
    ]);
  };

  const tokens = list && list.everyone === everyone && (!everyone || members) ? list.tokens : null;
  // Short-lived Nexus UI session tokens are not worth listing.
  const rows = (tokens ?? []).filter((t) => t.kind !== "ui");
  const hint = ANDROID ? "Hold a key to revoke it." : "Swipe a key to revoke it.";
  const failed = message?.error && !creating ? message.text : null;

  const keyRow = (token: TokenSummary, owner?: string) => {
    const name = token.label ?? KIND[token.kind];
    const revokeAction: RowAction = { key: "revoke", label: "Revoke", icon: { ios: "trash", android: "delete" }, onPress: () => revoke(token, owner), destructive: true };
    return (
      <RowMenu key={token.id} title={name} actions={[revokeAction]}>
        {(onLongPress) => (
          <SwipeActions actions={[{ key: "revoke", label: "Revoke", icon: "close", color: theme.danger, ink: "#ffffff", onPress: () => revoke(token, owner) }]}>
            {/* The card's colour on the row itself, so Revoke stays hidden under it until the swipe. */}
            <View style={{ backgroundColor: theme.card }}>
              <Row
                label={name}
                detail={`${KIND[token.kind]} · ${keyLine(token.prefix, token.expiresAt)}`}
                value={token.current ? "This device" : undefined}
                onLongPress={onLongPress}
                accessibilityActions={[{ name: "revoke", label: "Revoke" }]}
                onAccessibilityAction={() => revoke(token, owner)}
              />
            </View>
          </SwipeActions>
        )}
      </RowMenu>
    );
  };

  const groups = everyone && tokens ? keysByPerson(rows, members ?? [], me?.user?.id) : [];

  return (
    <>
      {admin ? (
        <View style={styles.scope}>
          <Segmented
            label="Show keys"
            options={[
              { id: "mine", label: "Yours" },
              { id: "everyone", label: "Everyone's" },
            ]}
            value={scope}
            onChange={setScope}
          />
          <Footnote>
            {everyone
              ? "As an owner or admin, you can see and revoke anyone's keys in this organization. You see only the start of each key, never the key itself."
              : "Your keys and sign-ins. Each one acts as you."}
          </Footnote>
        </View>
      ) : null}

      {everyone ? (
        tokens === null ? (
          <Section title="Everyone's keys" footer={failed} footerTone="danger">
            {failed ? null : <Loading bare rows={3} />}
          </Section>
        ) : groups.length === 0 ? (
          <Section footer={failed} footerTone="danger">
            <Empty>No one in this organization has a key yet.</Empty>
          </Section>
        ) : (
          groups.map((group, n) => (
            <Section key={group.userId} title={group.title} footer={n === groups.length - 1 ? (failed ?? hint) : undefined} footerTone={failed ? "danger" : undefined}>
              {group.keys.map((token) => keyRow(token, group.mine ? undefined : group.title))}
            </Section>
          ))
        )
      ) : (
        <Section
          title={admin ? undefined : "Your keys"}
          footer={failed ?? (admin ? hint : `Each one acts as you. ${hint}`)}
          footerTone={failed ? "danger" : undefined}
        >
          {tokens === null && !failed ? <Loading bare rows={2} /> : null}
          {tokens && rows.length === 0 ? <Empty>No keys yet. Create one for a CI job or a script.</Empty> : null}
          {rows.map((token) => keyRow(token))}
          <Row label="Create key" tone="primary" onPress={open} />
        </Section>
      )}

      {/* Create (P68·K): name it, then the key once, with Copy key. Nexus keeps only its start after this. */}
      <Sheet visible={creating} onClose={() => setCreating(false)}>
        {created ? (
          <View style={styles.created}>
            <Text style={[styles.sheetTitle, { color: theme.foreground }]}>{created.label}</Text>
            <Text style={[styles.sheetLabel, { color: theme.muted }]}>Your new key</Text>
            <Text style={[styles.secret, { color: theme.foreground, backgroundColor: theme.fill }]} selectable>
              {created.token}
            </Text>
            <Pressable style={({ pressed }) => [styles.button, { backgroundColor: theme.primary }, pressed && styles.pressed]} onPress={copy} accessibilityRole="button">
              <Text style={[styles.buttonText, { color: theme.onPrimary }]}>Copy key</Text>
            </Pressable>
            <Text style={[styles.sheetNote, { color: theme.tertiary }]}>Shown once. Copy it now; Nexus keeps only its start.</Text>
          </View>
        ) : (
          <View style={styles.created}>
            <Text style={[styles.sheetTitle, { color: theme.foreground }]}>New API key</Text>
            <Field
              style={[styles.field, { backgroundColor: theme.fill }]}
              value={label}
              onChangeText={setLabel}
              maxLength={80}
              placeholder="What it is for, e.g. CI deploys"
              accessibilityLabel="What the new key is for"
              autoFocus
              onSubmitEditing={create}
              returnKeyType="done"
            />
            <Pressable
              style={({ pressed }) => [styles.button, { backgroundColor: theme.primary }, (!label.trim() || busy) && styles.idle, pressed && styles.pressed]}
              onPress={create}
              disabled={!label.trim() || busy}
              accessibilityRole="button"
              accessibilityState={{ disabled: !label.trim() || busy, busy }}
            >
              {busy ? <ActivityIndicator color={theme.onPrimary} /> : <Text style={[styles.buttonText, { color: theme.onPrimary }]}>Create key</Text>}
            </Pressable>
            <Text style={[styles.sheetNote, { color: message?.error ? theme.danger : theme.tertiary }]}>{message?.error ? message.text : "Send it as Authorization: Bearer nx_…"}</Text>
          </View>
        )}
      </Sheet>
    </>
  );
}

const ANDROID = Platform.OS === "android";
// The board's sheet (P68·K): the key's name 20 pt, the key in mono on the fill, one full-width button 50 pt.
const styles = StyleSheet.create({
  // The switch and the line under it stay together, as a section's card and its footnote do.
  scope: { gap: 7 },
  created: { paddingHorizontal: 20, paddingTop: 8, paddingBottom: 8, gap: 12 },
  sheetTitle: { fontFamily: font.medium, fontSize: 20, lineHeight: 25 },
  sheetLabel: { ...text.sm, fontFamily: font.medium },
  field: { minHeight: 50, paddingHorizontal: 14, borderRadius: 12, borderCurve: "continuous" },
  secret: { fontFamily: mono, fontSize: 14, lineHeight: 20, padding: 14, borderRadius: 12, borderCurve: "continuous", overflow: "hidden" },
  button: { minHeight: 50, borderRadius: 25, alignItems: "center", justifyContent: "center" },
  buttonText: { ...text.body, fontFamily: font.medium },
  sheetNote: { ...text.caption, fontFamily: font.regular },
  idle: { opacity: 0.4 },
  pressed: { opacity: 0.7 },
});
