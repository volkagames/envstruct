#![allow(dead_code)]

use envstruct::prelude::*;
use std::error::Error as _;

/// Every place an error shows itself: `Display`, `Debug` and every cause.
fn shown(err: &dyn std::error::Error) -> String {
    let mut text = format!("{err} {err:?}");
    let mut source = err.source();
    while let Some(cause) = source {
        text.push_str(&format!(" / {cause} {cause:?}"));
        source = cause.source();
    }
    text
}

#[derive(EnvStruct, Debug)]
struct Creds {
    user: String,
    port: u16,
}

#[derive(EnvStruct, Debug)]
struct Conf {
    #[env(secret)]
    token: u64,
    #[env(secret, with = WithJson::<Vec<u8>>)]
    blob: Vec<u8>,
    #[env(secret)]
    creds: Creds,
    #[env(secret)]
    keys: EnvMap<String, u16>,
    plain: u16,
}

#[test]
fn parse_hides_every_secret_value_and_shows_the_rest() {
    let vars = EnvVars::from([
        ("APP_TOKEN", "SECRET-1"),
        ("APP_BLOB", "SECRET-2["),
        ("APP_CREDS_USER", "admin"),
        ("APP_CREDS_PORT", "SECRET-3"),
        ("APP_KEYS_A", "SECRET-4"),
        ("APP_PLAIN", "80a"),
    ]);
    let (value, report) = Conf::parse("APP", &vars);
    assert!(value.is_none());
    let vars: Vec<_> = report.iter().map(|issue| issue.var()).collect();
    assert_eq!(
        vars,
        [
            "APP_TOKEN",
            "APP_BLOB",
            "APP_CREDS_PORT",
            "APP_KEYS_A",
            "APP_PLAIN"
        ]
    );
    for issue in &report[..4] {
        assert_eq!(issue.value(), Some(SECRET_VALUE), "{}", issue.var());
        let text = shown(issue);
        assert!(!text.contains("SECRET-"), "{text}");
    }
    // what a failed parse prints is the report: its lines quote no secret either
    let printed = format!("{report} {report:?} {report:#?}");
    assert!(!printed.contains("SECRET-"), "{printed}");
    // the control: a variable not marked secret shows its value
    let plain = &report[4];
    assert_eq!(plain.value(), Some("80a"));
    assert_eq!(plain.to_string(), "`APP_PLAIN`: value `80a` does not parse");
}

#[derive(EnvStruct, Debug)]
struct BadDefault {
    #[env(secret, default = "SECRET-5")]
    pin: u32,
}

#[test]
fn a_secret_default_that_does_not_parse_is_hidden() {
    let (_, report) = BadDefault::parse("APP", &EnvVars::from([("OTHER", "1")]));
    assert_eq!(report.len(), 1);
    assert_eq!(report[0].code().as_str(), "invalid_default");
    assert_eq!(report[0].value(), Some(SECRET_VALUE));
    assert!(!shown(&report[0]).contains("SECRET-"));
}

#[derive(EnvStruct, Debug)]
struct Login {
    #[env(default = "SECRET-6")]
    password: String,
    #[env(default = 5432)]
    port: u16,
}

#[derive(EnvStruct, Debug)]
struct Db {
    #[env(secret, default = "SECRET-7")]
    password: String,
    #[env(secret)]
    login: Login,
    #[env(default = "db.local")]
    host: String,
}

#[test]
fn the_usage_table_hides_a_secret_default() {
    let usage = Db::usage("APP");
    assert!(!usage.contains("SECRET-"), "{usage}");
    for var in ["APP_PASSWORD", "APP_LOGIN_PASSWORD", "APP_LOGIN_PORT"] {
        let line = usage.lines().find(|line| line.contains(var)).unwrap();
        assert!(line.contains(r#""<secret>""#), "{line}");
    }
    // the control: a default not marked secret is shown
    assert!(usage.contains(r#""db.local""#), "{usage}");
}

#[derive(EnvStruct, Debug, Default)]
struct Section {
    #[env(flatten, gate)]
    on: Option<bool>,
    #[env(secret)]
    token: u64,
}

#[test]
fn a_softened_secret_stays_hidden() {
    let vars = EnvVars::from([("APP", "false"), ("APP_TOKEN", "SECRET-8")]);
    let (value, report) = Section::parse("APP", &vars);
    assert!(value.is_some());
    assert_eq!(report.len(), 1);
    assert_eq!(report[0].severity(), Severity::Warning);
    assert_eq!(report[0].value(), Some(SECRET_VALUE));
    assert!(!shown(&report[0]).contains("SECRET-"));
}

/// A `with` parser written by hand that records its failure with the public API only.
struct Hand;

impl Hand {
    fn parse_from_env_vars(
        vars: &EnvVars,
        var_name: impl AsRef<str>,
        default: Option<&str>,
    ) -> Result<u64, Issue> {
        read_var(vars, var_name.as_ref(), default, |val| {
            Ok(val.trim().parse()?)
        })
    }

    fn get_env_entries(prefix: impl AsRef<str>, default: Option<&str>) -> Vec<EnvEntry> {
        <u64 as EnvParsePrimitive>::get_env_entries(prefix, default)
    }
}

fn refine_vault(vault: &Vault, ctx: &mut RefineCtx<'_>) {
    if vault.key.len() < 8 {
        let issue = Issue::new(ctx.var("key").unwrap(), Code::Invalid, Severity::Error)
            .with_value(vault.key.clone());
        ctx.push(issue);
    }
}

#[derive(EnvStruct, Debug)]
#[env(refine = refine_vault)]
struct Vault {
    key: String,
}

#[derive(EnvStruct, Debug)]
struct Recorded {
    #[env(secret, with = Hand)]
    hand: u64,
    #[env(secret)]
    vault: Vault,
    plain: u16,
}

#[test]
fn an_issue_recorded_by_hand_inside_a_secret_field_is_hidden() {
    let vars = EnvVars::from([
        ("APP_HAND", "SECRET-9"),
        ("APP_VAULT_KEY", "SECRET"),
        ("APP_PLAIN", "80a"),
    ]);
    let (_, report) = Recorded::parse("APP", &vars);
    let vars: Vec<_> = report.iter().map(|issue| issue.var()).collect();
    assert_eq!(vars, ["APP_HAND", "APP_VAULT_KEY", "APP_PLAIN"]);
    for issue in &report[..2] {
        assert_eq!(issue.value(), Some(SECRET_VALUE), "{}", issue.var());
        assert_eq!(issue.code().as_str(), "invalid");
        let text = shown(issue);
        assert!(
            !text.contains("SECRET-") && !text.contains("`SECRET`"),
            "{text}"
        );
    }
    // the control: past the secret fields a value is shown again
    assert_eq!(report[2].value(), Some("80a"));
}

#[derive(EnvStruct, Debug)]
struct Inner {
    #[env(secret)]
    a: u64,
    b: u64,
}

#[derive(EnvStruct, Debug)]
struct Layered {
    #[env(secret)]
    inner: Inner,
    #[env(secret)]
    maybe: Option<Creds>,
    plain: u16,
}

#[test]
fn a_secret_inside_a_secret_keeps_the_outer_one_hidden() {
    let vars = EnvVars::from([
        ("APP_INNER_A", "SECRET-10"),
        ("APP_INNER_B", "SECRET-11"),
        ("APP_MAYBE_USER", "admin"),
        ("APP_MAYBE_PORT", "SECRET-12"),
        ("APP_PLAIN", "80a"),
    ]);
    let (_, report) = Layered::parse("APP", &vars);
    let vars: Vec<_> = report.iter().map(|issue| issue.var()).collect();
    assert_eq!(
        vars,
        ["APP_INNER_A", "APP_INNER_B", "APP_MAYBE_PORT", "APP_PLAIN"]
    );
    // `b` is read after the inner secret `a` ends, still inside the outer one
    for issue in &report[..3] {
        assert_eq!(issue.value(), Some(SECRET_VALUE), "{}", issue.var());
        let text = shown(issue);
        assert!(!text.contains("SECRET-"), "{text}");
    }
    assert_eq!(report[3].value(), Some("80a"));
}

fn refine_lock(lock: &Lock, ctx: &mut RefineCtx<'_>) {
    let var = ctx.var("key").unwrap();
    // an application's own text that quotes the value, with no value and no source of its own
    ctx.push(
        Issue::error(var.clone(), Code::Custom("too_short".into()))
            .with_message(format!("key `{}` is too short", lock.key)),
    );
    ctx.push(
        Issue::new(var, Code::Invalid, Severity::Warning)
            .with_source(format!("rejected {}", lock.key)),
    );
}

#[derive(EnvStruct, Debug)]
#[env(refine = refine_lock)]
struct Lock {
    key: String,
}

#[derive(EnvStruct, Debug)]
struct Locked {
    #[env(secret)]
    lock: Lock,
    #[env(secret)]
    missing: u64,
}

#[test]
fn every_issue_inside_a_secret_field_has_the_library_text() {
    let vars = EnvVars::from([("APP_LOCK_KEY", "SECRET-13")]);
    let (_, report) = Locked::parse("APP", &vars);
    for issue in &report {
        let text = shown(issue);
        assert!(!text.contains("SECRET-"), "{text}");
    }
    let summary: Vec<_> = report
        .iter()
        .map(|issue| {
            (
                issue.var(),
                issue.code().as_str(),
                issue.value(),
                issue.source().is_some(),
                issue.to_string(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            // the application's own text quoted the value: the message is dropped, its code kept
            (
                "APP_LOCK_KEY",
                "too_short",
                None,
                false,
                "`APP_LOCK_KEY`: too_short".to_owned()
            ),
            // a cause and no value: the cause is replaced, no value is made up
            (
                "APP_LOCK_KEY",
                "invalid",
                None,
                true,
                "`APP_LOCK_KEY` does not parse".to_owned()
            ),
            // neither: it reads as it did
            (
                "APP_MISSING",
                "missing",
                None,
                false,
                "`APP_MISSING` is not set or is empty".to_owned()
            ),
        ]
    );
}

#[derive(EnvStruct, Debug)]
struct One {
    a: u16,
}

#[derive(EnvStruct, Debug)]
struct SecretStandIn {
    #[env(flatten, gate)]
    pin: Option<bool>,
    // a default the nested struct does not read: its stand-in fails, and the error names it
    #[env(secret, default = "SECRET-9")]
    pair: One,
}

#[derive(EnvStruct, Debug)]
struct SecretTypeStandIn {
    #[env(flatten, gate)]
    pin: Option<bool>,
    // the same, the field hidden by its `Secret` type rather than the attribute
    #[env(default = "SECRET-9")]
    pair: Secret<One>,
}

#[test]
fn the_default_of_a_secret_type_stand_in_is_hidden() {
    // catches the stand-in's error recorded outside a secret scope for a `Secret` field read by
    // its own type: the type's scope covers only its parse, not the error the derive adds after
    let vars = EnvVars::from([("APP", "false"), ("APP_PAIR_A", "SECRET-10")]);
    let (value, report) = SecretTypeStandIn::parse("APP", &vars);
    assert!(value.is_none());
    assert!(report
        .iter()
        .any(|issue| issue.code().as_str() == "invalid_default"));
    for issue in &report {
        let text = format!("{} {:?}", shown(issue), issue.value());
        assert!(!text.contains("SECRET-"), "{text}");
    }
}

#[test]
fn the_default_of_a_secret_stand_in_is_hidden() {
    // catches recording the error of a stand-in that cannot be built outside the secret field:
    // it would show the default as its value
    let vars = EnvVars::from([("APP", "false"), ("APP_PAIR_A", "SECRET-10")]);
    let (value, report) = SecretStandIn::parse("APP", &vars);
    assert!(value.is_none());
    assert!(report
        .iter()
        .any(|issue| issue.code().as_str() == "invalid_default"));
    for issue in &report {
        let text = format!("{} {:?}", shown(issue), issue.value());
        assert!(!text.contains("SECRET-"), "{text}");
    }
}

fn refine_refused(refused: &Refused, ctx: &mut RefineCtx<'_>) {
    ctx.push(
        Issue::new(ctx.var("key").unwrap(), Code::Rejected, Severity::Error)
            .with_value(refused.key.clone()),
    );
}

#[derive(EnvStruct, Debug)]
#[env(refine = refine_refused)]
struct Refused {
    key: String,
}

#[derive(EnvStruct, Debug)]
struct Refusing {
    #[env(secret)]
    refused: Refused,
}

// catches: a `rejected` issue inside a secret field falling back to the generic hidden text
#[test]
fn a_rejected_secret_value_is_hidden() {
    let vars = EnvVars::from([("APP_REFUSED_KEY", "SECRET-15")]);
    let (value, report) = Refusing::parse("APP", &vars);
    assert!(value.is_none());
    let summary: Vec<_> = report
        .iter()
        .map(|issue| {
            (
                issue.var(),
                issue.code().as_str(),
                issue.value(),
                issue.to_string(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [(
            "APP_REFUSED_KEY",
            "rejected",
            Some(SECRET_VALUE),
            format!("`APP_REFUSED_KEY`: value `{SECRET_VALUE}` is rejected"),
        )]
    );
    for issue in &report {
        let text = shown(issue);
        assert!(!text.contains("SECRET-"), "{text}");
    }
}

fn refine_refused_bare(_: &RefusedBare, ctx: &mut RefineCtx<'_>) {
    ctx.push(Issue::new(
        ctx.var("key").unwrap(),
        Code::Rejected,
        Severity::Error,
    ));
}

#[derive(EnvStruct, Debug)]
#[env(refine = refine_refused_bare)]
struct RefusedBare {
    key: String,
}

#[derive(EnvStruct, Debug)]
struct RefusingBare {
    #[env(secret)]
    refused: RefusedBare,
}

// catches: a `rejected` issue with no value inside a secret field falling back to the generic
// hidden text
#[test]
fn a_rejected_secret_without_a_value_has_the_library_text() {
    let vars = EnvVars::from([("APP_REFUSED_KEY", "SECRET-16")]);
    let (_, report) = RefusingBare::parse("APP", &vars);
    let texts: Vec<_> = report.iter().map(ToString::to_string).collect();
    assert_eq!(texts, ["`APP_REFUSED_KEY` is rejected"]);
}
