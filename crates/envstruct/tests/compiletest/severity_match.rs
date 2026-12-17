use envstruct::prelude::*;

/// A `Severity` match of a downstream crate: the enum is `#[non_exhaustive]`, so only a match
/// with a catch-all arm compiles.
fn weight(severity: Severity) -> u8 {
    match severity {
        Severity::Error => 2,
        Severity::Warning => 1,
    }
}

fn main() {
    let _ = weight(Severity::Error);
}
