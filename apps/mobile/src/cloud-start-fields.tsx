import { useMemo, useState } from "react";
import { Keyboard } from "react-native";
import { useStored } from "@/auth";
import type { CloudStartSource } from "@/cloud-session-start";
import { haptic } from "@/haptics";
import { Field, Row, Section } from "@/list";

const SOURCES: { id: CloudStartSource; label: string }[] = [
  { id: "repository", label: "Repository" },
  { id: "project", label: "Project" },
];

export function useCloudStartSource(fromRepository: boolean) {
  const stored = useStored<CloudStartSource>("choice", "cloud-start-source");
  const [picked, setPicked] = useState<CloudStartSource>();
  const saved = useMemo(() => fromRepository ? undefined : stored.load(), [fromRepository, stored]);
  const source = picked ?? SOURCES.find(({ id }) => id === saved)?.id ?? "repository";
  return { source, select: (next: CloudStartSource) => { setPicked(next); stored.save(next); } };
}

export function CloudStartSourceRows({ source, onSelect, disabled }: {
  source: CloudStartSource;
  onSelect: (source: CloudStartSource) => void;
  disabled: boolean;
}) {
  return <Section title="Start from">
    {SOURCES.map(({ id: choice, label }) => <Row key={choice} label={label}
      selected={choice === source} disabled={disabled} accessibilityRole="radio"
      accessibilityState={{ checked: choice === source }}
      onPress={() => {
        if (choice === source) return;
        Keyboard.dismiss();
        haptic("selection");
        onSelect(choice);
      }} />)}
  </Section>;
}

export function CloudTitleField({ title, onChange, disabled }: { title: string; onChange: (title: string) => void; disabled: boolean }) {
  return <Section title="Title">
    <Field value={title} onChangeText={onChange} accessibilityLabel="Title (optional)" placeholder="Optional"
      editable={!disabled} maxLength={200} />
  </Section>;
}
