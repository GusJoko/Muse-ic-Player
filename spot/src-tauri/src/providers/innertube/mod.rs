//! InnerTube YouTube Music client for SPOT.
//!
//! **WARNING:** Unofficial API. Use at your own risk. See ADR-013.
//! - Off by default (feature flag in Settings)
//! - Personal use only, no redistribution
//! - Stream-only, no downloads to disk
//! - Fallback chain: WEB_REMIX → VISIONOS → IOS → ANDROID_VR

pub mod client;
pub mod models;
pub mod parser;
pub mod session;

pub use client::FallbackClient;
pub use models::*;
