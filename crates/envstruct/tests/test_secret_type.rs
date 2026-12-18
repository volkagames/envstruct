#![allow(dead_code)]

use envstruct::prelude::*;

// catches: a `Secret` whose `Debug` or `Display` writes the value instead of `<secret>`
#[derive(EnvStruct, Debug)]
struct Token {
    secret: Secret<String>,
    plain: String,
}

#[test]
fn the_debug_and_display_of_a_secret_show_no_value() {
    let vars = EnvVars::from([("APP_SECRET", "SECRET-1"), ("APP_PLAIN", "shown")]);
    let config = Token::parse("APP", &vars).0.expect("no errors");
    let shown = format!("{config:?} {} {}", config.secret, config.plain);
    assert!(shown.contains("<secret>"), "{shown}");
    assert!(!shown.contains("SECRET-"), "{shown}");
    // the control: a field not wrapped in `Secret` is shown
    assert!(shown.contains("shown"), "{shown}");
    // the value is there for the application that asks for it
    assert_eq!(config.secret.expose(), "SECRET-1");
    assert_eq!(config.secret.clone().into_inner(), "SECRET-1");
    // no `PartialEq`: comparing goes through `expose`
    let same = Secret::from(config.secret.expose().clone());
    assert_eq!(same.expose(), config.secret.expose());
    assert_eq!(*Secret::new(7u16).expose(), 7);
}

// catches: the issue of a `Secret` value that does not parse keeping the raw value or source
#[derive(EnvStruct, Debug)]
struct Port {
    secret: Secret<u16>,
    plain: u16,
}

#[test]
fn a_bad_secret_value_is_an_issue_holding_secret_value() {
    let vars = EnvVars::from([("APP_SECRET", "SECRET-2"), ("APP_PLAIN", "80")]);
    let (value, report) = Port::parse("APP", &vars);
    assert!(value.is_none());
    assert_eq!(report.len(), 1);
    let issue = &report[0];
    assert_eq!(issue.var(), "APP_SECRET");
    assert_eq!(issue.code().as_str(), "invalid");
    assert_eq!(issue.value(), Some(SECRET_VALUE));
    let printed = format!("{report} {report:?} {report:#?}");
    assert!(!printed.contains("SECRET-"), "{printed}");
    // the control: a plain field's bad value shows its own value
    let vars = EnvVars::from([("APP_SECRET", "8"), ("APP_PLAIN", "8x")]);
    let (_, report) = Port::parse("APP", &vars);
    assert_eq!(report.len(), 1);
    assert_eq!(report[0].var(), "APP_PLAIN");
    assert_eq!(report[0].value(), Some("8x"));
}

// catches: an `Option<Secret<T>>` reading its variable outside the secret, or recording a
// `missing` issue when unset
#[derive(EnvStruct, Debug)]
struct MaybePort {
    secret: Option<Secret<u16>>,
    plain: u16,
}

#[test]
fn an_option_of_a_secret_is_hidden_or_none() {
    // set and good: the value is there, and stays hidden
    let vars = EnvVars::from([("APP_SECRET", "80"), ("APP_PLAIN", "1")]);
    let config = MaybePort::parse("APP", &vars).0.expect("no errors");
    assert_eq!(*config.secret.as_ref().expect("set").expose(), 80);
    assert_eq!(format!("{:?}", config.secret), "Some(<secret>)");
    // unset: `None`, and nothing recorded
    let (value, report) = MaybePort::parse("APP", &EnvVars::from([("APP_PLAIN", "1")]));
    assert!(report.is_empty(), "{report}");
    assert!(value.expect("no errors").secret.is_none());
    // set and bad: one issue, hidden like the secret it is
    let vars = EnvVars::from([("APP_SECRET", "SECRET-3"), ("APP_PLAIN", "1")]);
    let (value, report) = MaybePort::parse("APP", &vars);
    assert!(value.is_none());
    assert_eq!(report.len(), 1);
    assert_eq!(report[0].value(), Some(SECRET_VALUE));
    let printed = format!("{report} {report:?} {report:#?}");
    assert!(!printed.contains("SECRET-"), "{printed}");
}

#[derive(EnvStruct, Debug)]
struct Creds {
    user: String,
    port: u16,
}

// catches: a `Secret` of a nested struct not entering the secret, so a field's issue shows
// its value
#[derive(EnvStruct, Debug)]
struct Wrapped {
    creds: Secret<Creds>,
    plain: u16,
}

#[test]
fn a_secret_of_a_nested_struct_hides_its_fields() {
    let vars = EnvVars::from([
        ("APP_CREDS_USER", "admin"),
        ("APP_CREDS_PORT", "SECRET-4"),
        ("APP_PLAIN", "80"),
    ]);
    let (value, report) = Wrapped::parse("APP", &vars);
    assert!(value.is_none());
    assert_eq!(report.len(), 1);
    assert_eq!(report[0].var(), "APP_CREDS_PORT");
    assert_eq!(report[0].value(), Some(SECRET_VALUE));
    let printed = format!("{report} {report:?} {report:#?}");
    assert!(!printed.contains("SECRET-"), "{printed}");
    // the `Debug` of the wrapper holds none of the section's fields
    let vars = EnvVars::from([
        ("APP_CREDS_USER", "admin"),
        ("APP_CREDS_PORT", "1"),
        ("APP_PLAIN", "80"),
    ]);
    let config = Wrapped::parse("APP", &vars).0.expect("no errors");
    let shown = format!("{config:?}");
    assert_eq!(shown, "Wrapped { creds: <secret>, plain: 80 }");
    assert!(!shown.contains("admin"), "{shown}");
    assert_eq!(config.creds.expose().user, "admin");
}

// catches: a `Secret` field's entries not passing through `secret_entries`: the default shows
#[derive(EnvStruct, Debug)]
struct Table {
    #[env(default = "SECRET-5")]
    token: Secret<String>,
    #[env(default = "shown")]
    host: String,
}

#[test]
fn the_usage_table_hides_a_secret_default() {
    let usage = Table::usage("APP");
    let line = usage
        .lines()
        .find(|line| line.contains("APP_TOKEN"))
        .unwrap();
    assert!(line.contains(r#""<secret>""#), "{line}");
    assert!(!usage.contains("SECRET-"), "{usage}");
    // the control: a plain field's default is shown
    assert!(usage.contains(r#""shown""#), "{usage}");
}

// catches: a `Secret` of a collection letting the list's own value escape: the docs say to
// write `Secret<Vec<T>>`, whose bad value is hidden
#[derive(EnvStruct, Debug)]
struct Ports {
    secret: Secret<Vec<u16>>,
    plain: u16,
}

#[test]
fn a_secret_of_a_collection_hides_the_list_value() {
    let vars = EnvVars::from([("APP_SECRET", "80,SECRET-6"), ("APP_PLAIN", "1")]);
    let (_, report) = Ports::parse("APP", &vars);
    assert_eq!(report.len(), 1);
    assert_eq!(report[0].var(), "APP_SECRET");
    assert_eq!(report[0].value(), Some(SECRET_VALUE));
    let printed = format!("{report} {report:?} {report:#?}");
    assert!(!printed.contains("SECRET-"), "{printed}");
    // the control: the same list unwrapped shows the value that failed
    #[derive(EnvStruct, Debug)]
    struct Unwrapped {
        ports: Vec<u16>,
    }
    let (_, report) = Unwrapped::parse("APP", &EnvVars::from([("APP_PORTS", "80,SECRET-7")]));
    assert_eq!(report.len(), 1);
    assert!(report[0].value().is_some_and(|v| v.contains("SECRET-")));
}

// catches: a `Secret` field read by a `with` or `parse_with` parser showing its value, its parser's
// error or its default, because that parser and not `Secret`'s own reads the variable
fn secret_port(text: &str) -> Result<Secret<u16>, std::num::ParseIntError> {
    text.parse().map(Secret::new)
}

#[derive(EnvStruct, Debug)]
struct OtherParsers {
    #[env(with = WithFromStr::<u16>, default = "SECRET-DEFAULT")]
    with: Secret<u16>,
    #[env(parse_with = secret_port)]
    parsed: Secret<u16>,
    plain: u16,
}

#[test]
fn a_secret_read_by_another_parser_stays_hidden() {
    let vars = EnvVars::from([
        ("APP_WITH", "SECRET-1"),
        ("APP_PARSED", "SECRET-2"),
        ("APP_PLAIN", "shown"),
    ]);
    let (value, report) = OtherParsers::parse("APP", &vars);
    assert!(value.is_none());
    let values: Vec<(&str, Option<&str>)> = report
        .iter()
        .map(|issue| (issue.var(), issue.value()))
        .collect();
    assert_eq!(
        values,
        [
            ("APP_WITH", Some(SECRET_VALUE)),
            ("APP_PARSED", Some(SECRET_VALUE)),
            ("APP_PLAIN", Some("shown")),
        ]
    );
    let text = format!("{report} {report:?} {report:#?}");
    assert!(!text.contains("SECRET-"), "{text}");
    // the parsers' errors are dropped for the secrets and kept for the plain field
    let shown = report.to_string();
    assert_eq!(shown.matches("invalid digit").count(), 1, "{shown}");
    let usage = OtherParsers::usage("APP");
    assert!(!usage.contains("SECRET-"), "{usage}");
}

/// A URL whose errors only name the rule: `QUOTES_VALUE` is `false`.
struct HttpsUrl(String);

impl EnvParsePrimitive for HttpsUrl {
    const QUOTES_VALUE: bool = false;

    fn parse(val: &str) -> Result<Self, BoxError> {
        if !val.starts_with("https://") {
            return Err("must start with https://".into());
        }
        Ok(Self(val.to_owned()))
    }
}

#[derive(EnvStruct)]
struct Hook {
    url: Secret<HttpsUrl>,
    maybe: Option<Secret<HttpsUrl>>,
    #[env(secret)]
    marked: Secret<HttpsUrl>,
}

/// The source text a hidden issue carries in place of the parser's error.
const SECRET_CAUSE_TEXT: &str = "the parser's error is not shown: it may quote the secret value";

fn source_of(issue: &Issue) -> Option<String> {
    std::error::Error::source(issue).map(ToString::to_string)
}

// catches: `Secret` ignoring `QUOTES_VALUE` (the rule's words replaced), `QUOTES_VALUE = false`
// letting the value through, an `Option` of it hiding the cause, and `#[env(secret)]` keeping a
// cause the attribute promises to hide
#[test]
fn a_secret_of_a_type_that_never_quotes_keeps_its_cause() {
    let bad = "http://user:SECRET-9@host";
    let vars = EnvVars::from([("URL", bad), ("MAYBE", bad), ("MARKED", bad)]);
    let (value, report) = Hook::parse("", &vars);
    assert!(value.is_none());
    assert_eq!(report.len(), 3, "{report}");
    for issue in report.iter() {
        assert_eq!(issue.value(), Some(SECRET_VALUE), "{issue}");
    }
    assert_eq!(
        source_of(&report[0]).as_deref(),
        Some("must start with https://")
    );
    assert_eq!(
        source_of(&report[1]).as_deref(),
        Some("must start with https://")
    );
    // the attribute hides the cause whatever the type says
    assert_eq!(source_of(&report[2]).as_deref(), Some(SECRET_CAUSE_TEXT));
    let printed = format!("{report} {report:?} {report:#?}");
    assert!(!printed.contains("SECRET-"), "{printed}");
    assert!(printed.contains("must start with https://"), "{printed}");
}

// catches: the cause of a type with the default `QUOTES_VALUE` kept inside a `Secret`
#[test]
fn a_secret_of_a_type_that_may_quote_hides_its_cause() {
    let vars = EnvVars::from([("APP_SECRET", "SECRET-3"), ("APP_PLAIN", "80")]);
    let (_, report) = Port::parse("APP", &vars);
    assert_eq!(source_of(&report[0]).as_deref(), Some(SECRET_CAUSE_TEXT));
    assert!(!format!("{report:?}").contains("SECRET-"));
}
