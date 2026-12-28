-- The layouts of released versions: see `layout_tests.rs`. Each statement follows the releases that have it.
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE projects (
  id text primary key,
  name text not null,
  path text not null unique,
  added_at integer not null,
  orchestration integer not null default 0,
  pinned integer not null default 0,
  archived integer not null default 0
);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0
CREATE TABLE threads (
  id text primary key,
  project_id text not null,
  scope text not null,
  title text not null,
  agent text not null,
  model text,
  permission_mode text not null,
  via text not null,
  status text not null,
  cost_usd real not null default 0,
  native_id text not null,
  native_started integer not null default 0,
  nexus_sessions text not null default '[]',
  context_tokens integer,
  context_window integer,
  created_at integer not null,
  updated_at integer not null,
  archived integer not null default 0,
  effort text,
  worktree text,
  account text,
  fork_from text,
  seed text,
  automatic_title integer not null default 0,
  parent_thread_id text,
  spawned_by text,
  group_id text,
  depth integer not null default 0,
  delivered_seq integer not null default 0,
  orchestration integer not null default 0,
  halt text,
  listed_at integer,
  pinned integer not null default 0,
  source_thread_id text,
  limit_stop text,
  snoozed_until integer,
  settled_at integer,
  settled_by integer,
  keep_listed integer not null default 0,
  side_chat integer not null default 0,
  name text,
  pull_requests text,
  fast integer not null default 0,
  acted_at integer,
  provider text,
  handoff_from text,
  handoff_at integer,
  cross_project integer not null default 0
);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE session_start_preferences (
  scope text not null, identity text not null, project_id text not null, preference text not null,
  primary key (scope, identity, project_id)
);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE session_start_receipts (
  scope text not null, identity text not null, parent_id text not null, request_key text not null,
  primary key (scope, identity, parent_id, request_key)
);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE project_setup (
  project_id text primary key,
  script text not null
);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE project_scripts (
  project_id text primary key,
  scripts text not null
);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE project_defaults (
  project_id text primary key,
  defaults_json text not null
);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE schedules (
  id text primary key,
  scope text not null,
  project_id text not null,
  body text not null,
  token text
);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE rewound_linked_results (
  thread_id text primary key,
  seq integer not null
);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE linked_subscriptions (
  thread_id text primary key,
  after_seq integer not null
);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE linked_reports (
  id integer primary key autoincrement,
  thread_id text not null,
  after_seq integer not null,
  text text not null
);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE events (
  thread_id text not null,
  seq integer not null,
  at integer not null,
  body text not null,
  primary key (thread_id, seq)
) without rowid;
-- in v0.11.3 v0.11.4
CREATE TABLE session_sync_threads (
  thread_id text primary key,
  scope text not null,
  owner text not null,
  sync_id text not null unique,
  confirmed integer not null default 0 check (confirmed >= 0),
  epoch integer check (epoch >= 0),
  last_attempt integer not null default 0
);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE session_sync_outbox (
  thread_id text primary key,
  batch text not null
);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE session_sync_deletions (
  sync_id text primary key,
  thread_id text not null,
  scope text not null,
  owner text not null,
  last_attempt integer not null default 0
);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE code_control_settings (
  scope text not null, owner text not null, enabled integer not null check (enabled in (0,1)), heartbeat integer not null default 0,
  primary key(scope,owner)
);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE code_control_pairing_mode (
  scope text not null, owner text not null, scoped integer not null check (scoped in (0,1)),
  primary key(scope,owner)
);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE code_control_device_grants (
  scope text not null, owner text not null, device_id text not null,
  primary key(scope,owner,device_id)
);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE code_control_poll (
  thread_id text primary key, last_poll integer not null, last_lease integer not null default 0
);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE code_control_receipts (
  command_id text primary key, scope text not null, owner text not null, sync_id text not null,
  completed integer check (completed in (0,1)),
  acknowledged integer not null default 0 check (acknowledged in (0,1))
);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE code_control_choices (
  scope text not null, owner text not null, enabled integer not null check (enabled in (0,1)),
  primary key(scope,owner)
);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE computer_outbox(id text not null,scope text not null,owner text not null,kind text not null,target text not null,digest text not null,body text not null,primary key(scope,owner,kind,id));
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE computer_origin(id integer primary key check(id=1),origin text not null);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE computer_required_payers(thread_id text primary key,scope text not null,payer text not null);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE computer_identity(id integer primary key check(id=1),computer_id text not null,name text not null);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE computer_generations(scope text not null,owner text not null,generation integer not null,enabled integer not null,primary key(scope,owner));
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE computer_requests(id text primary key,scope text not null,owner text not null,request_hash text not null,target text not null,stage text not null,reply text,acknowledged integer not null default 0);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE phone_invitations(id text primary key,scope text not null,owner text not null,record text not null);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE phone_pairing_outbox(
    scope text not null,owner text not null,invite_id text not null,expires_at integer not null,record text not null,
    primary key(scope,owner,invite_id)
);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE cli_transcripts (
  thread_id text primary key,
  scope text not null,
  agent text not null,
  native_id text not null,
  read_to integer not null default 0 check (read_to >= 0),
  unique (scope, agent, native_id)
);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE hook_claims (
  hook text not null,
  thread_id text not null,
  event text not null,
  event_key text not null,
  claimed_at integer not null,
  primary key (hook, thread_id, event, event_key)
) without rowid;
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE hook_runs (
  id integer primary key autoincrement,
  hook text not null,
  event text not null,
  thread_id text not null,
  started_at integer not null,
  exit_code integer,
  timed_out integer not null default 0,
  output text not null default ''
);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE project_claude_trust (
  project_id text primary key,
  trusted integer not null,
  answered_at integer not null
);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE terminal_commands (
  id text primary key,
  scope text not null,
  identity text not null,
  thread_id text not null,
  request_id text not null,
  digest text not null,
  body text not null,
  unique(scope, identity, thread_id, request_id)
);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE terminal_command_events (
  command_id text not null,
  seq integer not null,
  at integer not null,
  kind text not null,
  body text not null,
  primary key(command_id, seq)
);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE VIRTUAL TABLE events_fts using fts5 (
  text,
  thread_id unindexed,
  seq unindexed,
  tokenize = 'trigram remove_diacritics 1'
);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE open_sessions (
  session_id text primary key,
  thread_id text not null,
  started_at integer not null
);
-- in v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE project_memory_sharing (
  project_id text primary key,
  sharing text not null,
  chosen_at integer not null
);
-- in v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1
CREATE TABLE project_links (
  gateway text not null,
  gateway_project_id text not null,
  repo_key text not null,
  local_project_id text not null,
  manual integer not null default 0,
  linked_at integer not null,
  primary key (gateway, gateway_project_id, local_project_id)
);
-- in v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE session_sync_threads (
  thread_id text primary key,
  scope text not null,
  owner text not null,
  sync_id text not null unique,
  confirmed integer not null default 0 check (confirmed >= 0),
  epoch integer check (epoch >= 0),
  last_attempt integer not null default 0
, archived_synced integer);
-- in v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE code_control_revoked_devices (
  scope text not null, owner text not null, device_id text not null,
  primary key(scope,owner,device_id)
);
-- in v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE code_control_devices (
  scope text not null, owner text not null, device_id text not null, last_used integer not null,
  primary key(scope,owner,device_id)
);
-- in v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE code_control_thread_senders (
  thread_id text primary key, scope text not null, owner text not null, device_id text not null, at integer not null
);
-- in v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE cloud_children (
  id text primary key,
  parent_thread_id text not null,
  idempotency_key text not null,
  title text not null,
  agent text not null,
  model text,
  repo text,
  depth integer not null,
  created_at integer not null,
  delivered_seq integer not null default 0,
  delivered_end integer not null default 0,
  unique (parent_thread_id, idempotency_key)
);
-- in v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1
CREATE TABLE local_children (
  session_id text primary key,
  thread_id text not null unique,
  reported_seq integer not null default 0
);
-- in v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE link_phones (
  scope text not null, owner text not null, device_id text not null, last_linked integer not null,
  primary key(scope,owner,device_id)
);
-- in v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE link_settings (key text primary key, value text not null);
-- in v0.13.0 v0.14.0-beta.1
CREATE TABLE threads (
  id text primary key,
  project_id text not null,
  scope text not null,
  title text not null,
  agent text not null,
  model text,
  permission_mode text not null,
  via text not null,
  status text not null,
  cost_usd real not null default 0,
  native_id text not null,
  native_started integer not null default 0,
  nexus_sessions text not null default '[]',
  context_tokens integer,
  context_window integer,
  created_at integer not null,
  updated_at integer not null,
  archived integer not null default 0,
  effort text,
  worktree text,
  account text,
  fork_from text,
  seed text,
  automatic_title integer not null default 0,
  parent_thread_id text,
  spawned_by text,
  group_id text,
  depth integer not null default 0,
  delivered_seq integer not null default 0,
  orchestration integer not null default 0,
  halt text,
  listed_at integer,
  pinned integer not null default 0,
  source_thread_id text,
  limit_stop text,
  snoozed_until integer,
  settled_at integer,
  settled_by integer,
  keep_listed integer not null default 0,
  side_chat integer not null default 0,
  name text,
  pull_requests text,
  fast integer not null default 0,
  acted_at integer,
  provider text,
  handoff_from text,
  handoff_at integer,
  cross_project integer not null default 0,
  idle_reaped integer not null default 0
);
-- in v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE code_control_gone (
  sync_id text primary key, at integer not null
);
-- in v0.14.0
CREATE TABLE threads (
  id text primary key,
  project_id text not null,
  scope text not null,
  title text not null,
  agent text not null,
  model text,
  permission_mode text not null,
  via text not null,
  status text not null,
  cost_usd real not null default 0,
  native_id text not null,
  native_started integer not null default 0,
  nexus_sessions text not null default '[]',
  context_tokens integer,
  context_window integer,
  created_at integer not null,
  updated_at integer not null,
  archived integer not null default 0,
  effort text,
  worktree text,
  account text,
  fork_from text,
  seed text,
  automatic_title integer not null default 0,
  parent_thread_id text,
  spawned_by text,
  group_id text,
  depth integer not null default 0,
  delivered_seq integer not null default 0,
  orchestration integer not null default 0,
  halt text,
  listed_at integer,
  pinned integer not null default 0,
  source_thread_id text,
  limit_stop text,
  snoozed_until integer,
  settled_at integer,
  settled_by integer,
  keep_listed integer not null default 0,
  side_chat integer not null default 0,
  name text,
  pull_requests text,
  fast integer not null default 0,
  acted_at integer,
  provider text,
  handoff_from text,
  handoff_at integer,
  cross_project integer not null default 0,
  idle_reaped integer not null default 0,
  merged_head text
);
-- in v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5
CREATE TABLE threads (
  id text primary key,
  project_id text not null,
  scope text not null,
  title text not null,
  agent text not null,
  model text,
  permission_mode text not null,
  via text not null,
  status text not null,
  cost_usd real not null default 0,
  native_id text not null,
  native_started integer not null default 0,
  nexus_sessions text not null default '[]',
  context_tokens integer,
  context_window integer,
  created_at integer not null,
  updated_at integer not null,
  archived integer not null default 0,
  effort text,
  worktree text,
  account text,
  fork_from text,
  seed text,
  automatic_title integer not null default 0,
  parent_thread_id text,
  spawned_by text,
  group_id text,
  depth integer not null default 0,
  delivered_seq integer not null default 0,
  orchestration integer not null default 0,
  halt text,
  listed_at integer,
  pinned integer not null default 0,
  source_thread_id text,
  limit_stop text,
  snoozed_until integer,
  settled_at integer,
  settled_by integer,
  keep_listed integer not null default 0,
  side_chat integer not null default 0,
  name text,
  pull_requests text,
  fast integer not null default 0,
  acted_at integer,
  provider text,
  handoff_from text,
  handoff_at integer,
  cross_project integer not null default 0,
  -- Durable permission to resume a non-live parent for child results.
  idle_reaped integer not null default 0,
  merged_head text
);
-- in v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE inbox (
  id integer primary key,
  thread_id text not null,
  sender_id text not null,
  sender_title text not null,
  relation text not null,
  body text not null,
  idem_key text,
  state text not null,
  reason text,
  created_at integer not null,
  expires_at integer not null,
  delivered_seq integer,
  counted integer not null default 1, kind text not null default 'message', detail text,
  unique (sender_id, thread_id, idem_key)
);
-- in v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE grok_memory_rules (
    thread_id text primary key,
    native_id text not null
);
-- in v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE local_bot_runs (
  run_id text primary key,
  scope text not null,
  body text not null
);
-- in v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE folder_setup_runs (
  folder text primary key,
  run text not null
);
-- in v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE pushed_branches (
  thread_id text not null,
  host text not null,
  repository text not null,
  branch text not null,
  at integer not null,
  primary key (thread_id, host, repository, branch)
);
-- in v0.15.2-beta.3
CREATE TABLE custom_threads (
  id text primary key not null,
  scope text not null check(length(trim(scope))>0),
  installation blob not null check(length(installation)=16 and installation<>zeroblob(16)),
  owner blob not null check(length(owner)=16 and owner<>zeroblob(16)),
  profile text not null check(length(profile)>0),
  revision text not null check(length(revision)>0),
  native_id text not null check(length(native_id)>0),
  project_id text not null,
  title text not null,
  status text not null,
  unique(scope,installation,owner,profile,native_id)
);
-- in v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE custom_events (
  thread_id text not null,
  seq integer not null,
  at integer not null,
  body text not null,
  primary key(thread_id,seq)
);
-- in v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE local_children (
  session_id text primary key,
  thread_id text not null unique,
  reported_seq integer not null default 0,
  reports_blocked integer not null default 0
);
-- in v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1
CREATE TABLE custom_threads (
  id text primary key not null,
  scope text not null check(length(trim(scope))>0),
  installation blob not null check(length(installation)=16 and installation<>zeroblob(16)),
  owner blob not null check(length(owner)=16 and owner<>zeroblob(16)),
  profile text not null check(length(profile)>0),
  revision text not null check(length(revision)>0),
  native_id text check(length(native_id)>0),
  project_id text not null,
  title text not null,
  status text not null,
  run_token blob,
  unique(scope,installation,owner,profile,native_id)
);
-- in v0.15.2-beta.9 v0.15.2-beta.10
CREATE TABLE threads (
  id text primary key,
  project_id text not null,
  scope text not null,
  title text not null,
  agent text not null,
  model text,
  permission_mode text not null,
  via text not null,
  status text not null,
  cost_usd real not null default 0,
  native_id text not null,
  native_started integer not null default 0,
  nexus_sessions text not null default '[]',
  context_tokens integer,
  context_window integer,
  created_at integer not null,
  updated_at integer not null,
  archived integer not null default 0,
  effort text,
  worktree text,
  account text,
  account_pinned integer not null default 0,
  fork_from text,
  seed text,
  automatic_title integer not null default 0,
  parent_thread_id text,
  spawned_by text,
  group_id text,
  depth integer not null default 0,
  delivered_seq integer not null default 0,
  orchestration integer not null default 0,
  halt text,
  listed_at integer,
  pinned integer not null default 0,
  source_thread_id text,
  limit_stop text,
  snoozed_until integer,
  settled_at integer,
  settled_by integer,
  keep_listed integer not null default 0,
  side_chat integer not null default 0,
  name text,
  pull_requests text,
  fast integer not null default 0,
  acted_at integer,
  provider text,
  handoff_from text,
  handoff_at integer,
  cross_project integer not null default 0,
  -- Durable permission to resume a non-live parent for child results.
  idle_reaped integer not null default 0,
  merged_head text
);
-- in v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE session_start_places (
  scope text not null, identity text not null, project_id text not null, place text not null,
  primary key (scope, identity, project_id)
);
-- in v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE linked_report_texts (
  thread_id text not null,
  id integer not null,
  parent_thread_id text not null,
  text text not null,
  tests text,
  primary key (thread_id, id)
);
-- in v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE remote_control_consent (
  scope text not null, owner text not null, answer integer not null, answered_at integer not null,
  primary key(scope,owner)
);
-- in v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE session_server_sessions (
  scope text not null, owner text not null, sync_id text not null, local text not null,
  server_id text not null, sealed_deleted integer not null default 0,
  primary key(scope,owner,sync_id)
);
-- in v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE session_server_old_copies (
  scope text not null, owner text not null, server_id text not null,
  primary key(scope,owner,server_id)
);
-- in v0.15.2-beta.10 v0.15.3-beta.1
CREATE TABLE session_server_confirmed (
  scope text not null, owner text not null, sync_id text not null,
  primary key(scope,owner,sync_id)
);
-- in v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE sent_messages (
  thread_id text not null,
  message_id text not null,
  seq integer not null,
  at integer not null,
  primary key (thread_id, message_id)
);
-- in v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE queued_turns (
  thread_id text not null,
  seq integer not null,
  at integer not null,
  primary key (thread_id, seq)
);
-- in v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE threads (
  id text primary key,
  project_id text not null,
  scope text not null,
  title text not null,
  agent text not null,
  model text,
  permission_mode text not null,
  via text not null,
  status text not null,
  cost_usd real not null default 0,
  native_id text not null,
  native_started integer not null default 0,
  nexus_sessions text not null default '[]',
  context_tokens integer,
  context_window integer,
  created_at integer not null,
  updated_at integer not null,
  archived integer not null default 0,
  effort text,
  worktree text,
  account text,
  account_pinned integer not null default 0,
  fork_from text,
  seed text,
  automatic_title integer not null default 0,
  parent_thread_id text,
  spawned_by text,
  group_id text,
  depth integer not null default 0,
  delivered_seq integer not null default 0,
  orchestration integer not null default 0,
  halt text,
  listed_at integer,
  pinned integer not null default 0,
  source_thread_id text,
  limit_stop text,
  snoozed_until integer,
  settled_at integer,
  settled_by integer,
  keep_listed integer not null default 0,
  side_chat integer not null default 0,
  name text,
  pull_requests text,
  fast integer not null default 0,
  acted_at integer,
  provider text,
  handoff_from text,
  handoff_at integer,
  cross_project integer not null default 0,
  -- Durable permission to resume a non-live parent for child results.
  idle_reaped integer not null default 0,
  merged_head text,
  created_pull_requests text,
  -- The account of the last signed-in run (`store::reach`).
  owner_identity text
);
-- in v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE mcp_commands (
  project_id text not null,
  agent text not null,
  names text not null,
  at integer not null,
  primary key (project_id, agent)
);
-- in v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE code_control_grant_info (
  scope text not null, owner text not null, device_id text not null, client text, granted_at integer not null,
  primary key(scope,owner,device_id)
);
-- in v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE code_control_asks (
  scope text not null, owner text not null, device_id text not null, client text,
  asked_at integer not null, declined_at integer,
  primary key(scope,owner,device_id)
);
-- in v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE desktop_sessions (
  local text primary key, computer_id text not null
);
-- in v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE custom_threads (
  id text primary key not null,
  scope text not null check(length(trim(scope))>0),
  installation blob not null check(length(installation)=16 and installation<>zeroblob(16)),
  owner blob not null check(length(owner)=16 and owner<>zeroblob(16)),
  profile text not null check(length(profile)>0),
  revision text not null check(length(revision)>0),
  native_id text check(length(native_id)>0),
  project_id text not null,
  title text not null,
  status text not null,
  run_token blob,
  created_at integer not null default 0,
  updated_at integer not null default 0,
  archived integer not null default 0,
  pinned integer not null default 0,
  name text,
  acted_at integer,
  unique(scope,installation,owner,profile,native_id)
);
-- in v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE project_links (
  gateway text not null,
  gateway_project_id text not null,
  repo_key text not null,
  local_project_id text not null,
  manual integer not null default 0,
  linked_at integer not null,
  rev integer not null default 0,
  primary key (gateway, gateway_project_id, local_project_id)
);
-- in v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE project_link_drops (
  gateway text not null,
  local_project_id text not null,
  dropped_at integer not null,
  rev integer not null default 0,
  primary key (gateway, local_project_id)
);
-- in v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE sign_in_people (
  identity text primary key,
  person text not null
);
-- in v0.15.3-beta.3 v0.15.3-beta.4
CREATE TABLE sign_ins_earlier (identity text primary key);
-- in v0.15.3-beta.4
CREATE TABLE remote_control_turn_on_asks (
  scope text not null, owner text not null, device_id text not null,
  shown_at integer not null, quiet_until integer,
  primary key(scope,owner,device_id)
);
-- in v0.15.3-beta.4
CREATE TABLE command_answers (
  key text primary key,
  call text not null,
  answer text not null,
  at integer not null
);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE INDEX threads_scope on threads (scope, updated_at);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE INDEX threads_project on threads (project_id);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE INDEX linked_reports_thread on linked_reports (thread_id, id);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE INDEX session_sync_identity on session_sync_threads (scope, owner, last_attempt);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE INDEX session_sync_deletion_identity on session_sync_deletions (scope, owner, last_attempt);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE INDEX hook_runs_hook on hook_runs (hook, id);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE INDEX terminal_commands_thread on terminal_commands(scope, identity, thread_id);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE INDEX threads_parent on threads (parent_thread_id);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE UNIQUE INDEX threads_name_lower on threads (lower(name)) where name is not null;
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE INDEX events_lasting_rewind on events (thread_id, seq) where (json_extract(body, '$.kind') in ('commands', 'backgroundTasks', 'connection', 'rewind')
          or (json_extract(body, '$.kind') = 'tool' and json_extract(body, '$.name') = 'TodoWrite'));
-- in v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE INDEX cloud_children_parent on cloud_children (parent_thread_id, created_at);
-- in v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE INDEX threads_idle_reaped on threads (scope) where idle_reaped = 1;
-- in v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE INDEX events_session_messages on events (thread_id, seq, at, body)
             where case when json_valid(body) then
                 json_extract(body, '$.kind') = 'user' and json_extract(body, '$.from.kind') = 'session'
             end;
-- in v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE INDEX events_setup on events (thread_id, seq) where body like '{"kind":"setup"%';
-- in v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE INDEX inbox_pending on inbox (thread_id, state, id);
-- in v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE INDEX inbox_expiry on inbox (state, expires_at);
-- in v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE INDEX events_watch_turns on events (thread_id, seq, body) where case when json_valid(body) then json_extract(body, '$.kind') = 'watchTurn' end;
-- in v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE INDEX threads_result_resume_held on threads (scope) where idle_reaped = 2;
-- in v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE INDEX sent_messages_at on sent_messages (at);
-- in v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE UNIQUE INDEX custom_threads_name on custom_threads(lower(name)) where name is not null;
-- in v0.15.3-beta.4
CREATE INDEX command_answers_at on command_answers (at);
-- in v0.11.3 v0.11.4 v0.12.0-beta.1 v0.12.0 v0.13.0 v0.14.0-beta.1 v0.14.0 v0.15.0 v0.15.1 v0.15.2-beta.1 v0.15.2-beta.3 v0.15.2-beta.5 v0.15.2-beta.9 v0.15.2-beta.10 v0.15.3-beta.1 v0.15.3-beta.2 v0.15.3-beta.3 v0.15.3-beta.4
CREATE TRIGGER events_fts_thread_gone after delete on threads begin
  delete from events_fts where thread_id = old.id;
end;
