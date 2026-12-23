//! The plain data of Code sessions: what the workbench reports ([`event`]), how linked sessions nest
//! ([`session_tree`]), the rule for a session's name ([`session_name`]), how a streamed reply shows ([`reply_reveal`]),
//! and the small types those name.
//!
//! It also holds the rules that read a session's log, so every app reads it the same way: its agents
//! ([`crew_fold`]), where a sub-agent's events go ([`subagent`]), the messages that wait ([`queued_delivery`]), a cut
//! turn ([`interrupt`]), linked sessions' results ([`session_results`]), the setup script ([`setup_timeline`]), how work folds into cards ([`work_folds`]) and what an
//! opened call shows ([`tool_rows`]). [`voice_summary`] is the card a voice call leaves.
//!
//! No I/O: nothing here reads files, runs processes or opens connections, so the crate builds for every target,
//! WebAssembly included. Desktop and the browser app share it. `nexus-workbench` re-exports each module at its old
//! path, and keeps the methods that touch the computer as extension traits (`SessionAgentExt`, `HostOfRepo`).
//!
//! What the sidebar reads is here too: what a session asks of the person ([`attention`], [`limit_stop`]), its crew line
//! ([`crew_chips`], [`crew`]), a Code session and its project ([`code_sessions`], [`plain_project`]), its pickers'
//! values ([`picker_values`]) and a custom agent's artwork ([`profile_image`]).
//!
//! So are the rules of the message box: Enter and Tab in a list ([`markdown_newline`], [`markdown_indent`]), the word
//! being typed ([`mention_text`]), drafts ([`composer_drafts`]), messages that wait ([`chat_queue`], [`queued_edit`]),
//! files ([`attachments`], [`attachment_upload`]) and the "/" menu ([`slash`], [`code_skills`]). Its pickers: models
//! ([`code_picker`]), reasoning levels ([`effort`], [`model_levels`]) and fast mode ([`fast_mode`]). What each agent
//! offers is in [`agent_facts`].

pub mod app_actions;
pub mod attention;
pub mod branch_changes;
pub mod event;
pub mod limit_stop;
pub mod mode_words;
pub mod model_label;
pub mod placement;
pub mod reply_paragraphs;
pub mod reply_reveal;
pub mod session_choice;
pub mod session_name;
pub mod session_tree;
pub mod snooze;
pub mod source_host;
pub mod turn_files;
pub mod voice_summary;

// What the sidebar reads.
pub mod code_sessions;
pub mod crew;
pub mod crew_chips;
pub mod picker_values;
pub mod plain_project;
pub mod profile_image;

// What reads a session's log.
pub mod cite;
pub mod context_breakdown;
pub mod crew_fold;
pub mod diff_comment;
pub mod find;
pub mod interrupt;
pub mod notice_text;
pub mod prompt_cache;
pub mod queued_delivery;
pub mod result_text;
pub mod send_step;
pub mod session_lines;
pub mod session_results;
pub mod setup_timeline;
pub mod subagent;
pub mod tool_rows;
pub mod work_folds;

// What the message box reads.
pub mod agent_facts;
pub mod attachment_upload;
pub mod attachments;
pub mod chat_queue;
pub mod code_picker;
pub mod code_skills;
pub mod composer_drafts;
pub mod effort;
pub mod fast_mode;
pub mod markdown_indent;
pub mod markdown_newline;
pub mod mention_text;
pub mod model_levels;
pub mod queued_edit;
pub mod slash;
