#![allow(dead_code)]

use std::collections::{BTreeMap, HashMap};

use envstruct::prelude::*;

/// Every issue as `(var, code, severity, text)`, in the order they were recorded.
fn summary(issues: &[Box<dyn Issue>]) -> Vec<(String, String, Severity, String)> {
    issues
        .iter()
        .map(|issue| {
            (
                issue.var().to_owned(),
                issue.code().to_owned(),
                issue.severity(),
                issue.to_string(),
            )
        })
        .collect()
}

fn finding(
    var: &str,
    code: &str,
    severity: Severity,
    text: &str,
) -> (String, String, Severity, String) {
    (var.to_owned(), code.to_owned(), severity, text.to_owned())
}

#[derive(EnvStruct, Debug)]
struct Ports {
    ports: EnvMap<u16, String>,
}

// catches: a map that keeps the last value of a key: in name order `APP_PORTS_1` overwrites
// `APP_PORTS_01`, and `b` is lost without a word
#[test]
fn a_number_key_given_twice_is_an_error() {
    let vars = [("APP_PORTS_1", "a"), ("APP_PORTS_01", "b")];

    let err = Ports::with_prefix_from_vars("APP", vars).unwrap_err();
    let EnvStructError::DuplicateKey { var_name, first } = err else {
        panic!("not a duplicate key: {err}");
    };
    assert_eq!(var_name, "APP_PORTS_1");
    assert_eq!(first, "APP_PORTS_01");

    let (value, issues) = Ports::safe_parse(&EnvVars::from(vars), "APP");
    assert!(value.is_none());
    assert_eq!(
        summary(&issues),
        [finding(
            "APP_PORTS_1",
            "duplicate_key",
            Severity::Error,
            "`APP_PORTS_1` gives the same key as `APP_PORTS_01`",
        )]
    );
}

#[derive(EnvStruct, Debug)]
struct Names {
    names: EnvMap<String, String>,
}

// catches: raw variable names compared instead of the parsed keys: `APP_NAMES_A` and
// `APP_NAMES__A` are different names, and both keys are `A`
#[test]
fn a_string_key_given_twice_is_an_error() {
    let vars = EnvVars::from([("APP_NAMES_A", "x"), ("APP_NAMES__A", "y")]);
    let (value, issues) = Names::safe_parse(&vars, "APP");
    assert!(value.is_none());
    assert_eq!(
        summary(&issues),
        [finding(
            "APP_NAMES__A",
            "duplicate_key",
            Severity::Error,
            "`APP_NAMES__A` gives the same key as `APP_NAMES_A`",
        )]
    );
}

// catches: a duplicate check that fires for any two entries, not only two that give one key
#[test]
fn different_keys_are_kept() {
    let vars = EnvVars::from([("APP_PORTS_1", "a"), ("APP_PORTS_2", "b")]);
    let (value, issues) = Ports::safe_parse(&vars, "APP");
    let value = value.expect("distinct keys parse");
    assert_eq!(value.ports.get(&1).map(String::as_str), Some("a"));
    assert_eq!(value.ports.get(&2).map(String::as_str), Some("b"));
    assert_eq!(summary(&issues), []);
}

#[derive(EnvStruct, Debug)]
struct Tokens {
    #[env(secret)]
    tokens: EnvMap<String, String>,
}

// catches: an issue about a duplicated key that quotes a value, showing a secret token
#[test]
fn a_key_given_twice_in_a_secret_map_names_only_variables() {
    let vars = EnvVars::from([("APP_TOKENS_A", "SECRET-1"), ("APP_TOKENS__A", "SECRET-2")]);
    let (value, issues) = Tokens::safe_parse(&vars, "APP");
    assert!(value.is_none());
    let codes: Vec<_> = issues.iter().map(|issue| issue.code()).collect();
    assert_eq!(codes, ["duplicate_key"]);
    for issue in &issues {
        let text = format!("{} {:?} {:?}", issue, issue, issue.value());
        assert!(!text.contains("SECRET-"), "{text}");
    }
}

#[derive(EnvStruct, Debug)]
struct Limits {
    limits: HashMap<String, u16>,
    order: BTreeMap<String, u16>,
}

// catches: a list map that lets a later entry overwrite the earlier one, so `a=1;a=2` would
// quietly keep 2
#[test]
fn a_list_map_with_a_key_given_twice_is_an_error() {
    let vars = EnvVars::from([("APP_LIMITS", "a=1;a=2"), ("APP_ORDER", "b=1;b=2")]);
    let (value, issues) = Limits::safe_parse(&vars, "APP");
    assert!(value.is_none());
    let codes: Vec<_> = issues
        .iter()
        .map(|issue| (issue.var(), issue.code()))
        .collect();
    assert_eq!(codes, [("APP_LIMITS", "invalid"), ("APP_ORDER", "invalid")]);

    // the fail-fast parse names the variable and carries the list map's own cause
    let cases = [
        ("APP_LIMITS", "a=1;a=2", "APP_ORDER", "b=1"),
        ("APP_ORDER", "b=1;b=2", "APP_LIMITS", "a=1"),
    ];
    for (var, doubled, other_var, other_value) in cases {
        let err = Limits::with_prefix_from_vars("APP", [(var, doubled), (other_var, other_value)])
            .unwrap_err();
        let EnvStructError::ParseEnvError { var_name, .. } = &err else {
            panic!("not a parse error for `{var}`: {err}");
        };
        assert_eq!(var_name, var);
        let cause = std::error::Error::source(&err).expect("the list map's cause");
        assert_eq!(cause.to_string(), "two entries have the same key");
    }
}
