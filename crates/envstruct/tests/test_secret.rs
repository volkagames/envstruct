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
