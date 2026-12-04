//! Organ definition files, WAV sampler metadata and temperaments.
//!
//! Seeded from Module 1 of the OrganCraft planning doc (2026-12-02). No GrandOrgue code is
//! used here (GrandOrgue is GPL); the ODF reader is written against real sample sets.
#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::todo,
    clippy::unimplemented
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod odf;
pub mod riff;
pub mod temperament;
pub mod writer;
