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
struct Port {
    port: Option<u16>,
}

// catches: `PORT=` reaching the number parser as an empty string, so the field failed with
// `ParseEnvError` instead of reading as unset and coming out `None`.
#[test]
fn an_empty_value_leaves_an_option_none() {
    assert_eq!(Port::from_vars([("PORT", "")]).unwrap().port, None);
    assert_eq!(Port::from_vars([("PORT", "  ")]).unwrap().port, None);

    // the accepted case beside it: a value that is not whitespace still parses
    assert_eq!(Port::from_vars([("PORT", "8")]).unwrap().port, Some(8));
}

#[derive(EnvStruct, Debug)]
struct Name {
    name: Option<String>,
}

// catches: the retired behaviour itself, `NAME=` becoming `Some("")`: an empty string is no
// value, the field is `None`.
#[test]
fn an_empty_value_leaves_an_optional_string_none() {
    assert_eq!(Name::from_vars([("NAME", "")]).unwrap().name, None);

    // the accepted case beside it
    assert_eq!(
        Name::from_vars([("NAME", "x")]).unwrap().name.as_deref(),
        Some("x")
    );
}

#[derive(EnvStruct, Debug)]
struct Defaulted {
    #[env(default = 8080)]
    port: u16,
}

// catches: the default applying only to a literal `VarError::NotPresent`, so `PORT=` failed to
// parse as a number instead of taking 8080.
#[test]
fn an_empty_value_takes_the_declared_default() {
    assert_eq!(Defaulted::from_vars([("PORT", "")]).unwrap().port, 8080);
    assert_eq!(Defaulted::from_vars([("PORT", "  ")]).unwrap().port, 8080);

    // the accepted case beside it: a real value still wins over the default
    assert_eq!(Defaulted::from_vars([("PORT", "9")]).unwrap().port, 9);
}

#[derive(EnvStruct, Debug)]
struct Required {
    port: u16,
}

// catches: `PORT=` reported as `ParseEnvError` rather than `MissingEnvVar`, and the `missing`
// text not naming the empty value.
#[test]
fn an_empty_value_is_missing_for_a_required_field() {
    let err = Required::from_vars([("PORT", "")]).unwrap_err();
    assert!(matches!(err, EnvStructError::MissingEnvVar(name) if name == "PORT"));

    let vars = EnvVars::from([("PORT", "")]);
    let (value, issues) = Required::safe_parse(&vars, "");
    assert!(value.is_none());
    assert_eq!(
        summary(&issues),
        vec![issue("PORT", "missing", Severity::Error)]
    );
    assert_eq!(issues[0].to_string(), "`PORT` is not set or is empty");

    // the accepted case beside it
    assert_eq!(Required::from_vars([("PORT", "9")]).unwrap().port, 9);
}

#[derive(EnvStruct, Debug)]
struct List {
    #[env(default = "")]
    list: Vec<String>,
}

// catches: the empty-means-unset rule swallowing a declared `default = ""`: the default is the
// program's own value and still applies, so `LIST=` gives an empty list, not `missing`.
#[test]
fn an_empty_declared_default_still_applies() {
    let empty: Vec<String> = Vec::new();
    assert_eq!(List::from_vars([("LIST", "")]).unwrap().list, empty);

    // the accepted case beside it: a set list still parses
    assert_eq!(List::from_vars([("LIST", "a,b")]).unwrap().list, ["a", "b"]);
}

#[derive(EnvStruct, Debug)]
struct Ports {
    ports: EnvMap<String, u16>,
}

// catches: an empty `APP_PORTS_HTTPS=` kept as a map entry that cannot parse, instead of the
// entry being skipped as unset.
#[test]
fn an_empty_value_is_no_map_entry() {
    for empty in ["", "  "] {
        let config = Ports::with_prefix_from_vars(
            "APP",
            [("APP_PORTS_HTTP", "80"), ("APP_PORTS_HTTPS", empty)],
        )
        .unwrap();
        assert_eq!(config.ports.len(), 1, "{empty:?}");
        // the accepted case beside it: a non-empty entry is the one entry
        assert_eq!(config.ports.get("HTTP"), Some(&80), "{empty:?}");
        assert_eq!(config.ports.get("HTTPS"), None, "{empty:?}");
    }
}

#[derive(EnvStruct, Debug)]
struct Labels {
    labels: Option<EnvMap<String, u16>>,
}

// catches: an optional map counting an entry left empty as set, so all-empty `APP_LABELS_*` gave
// `Some` of an empty map instead of `None`.
#[test]
fn an_optional_map_with_only_empty_entries_is_none() {
    let vars = EnvVars::from([("APP_LABELS_A", ""), ("APP_LABELS_B", " ")]);
    let (value, issues) = Labels::safe_parse(&vars, "APP");
    assert!(value.unwrap().labels.is_none());
    assert!(issues.is_empty());

    // the accepted case beside it: one entry really set makes the map present
    let vars = EnvVars::from([("APP_LABELS_A", "1"), ("APP_LABELS_B", "")]);
    let (value, issues) = Labels::safe_parse(&vars, "APP");
    assert!(issues.is_empty());
    let labels = value.unwrap().labels.unwrap();
    assert_eq!(labels.len(), 1);
    assert_eq!(labels.get("A"), Some(&1));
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

// catches: a variable left empty counting as read when deciding whether a nested optional struct
// is present, so all-empty `APP_DB_*` produced a section failing on every field instead of
// `None`.
#[test]
fn a_nested_option_with_only_empty_values_is_none() {
    for empty in ["", "  "] {
        let vars = EnvVars::from([("APP_DB_HOST", empty), ("APP_DB_PORT", empty)]);
        let (value, issues) = App::safe_parse(&vars, "APP");
        assert!(value.unwrap().db.is_none(), "{empty:?}");
        assert!(issues.is_empty(), "{empty:?}");
    }

    // the accepted case beside it: one variable really set makes the section present, and an
    // empty or absent second one is `missing`, not skipped
    for port in [None, Some("")] {
        let vars: EnvVars = match port {
            None => EnvVars::from([("APP_DB_HOST", "db")]),
            Some(port) => EnvVars::from([("APP_DB_HOST", "db"), ("APP_DB_PORT", port)]),
        };
        let (value, issues) = App::safe_parse(&vars, "APP");
        assert!(value.is_none(), "{port:?}");
        assert_eq!(
            summary(&issues),
            vec![issue("APP_DB_PORT", "missing", Severity::Error)],
            "{port:?}"
        );
    }
}

#[derive(EnvStruct, Debug)]
struct Config {
    port: u16,
}

// catches: `unknown_vars` warning about a variable left empty by compose or Helm: an empty
// value counts as unset, so the variable was never meant to be read and is not unknown either.
#[test]
fn an_empty_value_is_not_an_unknown_var() {
    for empty in ["", "  "] {
        let vars = EnvVars::from([("APP_PORT", "1"), ("APP_PROT", empty), ("APP_TYPO", "1")]);
        let unknown = Config::unknown_vars(&vars, "APP", "APP_").unwrap();
        let names: Vec<_> = unknown.iter().map(|issue| issue.var()).collect();
        assert_eq!(names, ["APP_TYPO"], "{empty:?}");
    }

    // the accepted case beside it: a typo with a real value is still listed
    let vars = EnvVars::from([("APP_PORT", "1"), ("APP_PROT", "2")]);
    let unknown = Config::unknown_vars(&vars, "APP", "APP_").unwrap();
    let names: Vec<_> = unknown.iter().map(|issue| issue.var()).collect();
    assert_eq!(names, ["APP_PROT"]);
}

#[derive(EnvStruct, Debug)]
struct Mail {
    #[env(gate)]
    enabled: bool,
}

#[derive(EnvStruct, Debug)]
struct MailOff {
    #[env(gate, default = false)]
    enabled: bool,
}

// catches: the empty-means-unset rule not reaching a gate: `APP_MAIL_ENABLED=` would reach the
// bool parser and fail as invalid instead of reading as the required variable being missing.
#[test]
fn an_empty_gate_without_a_default_is_missing() {
    let vars = EnvVars::from([("APP_MAIL_ENABLED", "")]);
    let (value, issues) = Mail::safe_parse(&vars, "APP_MAIL");
    assert!(value.is_none());
    assert_eq!(
        summary(&issues),
        vec![issue("APP_MAIL_ENABLED", "missing", Severity::Error)]
    );

    // the accepted case beside it: a real value still switches the gate
    let vars = EnvVars::from([("APP_MAIL_ENABLED", "true")]);
    let (value, issues) = Mail::safe_parse(&vars, "APP_MAIL");
    assert!(issues.is_empty());
    assert!(value.unwrap().enabled);
}

// catches: an empty value skipping a declared default on a gate, so the section switched on
// where `default = false` says off.
#[test]
fn an_empty_gate_with_a_default_is_off() {
    let vars = EnvVars::from([("APP_MAIL_ENABLED", "")]);
    let (value, issues) = MailOff::safe_parse(&vars, "APP_MAIL");
    assert!(issues.is_empty());
    assert!(!value.unwrap().enabled);

    // the accepted case beside it
    let vars = EnvVars::from([("APP_MAIL_ENABLED", "true")]);
    let (value, issues) = MailOff::safe_parse(&vars, "APP_MAIL");
    assert!(issues.is_empty());
    assert!(value.unwrap().enabled);
}
