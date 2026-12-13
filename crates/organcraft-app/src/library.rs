//! The organ library of the window's Library page: the scan lives in `organcraft-core`
//! (`organcraft_core::library`) so `organs.installed` on the command line and over MCP lists
//! the same organs.

pub(crate) use organcraft_core::library::{library_dirs, scan_all, LibraryEntry};
