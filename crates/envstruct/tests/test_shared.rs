#![allow(dead_code)]

use envstruct::prelude::*;

#[derive(EnvStruct, Debug)]
struct Db {
    host: String,
}

// catches: a parse not warning when the fields' listing holds one name more than once
#[derive(EnvStruct, Debug)]
struct Shared {
    db_host: String, // APP_DB_HOST: the name the nested `db` gives its `host` too
    #[env(name = "db_host")]
    again: String, // and a third reading of it
    db: Db,
}

#[test]
fn fields_reading_one_variable_warn_once_before_the_parse() {
    let vars = EnvVars::from([("APP_DB_HOST", "db.local")]);
    let (value, report) = Shared::parse("APP", &vars);
    // the parse succeeds: a warning does not fail it, three readings or two
    assert_eq!(value.expect("no errors").db.host, "db.local");
    assert_eq!(report.len(), 1);
    let issue = &report[0];
    assert_eq!(
        (issue.var(), issue.code().as_str(), issue.severity()),
        ("APP_DB_HOST", "shared", Severity::Warning)
    );
    assert_eq!(
        issue.to_string(),
        "`APP_DB_HOST` is read by more than one field"
    );
    // `from_vars` drops it on success, like any warning
    let config = Shared::from_vars("APP", [("APP_DB_HOST", "db.local")]).unwrap();
    assert_eq!(config.again, "db.local");
}

// catches: the `shared` warning recorded after the parse's own issues
#[derive(EnvStruct, Debug)]
struct DbPort {
    port: u16,
}

#[derive(EnvStruct, Debug)]
struct SharedBad {
    db_port: u16,
    db: DbPort,
}

#[test]
fn the_shared_warning_precedes_the_parse_issues() {
    let vars = EnvVars::from([("APP_DB_PORT", "http")]);
    let (value, report) = SharedBad::parse("APP", &vars);
    assert!(value.is_none());
    let found: Vec<(&str, &str)> = report
        .iter()
        .map(|issue| (issue.var(), issue.code().as_str()))
        .collect();
    assert_eq!(
        found,
        [
            ("APP_DB_PORT", "shared"),
            ("APP_DB_PORT", "invalid"),
            ("APP_DB_PORT", "invalid"),
        ]
    );
}

// catches: the warning raised for distinct names, or for a map's `PREFIX_*` pattern: two maps
// under one prefix share the pattern, and a field whose name falls under a map's prefix is read
// by the map too but is not compared with its pattern
#[derive(EnvStruct, Debug)]
struct Maps {
    host: String, // APP_HOST
    #[env(name = "m")]
    one: EnvMap<String, u16>, // APP_M_*
    #[env(name = "m")]
    two: EnvMap<String, u16>, // APP_M_* again
    m_a: u16,     // APP_M_A, under the maps' prefix but not its pattern
}

#[test]
fn distinct_names_and_map_patterns_warn_of_nothing() {
    let vars = EnvVars::from([("APP_HOST", "h"), ("APP_M_A", "1"), ("APP_M_B", "2")]);
    let (value, report) = Maps::parse("APP", &vars);
    assert_eq!(report.len(), 0, "{report}");
    assert_eq!(value.expect("no errors").m_a, 1);
}

// catches: the `missing` issue of a present `Option<Struct>` not saying why it is required
#[derive(EnvStruct, Debug)]
struct Mail {
    host: String,
    port: u16,
}

#[derive(EnvStruct, Debug)]
struct Optional {
    mail: Option<Mail>,
}

#[test]
fn a_present_optional_section_explains_its_missing_fields() {
    let vars = EnvVars::from([("APP_MAIL_PORT", "25")]);
    let (value, report) = Optional::parse("APP", &vars);
    assert!(value.is_none());
    assert_eq!(report.len(), 1);
    let issue = &report[0];
    assert_eq!(issue.var(), "APP_MAIL_HOST");
    assert_eq!(
        issue.message(),
        Some("required because `APP_MAIL_PORT` is set")
    );
    assert_eq!(
        issue.to_string(),
        "`APP_MAIL_HOST` is not set or is empty: required because `APP_MAIL_PORT` is set"
    );
}

// catches: an absent optional section recording a `missing` issue or claiming a reason
#[test]
fn an_absent_optional_section_records_nothing() {
    let (value, report) = Optional::parse("APP", &EnvVars::from([("OTHER", "1")]));
    assert!(report.is_empty(), "{report}");
    assert!(value.expect("no errors").mail.is_none());
}

#[derive(EnvStruct, Debug)]
struct Pool {
    min: u16,
    max: u16,
}

#[derive(EnvStruct, Debug)]
struct DbPool {
    host: String,
    pool: Option<Pool>,
}

#[derive(EnvStruct, Debug)]
struct Outer {
    db: Option<DbPool>,
}

// catches: the outer optional section overwriting the reason an inner one gave: it names its
// own set variable, and the outer one leaves an explained issue alone
#[test]
fn an_inner_optional_section_explains_its_own_issues() {
    let vars = EnvVars::from([("APP_DB_HOST", "db.local"), ("APP_DB_POOL_MAX", "10")]);
    let (value, report) = Outer::parse("APP", &vars);
    assert!(value.is_none());
    assert_eq!(report.len(), 1);
    let issue = &report[0];
    assert_eq!(issue.var(), "APP_DB_POOL_MIN");
    assert_eq!(
        issue.message(),
        Some("required because `APP_DB_POOL_MAX` is set")
    );
}

// catches: the explanation naming a map's `PREFIX_*` pattern instead of the variable set
// under it, or not taking the first set name
#[derive(EnvStruct, Debug)]
struct Labels {
    host: String,
    tags: EnvMap<String, u16>,
}

#[derive(EnvStruct, Debug)]
struct WithMap {
    extra: Option<Labels>,
}

#[test]
fn a_set_variable_under_a_map_pattern_names_itself() {
    let vars = EnvVars::from([("APP_EXTRA_TAGS_B", "1"), ("APP_EXTRA_TAGS_A", "2")]);
    let (value, report) = WithMap::parse("APP", &vars);
    assert!(value.is_none());
    let issue = report
        .iter()
        .find(|issue| issue.var() == "APP_EXTRA_HOST")
        .expect("the section is present, so its host is missing");
    assert_eq!(
        issue.message(),
        Some("required because `APP_EXTRA_TAGS_A` is set")
    );
}

// catches: the explanation naming the first set variable in field order instead of the lowest
// name
#[derive(EnvStruct, Debug)]
struct Server {
    port: u16,    // APP_SRV_PORT, listed first
    host: String, // APP_SRV_HOST, the lower name
    name: String, // APP_SRV_NAME, missing
}

#[derive(EnvStruct, Debug)]
struct OptionalServer {
    srv: Option<Server>,
}

#[test]
fn the_explanation_names_the_lowest_set_variable() {
    let vars = EnvVars::from([("APP_SRV_PORT", "80"), ("APP_SRV_HOST", "h")]);
    let (value, report) = OptionalServer::parse("APP", &vars);
    assert!(value.is_none());
    let issue = report.errors().next().expect("the missing name");
    assert_eq!(issue.var(), "APP_SRV_NAME");
    assert_eq!(
        issue.message(),
        Some("required because `APP_SRV_HOST` is set")
    );
}

// catches: `#[env(shared)]` not silencing the warning for a variable read on purpose, or
// silencing it while two other fields not marked still read the variable
#[derive(EnvStruct, Debug)]
struct Mailer {
    #[env(flatten, gate)]
    enabled: Option<bool>, // APP_MAIL
    host: Option<String>,
}

#[derive(EnvStruct, Debug)]
struct OnPurpose {
    mail: Mailer,
    // the switch's raw text, read on purpose next to the switch
    #[env(shared, name = "mail")]
    mail_raw: Option<String>,
}

#[derive(EnvStruct, Debug)]
struct ThreeReaders {
    port: u16,
    #[env(name = "port")]
    again: u16,
    #[env(shared, name = "port")]
    marked: u16,
}

#[test]
fn a_field_marked_shared_counts_towards_no_shared_warning() {
    let vars = EnvVars::from([("APP_MAIL", "true"), ("APP_PORT", "1")]);
    let (value, report) = OnPurpose::parse("APP", &vars);
    assert!(report.is_empty(), "{report}");
    assert_eq!(value.expect("no errors").mail_raw.as_deref(), Some("true"));

    // two fields not marked still read `APP_PORT`: the mark covers only its own field
    let (value, report) = ThreeReaders::parse("APP", &vars);
    assert!(value.is_some());
    let found: Vec<(&str, &str)> = report
        .iter()
        .map(|issue| (issue.var(), issue.code().as_str()))
        .collect();
    assert_eq!(found, [("APP_PORT", "shared")]);
}

#[test]
fn the_entries_of_a_marked_field_say_so() {
    let entries = OnPurpose::get_env_entries("APP", None);
    let marked: Vec<(&str, bool)> = entries
        .iter()
        .map(|entry| (entry.name.as_str(), entry.shared))
        .collect();
    assert_eq!(
        marked,
        [
            ("APP_MAIL", false),
            ("APP_MAIL_HOST", false),
            ("APP_MAIL", true)
        ]
    );
}
