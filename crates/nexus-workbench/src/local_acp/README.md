# Custom ACP session storage

Custom ACP keeps its history in separate tables.
The shared local session layer will give custom and built-in sessions the same interface.
This note explains the storage decision and guides people and agents who change custom ACP or the session store.
A custom ACP profile runs a user-approved local agent over standard input and output.

## Storage invariants

Store custom sessions in `custom_threads` and `custom_events`.
Keep their rows out of the shared `threads` and `events` tables.

### Locality

Custom sessions stay on the machine that runs them.
Encrypted session sync and the device link to the phone read built-in session records.
Host history and status also read built-in records across process boundaries.
Shared history lists select by organization scope.
Readers can apply further checks, such as the sync owner check.
Older binaries can also query the shared tables directly.

Separate tables keep custom rows outside those reads by construction.
The boundary holds even for binaries that predate custom ACP.
The [`old_readers_cannot_find_custom_history` test](../store/custom_tests.rs)
checks direct reads of the shared tables through a bare database connection.

### Account isolation

All custom session reads and writes require a `HistoryScope` with an installation, an owner and a workbench scope.
The [local ACP history API](history.rs) derives this value from the trusted local ACP owner.
Use that API for session access.
The custom store checks all three fields on the thread before reading or writing its events.
The shared history list uses organization scope alone as its account boundary.

### Profile approvals and scope renames

The [profile registry](../acp_profile/registry.rs) supplies launch approval.
Custom ACP checks that approval again when it starts or resumes a session.
When an organization changes its handle, the local ACP owner coordinates the custom history move with the profile registry.
The [generic scope rename](../scope_rename.rs) skips custom history and leaves the registry alone.
Keep the registry move and the custom history move together.

## Shared local session layer

Route local session operations through one layer.
The layer takes [`SessionIdentity`](../local_acp.rs), either `Builtin(Builtin)` or `Acp(ProfileId)`.
The built-in value identifies a built-in agent.
The profile ID identifies the approved local profile for a custom agent.
The layer projects custom history into the same [`ThreadSummary` and `StoredEvent` types](../event.rs) used for built-in sessions.
It routes start, send, interrupt and approval responses to the runtime for the session identity.
It routes session renames to the corresponding session implementation.
Organization scope changes still use the owner and registry path described above.

The picker, sidebar, transcript and outside-access tools use this layer for their local session operations.
Keep runtime and storage dispatch in the layer so each caller can use the same session interface.
Keep the projection local so it cannot add custom rows to sync or host history.

### Current implementation

Workbench defines `SessionIdentity` and uses the custom variant to select a profile.
The dedicated [local runtime](runtime.rs) starts and resumes sessions.
Its process handle accepts prompts, interrupts and approval responses.
Custom history returns `CustomThread` and `CustomEvent` from the separate store.
The common projection and dispatcher are still the intended design.
The picker, sidebar, transcript and outside-access tools do not yet share that layer.

## Capability and boundary checks

Use the existing `Harness` trait for capability differences.
Built-in harnesses already differ in usage reads, model handling, accounts and permission modes.
The [ACP harness](../harness/local_acp.rs) implements the same trait.
It reports local-only operation and offers no plan usage reads, account folders or permission modes.

Use the purpose of a `require_builtin` guard to decide how it fits the shared layer.

- **Capability check.** Use the harness to decide if the agent supports an operation such as reading usage or accounts.
- **Local dispatch.** At a local session entry point, route the request by identity to the corresponding runtime.
  Keep built-in storage and launch helpers behind that dispatch.
- **Remote refusal.** Keep the refusal at Gateway launch and billing, cloud starts and host entry points.
  These boundaries must reject custom profiles.

## When to revisit storage

Consider a merge only for shared linked session trees, unique names across both session types or one search index.
Before merging, enforce locality and account isolation in the shared tables.
The locality check must hold for older readers of those tables too.
