use envstruct::prelude::*;
use std::{
    collections::HashMap,
    sync::atomic::{AtomicUsize, Ordering},
};

/// Each issue of a report as `(variable, code, severity)`.
fn summary(issues: &[Issue]) -> Vec<(String, String, Severity)> {
    issues
        .iter()
        .map(|issue| {
            (
                issue.var().to_owned(),
                issue.code().as_str().to_owned(),
                issue.severity(),
            )
        })
        .collect()
}

fn issue(var: &str, code: &str, severity: Severity) -> (String, String, Severity) {
    (var.to_owned(), code.to_owned(), severity)
}

/// The rows of `usage` as `(name, type, default)`, the header and separator dropped.
fn usage_rows(usage: &str) -> Vec<Vec<String>> {
    usage
        .lines()
        .skip(2)
        .map(|line| line.split('|').map(|cell| cell.trim().to_owned()).collect())
        .collect()
}

// ---- var ----

#[derive(EnvStruct, Debug)]
struct Db {
    host: String,
}

fn refine_platform(_: &Platform, ctx: &mut RefineCtx<'_>) {
    // the names the refine sees, reported back as warnings so the test can read them
    for field in ["port", "proxy", "db", "db.host", "labels"] {
        let var = ctx.var(field).unwrap();
        ctx.push(Issue::warning(var, Code::Custom(field.into())));
    }
}

#[derive(EnvStruct, Debug)]
#[env(refine = refine_platform)]
struct Platform {
    #[env(var = "PORT")]
    port: u16,
    #[env(var = "http_proxy")]
    proxy: Option<String>,
    #[env(var = "DB")]
    db: Db,
    #[env(var = "LABELS")]
    labels: EnvMap<String, String>,
    name: String,
}

#[test]
fn var_reads_its_name_as_written_outside_the_prefix() {
    // catches `var` joined to the prefix: `APP_PORT` (1) would be read instead of `PORT`
    let vars = EnvVars::from([
        ("PORT", "80"),
        ("APP_PORT", "1"),
        ("http_proxy", "http://proxy"),
        ("DB_HOST", "db.local"),
        ("LABELS_TEAM", "core"),
        ("APP_NAME", "svc"),
    ]);
    let (value, report) = Platform::parse("APP", &vars);
    let platform = value.unwrap();
    assert_eq!(platform.port, 80);
    assert_eq!(platform.proxy.as_deref(), Some("http://proxy"));
    // a nested struct and a map read under the name as their prefix
    assert_eq!(platform.db.host, "db.local");
    assert_eq!(
        platform.labels.get("TEAM").map(String::as_str),
        Some("core")
    );
    // a field without `var` still reads under the prefix
    assert_eq!(platform.name, "svc");
    // `RefineCtx::var` gives the names the parse read
    let names: Vec<&str> = report.iter().map(Issue::var).collect();
    assert_eq!(names, ["PORT", "http_proxy", "DB", "DB_HOST", "LABELS"]);
}

#[derive(EnvStruct, Debug)]
struct OnlyVar {
    #[env(var = "PORT")]
    port: u16,
}

#[test]
fn var_reads_the_same_name_under_any_prefix() {
    // catches `var` joined to the prefix; the struct also compiles with its prefix unused
    for prefix in ["", "APP", "app"] {
        let only = OnlyVar::from_vars(prefix, [("PORT", "80")]).unwrap();
        assert_eq!(only.port, 80, "prefix {prefix:?}");
    }
}

#[test]
fn var_keeps_the_case_it_is_written_in() {
    // catches `var` uppercased: `HTTP_PROXY` would be read instead of `http_proxy`
    let vars = EnvVars::from([
        ("PORT", "80"),
        ("HTTP_PROXY", "http://upper"),
        ("DB_HOST", "db.local"),
        ("APP_NAME", "svc"),
    ]);
    let (value, _) = Platform::parse("APP", &vars);
    assert_eq!(value.unwrap().proxy, None);
}

#[test]
fn var_is_the_name_the_usage_table_shows() {
    // catches the usage table naming `APP_PORT` while the parse reads `PORT`
    let names: Vec<String> = Platform::get_env_entries("APP", None)
        .into_iter()
        .map(|entry| entry.name)
        .collect();
    assert_eq!(
        names,
        ["PORT", "http_proxy", "DB_HOST", "LABELS_*", "APP_NAME"]
    );
    let missing = Platform::from_vars("APP", [("APP_NAME", "svc")]).unwrap_err();
    assert_eq!(
        summary(&missing),
        vec![
            issue("PORT", "missing", Severity::Error),
            issue("DB_HOST", "missing", Severity::Error),
        ]
    );
}

// ---- float, negative and suffixed defaults ----

#[derive(EnvStruct, Debug)]
struct Numbers {
    #[env(default = 1.5)]
    ratio: f64,
    #[env(default = -3)]
    offset: i32,
    #[env(default = -0.25)]
    bias: f32,
    #[env(default = 8080u16)]
    port: u16,
    #[env(default = 1.5f32)]
    scale: f32,
}

#[test]
fn number_defaults_mean_their_digits_as_written() {
    // catches the suffix kept (`8080u16` does not parse as a u16: `invalid_default`) and the `-`
    // dropped from a negative default
    let numbers = Numbers::from_vars::<&str, &str>("", []).unwrap();
    assert_eq!(numbers.ratio, 1.5);
    assert_eq!(numbers.offset, -3);
    assert_eq!(numbers.bias, -0.25);
    assert_eq!(numbers.port, 8080);
    assert_eq!(numbers.scale, 1.5);
    let defaults: Vec<Option<String>> = Numbers::get_env_entries("", None)
        .into_iter()
        .map(|entry| entry.default)
        .collect();
    assert_eq!(
        defaults,
        ["1.5", "-3", "-0.25", "8080", "1.5"].map(|d| Some(d.to_owned()))
    );
}

#[test]
fn a_set_variable_overrides_a_number_default() {
    // catches a number default read in place of a value that is set
    let numbers = Numbers::from_vars("", [("OFFSET", "7"), ("RATIO", "2.5")]).unwrap();
    assert_eq!((numbers.offset, numbers.ratio), (7, 2.5));
}

// ---- default_value ----

static EVALUATED: AtomicUsize = AtomicUsize::new(0);

fn counted_port() -> u16 {
    EVALUATED.fetch_add(1, Ordering::SeqCst);
    7
}

#[derive(EnvStruct, Debug)]
struct Typed {
    #[env(default_value = counted_port())]
    port: u16,
    #[env(default_value = vec!["a".to_owned(), "b".to_owned()])]
    names: Vec<String>,
}

#[test]
fn default_value_is_taken_while_the_variable_is_unset_or_empty() {
    // catches `default_value` taken only for an unset variable: an empty one would be `missing`
    for vars in [
        EnvVars::from([("PORT", "")]),
        EnvVars::from([("PORT", "  ")]),
    ] {
        let (value, report) = Typed::parse("", &vars);
        assert!(report.is_empty(), "{report}");
        let typed = value.unwrap();
        assert_eq!(typed.port, 7);
        assert_eq!(typed.names, ["a", "b"]);
    }
}

#[test]
fn default_value_is_not_taken_once_a_variable_is_set() {
    // catches the default taken in place of a set value, or as a fallback for a bad one
    let typed = Typed::from_vars("", [("PORT", "9"), ("NAMES", "x")]).unwrap();
    assert_eq!((typed.port, typed.names), (9, vec!["x".to_owned()]));

    let report = Typed::from_vars("", [("PORT", "nine")]).unwrap_err();
    assert_eq!(
        summary(&report),
        vec![issue("PORT", "invalid", Severity::Error)]
    );
}

#[test]
fn default_value_is_evaluated_only_when_taken() {
    // catches the expression evaluated on every parse, a set variable's included
    let before = EVALUATED.load(Ordering::SeqCst);
    Typed::from_vars("", [("PORT", "9")]).unwrap();
    assert_eq!(EVALUATED.load(Ordering::SeqCst), before);
    Typed::from_vars::<&str, &str>("", []).unwrap();
    assert_eq!(EVALUATED.load(Ordering::SeqCst), before + 1);
}

#[test]
fn default_value_shows_its_source_text_in_usage() {
    // catches a `default_value` left out of the usage table
    let rows = usage_rows(&Typed::usage("APP"));
    assert_eq!(rows[0][0], "APP_PORT");
    assert_eq!(rows[0][2], r#""counted_port()""#);
    assert!(rows[1][2].contains("vec!"), "{}", rows[1][2]);
}

#[derive(EnvStruct, Debug)]
struct Section {
    #[env(flatten, gate)]
    on: Option<bool>,
    #[env(default_value = 7)]
    port: u16,
}

#[test]
fn default_value_stands_in_for_a_field_that_failed_in_a_section_off() {
    // catches `Default::default()` (0) standing in instead of the `default_value`
    let vars = EnvVars::from([("APP_S", "false"), ("APP_S_PORT", "nowhere")]);
    let (value, report) = Section::parse("APP_S", &vars);
    let section = value.unwrap();
    assert_eq!((section.on, section.port), (Some(false), 7));
    assert_eq!(
        summary(&report),
        vec![issue("APP_S_PORT", "invalid", Severity::Warning)]
    );
}

#[derive(EnvStruct, Debug)]
struct Secretive {
    #[env(secret, default_value = String::from("hunter2"))]
    token: String,
}

#[test]
fn a_secret_default_value_is_hidden_in_usage() {
    // catches a secret's `default_value` shown in the usage table
    let usage = Secretive::usage("");
    assert!(!usage.contains("hunter2"), "{usage}");
    assert_eq!(usage_rows(&usage)[0][2], format!(r#""{SECRET_VALUE}""#));
    let secretive = Secretive::from_vars::<&str, &str>("", []).unwrap();
    assert_eq!(secretive.token, "hunter2");
}

#[derive(EnvStruct, Debug)]
struct NestedDefault {
    #[env(default_value = Db { host: "localhost".to_owned() })]
    db: Db,
}

#[test]
fn default_value_of_a_nested_struct_waits_for_any_of_its_variables() {
    // catches `default_value` judging only the field's own name: `DB` is never set itself
    let nested = NestedDefault::from_vars::<&str, &str>("", []).unwrap();
    assert_eq!(nested.db.host, "localhost");
    let nested = NestedDefault::from_vars("", [("DB_HOST", "db.local")]).unwrap();
    assert_eq!(nested.db.host, "db.local");
}

// ---- parse_with ----

#[derive(Debug, PartialEq)]
enum Level {
    Low,
    High,
}

fn parse_level(text: &str) -> Result<Level, String> {
    match text.trim() {
        "low" => Ok(Level::Low),
        "high" => Ok(Level::High),
        other => Err(format!("unknown level `{other}`")),
    }
}

#[derive(EnvStruct, Debug)]
struct Levels {
    #[env(parse_with = parse_level)]
    level: Level,
    #[env(parse_with = parse_level, default = "low")]
    floor: Level,
}

#[test]
fn parse_with_reads_the_variable_through_the_function() {
    // catches the function skipped or its default not parsed by it
    let levels = Levels::from_vars("", [("LEVEL", "high")]).unwrap();
    assert_eq!((levels.level, levels.floor), (Level::High, Level::Low));
    // an empty value is unset: the default, parsed by the function
    let levels = Levels::from_vars("", [("LEVEL", "low"), ("FLOOR", " ")]).unwrap();
    assert_eq!(levels.floor, Level::Low);
}

#[test]
fn parse_with_refusal_is_invalid_with_the_functions_error() {
    // catches the function's error dropped, or the issue given another code
    let report = Levels::from_vars("", [("LEVEL", "medium")]).unwrap_err();
    assert_eq!(
        summary(&report),
        vec![issue("LEVEL", "invalid", Severity::Error)]
    );
    let source = std::error::Error::source(&report[0]).map(ToString::to_string);
    assert_eq!(source.as_deref(), Some("unknown level `medium`"));
    let report = Levels::from_vars::<&str, &str>("", []).unwrap_err();
    assert_eq!(
        summary(&report),
        vec![issue("LEVEL", "missing", Severity::Error)]
    );
}

#[test]
fn parse_with_lists_one_variable_of_the_fields_type() {
    // catches the entry naming another type or the default lost
    let entries = Levels::get_env_entries("APP", None);
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].name, "APP_LEVEL");
    assert!(entries[0].typ.ends_with("Level"), "{}", entries[0].typ);
    assert_eq!(entries[1].default.as_deref(), Some("low"));
    // a field read by a function has no fields of its own to name
    assert_eq!(
        <Levels as EnvParseNested>::env_var("APP", "level").as_deref(),
        Some("APP_LEVEL")
    );
    assert_eq!(<Levels as EnvParseNested>::env_var("APP", "level.x"), None);
}

// ---- sep ----

#[derive(EnvStruct, Debug)]
struct Separated {
    #[env(sep = "|")]
    hosts: Vec<String>,
    #[env(sep = ",")]
    limits: HashMap<String, u32>,
    #[env(sep = "|", default = "x|y")]
    fallback: Vec<String>,
}

#[test]
fn sep_splits_a_list_and_a_map_on_the_named_text() {
    // catches `sep` ignored: the default `,` would split `a,b` and `;` would leave one map entry
    let separated = Separated::from_vars("", [("HOSTS", "a,b|c"), ("LIMITS", "x=1,y=2")]).unwrap();
    assert_eq!(separated.hosts, ["a,b", "c"]);
    assert_eq!(
        separated.limits,
        HashMap::from([("x".to_owned(), 1), ("y".to_owned(), 2)])
    );
    // the default is split on the same text
    assert_eq!(separated.fallback, ["x", "y"]);
}

#[test]
fn sep_keeps_its_issue_and_its_one_entry() {
    // catches a map entry with a `;` not refused once `,` is its separator, and a lost entry
    let report = Separated::from_vars("", [("HOSTS", "a"), ("LIMITS", "x=1;y=2")]).unwrap_err();
    assert_eq!(
        summary(&report),
        vec![issue("LIMITS", "invalid", Severity::Error)]
    );
    let names: Vec<String> = Separated::get_env_entries("", None)
        .into_iter()
        .map(|entry| entry.name)
        .collect();
    assert_eq!(names, ["HOSTS", "LIMITS", "FALLBACK"]);
}

#[derive(EnvStruct, Debug)]
struct Unseparated {
    hosts: Vec<String>,
    limits: HashMap<String, u32>,
}

#[test]
fn without_sep_lists_split_on_comma_and_maps_on_semicolon() {
    // catches the default separators changed when the parse moved to `parse_separated`
    let unseparated =
        Unseparated::from_vars("", [("HOSTS", "a,b|c"), ("LIMITS", "x=1;y=2")]).unwrap();
    assert_eq!(unseparated.hosts, ["a", "b|c"]);
    assert_eq!(
        unseparated.limits,
        HashMap::from([("x".to_owned(), 1), ("y".to_owned(), 2)])
    );
}

// ---- fixes after review ----

#[derive(EnvStruct, Debug)]
struct Lower {
    #[env(var = "db")]
    db: Db,
    #[env(var = "labels")]
    labels: EnvMap<String, String>,
}

#[test]
fn var_on_a_nested_struct_is_a_prefix_joined_in_upper_case() {
    // catches docs and code parting ways: on a nested struct `var` is the prefix, and the names
    // below it are joined in upper case as everywhere; a map's pattern keeps the case written
    let lower = Lower::from_vars("APP", [("DB_HOST", "h"), ("labels_a", "1")]).unwrap();
    assert_eq!(lower.db.host, "h");
    assert_eq!(lower.labels.get("a").map(String::as_str), Some("1"));

    // the refusal beside it: the lower-case name below a nested `var` is not read
    let Err(report) = Lower::from_vars("APP", [("db_host", "h")]) else {
        panic!("`db_host` is not `DB_HOST`");
    };
    assert_eq!(report[0].var(), "DB_HOST");
    assert_eq!(report[0].code(), &Code::Missing);
}

#[derive(EnvStruct, Debug)]
struct Pair {
    host: String,
    port: u16,
}

#[derive(EnvStruct, Debug)]
struct PairDefault {
    #[env(default_value = Pair { host: "localhost".to_owned(), port: 5432 })]
    db: Pair,
}

#[test]
fn default_value_of_a_section_gives_way_once_any_of_its_variables_is_set() {
    // catches `default_value` waiting for every variable of the section rather than any: one set
    // value would be dropped for the default
    let config = PairDefault::from_vars::<&str, &str>("", []).unwrap();
    assert_eq!(
        (config.db.host.as_str(), config.db.port),
        ("localhost", 5432)
    );

    let Err(report) = PairDefault::from_vars("", [("DB_HOST", "db.local")]) else {
        panic!("a section once set reads every required field");
    };
    assert_eq!(report[0].var(), "DB_PORT");
    assert_eq!(report[0].code(), &Code::Missing);
}

/// Items whose names are also the parse's locals: a `default_value` must see these.
fn prefix() -> u16 {
    7
}
fn vars() -> u16 {
    8
}

#[derive(EnvStruct, Debug)]
struct LocalNames {
    #[env(default_value = prefix())]
    a: u16,
    #[env(default_value = vars())]
    b: u16,
}

#[test]
fn default_value_sees_the_users_items_not_the_parses_locals() {
    // catches the expression placed inside the parse, where `prefix` and `vars` are its locals
    let config = LocalNames::from_vars::<&str, &str>("", []).unwrap();
    assert_eq!((config.a, config.b), (7, 8));

    // the accepted case beside it: a set variable still wins
    let config = LocalNames::from_vars("", [("A", "1")]).unwrap();
    assert_eq!((config.a, config.b), (1, 8));
}

#[allow(dead_code)] // read only through its usage table
#[derive(EnvStruct, Debug)]
struct Spelled {
    #[env(default_value = std::time::Duration::from_secs(30))]
    timeout: std::time::Duration,
}

#[test]
fn default_value_reads_in_usage_as_written() {
    // catches the usage table showing `quote`'s spacing (`Duration :: from_secs (30)`)
    let rows = usage_rows(&Spelled::usage(""));
    assert_eq!(rows[0][2], r#""std::time::Duration::from_secs(30)""#);
}

#[derive(EnvStruct, Debug, Default)]
struct AllSkipped {
    #[env(skip)]
    cache: u16,
}

#[test]
fn a_struct_whose_every_field_is_skipped_compiles_and_lists_nothing() {
    // catches the generated listing left untyped: with no field to list it did not compile
    let config = AllSkipped::from_vars::<&str, &str>("APP", []).unwrap();
    assert_eq!(config.cache, 0);
    assert_eq!(AllSkipped::get_env_entries("APP", None).len(), 0);
}
