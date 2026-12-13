//! The kanban board OrganCraft's Sample Set page draws, with the theme tokens and widgets it
//! needs: vendored from `craft-biz-ui` (sandraschi/craft-biz, rev ff7692f, same author,
//! MIT OR Apache-2.0) so the repository builds without a git dependency on a private-fleet
//! repo. `kanban.rs`, `theme.rs` and `widgets.rs` are unchanged copies except for one test that
//! needed the rest of the kit; take fixes from upstream by copying the files again.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

pub mod kanban;
pub mod theme;
pub mod widgets;

pub use theme::Tone;
