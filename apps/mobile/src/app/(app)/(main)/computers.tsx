import type { ComputerPresence } from "@nexus/kit/computer-types";
import { router } from "expo-router";
import { useState } from "react";
import { ActivityIndicator, Alert, StyleSheet, View } from "react-native";
import { useAuth, useCore } from "@/auth";
import { CONFIRM_HREF, confirmLabel, UNCONFIRMED_TEXT } from "@/code-sessions";
import { ConnectButton, ConnectHeader } from "@/connect-controls";
import { computerState, issueText, removeText, STATE_DETAIL, STATE_WORDS } from "@/computer-status";
import { removeComputer, useComputers } from "@/computers";
import { haptic } from "@/haptics";
import { Footnote, Page, Row, Section } from "@/list";
import { useOrgs } from "@/org-switcher";
import { orgLabel, orgSwitchKey } from "@/orgs";
import { RowMenu } from "@/row-menu";
import { useTheme } from "@/theme";
import { useToast } from "@/toast";

export default function Computers() {
  const computers = useComputers();
  const theme = useTheme();
  const { switchOrg, gateway } = useAuth();
  const core = useCore();
  const toast = useToast();
  const { orgs } = useOrgs(computers.issues.some((issue) => issue.problem.reason === "organization"));
  const [switching, setSwitching] = useState(false);
  const [removing, setRemoving] = useState<string>();
  const loading = computers.at === 0 && !computers.error && !computers.needsPairing;
  const empty = !loading && !computers.computers.length && !computers.issues.length && !computers.pending.length && (!computers.error || computers.needsPairing);
  const orgOf = (tenantId: string) => orgs?.find((org) => org.id === tenantId);
  const switchTo = (tenantId: string) => {
    if (switching) return;
    const org = orgOf(tenantId);
    setSwitching(true);
    haptic("selection");
    switchOrg(org ? orgSwitchKey(org) : tenantId).catch((e: unknown) => {
      haptic("error");
      Alert.alert("Couldn't switch organization", e instanceof Error ? e.message : String(e));
    }).finally(() => setSwitching(false));
  };
  // Remove revokes the computer's device: say so before, in plain words.
  const remove = (computer: ComputerPresence) => {
    haptic("longPress");
    Alert.alert(`Remove ${computer.name}?`, removeText(computer.name, computer.runnerDeviceId === computers.approvedBy), [
      { text: "Cancel", style: "cancel" },
      { text: "Remove", style: "destructive", onPress: () => {
        if (!core || !gateway) return;
        setRemoving(computer.computerId);
        removeComputer(core, gateway, computer.runnerDeviceId).then(() => {
          toast({ text: `Removed ${computer.name}`, icon: "computer", haptic: "success" });
          void computers.refresh();
        }, (e: unknown) => {
          haptic("error");
          Alert.alert(`Couldn't remove ${computer.name}`, e instanceof Error ? e.message : String(e));
        }).finally(() => setRemoving(undefined));
      } },
    ]);
  };
  // Listed by Gateway, but not usable here: each says why and what fixes it.
  const issues = computers.issues.length ? (
    <Section title="Can't use from this phone">
      {computers.issues.map((issue, n) => {
        const { problem } = issue;
        const org = problem.reason === "organization" ? orgOf(problem.tenantId) : undefined;
        return <Row
          key={`${issue.computerId}:${n}`}
          label={issue.name}
          icon="computer"
          detail={issueText(problem, org ? orgLabel(org) : undefined)}
          value={problem.reason === "organization" ? "Switch" : problem.reason === "invalid" ? undefined : "Fix"}
          valueTone="primary"
          accessory={problem.reason === "organization" && switching ? <ActivityIndicator color={theme.muted} /> : undefined}
          onPress={problem.reason === "organization" ? () => switchTo(problem.tenantId) : problem.reason === "invalid" ? undefined : () => { haptic("tap"); router.push(problem.reason === "unconfirmed" ? CONFIRM_HREF : "/computers/connect"); }}
        />;
      })}
    </Section>
  ) : null;
  // Trusted on Gateway, but its approver is not confirmed here: no computer is trusted and no session opens until it is.
  const confirm = computers.approver ? (
    <Section title="Finish setting up this phone" footer={UNCONFIRMED_TEXT}>
      <Row label={confirmLabel(computers.approver.name)} icon="keys" detail="Type the fingerprint it shows in Settings → Devices." href={CONFIRM_HREF} />
    </Section>
  ) : null;
  // Gateway vouches for the person's devices: computers show up with no scan. Only a removed phone acts.
  const connect = !computers.gateway
    ? <ConnectButton label="Connect a computer" icon="scan" primary onPress={() => router.push("/computers/connect")} />
    : computers.needsPairing ? <ConnectButton label="Set up this phone again" icon="keys" primary onPress={() => router.push("/computers/connect")} /> : null;
  // A tap opens Approve computer, where the person compares the code with the computer's screen.
  const waiting = computers.pending.length ? (
    <Section title="Waiting for approval" footer="Compare the code with the one on the computer, then approve it.">
      {computers.pending.map((device) => (
        <Row
          key={device.id}
          label={device.name}
          icon="computer"
          value="Approve"
          href={{ pathname: "/computers/connect", params: { approve: device.approval } }}
        />
      ))}
    </Section>
  ) : null;

  return (
    <Page onRefresh={() => void computers.refresh()}>
      {confirm}
      {waiting}
      {empty ? <View style={styles.empty}>
        {computers.gateway ? <ConnectHeader title="No computer yet" icon="computer">
          {computers.needsPairing ? computers.error : "Sign in to Nexus on your computer with this account. It shows here, ready to follow and steer its sessions."}
        </ConnectHeader> : <ConnectHeader title="No computer paired" icon="computer">
          Connect Nexus on your computer to follow and steer its sessions from here.
        </ConnectHeader>}
        {connect}
      </View> : <>
        {loading || computers.computers.length ? <Section title="Your computers" footer="Turn on Remote control on a computer to start sessions, send messages and answer approvals. The computer must be awake and online. Touch and hold a computer to remove it.">
          {loading ? <Row label="Loading computers…" accessory={<ActivityIndicator color={theme.muted} />} /> : null}
          {computers.computers.map((computer) => {
            const state = computerState(computer, computers.awake(computer));
            const action = { key: "remove", label: "Remove", icon: { ios: "trash", android: "delete" }, destructive: true, onPress: () => remove(computer) } as const;
            return <RowMenu key={computer.computerId} title={computer.name} actions={[action]}>{(onLongPress) => <Row
              label={computer.name}
              icon="computer"
              value={STATE_WORDS[state]}
              detail={STATE_DETAIL[state]}
              accessory={removing === computer.computerId ? <ActivityIndicator color={theme.muted} /> : undefined}
              href={{ pathname: "/session/[id]", params: { id: "new", computer: computer.computerId } }}
              onLongPress={onLongPress}
              accessibilityActions={[{ name: "remove", label: "Remove" }]}
              onAccessibilityAction={({ nativeEvent }) => { if (nativeEvent.actionName === "remove") remove(computer); }}
            />}</RowMenu>;
          })}
        </Section> : null}
        {issues}
        {computers.error && !computers.needsPairing ? <Footnote>{computers.error}</Footnote> : null}
        {connect}
      </>}
      <Footnote>Your files and coding tools stay on the computer. Your phone reads synced history and sends encrypted instructions.</Footnote>
    </Page>
  );
}

const styles = StyleSheet.create({
  empty: { minHeight: 420, justifyContent: "center", gap: 20, width: "100%", maxWidth: 380, alignSelf: "center" },
});
