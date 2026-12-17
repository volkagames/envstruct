// The README is the crate's documentation, so its examples run as doctests. They use the types of
// the default features, so it is included only where those are on.
#![cfg_attr(
    all(feature = "url", feature = "humantime", feature = "bytesize"),
    doc = include_str!("../README.md")
)]
#![cfg_attr(docsrs, feature(doc_cfg))]
#![allow(internal_features)]
#![cfg_attr(
    not(test),
    deny(
        clippy::disallowed_methods,
        clippy::expect_used,
        clippy::indexing_slicing,
        clippy::panic,
        clippy::todo,
        clippy::unimplemented,
        clippy::unreachable,
        clippy::unwrap_used
    )
)]

mod env_json;
mod env_map;
mod env_struct;
mod env_vars;
mod error;
mod issue;
mod parse_nested;
mod parse_primitive;
mod secret;
mod usage;
mod with_from_str;
mod with_json;

pub use env_map::*;
pub use env_struct::*;
pub use env_vars::*;
pub use error::*;
pub use issue::*;
pub use parse_nested::*;
pub use parse_primitive::*;
pub use secret::*;
pub use usage::*;
pub use with_from_str::*;
// the module exists only with the feature: a glob of a missing module fails the build
#[cfg(feature = "serde_json")]
pub use {env_json::*, with_json::*};

pub use envstruct_derive::*;

/// The `prelude` module re-exports common items for easy inclusion.
pub mod prelude {
    pub use super::{
        env_map::*, env_struct::*, env_vars::*, error::*, issue::*, parse_nested::*,
        parse_primitive::*, secret::*, usage::*, with_from_str::*,
    };
    // the two modules exist only with the feature: a glob of a missing module fails the build
    #[cfg(feature = "serde_json")]
    pub use super::{env_json::*, with_json::*};
    pub use envstruct_derive::*;
}

// re-export

/// Re-export of the `bytesize` crate if the `bytesize` feature is enabled.
#[cfg(feature = "bytesize")]
pub use bytesize::{self, ByteSize};

/// Re-export of the `chrono` crate if the `chrono` feature is enabled.
#[cfg(feature = "chrono")]
pub use chrono::{self, DateTime, TimeZone, Utc};

/// Re-export of the `humantime` crate if the `humantime` feature is enabled.
#[cfg(feature = "humantime")]
pub use humantime::{self, Duration};

/// Re-export of the `jiff` crate if the `jiff` feature is enabled.
///
/// Only the crate itself is re-exported: `DateTime`, `Utc` and `Span` would
/// collide with the flat `chrono` and `humantime` re-exports above.
#[cfg(feature = "jiff")]
pub use jiff;

/// Re-export of the `url` crate if the `url` feature is enabled.
#[cfg(feature = "url")]
pub use url::{self, Url};

/// Re-export of the `regex` crate if the `regex` feature is enabled.
#[cfg(feature = "regex")]
pub use regex::{self, Regex};

/// Re-export of the `serde_json` crate if the `serde_json` feature is enabled.
#[cfg(feature = "serde_json")]
pub use serde_json::{self, Value};
