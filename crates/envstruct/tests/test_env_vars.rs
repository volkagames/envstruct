#![allow(dead_code)]

use envstruct::prelude::*;
use serde::Deserialize;

#[derive(EnvStruct, Debug, PartialEq, Deserialize)]
pub struct DB {
    pub dsn: String,
    pub secret: String,
}

#[test]
fn test_from_vars_primitives() {
    #[derive(EnvStruct, Debug)]
    pub struct Config {
        pub port: u16,
        pub hosts: Vec<String>,
        #[env(default = "info")]
        pub log_level: String,
    }

    let config = Config::from_vars("", [("PORT", "8080"), ("HOSTS", "a, b")]).unwrap();
    assert_eq!(config.port, 8080);
    assert_eq!(config.hosts, vec!["a", "b"]);
    assert_eq!(config.log_level, "info");

    let config = Config::from_vars("APP", [("APP_PORT", "1"), ("APP_HOSTS", "c")]).unwrap();
    assert_eq!(config.port, 1);
    assert_eq!(config.hosts, vec!["c"]);

    let Err(report) = Config::from_vars("", [("PORT", "nan"), ("HOSTS", "a")]) else {
        panic!("`nan` is no port");
    };
    assert_eq!(
        (report[0].var(), report[0].code()),
        ("PORT", &Code::Invalid)
    );
}

#[test]
fn test_from_vars_ignores_process_env() {
    #[derive(EnvStruct, Debug)]
    pub struct Config {
        pub path: String,
    }

    // `PATH` is set in any process that runs the tests
    assert!(std::env::var_os("PATH").is_some());
    let Err(report) = Config::from_vars("", Vec::<(String, String)>::new()) else {
        panic!("a fixed set reads no process variable, `PATH` included");
    };
    assert_eq!(
        (report[0].var(), report[0].code()),
        ("PATH", &Code::Missing)
    );
}

#[test]
fn test_from_vars_nested() {
    #[derive(EnvStruct, Debug)]
    pub struct Config {
        pub db: DB,
        pub replica: Option<DB>,
        pub timeout: Option<u32>,
    }

    let config = Config::from_vars(
        "APP",
        [("APP_DB_DSN", "dsn://main"), ("APP_DB_SECRET", "secret")],
    )
    .unwrap();
    assert_eq!(config.db.dsn, "dsn://main");
    assert_eq!(config.replica, None);
    assert_eq!(config.timeout, None);

    let config = Config::from_vars(
        "APP",
        [
            ("APP_DB_DSN", "dsn://main"),
            ("APP_DB_SECRET", "secret"),
            ("APP_REPLICA_DSN", "dsn://replica"),
            ("APP_REPLICA_SECRET", "secret"),
            ("APP_TIMEOUT", "30"),
        ],
    )
    .unwrap();
    assert_eq!(config.replica.unwrap().dsn, "dsn://replica");
    assert_eq!(config.timeout, Some(30));

    // any variable of an optional struct makes all of its fields required
    let Err(report) = Config::from_vars(
        "APP",
        [
            ("APP_DB_DSN", "dsn://main"),
            ("APP_DB_SECRET", "secret"),
            ("APP_REPLICA_DSN", "dsn://replica"),
        ],
    ) else {
        panic!("`APP_REPLICA_SECRET` is required once `APP_REPLICA_DSN` is set");
    };
    assert_eq!(
        (report[0].var(), report[0].code()),
        ("APP_REPLICA_SECRET", &Code::Missing)
    );
}

#[test]
fn test_from_vars_env_map() {
    #[derive(EnvStruct, Debug)]
    pub struct Config {
        pub limits: EnvMap<String, u32>,
    }

    let config = Config::from_vars(
        "APP",
        [("APP_LIMITS_A", "1"), ("APP_LIMITS_B", "2"), ("OTHER", "3")],
    )
    .unwrap();
    assert_eq!(config.limits.len(), 2);
    assert_eq!(config.limits["A"], 1);
    assert_eq!(config.limits["B"], 2);
}

#[test]
fn test_from_vars_with() {
    #[derive(EnvStruct, Debug)]
    pub struct Config {
        #[env(with = WithJson::<DB>)]
        pub db: DB,

        #[env(with = Doubled)]
        pub count: u32,
    }

    pub struct Doubled;
    impl Doubled {
        fn parse_from_env_vars(
            vars: &EnvVars,
            var_name: impl AsRef<str>,
            default: Option<&str>,
        ) -> Result<u32, Issue> {
            let count = read_var(
                vars,
                var_name.as_ref(),
                default,
                <u32 as EnvParsePrimitive>::parse,
            )?;
            Ok(count * 2)
        }

        fn get_env_entries(prefix: impl AsRef<str>, default: Option<&str>) -> Vec<EnvEntry> {
            <u32 as EnvParsePrimitive>::get_env_entries(prefix, default)
        }
    }

    let config = Config::from_vars(
        "",
        [
            ("DB", r#"{"dsn": "localhost", "secret": "my secret"}"#),
            ("COUNT", "21"),
        ],
    )
    .unwrap();
    assert_eq!(config.db.dsn, "localhost");
    assert_eq!(config.count, 42);
}

#[test]
fn test_parse_reuse_over_two_prefixes() {
    #[derive(EnvStruct, Debug)]
    pub struct Config {
        pub port: u16,
    }

    let vars = EnvVars::from([("A_PORT", "1"), ("B_PORT", "2")]);
    let (a, report) = Config::parse("A", &vars);
    assert!(!report.has_errors(), "{report}");
    let (b, report) = Config::parse("B", &vars);
    assert!(!report.has_errors(), "{report}");
    assert_eq!((a.unwrap().port, b.unwrap().port), (1, 2));
}

#[cfg(unix)]
#[test]
fn test_from_vars_non_unicode_value() {
    use std::{ffi::OsString, os::unix::ffi::OsStringExt};

    #[derive(EnvStruct, Debug)]
    pub struct Config {
        pub name: String,
    }

    let Err(report) = Config::from_vars(
        "",
        [(OsString::from("NAME"), OsString::from_vec(vec![0xff]))],
    ) else {
        panic!("a value that is not unicode is an error");
    };
    assert_eq!(
        (report[0].var(), report[0].code()),
        ("NAME", &Code::NotUnicode)
    );
}

#[test]
fn the_debug_of_a_fixed_set_shows_names_not_values() {
    // catches: deriving `Debug`, which prints every value of the set, secrets included
    let vars = EnvVars::from([("APP_TOKEN", "SECRET-DEBUG"), ("APP_PORT", "1")]);
    let shown = format!("{vars:?}");
    assert_eq!(
        shown,
        r#"EnvVars { source: "fixed", names: ["APP_PORT", "APP_TOKEN"], .. }"#
    );
    assert_eq!(
        format!("{:?}", EnvVars::process()),
        r#"EnvVars { source: "process" }"#
    );
}
