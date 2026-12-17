#![allow(dead_code)]

use envstruct::prelude::*;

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
fn safe_parse_hides_every_secret_value_and_shows_the_rest() {
    let vars = EnvVars::from([
        ("APP_TOKEN", "SECRET-1"),
        ("APP_BLOB", "SECRET-2["),
        ("APP_CREDS_USER", "admin"),
        ("APP_CREDS_PORT", "SECRET-3"),
        ("APP_KEYS_A", "SECRET-4"),
        ("APP_PLAIN", "80a"),
    ]);
    let (value, issues) = Conf::safe_parse(&vars, "APP");
    assert!(value.is_none());
    let vars: Vec<_> = issues.iter().map(|issue| issue.var()).collect();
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
    for issue in &issues[..4] {
        assert_eq!(issue.value(), Some(SECRET_VALUE), "{}", issue.var());
        let text = shown(&**issue);
        assert!(!text.contains("SECRET-"), "{text}");
    }
    // the control: a variable not marked secret shows its value
    let plain = &issues[4];
    assert_eq!(plain.value(), Some("80a"));
    assert_eq!(plain.to_string(), "`APP_PLAIN`: value `80a` does not parse");
}

#[derive(EnvStruct, Debug)]
struct Token {
    #[env(secret)]
    token: u64,
}

#[derive(EnvStruct, Debug)]
struct Blob {
    #[env(secret, with = WithJson::<Vec<u8>>)]
    blob: Vec<u8>,
}

#[derive(EnvStruct, Debug)]
struct Nested {
    #[env(secret)]
    creds: Creds,
}

#[derive(EnvStruct, Debug)]
struct Keys {
    #[env(secret)]
    keys: EnvMap<String, u16>,
}

#[derive(EnvStruct, Debug)]
struct Plain {
    token: u64,
}

#[test]
fn the_fail_fast_parse_hides_every_secret_value_and_shows_the_rest() {
    let errors = [
        Token::with_prefix_from_vars("APP", [("APP_TOKEN", "SECRET-1")]).unwrap_err(),
        Blob::with_prefix_from_vars("APP", [("APP_BLOB", "SECRET-2[")]).unwrap_err(),
        Nested::with_prefix_from_vars(
            "APP",
            [("APP_CREDS_USER", "admin"), ("APP_CREDS_PORT", "SECRET-3")],
        )
        .unwrap_err(),
        Keys::with_prefix_from_vars("APP", [("APP_KEYS_A", "SECRET-4")]).unwrap_err(),
    ];
    for err in &errors {
        assert!(
            matches!(err, EnvStructError::ParseEnvError { var_value, .. } if var_value == SECRET_VALUE),
            "{err:?}"
        );
        let text = shown(err);
        assert!(!text.contains("SECRET-"), "{text}");
    }
    // the control: a variable not marked secret shows its value
    let err = Plain::with_prefix_from_vars("APP", [("APP_TOKEN", "80a")]).unwrap_err();
    assert!(err.to_string().contains("`80a`"), "{err}");
}

#[derive(EnvStruct, Debug)]
struct BadDefault {
    #[env(secret, default = "SECRET-5")]
    pin: u32,
}

#[test]
fn a_secret_default_that_does_not_parse_is_hidden() {
    let err = BadDefault::with_prefix_from_vars("APP", [("OTHER", "1")]).unwrap_err();
    assert!(
        matches!(&err, EnvStructError::ParseDefaultError { var_value, .. } if var_value == SECRET_VALUE),
        "{err:?}"
    );
    assert!(!shown(&err).contains("SECRET-"), "{err:?}");

    let (_, issues) = BadDefault::safe_parse(&EnvVars::from([("OTHER", "1")]), "APP");
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].code(), "invalid_default");
    assert_eq!(issues[0].value(), Some(SECRET_VALUE));
    assert!(!shown(&*issues[0]).contains("SECRET-"));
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
    let usage = Db::usage_with_prefix("APP").unwrap();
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
    let (value, issues) = Section::safe_parse(&vars, "APP");
    assert!(value.is_some());
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].severity(), Severity::Warning);
    assert_eq!(issues[0].value(), Some(SECRET_VALUE));
    assert!(!shown(&*issues[0]).contains("SECRET-"));
}

/// A parse type written by hand that records its failure with the public API only.
#[derive(Debug)]
struct Hand(u64);

impl EnvParseNested for Hand {
    fn parse_from_env_var(
        var_name: impl AsRef<str>,
        default: Option<&str>,
    ) -> Result<Self, EnvStructError> {
        Self::parse_from_env_vars(&EnvVars::process(), var_name, default)
    }

    fn parse_from_env_vars(
        vars: &EnvVars,
        var_name: impl AsRef<str>,
        default: Option<&str>,
    ) -> Result<Self, EnvStructError> {
        Ok(Hand(u64::parse_from_env_vars(vars, var_name, default)?))
    }

    fn collect_from_env_vars(
        vars: &EnvVars,
        var_name: impl AsRef<str>,
        default: Option<&str>,
        sink: &mut IssueSink,
    ) -> Option<Self> {
        let parsed = Self::parse_from_env_vars(vars, var_name, default);
        match parsed {
            Ok(hand) => Some(hand),
            Err(err) => {
                sink.push(BasicIssue::from(err));
                None
            }
        }
    }

    fn get_env_entries(
        prefix: impl AsRef<str>,
        default: Option<&str>,
    ) -> Result<Vec<EnvEntry>, EnvStructError> {
        u64::get_env_entries(prefix, default)
    }
}

fn refine_vault(vault: &Vault, ctx: &mut RefineCtx<'_>) {
    if vault.key.len() < 8 {
        let issue = BasicIssue::new(ctx.var("key").unwrap(), BasicCode::Invalid, Severity::Error)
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
    #[env(secret)]
    hand: Hand,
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
    let (_, issues) = Recorded::safe_parse(&vars, "APP");
    let vars: Vec<_> = issues.iter().map(|issue| issue.var()).collect();
    assert_eq!(vars, ["APP_HAND", "APP_VAULT_KEY", "APP_PLAIN"]);
    for issue in &issues[..2] {
        assert_eq!(issue.value(), Some(SECRET_VALUE), "{}", issue.var());
        assert_eq!(issue.code(), "invalid");
        let text = shown(&**issue);
        assert!(
            !text.contains("SECRET-") && !text.contains("`SECRET`"),
            "{text}"
        );
    }
    // the control: past the secret fields a value is shown again
    assert_eq!(issues[2].value(), Some("80a"));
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
    let (_, issues) = Layered::safe_parse(&vars, "APP");
    let vars: Vec<_> = issues.iter().map(|issue| issue.var()).collect();
    assert_eq!(
        vars,
        ["APP_INNER_A", "APP_INNER_B", "APP_MAYBE_PORT", "APP_PLAIN"]
    );
    // `b` is read after the inner secret `a` ends, still inside the outer one
    for issue in &issues[..3] {
        assert_eq!(issue.value(), Some(SECRET_VALUE), "{}", issue.var());
        let text = shown(&**issue);
        assert!(!text.contains("SECRET-"), "{text}");
    }
    assert_eq!(issues[3].value(), Some("80a"));
}

/// An application's issue whose own text quotes the value, with no `value()` and no cause.
#[derive(Debug)]
struct TooShort {
    var: String,
    key: String,
}

impl std::fmt::Display for TooShort {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "`{}`: key `{}` is too short", self.var, self.key)
    }
}

impl std::error::Error for TooShort {}

impl Issue for TooShort {
    fn var(&self) -> &str {
        &self.var
    }

    fn code(&self) -> &str {
        "too_short"
    }

    fn severity(&self) -> Severity {
        Severity::Error
    }
}

fn refine_lock(lock: &Lock, ctx: &mut RefineCtx<'_>) {
    let var = ctx.var("key").unwrap();
    ctx.push(TooShort {
        var: var.clone(),
        key: lock.key.clone(),
    });
    ctx.push(
        BasicIssue::new(var, BasicCode::Invalid, Severity::Warning)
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
    let (_, issues) = Locked::safe_parse(&vars, "APP");
    for issue in &issues {
        let text = shown(&**issue);
        assert!(!text.contains("SECRET-"), "{text}");
    }
    let summary: Vec<_> = issues
        .iter()
        .map(|issue| {
            (
                issue.var(),
                issue.code(),
                issue.value(),
                std::error::Error::source(&**issue).is_some(),
                issue.to_string(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            // the application's own text quoted the value: replaced, its code kept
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

/// A parse type written by hand whose entries cannot be listed: its error quotes a default.
#[derive(Debug)]
struct BadEntries(u64);

impl EnvParseNested for BadEntries {
    fn parse_from_env_var(
        var_name: impl AsRef<str>,
        default: Option<&str>,
    ) -> Result<Self, EnvStructError> {
        Self::parse_from_env_vars(&EnvVars::process(), var_name, default)
    }

    fn parse_from_env_vars(
        vars: &EnvVars,
        var_name: impl AsRef<str>,
        default: Option<&str>,
    ) -> Result<Self, EnvStructError> {
        Ok(BadEntries(u64::parse_from_env_vars(
            vars, var_name, default,
        )?))
    }

    fn get_env_entries(
        prefix: impl AsRef<str>,
        _default: Option<&str>,
    ) -> Result<Vec<EnvEntry>, EnvStructError> {
        Err(EnvStructError::ParseDefaultError {
            var_name: prefix.as_ref().to_owned(),
            var_value: "SECRET-14".to_owned(),
            source: "SECRET-14 is no number".into(),
        })
    }
}

#[derive(EnvStruct, Debug)]
struct Listed {
    #[env(secret)]
    bad: BadEntries,
}

#[test]
fn an_entries_error_of_a_secret_field_is_hidden() {
    let err = Listed::usage_with_prefix("APP").unwrap_err();
    assert!(!shown(&err).contains("SECRET-"), "{err:?}");

    let (_, issues) = Listed::safe_parse(&EnvVars::from([("APP_BAD", "1")]), "APP");
    assert!(!issues.is_empty());
    for issue in &issues {
        let text = shown(&**issue);
        assert!(!text.contains("SECRET-"), "{text}");
    }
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

#[test]
fn the_default_of_a_secret_stand_in_is_hidden() {
    // catches recording the error of a stand-in that cannot be built outside the secret field:
    // it would show the default as its value
    let vars = EnvVars::from([("APP", "false"), ("APP_PAIR_A", "SECRET-10")]);
    let (value, issues) = SecretStandIn::safe_parse(&vars, "APP");
    assert!(value.is_none());
    assert!(issues.iter().any(|issue| issue.code() == "invalid_default"));
    for issue in &issues {
        let text = format!("{} {:?}", shown(&**issue), issue.value());
        assert!(!text.contains("SECRET-"), "{text}");
    }
}

fn refine_refused(refused: &Refused, ctx: &mut RefineCtx<'_>) {
    ctx.push(
        BasicIssue::new(
            ctx.var("key").unwrap(),
            BasicCode::Rejected,
            Severity::Error,
        )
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
    let (value, issues) = Refusing::safe_parse(&vars, "APP");
    assert!(value.is_none());
    let summary: Vec<_> = issues
        .iter()
        .map(|issue| (issue.var(), issue.code(), issue.value(), issue.to_string()))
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
    for issue in &issues {
        let text = shown(&**issue);
        assert!(!text.contains("SECRET-"), "{text}");
    }
}

fn refine_refused_bare(_: &RefusedBare, ctx: &mut RefineCtx<'_>) {
    ctx.push(BasicIssue::new(
        ctx.var("key").unwrap(),
        BasicCode::Rejected,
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
    let (_, issues) = RefusingBare::safe_parse(&vars, "APP");
    let texts: Vec<_> = issues.iter().map(ToString::to_string).collect();
    assert_eq!(texts, ["`APP_REFUSED_KEY` is rejected"]);
}
