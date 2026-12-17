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
struct Root {
    #[env(flatten)]
    labels: Option<EnvMap<String, u16>>,
}

// Catches: a map at the root named `_*`, which no key it reads matches, so the field was `None`
// while the map itself reads every variable.
#[test]
fn an_optional_map_at_the_root_is_read_when_any_variable_is_set() {
    let config = Root::from_vars([("A", "1")]).unwrap();
    assert_eq!(config.labels.unwrap().get("A"), Some(&1));

    let vars = EnvVars::from([("A", "1")]);
    let (value, issues) = Root::safe_parse(&vars, "");
    assert!(issues.is_empty());
    assert_eq!(value.unwrap().labels.unwrap().get("A"), Some(&1));
}

// Catches: matching a key without its `_` separator, which would read `APP_LABELSX` as a key.
#[test]
fn a_name_that_only_starts_like_the_map_is_not_a_key() {
    let vars = EnvVars::from([("APP_LABELSX", "1")]);
    let config = Labelled::parse_from_env_vars(&vars, "APP", None).unwrap();
    assert!(config.labels.is_none());

    let (value, issues) = Labelled::safe_parse(&vars, "APP");
    assert!(issues.is_empty());
    assert!(value.unwrap().labels.is_none());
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

    // Catches: skipping a key name that is not valid unicode when deciding whether the map is
    // set, which would turn the field into a silent `None`.
    #[test]
    fn a_not_unicode_key_under_an_optional_map_is_an_error() {
        let vars = || {
            EnvVars::from([(
                OsString::from_vec(b"APP_LABELS_\xff".to_vec()),
                OsString::from("1"),
            )])
        };
        let res = Labelled::parse_from_env_vars(&vars(), "APP", None);
        assert!(matches!(
            res.err().unwrap(),
            EnvStructError::InvalidKeyFormat(_)
        ));

        let (value, issues) = Labelled::safe_parse(&vars(), "APP");
        assert!(value.is_none());
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].code(), "invalid_key");
        assert_eq!(issues[0].severity(), Severity::Error);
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

    /// The value `1` followed by a byte that is not valid unicode.
    fn bad() -> OsString {
        OsString::from_vec(vec![0x31, 0xff])
    }

    // Catches: an empty-value check that drops a value which is not valid unicode, turning the
    // map entry into no entry and losing the error.
    #[test]
    fn a_not_unicode_map_value_is_an_error() {
        let vars = EnvVars::from([(OsString::from("APP_LABELS_A"), bad())]);
        let (value, issues) = Labelled::safe_parse(&vars, "APP");
        assert!(value.is_none());
        assert_eq!(
            summary(&issues),
            vec![issue("APP_LABELS_A", "not_unicode", Severity::Error)]
        );
    }

    #[derive(EnvStruct, Debug)]
    struct Db {
        host: String,
        port: u16,
    }

    #[derive(EnvStruct, Debug)]
    struct App {
        db: Option<Db>,
    }

    // Catches: an empty-value check that counts a value which is not valid unicode as unset, so
    // the nested optional struct became a silent `None`.
    #[test]
    fn a_not_unicode_value_makes_a_nested_option_present() {
        let vars = EnvVars::from([
            (OsString::from("APP_DB_HOST"), bad()),
            (OsString::from("APP_DB_PORT"), OsString::from("1")),
        ]);
        let (value, issues) = App::safe_parse(&vars, "APP");
        assert!(value.is_none());
        assert_eq!(
            summary(&issues),
            vec![issue("APP_DB_HOST", "not_unicode", Severity::Error)]
        );
    }

    #[derive(EnvStruct, Debug)]
    struct Config {
        port: u16,
    }

    // Catches: an empty-value check that skips a value which is not valid unicode, so a mistyped
    // variable holding one was not reported as unknown.
    #[test]
    fn a_not_unicode_value_is_still_an_unknown_var() {
        let vars = EnvVars::from([
            (OsString::from("APP_PORT"), OsString::from("1")),
            (OsString::from("APP_PROT"), bad()),
        ]);
        let unknown = Config::unknown_vars(&vars, "APP", "APP_").unwrap();
        let names: Vec<_> = unknown.iter().map(|issue| issue.var()).collect();
        assert_eq!(names, ["APP_PROT"]);
    }
}
