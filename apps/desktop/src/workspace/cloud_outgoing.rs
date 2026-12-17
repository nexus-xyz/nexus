//! The queue rows of messages on their way to another machine. The outbox they come from is
//! `nexus_desktop_sessions::outgoing`; these are its tests through the view.

#[cfg(test)]
#[path = "cloud_outgoing_tests.rs"]
mod view_tests;
