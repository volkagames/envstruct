use envstruct::prelude::*;

/// A `Code` match of a downstream crate: the enum is `#[non_exhaustive]`, so only a match
/// with a catch-all arm compiles.
fn word(code: &Code) -> &'static str {
    match code {
        Code::Missing => "missing",
        Code::Invalid => "invalid",
        Code::Rejected => "rejected",
        Code::InvalidDefault => "invalid_default",
        Code::NotUnicode => "not_unicode",
        Code::InvalidKey => "invalid_key",
        Code::DuplicateKey { .. } => "duplicate_key",
        Code::Unknown => "unknown",
        Code::Ignored { .. } => "ignored",
        Code::Custom(_) => "custom",
    }
}

fn main() {
    let _ = word(&Code::Missing);
}
