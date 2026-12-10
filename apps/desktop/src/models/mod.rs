//! State without a view, one owner per domain (`ARCHITECTURE.md`). A model is a GPUI `Entity` that changes only
//! through its own methods. Models never reach into `workspace`, `features`, `pages` or `side`.

pub(crate) mod code_sessions;
pub(crate) mod gateway_projects;
pub(crate) mod local_clone;
pub(crate) mod plain_project;
pub(crate) mod project_create;
pub(crate) mod project_import;
pub(crate) mod project_part_writes;
pub(crate) mod project_parts;
pub(crate) mod project_parts_parse;
pub(crate) mod project_repo_base;
pub(crate) mod project_store;
pub(crate) mod project_writes;
pub(crate) mod projects_mode;
