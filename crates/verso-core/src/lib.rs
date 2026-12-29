//! Verso's shared core: the document engine, library, store, annotations,
//! dictionary, sync, OPDS, stats, online lookup, KOReader import, i18n
//! machinery, reader rules and the shared leaf helpers every Verso app uses.
//!
//! This crate never names an app, a platform or a screen.

/// The version of the shared code, which is the e-reader app's. The phone app
/// has one of its own.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub mod annotations;
/// Playback rules every app that plays audiobooks shares.
#[cfg(feature = "audio")]
pub mod audio;
pub mod clock;
pub mod config;
pub mod device;
pub mod dictionary;
pub mod disk;
pub mod document;
pub mod download;
mod entropy;
pub mod geom;
pub mod gfx;
pub mod guide;
pub mod host;
pub mod i18n;
pub mod koreader;
pub mod library;
pub mod lock;
pub mod markdown;
mod memory;
pub mod net;
pub mod network;
pub mod online;
pub mod opds;
pub mod page_layout;
pub mod paths;
pub mod perf;
pub mod reader;
pub mod report;
pub mod stats;
pub mod store;
pub mod storyteller;
pub mod sync;
