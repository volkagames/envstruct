// catches: `#[env(from_str)]` reading a field through anything but the field type's own
// `std::str::FromStr`, or `WithFromStr` naming the wrapper instead of the field in the usage table
#![allow(dead_code)]

use envstruct::prelude::*;
use std::{error::Error as _, net::SocketAddr, str::FromStr};

/// A local type with a hand-written `FromStr` whose `Err` is a `String`: neither a crate
/// primitive nor a known error type.
#[derive(Debug, PartialEq)]
enum Level {
    Info,
    Debug,
}

impl FromStr for Level {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "info" => Ok(Level::Info),
            "debug" => Ok(Level::Debug),
            other => Err(format!("unknown level `{other}`")),
        }
    }
}

#[derive(EnvStruct, Debug)]
struct Config {
    #[env(from_str)]
    addr: SocketAddr,
}

#[derive(EnvStruct, Debug)]
struct LevelConfig {
    #[env(from_str, default = "info")]
    level: Level,
}

#[derive(EnvStruct, Debug)]
struct WithLevelConfig {
    #[env(with = WithFromStr::<Level>, default = "info")]
    level: Level,
}

#[test]
fn from_str_reads_a_type_the_crate_does_not_parse_itself() {
    // catches: `#[env(from_str)]` not wiring the field to `WithFromStr` of the field's own type
    let config = Config::from_vars("", [("ADDR", "127.0.0.1:8080")]).unwrap();
    assert_eq!(config.addr.port(), 8080);

    // the accepted case above; a value that does not parse is an invalid value of its variable
    let Err(report) = Config::from_vars("", [("ADDR", "nowhere")]) else {
        panic!("`nowhere` parsed");
    };
    assert_eq!(report[0].code(), &Code::Invalid);
}

#[test]
fn from_str_takes_its_default_parses_and_records_its_error() {
    // catches: the `from_str` parse skipping the default, or its error losing its source
    // unset: the declared default, parsed through the same `FromStr`
    let config = LevelConfig::from_vars("", [("NOISE", "1")]).unwrap();
    assert_eq!(config.level, Level::Info);

    // the accepted case
    let config = LevelConfig::from_vars("", [("LEVEL", "debug")]).unwrap();
    assert_eq!(config.level, Level::Debug);

    // the rejection: one error about LEVEL, its source the `String` of the failed parse
    let vars = EnvVars::from([("LEVEL", "loud")]);
    let (config, report) = LevelConfig::parse("", &vars);
    assert!(config.is_none());
    assert_eq!(report.len(), 1, "{report:?}");
    assert_eq!(
        (report[0].var(), report[0].code(), report[0].severity()),
        ("LEVEL", &Code::Invalid, Severity::Error)
    );
    let source = report[0].source().unwrap();
    assert_eq!(source.to_string(), "unknown level `loud`");
}

#[test]
fn with_from_str_is_the_same_parser_for_with() {
    // catches: `WithFromStr` diverging from what `#[env(from_str)]` generates
    let via_flag = LevelConfig::from_vars("", [("LEVEL", "debug")]).unwrap();
    let via_with = WithLevelConfig::from_vars("", [("LEVEL", "debug")]).unwrap();
    assert_eq!(via_with.level, Level::Debug);
    assert_eq!(via_flag.level, via_with.level);

    let unset = WithLevelConfig::from_vars("", [("NOISE", "1")]).unwrap();
    assert_eq!(unset.level, Level::Info);
}

#[test]
fn the_usage_table_names_the_field_type_not_the_wrapper() {
    // catches: `WithFromStr::get_env_entries` naming `WithFromStr<Level>` in the table
    for usage in [LevelConfig::usage(""), WithLevelConfig::usage("")] {
        // the TYPE column shows the field's own type, stripped to `Level`
        assert!(usage.contains("Level"), "{usage}");
        assert!(!usage.contains("WithFromStr"), "{usage}");
    }
}
