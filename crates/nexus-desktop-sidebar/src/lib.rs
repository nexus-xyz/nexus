//! The sidebar: its view (`view.rs`: the `Sidebar` entity, what it holds and what it asks of its window), which draws
//! through its host (`host.rs`, the app's Workspace; `client_host.rs`, over the core protocol), its rows (`rows.rs`), the session tree's rules
//! (`session_tree.rs`), a Gateway project's rows and menu (`gateway_rows.rs`), and the rules for its lists: projects
//! and sections (`project_groups.rs`, `project_list.rs`, `session_sections.rs`), session order and paging
//! (`session_order.rs`, `sessions_list.rs`), and where a dragged session lands (`session_drop.rs`,
//! `session_drag_machine.rs`, `drag_edge.rs`). Also its kept folds (`folds.rs`), the edge cue (`edge_cue.rs`), its ask
//! to bring a new head into view (`reveal.rs`), select mode's picks (`picked.rs`), the More menu (`more.rs`), the new
//! design's rail (`rail.rs`), the find field (`filter.rs`), the panel's frame, org and person rows (`panel.rs`), the
//! organization switcher's menu (`org_menu.rs`), a chat's row and a section's head (`chat_rows.rs`), and the section rows that New session's chip and the session
//! menu share (`section_pick.rs`). The app's `workspace/sidebar*.rs` draw the panel from the window's data and re-export
//! what moved here at the old paths.

pub mod chat_rows;
pub mod client_host;
pub mod drag_edge;
pub mod edge_cue;
pub mod filter;
pub mod folds;
// A Gateway project's rows read the projects store; projects come to the browser in a later step.
#[cfg(feature = "native")]
pub mod gateway_rows;
pub mod hold;
pub mod host;
pub mod more;
pub mod org_menu;
pub mod panel;
pub mod picked;
pub mod project_drag;
pub mod project_groups;
// The project list merges this computer's repositories (`nexus-desktop-sessions`' repo groups).
#[cfg(feature = "native")]
pub mod project_list;
pub mod rail;
pub mod reveal;
pub mod rows;
pub mod section_pick;
pub mod session_drag;
pub mod session_drag_machine;
pub mod session_drop;
pub mod session_order;
pub mod session_sections;
pub mod session_tree;
pub mod sessions_list;
#[cfg(test)]
mod test_session;
pub mod view;
