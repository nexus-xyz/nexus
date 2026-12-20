import { searchNotes, seenOf, type MemoryConflict, type MemoryConflictChoice, type MemorySeen, type ProjectNoteDraft, type ProjectNoteRow } from "@nexus/kit";
import { Redirect, useLocalSearchParams } from "expo-router";
import { useState } from "react";
import { Alert } from "react-native";
import { Blank, Empty, Field, Footnote, LargeTitle, Page, Row, Section } from "@/list";
import { PROJECT_MEMORY } from "@/project-memory-flag";
import { NoteEditor, NoteReader } from "@/project-memory-sheets";
import { useProjectMemory } from "@/project-memory-state";
import { conflictLabel, CHOICE_LABELS } from "@/project-memory-words";

/** A project's shared memory: its notes, a search, and the person's changes, which wait on the phone until they go. */
export default function ProjectMemory() {
  const { id } = useLocalSearchParams<{ id: string }>();
  if (!PROJECT_MEMORY || !id) return <Redirect href="/settings" />;
  return <MemoryPage projectId={id} />;
}

type Editing = { noteId?: string; seen?: MemorySeen; draft: ProjectNoteDraft };

function MemoryPage({ projectId }: { projectId: string }) {
  const memory = useProjectMemory(projectId);
  const [query, setQuery] = useState("");
  const [reading, setReading] = useState<{ row: ProjectNoteRow; seen: MemorySeen }>();
  const [editing, setEditing] = useState<Editing>();

  if (memory.status === "off") return <Blank title="Project memory is not on here" body="This Gateway does not offer project memory yet." />;
  // A purge forgets the generation too (`forgetPurged`); lost access keeps it (`forgetNotes`).
  if (memory.state.held && memory.state.generation === null)
    return <Blank title="This project's memory was cleared" body="Your waiting changes are kept for review." action={{ label: "Load it again", onPress: memory.refresh }} />;
  if (memory.status === "forgotten" || memory.state.held) return <Blank title="You cannot read this project's memory" body="Your changes stay on this phone until your access comes back." />;

  const rows = searchNotes(memory.rows, query);
  // What the person saw when the sheet opened goes with the save, so a save on an older view goes to review.
  const open = (row: ProjectNoteRow) => setReading({ row, seen: seenOf(memory.state, row) });
  const startEdit = () => reading && setEditing({ noteId: reading.row.id, seen: reading.seen, draft: { title: reading.row.title, body: reading.row.body, tags: reading.row.tags } });
  const save = () => {
    if (!editing) return;
    const kept = editing.noteId && editing.seen ? memory.edit(editing.noteId, editing.draft, editing.seen) : memory.create(editing.draft);
    if (kept) {
      setEditing(undefined);
      setReading(undefined);
    }
  };
  const confirmDelete = () => {
    const target = reading;
    if (!target) return;
    Alert.alert("Delete this note?", "It goes for everyone in the project.", [
      { text: "Cancel", style: "cancel" },
      { text: "Delete", style: "destructive", onPress: () => memory.remove(target.row.id, target.seen) && setReading(undefined) },
    ]);
  };
  const review = (conflict: MemoryConflict) => {
    const row = memory.rows.find((r) => r.id === conflict.noteId);
    const seen: MemorySeen = row ? seenOf(memory.state, row) : { revision: 0, generation: memory.state.generation };
    const choose = (choice: MemoryConflictChoice) => memory.resolve(conflict, choice, seen);
    Alert.alert(conflictLabel(conflict), conflict.draft?.body.slice(0, 300), [
      ...memory.choices(conflict).map((choice) => ({ text: CHOICE_LABELS[choice], style: choice === "discard" ? ("destructive" as const) : ("default" as const), onPress: () => choose(choice) })),
      { text: "Later", style: "cancel" as const },
    ]);
  };

  return (
    <Page onRefresh={memory.refresh}>
      <LargeTitle>Memory</LargeTitle>
      {memory.status === "paused" ? <Footnote>Memory is off for this project. Your changes wait on this phone.</Footnote> : null}
      {memory.state.conflicts.length ? (
        <Section title="To review">
          {memory.state.conflicts.map((conflict) => (
            <Row key={conflict.id} label={conflict.draft?.title || conflict.current?.title || "A change"} detail={conflictLabel(conflict)} onPress={() => review(conflict)} />
          ))}
        </Section>
      ) : null}
      <Section>
        <Field value={query} onChangeText={setQuery} placeholder="Search notes" accessibilityLabel="Search notes" autoCorrect={false} />
      </Section>
      <Section>
        {memory.canWrite ? <Row label="New note" tone="primary" onPress={() => setEditing({ draft: { title: "", body: "", tags: [] } })} /> : null}
        {rows.length === 0 ? <Empty>{query ? "No note holds these words." : "This project keeps no notes yet."}</Empty> : null}
        {rows.map((row) => (
          <Row key={row.id} label={row.title} detail={row.body.split("\n").find((line) => line.trim()) ?? ""} value={row.pending ? "Waiting" : undefined} onPress={() => open(row)} />
        ))}
      </Section>
      <NoteReader row={editing ? undefined : reading?.row} canWrite={memory.canWrite} onEdit={startEdit} onDelete={confirmDelete} onClose={() => setReading(undefined)} />
      <NoteEditor
        heading={editing?.noteId ? "Edit note" : "New note"}
        draft={editing?.draft}
        onDraft={(draft) => setEditing((now) => (now ? { ...now, draft } : now))}
        onSave={save}
        onClose={() => setEditing(undefined)}
      />
    </Page>
  );
}
