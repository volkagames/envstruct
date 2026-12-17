use envstruct::prelude::*;

/// A `BasicCode` and an `EnvStructError` match of a downstream crate: both enums are
/// `#[non_exhaustive]`, so only a match with a catch-all arm compiles.
fn word(code: &BasicCode) -> &'static str {
    match code {
        BasicCode::Missing => "missing",
        BasicCode::Invalid => "invalid",
        BasicCode::InvalidDefault => "invalid_default",
        BasicCode::NotUnicode => "not_unicode",
        BasicCode::InvalidKey => "invalid_key",
        BasicCode::DuplicateKey { .. } => "duplicate_key",
        BasicCode::Unknown => "unknown",
        BasicCode::Ignored { .. } => "ignored",
        BasicCode::Rejected => "rejected",
    }
}

fn var(err: &EnvStructError) -> &str {
    match err {
        EnvStructError::ParseEnvError { var_name, .. } => var_name,
        EnvStructError::ParseDefaultError { var_name, .. } => var_name,
        EnvStructError::MissingEnvVar(var_name) => var_name,
        EnvStructError::InvalidKeyFormat(var_name) => var_name,
        EnvStructError::InvalidVarFormat(var_name) => var_name,
        EnvStructError::DuplicateKey { var_name, .. } => var_name,
    }
}

fn main() {
    let _ = word(&BasicCode::Missing);
    let _ = var(&EnvStructError::MissingEnvVar(String::new()));
}
