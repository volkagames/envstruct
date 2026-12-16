#![allow(dead_code)]

use envstruct::prelude::*;

/// Every issue as `(var, code, severity)`, in order.
fn summary(issues: &[Box<dyn Issue>]) -> Vec<(String, String, Severity)> {
    issues
        .iter()
        .map(|issue| {
            (
                issue.var().to_owned(),
                issue.code().to_owned(),
                issue.severity(),
            )
        })
        .collect()
}

fn issue(var: &str, code: &str, severity: Severity) -> (String, String, Severity) {
    (var.to_owned(), code.to_owned(), severity)
}

#[derive(EnvStruct, Debug)]
struct Labelled {
    labels: Option<EnvMap<String, u16>>,
}

// Catches: `Option<T>` deciding "set" by a literal `var_os` of the map's `APP_LABELS_*` entry,
// which no variable has, so the map would always be `None`.
#[test]
fn an_optional_map_is_none_unset_and_some_when_a_key_is_set() {
    let none = EnvVars::from([("APP_OTHER", "1")]);
    let config = Labelled::parse_from_env_vars(&none, "APP", None).unwrap();
    assert!(config.labels.is_none());
    let (value, issues) = Labelled::safe_parse(&none, "APP");
    assert!(issues.is_empty());
    assert!(value.unwrap().labels.is_none());

    let set = EnvVars::from([("APP_LABELS_A", "1")]);
    let config = Labelled::parse_from_env_vars(&set, "APP", None).unwrap();
    let labels = config.labels.unwrap();
    assert_eq!(labels.len(), 1);
    assert_eq!(labels.get("A"), Some(&1));

    let (value, issues) = Labelled::safe_parse(&set, "APP");
    assert!(issues.is_empty());
    let labels = value.unwrap().labels.unwrap();
    assert_eq!(labels.len(), 1);
    assert_eq!(labels.get("A"), Some(&1));
}

// Catches: the same literal `var_os` check, which turned a map value that does not parse into a
// silent `None` and lost the error.
#[test]
fn an_optional_map_with_a_bad_value_is_an_error() {
    let vars = EnvVars::from([("APP_LABELS_A", "x")]);
    let res = Labelled::parse_from_env_vars(&vars, "APP", None);
    assert!(matches!(
        res.err().unwrap(),
        EnvStructError::ParseEnvError { var_name, .. } if var_name == "APP_LABELS_A"
    ));

    let (value, issues) = Labelled::safe_parse(&vars, "APP");
    assert!(value.is_none());
    assert_eq!(
        summary(&issues),
        vec![issue("APP_LABELS_A", "invalid", Severity::Error)]
    );
}

#[derive(EnvStruct, Debug)]
struct Defaulted {
    #[env(default = 7)]
    n: u16,
}

// Catches: an over-broad fix that stops an unset variable from taking its default.
#[test]
fn an_unset_value_still_takes_its_default() {
    let vars = EnvVars::from([("APP_OTHER", "1")]);
    let config = Defaulted::parse_from_env_vars(&vars, "APP", None).unwrap();
    assert_eq!(config.n, 7);

    let (value, issues) = Defaulted::safe_parse(&vars, "APP");
    assert!(issues.is_empty());
    assert_eq!(value.unwrap().n, 7);
}

#[cfg(unix)]
mod unicode {
    use super::*;
    use std::{ffi::OsString, os::unix::ffi::OsStringExt};

    #[derive(EnvStruct, Debug)]
    struct Required {
        n: u16,
    }

    /// `APP_N` holding `1` followed by a byte that is not valid unicode.
    fn not_unicode() -> EnvVars {
        EnvVars::from([(
            OsString::from("APP_N"),
            OsString::from_vec(vec![0x31, 0xff]),
        )])
    }

    // Catches: `parse_var` falling back to the default on any `VarError`, `NotUnicode` included,
    // which replaced the value by 7 with no issue.
    #[test]
    fn a_not_unicode_value_is_an_error_even_with_a_default() {
        let res = Defaulted::parse_from_env_vars(&not_unicode(), "APP", None);
        assert!(matches!(
            res.err().unwrap(),
            EnvStructError::InvalidVarFormat(var_name) if var_name == "APP_N"
        ));

        let (value, issues) = Defaulted::safe_parse(&not_unicode(), "APP");
        assert!(value.is_none());
        assert_eq!(
            summary(&issues),
            vec![issue("APP_N", "not_unicode", Severity::Error)]
        );
    }

    // A control: without a default a not-unicode value was an error before the fix and stays one.
    #[test]
    fn a_not_unicode_value_without_a_default_is_an_error() {
        let res = Required::parse_from_env_vars(&not_unicode(), "APP", None);
        assert!(matches!(
            res.err().unwrap(),
            EnvStructError::InvalidVarFormat(var_name) if var_name == "APP_N"
        ));

        let (value, issues) = Required::safe_parse(&not_unicode(), "APP");
        assert!(value.is_none());
        assert_eq!(
            summary(&issues),
            vec![issue("APP_N", "not_unicode", Severity::Error)]
        );
    }
}
