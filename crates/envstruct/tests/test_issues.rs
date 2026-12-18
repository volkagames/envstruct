#![allow(dead_code)]

use envstruct::prelude::*;
use std::error::Error as _;

/// Every issue as `(var, code, severity)`, in order.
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

#[derive(EnvStruct, Debug)]
struct Db {
    dsn: String,
    #[env(default = 5)]
    pool: u16,
}

#[derive(EnvStruct, Debug)]
struct App {
    port: u16,
    workers: usize,
    name: String,
    db: Db,
    replica: Option<Db>,
}

#[test]
fn every_issue_is_reported_at_once() {
    let vars = EnvVars::from([
        ("APP_PORT", "http"),
        ("APP_WORKERS", "-1"),
        ("APP_DB_POOL", "many"),
        ("APP_REPLICA_POOL", "x"),
    ]);
    let (value, report) = App::parse("APP", &vars);
    assert!(value.is_none());
    assert_eq!(
        summary(&report),
        vec![
            issue("APP_PORT", "invalid", Severity::Error),
            issue("APP_WORKERS", "invalid", Severity::Error),
            issue("APP_NAME", "missing", Severity::Error),
            issue("APP_DB_DSN", "missing", Severity::Error),
            issue("APP_DB_POOL", "invalid", Severity::Error),
            issue("APP_REPLICA_DSN", "missing", Severity::Error),
            issue("APP_REPLICA_POOL", "invalid", Severity::Error),
        ]
    );
}

#[test]
fn a_clean_parse_has_no_issues() {
    let vars = EnvVars::from([
        ("APP_PORT", "80"),
        ("APP_WORKERS", "4"),
        ("APP_NAME", "app"),
        ("APP_DB_DSN", "pg://"),
    ]);
    let (value, report) = App::parse("APP", &vars);
    assert!(report.is_empty(), "{report:?}");
    let app = value.unwrap();
    assert_eq!((app.port, app.db.pool), (80, 5));
    assert!(app.replica.is_none());
}

#[derive(EnvStruct, Debug)]
struct Token {
    token: u64,
}

#[test]
fn an_issue_shows_the_value_that_does_not_parse() {
    let vars = EnvVars::from([("APP_TOKEN", "12x")]);
    let (_, report) = Token::parse("APP", &vars);
    assert_eq!(report.len(), 1);
    let issue = &report[0];
    assert_eq!(issue.value(), Some("12x"));
    assert_eq!(issue.to_string(), "`APP_TOKEN`: value `12x` does not parse");
    // the cause stays a link: the type's own refusal
    assert!(issue.source().is_some());
}

fn refine_ftps(env: &Ftps, ctx: &mut RefineCtx<'_>) {
    if env.pasv_min > env.pasv_max {
        let var = ctx.var("pasv_min").unwrap();
        ctx.push(Issue::new(var, Code::Invalid, Severity::Error));
    }
}

#[derive(EnvStruct, Debug)]
#[env(refine = refine_ftps)]
struct Ftps {
    #[env(flatten, gate)]
    pin: Option<bool>,
    #[env(default = 21)]
    port: u16,
    #[env(default = 1)]
    pasv_min: u16,
    #[env(default = 2)]
    pasv_max: u16,
}

#[test]
fn a_gate_off_softens_its_section_and_still_builds_it() {
    let vars = EnvVars::from([
        ("APP_FTPS", "false"),
        ("APP_FTPS_PORT", "nowhere"),
        ("APP_FTPS_PASV_MIN", "9"),
    ]);
    let (value, report) = Ftps::parse("APP_FTPS", &vars);
    // the refine judges only parsed values, so with the port broken it does not run
    assert_eq!(
        summary(&report),
        vec![issue("APP_FTPS_PORT", "invalid", Severity::Warning)]
    );
    // the field that failed took its declared default; catches a stand-in of `Default::default()`
    // for a field that declares a default (0)
    let ftps = value.unwrap();
    assert_eq!(ftps.port, 21);
    assert_eq!((ftps.pasv_min, ftps.pasv_max), (9, 2));
    // the softened warning names its gate in its text and keeps its code and value
    assert_eq!(report[0].gate(), Some("APP_FTPS"));
    assert_eq!(
        report[0].to_string(),
        "`APP_FTPS_PORT`: value `nowhere` does not parse \
         (ignored while `APP_FTPS` turns its section off)"
    );

    // every field parsed: the refine runs, and its error is softened too
    let vars = EnvVars::from([("APP_FTPS", "false"), ("APP_FTPS_PASV_MIN", "9")]);
    let (value, report) = Ftps::parse("APP_FTPS", &vars);
    assert!(value.is_some());
    assert_eq!(
        summary(&report),
        vec![issue("APP_FTPS_PASV_MIN", "invalid", Severity::Warning)]
    );
}

#[test]
fn a_gate_on_or_unset_keeps_errors() {
    for pin in [Some("true"), None] {
        let mut vars = vec![("APP_FTPS_PORT", "nowhere"), ("APP_FTPS_PASV_MIN", "9")];
        vars.extend(pin.map(|pin| ("APP_FTPS", pin)));
        let (value, report) = Ftps::parse("APP_FTPS", &vars.into_iter().collect());
        assert!(value.is_none());
        assert_eq!(
            summary(&report),
            vec![issue("APP_FTPS_PORT", "invalid", Severity::Error)],
            "pin {pin:?}"
        );
    }
}

#[test]
fn a_refine_reports_under_the_struct_prefix() {
    let vars = EnvVars::from([("APP_FTPS_PASV_MIN", "9")]);
    let (value, report) = Ftps::parse("APP_FTPS", &vars);
    assert!(value.is_none());
    assert_eq!(
        summary(&report),
        vec![issue("APP_FTPS_PASV_MIN", "invalid", Severity::Error)]
    );
}

#[test]
fn a_gate_that_does_not_parse_is_an_error_and_softens_nothing() {
    let vars = EnvVars::from([("APP_FTPS", "maybe"), ("APP_FTPS_PORT", "nowhere")]);
    let (value, report) = Ftps::parse("APP_FTPS", &vars);
    assert!(value.is_none());
    assert_eq!(
        summary(&report),
        vec![
            issue("APP_FTPS", "invalid", Severity::Error),
            issue("APP_FTPS_PORT", "invalid", Severity::Error),
        ]
    );
}

fn refine_server(env: &Server, ctx: &mut RefineCtx<'_>) {
    if env.ftps.port != 21 && env.public_host.is_empty() {
        let var = ctx.var("ftps.port").unwrap();
        ctx.push(Issue::ignored(var, ctx.var("public_host").unwrap()));
    }
    if env.ftps.pasv_max > env.port {
        let var = ctx.var("ftps.pasv_max").unwrap();
        ctx.push(Issue::new(var, Code::Invalid, Severity::Error));
    }
}

#[derive(EnvStruct, Debug)]
#[env(refine = refine_server)]
struct Server {
    #[env(default = 8000)]
    port: u16,
    #[env(default = "")]
    public_host: String,
    ftps: Ftps,
}

#[test]
fn an_enclosing_refine_is_softened_inside_a_gated_section() {
    let vars = EnvVars::from([("APP_FTPS", "false"), ("APP_FTPS_PASV_MAX", "9000")]);
    let (value, report) = Server::parse("APP", &vars);
    assert!(value.is_some(), "{report:?}");
    assert_eq!(
        summary(&report),
        vec![issue("APP_FTPS_PASV_MAX", "invalid", Severity::Warning)]
    );

    let vars = EnvVars::from([("APP_FTPS_PASV_MAX", "9000")]);
    let (value, report) = Server::parse("APP", &vars);
    assert!(value.is_none());
    assert_eq!(
        summary(&report),
        vec![issue("APP_FTPS_PASV_MAX", "invalid", Severity::Error)]
    );
}

#[test]
fn a_warning_alone_does_not_fail_the_parse() {
    let vars = EnvVars::from([("APP_FTPS_PORT", "2121")]);
    let (value, report) = Server::parse("APP", &vars);
    assert!(value.is_some());
    assert_eq!(
        summary(&report),
        vec![issue("APP_FTPS_PORT", "ignored", Severity::Warning)]
    );
    assert_eq!(
        report[0].to_string(),
        "`APP_FTPS_PORT` has no effect while `APP_PUBLIC_HOST` is not set"
    );
}

#[test]
fn a_refine_does_not_run_on_a_struct_that_was_not_built() {
    // the port does not parse, so `Server` is not built and its refine, which would flag the pasv
    // range against the port, does not run; `Ftps` is built and its own refine runs
    let vars = EnvVars::from([
        ("APP_PORT", "http"),
        ("APP_FTPS_PASV_MIN", "9500"),
        ("APP_FTPS_PASV_MAX", "9000"),
    ]);
    let (value, report) = Server::parse("APP", &vars);
    assert!(value.is_none());
    assert_eq!(
        summary(&report),
        vec![
            issue("APP_PORT", "invalid", Severity::Error),
            issue("APP_FTPS_PASV_MIN", "invalid", Severity::Error),
        ]
    );
}

#[derive(EnvStruct, Debug)]
struct BrokenDefault {
    #[env(flatten, gate)]
    pin: Option<bool>,
    #[env(default = "not a number")]
    limit: u32,
}

#[test]
fn a_default_that_does_not_parse_is_never_softened() {
    let vars = EnvVars::from([("APP", "false")]);
    let (value, report) = BrokenDefault::parse("APP", &vars);
    assert!(value.is_none());
    assert_eq!(
        summary(&report),
        vec![issue("APP_LIMIT", "invalid_default", Severity::Error)]
    );
}

#[derive(EnvStruct, Debug)]
struct WithMap {
    port: u16,
    labels: EnvMap<String, String>,
}

#[test]
fn unknown_vars_are_the_namespace_names_no_field_reads() {
    let vars = EnvVars::from([
        ("APP_PORT", "1"),
        ("APP_POTR", "1"),
        ("APP_LABELS_TEAM", "core"),
        ("PATH", "/bin"),
    ]);
    let unknown = WithMap::unknown_vars("APP", &vars, "APP_");
    let unknown: Vec<_> = unknown
        .iter()
        .map(|issue| (issue.var(), issue.code().as_str(), issue.severity()))
        .collect();
    assert_eq!(unknown, vec![("APP_POTR", "unknown", Severity::Warning)]);
}

static REFINED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn count_refine(_: &Counted, _: &mut RefineCtx<'_>) {
    REFINED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
}

#[derive(EnvStruct, Debug)]
#[env(refine = count_refine)]
struct Counted {
    #[env(flatten, gate)]
    pin: Option<bool>,
    port: u16,
}

#[test]
fn a_refine_does_not_run_on_a_section_off_with_a_field_that_failed() {
    let before = REFINED.load(std::sync::atomic::Ordering::SeqCst);
    let vars = EnvVars::from([("APP", "false"), ("APP_PORT", "x")]);
    let (value, report) = Counted::parse("APP", &vars);
    assert!(value.is_some());
    assert_eq!(
        summary(&report),
        vec![issue("APP_PORT", "invalid", Severity::Warning)]
    );
    assert_eq!(REFINED.load(std::sync::atomic::Ordering::SeqCst), before);

    let vars = EnvVars::from([("APP", "false"), ("APP_PORT", "1")]);
    let (value, _) = Counted::parse("APP", &vars);
    assert!(value.is_some());
    assert_eq!(
        REFINED.load(std::sync::atomic::Ordering::SeqCst),
        before + 1
    );
}

#[derive(EnvStruct, Debug, Default)]
struct Sec {
    #[env(flatten, gate)]
    pin: Option<bool>,
    port: u16,
}

#[derive(EnvStruct, Debug)]
struct Shared {
    sec: Sec,
    #[env(name = "sec_port")]
    dup: u16,
}

#[test]
fn a_variable_two_fields_read_is_softened_only_where_the_section_off_reads_it() {
    let vars = EnvVars::from([("APP_SEC", "false"), ("APP_SEC_PORT", "x")]);
    let (value, report) = Shared::parse("APP", &vars);
    assert!(value.is_none());
    assert_eq!(
        summary(&report),
        vec![
            issue("APP_SEC_PORT", "shared", Severity::Warning),
            issue("APP_SEC_PORT", "invalid", Severity::Warning),
            issue("APP_SEC_PORT", "invalid", Severity::Error),
        ]
    );
}

#[test]
fn a_direct_collect_softens_only_the_section_off() {
    // catches softening by name alone: the active field's error would become a warning, since
    // nothing but `parse`'s listing guarded a variable two fields read, and a direct collect has
    // none
    let vars = EnvVars::from([("APP_SEC", "false"), ("APP_SEC_PORT", "x")]);
    let mut sink = IssueSink::new();
    let value = Shared::collect_from_env_vars(&vars, "APP", None, &mut sink);
    assert!(value.is_none());
    assert_eq!(
        summary(sink.issues()),
        vec![
            issue("APP_SEC_PORT", "invalid", Severity::Warning),
            issue("APP_SEC_PORT", "invalid", Severity::Error),
        ]
    );
}

#[derive(EnvStruct, Debug)]
struct Outer {
    #[env(flatten, gate)]
    on: bool,
    #[env(default = 1)]
    level: u8,
    inner: Sec,
    #[env(with = WithJson::<Vec<u8>>, default = "[]")]
    bytes: Vec<u8>,
}

#[test]
fn a_gated_section_inside_a_gated_section() {
    // the outer gate off softens everything below it, the inner section's own fields included
    let vars = EnvVars::from([
        ("APP", "false"),
        ("APP_LEVEL", "x"),
        ("APP_INNER_PORT", "x"),
        ("APP_BYTES", "{"),
    ]);
    let (value, report) = Outer::parse("APP", &vars);
    assert!(value.is_some(), "{report:?}");
    assert_eq!(
        summary(&report),
        vec![
            issue("APP_LEVEL", "invalid", Severity::Warning),
            issue("APP_INNER_PORT", "invalid", Severity::Warning),
            issue("APP_BYTES", "invalid", Severity::Warning),
        ]
    );

    // the outer on and the inner off: only the inner section is softened; a `with` field is
    // collected too
    let vars = EnvVars::from([
        ("APP", "true"),
        ("APP_LEVEL", "x"),
        ("APP_INNER", "false"),
        ("APP_INNER_PORT", "x"),
        ("APP_BYTES", "{"),
    ]);
    let (value, report) = Outer::parse("APP", &vars);
    assert!(value.is_none());
    assert_eq!(
        summary(&report),
        vec![
            issue("APP_LEVEL", "invalid", Severity::Error),
            issue("APP_INNER_PORT", "invalid", Severity::Warning),
            issue("APP_BYTES", "invalid", Severity::Error),
        ]
    );
}

#[derive(EnvStruct, Debug)]
struct TwoGates {
    #[env(gate)]
    enabled: bool,
    #[env(gate)]
    licensed: Option<bool>,
    port: u16,
}

#[test]
fn any_gate_off_turns_the_section_off() {
    for (enabled, licensed, severity) in [
        ("false", "true", Severity::Warning),
        ("true", "false", Severity::Warning),
        ("true", "true", Severity::Error),
    ] {
        let vars = EnvVars::from([
            ("APP_ENABLED", enabled),
            ("APP_LICENSED", licensed),
            ("APP_PORT", "x"),
        ]);
        let (_, report) = TwoGates::parse("APP", &vars);
        assert_eq!(
            summary(&report),
            vec![issue("APP_PORT", "invalid", severity)],
            "{enabled} {licensed}"
        );
    }
}

#[derive(EnvStruct, Debug)]
struct Pair(#[env(name = "a")] u8, #[env(name = "b")] u8);

#[derive(EnvStruct, Debug)]
struct Generic<T: EnvParsePrimitive + std::fmt::Debug> {
    value: T,
    other: u8,
}

#[test]
fn tuple_and_generic_structs_collect_every_issue() {
    let vars = EnvVars::from([("APP_A", "x"), ("APP_B", "y")]);
    let (value, report) = Pair::parse("APP", &vars);
    assert!(value.is_none());
    assert_eq!(
        summary(&report),
        vec![
            issue("APP_A", "invalid", Severity::Error),
            issue("APP_B", "invalid", Severity::Error),
        ]
    );

    let vars = EnvVars::from([("APP_VALUE", "x"), ("APP_OTHER", "y")]);
    let (value, report) = Generic::<u16>::parse("APP", &vars);
    assert!(value.is_none());
    assert_eq!(report.len(), 2, "{report:?}");
}

fn refine_cfg(env: &Cfg, ctx: &mut RefineCtx<'_>) {
    if env.min > env.max {
        ctx.push(Issue::new("APP_MIN", Code::Invalid, Severity::Error));
    }
}

#[derive(EnvStruct, Debug)]
struct Cache {
    #[env(flatten, gate)]
    pin: Option<bool>,
    url: String,
}

#[derive(EnvStruct, Debug)]
#[env(refine = refine_cfg)]
struct Cfg {
    cache: Cache,
    min: u16,
    max: u16,
}

#[test]
fn an_enclosing_refine_runs_while_a_section_below_holds_stand_ins() {
    // catches skipping the enclosing refine when a section below was built with a stand-in: the
    // unset URL of the cache switched off would drop the check of the fields that are on
    let vars = EnvVars::from([("APP_CACHE", "false"), ("APP_MIN", "9"), ("APP_MAX", "1")]);
    let (value, report) = Cfg::parse("APP", &vars);
    assert!(value.is_none());
    assert_eq!(
        summary(&report),
        vec![issue("APP_MIN", "invalid", Severity::Error)]
    );
}

#[derive(EnvStruct, Debug)]
struct Labels {
    #[env(gate)]
    enabled: bool,
    labels: EnvMap<String, u16>,
}

#[derive(EnvStruct, Debug)]
struct Labelled {
    #[env(flatten)]
    section: Labels,
    labels_limit: u16,
}

#[test]
fn a_map_of_a_section_off_does_not_soften_an_active_field_under_its_prefix() {
    // catches softening by name alone: the map's `APP_LABELS_*` would soften the active
    // `APP_LABELS_LIMIT`, and the parse would return no value and no error
    let vars = EnvVars::from([("APP_ENABLED", "false"), ("APP_LABELS_LIMIT", "x")]);
    let (value, report) = Labelled::parse("APP", &vars);
    assert!(value.is_none());
    assert_eq!(
        summary(&report),
        vec![
            issue("APP_LABELS_LIMIT", "invalid", Severity::Warning),
            issue("APP_LABELS_LIMIT", "invalid", Severity::Error),
        ]
    );
}

#[test]
fn a_gate_that_does_not_parse_is_softened_while_another_gate_is_off() {
    // catches taking the mark after the gates are parsed: the broken gate would stay an error
    let vars = EnvVars::from([
        ("APP_ENABLED", "false"),
        ("APP_LICENSED", "maybe"),
        ("APP_PORT", "x"),
    ]);
    let (value, report) = TwoGates::parse("APP", &vars);
    assert!(value.is_some(), "{report:?}");
    assert_eq!(
        summary(&report),
        vec![
            issue("APP_LICENSED", "invalid", Severity::Warning),
            issue("APP_PORT", "invalid", Severity::Warning),
        ]
    );
}

#[derive(EnvStruct, Debug)]
struct Mailer {
    #[env(flatten, gate)]
    pin: Option<bool>,
    host: String,
    port: u16,
}

#[test]
fn an_unset_variable_of_a_section_off_is_not_reported() {
    // catches softening a `missing` error instead of dropping it: a warning per unset variable
    let vars = EnvVars::from([("APP", "false")]);
    let (value, report) = Mailer::parse("APP", &vars);
    assert!(report.is_empty(), "{report:?}");
    let mailer = value.unwrap();
    assert_eq!((mailer.host.as_str(), mailer.port), ("", 0));
}

#[test]
fn a_failed_field_whose_default_does_not_parse_fails_the_section_off() {
    // catches a stand-in of `Default::default()` for a field that declares a default: the default
    // would never be parsed, and the section would be built
    let vars = EnvVars::from([("APP", "false"), ("APP_LIMIT", "x")]);
    let (value, report) = BrokenDefault::parse("APP", &vars);
    assert!(value.is_none());
    assert_eq!(
        summary(&report),
        vec![
            issue("APP_LIMIT", "invalid", Severity::Warning),
            issue("APP_LIMIT", "invalid_default", Severity::Error),
        ]
    );
}

fn refine_site(env: &Site, ctx: &mut RefineCtx<'_>) {
    if env.ftps.port == 21 {
        ctx.push(Issue::new("APP_FTPS_PORT", Code::Invalid, Severity::Error));
    }
}

#[derive(EnvStruct, Debug)]
#[env(refine = refine_site)]
struct Site {
    ftps: Ftps,
}

#[test]
fn an_enclosing_refine_about_a_variable_of_a_section_off_is_a_warning() {
    // catches `RefineCtx::push` recording without softening by name: the error would stay one
    let vars = EnvVars::from([("APP_FTPS", "false")]);
    let (value, report) = Site::parse("APP", &vars);
    assert!(value.is_some(), "{report:?}");
    assert_eq!(
        summary(&report),
        vec![issue("APP_FTPS_PORT", "invalid", Severity::Warning)]
    );
}

#[derive(EnvStruct, Debug, Default)]
struct Single {
    a: u16,
}

#[derive(EnvStruct, Debug)]
struct StandIn {
    #[env(flatten, gate)]
    pin: Option<bool>,
    // a default the nested struct does not read: its stand-in cannot be built with no variable
    #[env(default = "x")]
    pair: Single,
}

#[test]
fn a_stand_in_that_cannot_be_built_is_an_error_about_its_default() {
    // catches keeping the stand-in's own records: a false "`APP_PAIR_A` is not set"; and dropping
    // the error for a stand-in that failed with none: the section `None` with no error
    let vars = EnvVars::from([("APP", "false"), ("APP_PAIR_A", "x")]);
    let (value, report) = StandIn::parse("APP", &vars);
    assert!(value.is_none());
    assert_eq!(
        summary(&report),
        vec![
            issue("APP_PAIR_A", "invalid", Severity::Warning),
            issue("APP_PAIR", "invalid_default", Severity::Error),
        ]
    );
    assert_eq!(
        report[1].to_string(),
        "`APP_PAIR`: default `x` does not parse"
    );
}

fn refine_limits(env: &Limits, ctx: &mut RefineCtx<'_>) {
    if env.max == 5 {
        ctx.push(Issue::new("APP_LIMITS_MAX", Code::Invalid, Severity::Error));
    }
}

#[derive(EnvStruct, Debug)]
#[env(refine = refine_limits)]
struct Limits {
    #[env(default = 5)]
    max: u16,
}

#[derive(EnvStruct, Debug)]
struct Throttle {
    #[env(flatten, gate)]
    pin: Option<bool>,
    // the struct reads no default of its own: its fields' defaults build it
    #[env(default = "")]
    limits: Limits,
}

#[test]
fn a_stand_in_does_not_report_the_checks_run_on_its_defaults() {
    // catches recording what the stand-in recorded: its refine's error on the default `max`
    // would fail the section switched off
    let vars = EnvVars::from([("APP", "false"), ("APP_LIMITS_MAX", "x")]);
    let (value, report) = Throttle::parse("APP", &vars);
    assert_eq!(
        value.map(|throttle| throttle.limits.max),
        Some(5),
        "{report:?}"
    );
    assert_eq!(
        summary(&report),
        vec![issue("APP_LIMITS_MAX", "invalid", Severity::Warning)]
    );
}

fn refine_shared(env: &SharedChecked, ctx: &mut RefineCtx<'_>) {
    if env.dup == 9 {
        ctx.push(Issue::new("APP_SEC_PORT", Code::Invalid, Severity::Error));
    }
}

#[derive(EnvStruct, Debug)]
#[env(refine = refine_shared)]
struct SharedChecked {
    sec: Sec,
    #[env(name = "sec_port")]
    dup: u16,
}

#[test]
fn a_refine_error_about_a_variable_a_field_on_reads_too_stays_an_error() {
    // catches softening a refine's error by name alone: the section off reads `APP_SEC_PORT`, but
    // so does the field `dup`, which is on, and its value would pass with a warning
    let vars = EnvVars::from([("APP_SEC", "false"), ("APP_SEC_PORT", "9")]);
    let (value, report) = SharedChecked::parse("APP", &vars);
    assert!(value.is_none());
    assert_eq!(
        summary(&report),
        vec![
            issue("APP_SEC_PORT", "shared", Severity::Warning),
            issue("APP_SEC_PORT", "invalid", Severity::Error),
        ]
    );
}

#[test]
fn a_repeat_is_dropped_and_a_different_error_of_the_same_variable_kept() {
    // catches telling repeats by variable and code alone: the default `2` would be dropped too
    let default =
        |value: &str| Issue::new("APP_N", Code::InvalidDefault, Severity::Error).with_value(value);
    let mut sink = IssueSink::new();
    let earlier = sink.mark();
    sink.push(default("1"));
    let since = sink.mark();
    sink.push(default("2"));
    sink.push(default("1"));
    sink.drop_repeats(earlier, since);
    let shown: Vec<_> = sink.issues().iter().map(ToString::to_string).collect();
    assert_eq!(
        shown,
        vec![
            "`APP_N`: default `1` does not parse",
            "`APP_N`: default `2` does not parse",
        ]
    );
}

fn refine_limit(env: &LabelledChecked, ctx: &mut RefineCtx<'_>) {
    if env.labels_limit == 7 {
        ctx.push(Issue::new(
            "APP_LABELS_LIMIT",
            Code::Invalid,
            Severity::Error,
        ));
    }
}

#[derive(EnvStruct, Debug)]
#[env(refine = refine_limit)]
struct LabelledChecked {
    #[env(flatten)]
    section: Labels,
    labels_limit: u16,
}

#[test]
fn a_refine_error_about_a_variable_a_map_off_reads_too_stays_an_error() {
    // catches telling the variables two fields read by their exact names: the map's
    // `APP_LABELS_*` and the field `labels_limit`, which is on, both read `APP_LABELS_LIMIT`
    let vars = EnvVars::from([("APP_ENABLED", "false"), ("APP_LABELS_LIMIT", "7")]);
    let (value, report) = LabelledChecked::parse("APP", &vars);
    assert!(value.is_none());
    assert_eq!(
        summary(&report),
        vec![issue("APP_LABELS_LIMIT", "invalid", Severity::Error)]
    );
}

#[derive(EnvStruct, Debug)]
struct Ports {
    ports: EnvMap<String, u16>,
}

#[test]
fn a_map_reports_every_entry_that_does_not_parse_in_name_order() {
    // catches a map parsed by the default `collect_from_env_vars`: it stops at the first bad
    // entry, and which one comes first hangs on the order of the environment
    let vars = EnvVars::from([
        ("APP_PORTS_B", "y"),
        ("APP_PORTS_OK", "21"),
        ("APP_PORTS_A", "x"),
    ]);
    let (value, report) = Ports::parse("APP", &vars);
    assert!(value.is_none());
    assert_eq!(
        summary(&report),
        vec![
            issue("APP_PORTS_A", "invalid", Severity::Error),
            issue("APP_PORTS_B", "invalid", Severity::Error),
        ]
    );
}

#[derive(EnvStruct, Debug)]
struct S3 {
    #[env(gate)]
    enabled: bool,
    port: u16,
}

#[derive(EnvStruct, Debug)]
struct Flagged {
    s3: S3,
    #[env(flatten)]
    flags: EnvMap<String, bool>,
}

#[test]
fn a_map_on_that_reads_a_variable_of_a_section_off_keeps_its_error() {
    // catches softening by variable name: the map's error about `APP_S3_PORT` would become a
    // warning, and the parse would return no value and no error
    let vars = EnvVars::from([("APP_S3_ENABLED", "false"), ("APP_S3_PORT", "x")]);
    let (value, report) = Flagged::parse("APP", &vars);
    assert!(value.is_none());
    assert_eq!(
        summary(&report),
        vec![
            issue("APP_S3_PORT", "invalid", Severity::Warning),
            issue("APP_S3_PORT", "invalid", Severity::Error),
        ]
    );
}

fn refine_tags(env: &TagsRoot, ctx: &mut RefineCtx<'_>) {
    if env.s.tags_max > env.cap {
        let var = ctx.var("s.tags_max").unwrap();
        ctx.push(Issue::new(var, Code::Invalid, Severity::Error));
    }
}

#[derive(EnvStruct, Debug, Default)]
struct Tags {
    #[env(gate)]
    enabled: bool,
    tags: EnvMap<String, String>,
    #[env(default = 5)]
    tags_max: u16,
}

#[derive(EnvStruct, Debug)]
#[env(refine = refine_tags)]
struct TagsRoot {
    s: Tags,
    #[env(default = 1)]
    cap: u16,
}

#[test]
fn a_refine_error_about_a_variable_only_sections_off_read_is_a_warning() {
    // catches: counting the readers of a variable without telling switched-off fields from fields
    // on: `APP_S_TAGS_MAX` is read by the map and the field of one section off, both switched off,
    // and the error stayed one
    let vars = EnvVars::from([("APP_S_ENABLED", "false")]);
    let (value, report) = TagsRoot::parse("APP", &vars);
    assert!(value.is_some(), "{report:?}");
    assert_eq!(
        summary(&report),
        vec![issue("APP_S_TAGS_MAX", "invalid", Severity::Warning)]
    );
}

fn refine_prefix(_: &Prefixed, ctx: &mut RefineCtx<'_>) {
    let map = ctx.var("s.labels").unwrap();
    ctx.push(Issue::new(map, Code::Invalid, Severity::Error));
    let nested = ctx.var("s.nested").unwrap();
    ctx.push(Issue::new(nested, Code::Invalid, Severity::Error));
}

#[derive(EnvStruct, Debug, Default)]
struct Host {
    #[env(default = "h")]
    host: String,
}

#[derive(EnvStruct, Debug, Default)]
struct Switched {
    #[env(gate)]
    enabled: bool,
    labels: EnvMap<String, String>,
    nested: Host,
}

#[derive(EnvStruct, Debug)]
#[env(refine = refine_prefix)]
struct Prefixed {
    s: Switched,
}

#[test]
fn a_refine_error_naming_a_map_or_a_struct_of_a_section_off_is_a_warning() {
    // catches: matching the remembered names with `reads` only: no remembered name reads the map's
    // or the nested struct's prefix `RefineCtx::var` gives, so both errors stayed errors
    let vars = EnvVars::from([("APP_S_ENABLED", "false")]);
    let (value, report) = Prefixed::parse("APP", &vars);
    assert!(value.is_some(), "{report:?}");
    assert_eq!(
        summary(&report),
        vec![
            issue("APP_S_LABELS", "invalid", Severity::Warning),
            issue("APP_S_NESTED", "invalid", Severity::Warning),
        ]
    );
}

fn refine_prefix_on(_: &PrefixOn, ctx: &mut RefineCtx<'_>) {
    let var = ctx.var("s.labels").unwrap();
    ctx.push(Issue::new(var, Code::Invalid, Severity::Error));
}

#[derive(EnvStruct, Debug)]
#[env(refine = refine_prefix_on)]
struct PrefixOn {
    s: Switched,
    #[env(name = "s_labels_limit", default = 3)]
    limit: u16,
}

#[test]
fn a_prefix_a_field_on_reads_under_stays_an_error() {
    // catches: softening a prefix because the map under it is switched off, while a field still on
    // reads a name under that prefix: `APP_S_LABELS_LIMIT` is read by `limit`, which is on
    let vars = EnvVars::from([("APP_S_ENABLED", "false")]);
    let (value, report) = PrefixOn::parse("APP", &vars);
    assert!(value.is_none());
    assert_eq!(
        summary(&report),
        vec![issue("APP_S_LABELS", "invalid", Severity::Error)]
    );
}

fn refine_nest(_: &Nest, ctx: &mut RefineCtx<'_>) {
    ctx.push(Issue::new(
        "APP_O_INNER_PORT",
        Code::Invalid,
        Severity::Error,
    ));
}

#[derive(EnvStruct, Debug, Default)]
struct NestInner {
    #[env(gate)]
    on: bool,
    #[env(default = 1)]
    port: u16,
}

#[derive(EnvStruct, Debug, Default)]
struct NestOuter {
    #[env(gate)]
    on: bool,
    inner: NestInner,
}

#[derive(EnvStruct, Debug)]
#[env(refine = refine_nest)]
struct Nest {
    o: NestOuter,
    #[env(name = "o_inner_port", default = 2)]
    port_again: u16,
}

#[test]
fn a_section_off_inside_a_section_off_is_remembered_once() {
    // catches: dropping the truncate in `switch_off`: the outer section also holds the inner
    // section's entry, so the name was remembered twice and outweighed the field still on reading
    // it, softening an error that stays one
    let vars = EnvVars::from([("APP_O_ON", "false"), ("APP_O_INNER_ON", "false")]);
    let (value, report) = Nest::parse("APP", &vars);
    assert!(value.is_none());
    assert_eq!(
        summary(&report),
        vec![
            issue("APP_O_INNER_PORT", "shared", Severity::Warning),
            issue("APP_O_INNER_PORT", "invalid", Severity::Error),
        ]
    );
}

#[derive(EnvStruct, Debug, Default)]
struct RootSection {
    #[env(gate)]
    sec_on: bool,
    #[env(flatten)]
    rest: EnvMap<String, String>,
}

fn refine_root(_: &RootPrefix, ctx: &mut RefineCtx<'_>) {
    // the flattened section at the root reads under the empty prefix
    let var = ctx.var("sec").unwrap();
    ctx.push(Issue::new(var, Code::Invalid, Severity::Error));
}

#[derive(EnvStruct, Debug)]
#[env(refine = refine_root)]
struct RootPrefix {
    #[env(flatten)]
    sec: RootSection,
    #[env(default = 1)]
    port: u16,
}

#[test]
fn an_error_about_the_root_prefix_a_field_on_reads_under_stays_an_error() {
    // catches: an empty prefix covering no name but the root map's `*`: the map is off, so the
    // error was softened although `PORT` and the gate `SEC_ON`, both on, read under it
    let vars = EnvVars::from([("SEC_ON", "false"), ("PORT", "7")]);
    let (value, report) = RootPrefix::parse("", &vars);
    assert!(value.is_none(), "{report:?}");
    assert_eq!(
        summary(&report),
        vec![issue("", "invalid", Severity::Error)]
    );
}

// catches: `Code::Rejected` falling into another code's text
#[test]
fn a_rejected_value_reads_as_refused_not_unparsed() {
    let issue = Issue::new("APP_X", Code::Rejected, Severity::Error).with_value("7");
    assert_eq!(issue.code().as_str(), "rejected");
    assert_eq!(issue.to_string(), "`APP_X`: value `7` is rejected");

    let issue = Issue::new("APP_X", Code::Rejected, Severity::Error);
    assert_eq!(issue.code().as_str(), "rejected");
    assert_eq!(issue.to_string(), "`APP_X` is rejected");
}

#[derive(EnvStruct, Debug, Default)]
struct Mail {
    #[env(gate)]
    enabled: bool,
    #[env(default = "localhost")]
    host: String,
    #[env(default = 25)]
    port: u16,
}

fn refine_mail_section(_: &MailRoot, ctx: &mut RefineCtx<'_>) {
    let var = ctx.var("mail").unwrap();
    ctx.push(Issue::new(var, Code::Rejected, Severity::Error));
}

#[derive(EnvStruct, Debug)]
#[env(refine = refine_mail_section)]
struct MailRoot {
    mail: Mail,
}

#[test]
fn a_refine_error_about_the_prefix_of_a_section_off_is_a_warning() {
    // catches: counting the switch of a section off as a field still on: every error about the
    // section's own prefix stayed an error, since the switch lies under it
    let vars = EnvVars::from([("APP_MAIL_ENABLED", "false")]);
    let (value, report) = MailRoot::parse("APP", &vars);
    assert!(value.is_some(), "{report:?}");
    assert_eq!(
        summary(&report),
        vec![issue("APP_MAIL", "rejected", Severity::Warning)]
    );
}

#[test]
fn a_refine_error_about_the_prefix_of_a_section_on_stays_an_error() {
    // catches: remembering the switches of a section that is on
    let vars = EnvVars::from([("APP_MAIL_ENABLED", "true")]);
    let (value, report) = MailRoot::parse("APP", &vars);
    assert!(value.is_none());
    assert_eq!(
        summary(&report),
        vec![issue("APP_MAIL", "rejected", Severity::Error)]
    );
}

fn refine_mail_switch(_: &MailSwitch, ctx: &mut RefineCtx<'_>) {
    let var = ctx.var("mail.enabled").unwrap();
    ctx.push(Issue::new(var, Code::Rejected, Severity::Error));
}

#[derive(EnvStruct, Debug)]
#[env(refine = refine_mail_switch)]
struct MailSwitch {
    mail: Mail,
}

#[test]
fn a_refine_error_about_the_switch_of_a_section_off_stays_an_error() {
    // catches: letting a switch stand off for an error about its own variable, which was read and
    // turned the section off
    let vars = EnvVars::from([("APP_MAIL_ENABLED", "false")]);
    let (value, report) = MailSwitch::parse("APP", &vars);
    assert!(value.is_none());
    assert_eq!(
        summary(&report),
        vec![issue("APP_MAIL_ENABLED", "rejected", Severity::Error)]
    );
}

#[test]
fn a_direct_parse_keeps_an_error_about_a_switch_an_error() {
    // catches: the same, where no fields are listed and only the remembered names decide
    let vars = EnvVars::from([("APP_MAIL_ENABLED", "false")]);
    let mut sink = IssueSink::new();
    let value = MailSwitch::collect_from_env_vars(&vars, "APP", None, &mut sink);
    assert!(value.is_some());
    assert_eq!(
        summary(sink.issues()),
        vec![issue("APP_MAIL_ENABLED", "rejected", Severity::Error)]
    );
}

#[derive(EnvStruct, Debug, Default)]
struct Pinned {
    #[env(flatten, gate)]
    pin: Option<bool>,
    #[env(default = 1)]
    level: u16,
}

fn refine_pinned(_: &PinnedRoot, ctx: &mut RefineCtx<'_>) {
    let var = ctx.var("pinned").unwrap();
    ctx.push(Issue::new(var, Code::Rejected, Severity::Error));
}

#[derive(EnvStruct, Debug)]
#[env(refine = refine_pinned)]
struct PinnedRoot {
    pinned: Pinned,
}

#[test]
fn an_error_about_the_prefix_a_flattened_switch_reads_stays_an_error() {
    // catches: softening an error about a flattened switch: its variable is the section's prefix,
    // so the error names the switch itself, which was read and turned the section off
    let vars = EnvVars::from([("APP_PINNED", "false")]);
    let (value, report) = PinnedRoot::parse("APP", &vars);
    assert!(value.is_none());
    assert_eq!(
        summary(&report),
        vec![issue("APP_PINNED", "rejected", Severity::Error)]
    );
}

#[test]
fn a_direct_parse_keeps_an_error_about_the_prefix_a_flattened_switch_reads_an_error() {
    // catches: softening by the section's other fields under the prefix where no fields are
    // listed: the prefix is the switch's own variable, read and decided
    let vars = EnvVars::from([("APP_PINNED", "false")]);
    let mut sink = IssueSink::new();
    let value = PinnedRoot::collect_from_env_vars(&vars, "APP", None, &mut sink);
    assert!(value.is_some());
    assert_eq!(
        summary(sink.issues()),
        vec![issue("APP_PINNED", "rejected", Severity::Error)]
    );
}

#[derive(EnvStruct, Debug, Default)]
struct Spool {
    #[env(gate)]
    enabled: bool,
    #[env(default = 1)]
    depth: u16,
}

#[derive(EnvStruct, Debug, Default)]
struct Relay {
    #[env(gate)]
    enabled: bool,
    #[env(default = 1)]
    port: u16,
    spool: Spool,
}

/// Rejects every name of the two sections, so each outcome shows which of them stands off.
fn refine_relay(_: &RelayRoot, ctx: &mut RefineCtx<'_>) {
    for field in [
        "relay",
        "relay.enabled",
        "relay.spool",
        "relay.spool.enabled",
    ] {
        let var = ctx.var(field).unwrap();
        ctx.push(Issue::new(var, Code::Rejected, Severity::Error));
    }
}

#[derive(EnvStruct, Debug)]
#[env(refine = refine_relay)]
struct RelayRoot {
    relay: Relay,
}

#[test]
fn an_inner_section_off_inside_one_on_softens_only_its_own_prefix() {
    // catches: the inner switch standing off for its own variable, or the inner section off
    // switching off the outer prefix, which the outer section's fields still on read
    let vars = EnvVars::from([
        ("APP_RELAY_ENABLED", "true"),
        ("APP_RELAY_SPOOL_ENABLED", "false"),
    ]);
    let (_, report) = RelayRoot::parse("APP", &vars);
    assert_eq!(
        summary(&report),
        vec![
            issue("APP_RELAY", "rejected", Severity::Error),
            issue("APP_RELAY_ENABLED", "rejected", Severity::Error),
            issue("APP_RELAY_SPOOL", "rejected", Severity::Warning),
            issue("APP_RELAY_SPOOL_ENABLED", "rejected", Severity::Error),
        ]
    );
}

#[test]
fn a_section_off_switches_off_the_switch_of_a_section_inside_it() {
    // catches: the inner switch kept as a switch once the outer section is off, though nothing
    // reads it then; and the outer switch softened for its own variable
    let vars = EnvVars::from([
        ("APP_RELAY_ENABLED", "false"),
        ("APP_RELAY_SPOOL_ENABLED", "false"),
    ]);
    let (value, report) = RelayRoot::parse("APP", &vars);
    assert!(value.is_none());
    assert_eq!(
        summary(&report),
        vec![
            issue("APP_RELAY", "rejected", Severity::Warning),
            issue("APP_RELAY_ENABLED", "rejected", Severity::Error),
            issue("APP_RELAY_SPOOL", "rejected", Severity::Warning),
            issue("APP_RELAY_SPOOL_ENABLED", "rejected", Severity::Warning),
        ]
    );
}

#[derive(EnvStruct, Debug, Default)]
struct SwitchReader {
    #[env(name = "enabled")]
    raw: Option<String>,
}

fn refine_watched(_: &Watched, ctx: &mut RefineCtx<'_>) {
    for field in ["mail", "mail.enabled"] {
        let var = ctx.var(field).unwrap();
        ctx.push(Issue::new(var, Code::Rejected, Severity::Error));
    }
}

#[derive(EnvStruct, Debug)]
#[env(refine = refine_watched)]
struct Watched {
    mail: Mail,
    #[env(name = "mail")]
    reader: SwitchReader,
}

#[test]
fn a_switch_another_field_still_on_reads_keeps_the_prefix_an_error() {
    // catches: softening by the switched-off section alone, while a field outside it, still on,
    // reads the switch's variable under the same prefix
    let vars = EnvVars::from([("APP_MAIL_ENABLED", "false")]);
    let (value, report) = Watched::parse("APP", &vars);
    assert!(value.is_none());
    assert_eq!(
        summary(&report),
        vec![
            issue("APP_MAIL_ENABLED", "shared", Severity::Warning),
            issue("APP_MAIL", "rejected", Severity::Error),
            issue("APP_MAIL_ENABLED", "rejected", Severity::Error),
        ]
    );
}

#[derive(EnvStruct, Debug)]
struct Quota {
    #[env(gate)]
    enabled: bool,
    limits: EnvJson<Vec<u16>>,
}

#[derive(EnvStruct, Debug)]
struct QuotaRoot {
    quota: Quota,
}

#[test]
fn a_json_field_without_a_default_stands_in_a_section_off() {
    // catches: `EnvJson` without `Default`, which a field of a gated section with no declared
    // default needs for its stand-in; this test then does not compile
    let vars = EnvVars::from([("APP_QUOTA_ENABLED", "false"), ("APP_QUOTA_LIMITS", "[x]")]);
    let (value, report) = QuotaRoot::parse("APP", &vars);
    assert_eq!(
        value.map(|root| root.quota.limits),
        Some(EnvJson::default())
    );
    assert_eq!(
        summary(&report),
        vec![issue("APP_QUOTA_LIMITS", "invalid", Severity::Warning)]
    );
}

fn reject_pool(pool: &Pool, ctx: &mut RefineCtx<'_>) {
    if pool.size == 0 {
        ctx.reject(
            "size",
            Some(pool.size.to_string()),
            "must be greater than zero",
        );
    }
    if pool.idle.is_zero() {
        // a parsed duration does not read as it was set, so it is not shown
        ctx.reject("idle", None, "must be greater than zero");
    }
}

#[derive(EnvStruct, Debug)]
#[env(refine = reject_pool)]
struct Pool {
    #[env(flatten, gate)]
    pin: Option<bool>,
    #[env(default = 4)]
    size: usize,
    #[env(default = "30s")]
    idle: std::time::Duration,
}

// catches: `reject` naming another variable or code, dropping the message, showing a value it was
// not given, or recording its error unsoftened under a gate that is off
#[test]
fn a_rejection_names_the_fields_variable_and_is_softened_like_any_issue() {
    let vars = EnvVars::from([("APP_POOL_SIZE", "0"), ("APP_POOL_IDLE", "0s")]);
    let (pool, report) = Pool::parse("APP_POOL", &vars);
    assert!(pool.is_none());
    assert_eq!(
        summary(&report),
        vec![
            issue("APP_POOL_SIZE", "rejected", Severity::Error),
            issue("APP_POOL_IDLE", "rejected", Severity::Error),
        ]
    );
    assert_eq!(report[0].value(), Some("0"));
    assert_eq!(report[1].value(), None);
    for issue in report.iter() {
        assert_eq!(issue.message(), Some("must be greater than zero"));
    }

    let vars = EnvVars::from([("APP_POOL", "false"), ("APP_POOL_SIZE", "0")]);
    let (pool, report) = Pool::parse("APP_POOL", &vars);
    assert!(pool.is_some());
    assert_eq!(
        summary(&report),
        vec![issue("APP_POOL_SIZE", "rejected", Severity::Warning)]
    );

    // the values next to the bound pass: the check rejects zero only
    let vars = EnvVars::from([("APP_POOL_SIZE", "1"), ("APP_POOL_IDLE", "1ns")]);
    let (pool, report) = Pool::parse("APP_POOL", &vars);
    assert!(pool.is_some() && report.is_empty(), "{report}");
}

fn reject_misspelt(_: &Misspelt, ctx: &mut RefineCtx<'_>) {
    ctx.reject("sise", None, "never");
}

#[derive(EnvStruct, Debug)]
#[env(refine = reject_misspelt)]
struct Misspelt {
    #[env(default = 1)]
    size: usize,
}

// catches: a misspelt field name passing silently as an issue about no variable
#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "the refined struct has no field `sise`")]
fn a_rejection_of_a_field_the_struct_lacks_panics_in_a_debug_build() {
    let _ = Misspelt::parse("APP", &EnvVars::from([("APP_SIZE", "1")]));
}

fn reject_secrets(login: &Login, ctx: &mut RefineCtx<'_>) {
    if login.password.len() < 8 {
        ctx.reject(
            "password",
            Some(login.password.clone()),
            "shorter than `pw-SECRET`",
        );
    }
    if login.token.expose().len() < 8 {
        let var = ctx.var("token").unwrap();
        let issue = Issue::error(var, Code::Rejected)
            .with_value(login.token.expose().clone())
            .with_message("shorter than `tk-SECRET`");
        ctx.push(issue);
    }
    if login.user.len() < 2 {
        ctx.reject("user", Some(login.user.clone()), "too short");
    }
}

#[derive(EnvStruct, Debug)]
struct Inner {
    key: String,
}

fn reject_inner(cfg: &Vault, ctx: &mut RefineCtx<'_>) {
    if cfg.inner.key.len() < 8 {
        let var = format!("{}_KEY", ctx.var("inner").unwrap());
        ctx.push(Issue::error(var, Code::Rejected).with_value(cfg.inner.key.clone()));
    }
}

#[derive(EnvStruct, Debug)]
#[env(refine = reject_inner)]
struct Vault {
    #[env(secret)]
    inner: Inner,
}

#[derive(EnvStruct, Debug)]
#[env(refine = reject_secrets)]
struct Login {
    user: String,
    #[env(secret)]
    password: String,
    token: Secret<String>,
}

// catches: a refine's issue about a secret field recorded as given, its value or words showing
// the secret, where the field's own parse would have hidden them; and a plain field's issue
// hidden along with them
#[test]
fn a_refines_issue_about_a_secret_field_is_hidden() {
    let vars = EnvVars::from([
        ("APP_USER", "u"),
        ("APP_PASSWORD", "pw-SECRET"),
        ("APP_TOKEN", "tk-S"),
    ]);
    let (login, report) = Login::parse("APP", &vars);
    assert!(login.is_none());
    let printed = format!("{report} {report:?} {report:#?}");
    assert!(!printed.contains("SECRET"), "{printed}");
    assert!(!printed.contains("tk-S"), "{printed}");
    let hidden: Vec<_> = report
        .iter()
        .filter(|issue| issue.var() != "APP_USER")
        .map(|issue| (issue.var(), issue.value(), issue.message()))
        .collect();
    assert_eq!(
        hidden,
        [("APP_TOKEN", Some(SECRET_VALUE), None),],
        "the password is long enough; the token is hidden: {report}"
    );
    let user = report
        .iter()
        .find(|issue| issue.var() == "APP_USER")
        .unwrap();
    assert_eq!(
        (user.value(), user.message()),
        (Some("u"), Some("too short"))
    );

    let vars = EnvVars::from([
        ("APP_USER", "user"),
        ("APP_PASSWORD", "pw-SEC"),
        ("APP_TOKEN", "tk-longer"),
    ]);
    let (_, report) = Login::parse("APP", &vars);
    let printed = format!("{report} {report:?} {report:#?}");
    assert!(!printed.contains("pw-SEC"), "{printed}");
    assert_eq!(
        report
            .iter()
            .map(|issue| (issue.var(), issue.value()))
            .collect::<Vec<_>>(),
        [("APP_PASSWORD", Some(SECRET_VALUE))]
    );

    // a variable inside a secret section is hidden too
    let vars = EnvVars::from([("APP_INNER_KEY", "k-SEC")]);
    let (_, report) = Vault::parse("APP", &vars);
    assert_eq!(report.len(), 1, "{report}");
    assert_eq!(report[0].value(), Some(SECRET_VALUE));
    assert!(!format!("{report} {report:?}").contains("k-SEC"));
}

fn reject_db_url(cfg: &Sibling, ctx: &mut RefineCtx<'_>) {
    ctx.reject("db_url", Some(cfg.db_url.clone()), "must use tls");
    ctx.reject("db", Some(cfg.db.expose().clone()), "must use tls");
}

#[derive(EnvStruct, Debug)]
#[env(refine = reject_db_url)]
struct Sibling {
    db: Secret<String>,
    db_url: String,
}

#[derive(EnvStruct, Debug)]
struct Creds {
    password: String,
}

fn reject_flat(cfg: &Flat, ctx: &mut RefineCtx<'_>) {
    ctx.reject("port", Some(cfg.port.to_string()), "too low");
    ctx.reject(
        "creds.password",
        Some(cfg.creds.password.clone()),
        "too short",
    );
}

#[derive(EnvStruct, Debug)]
#[env(refine = reject_flat)]
struct Flat {
    port: u16,
    #[env(flatten, secret)]
    creds: Creds,
}

fn reject_named(cfg: &Named, ctx: &mut RefineCtx<'_>) {
    ctx.reject(
        "creds.password",
        Some(cfg.creds.password.clone()),
        "too short",
    );
}

#[derive(EnvStruct, Debug)]
#[env(refine = reject_named)]
struct Named {
    #[env(secret, var = "creds")]
    creds: Creds,
}

fn dev_token() -> String {
    "dev-SECRET".into()
}

fn reject_token(cfg: &Defaulted, ctx: &mut RefineCtx<'_>) {
    ctx.reject("token", Some(cfg.token.clone()), "a development token");
    ctx.reject("user", Some(cfg.user.clone()), "unknown");
}

#[derive(EnvStruct, Debug)]
#[env(refine = reject_token)]
struct Defaulted {
    user: String,
    #[env(secret, default_value = dev_token())]
    token: String,
}

/// Every issue as `(var, value, message)`, in order.
fn shown(report: &Report) -> Vec<(&str, Option<&str>, Option<&str>)> {
    report
        .iter()
        .map(|issue| (issue.var(), issue.value(), issue.message()))
        .collect()
}

// catches: a secret's name matched as a prefix, so a sibling whose name starts with it is hidden;
// and the secret itself shown once the prefix rule is gone
#[test]
fn a_sibling_whose_name_starts_with_a_secrets_stays_shown() {
    let vars = EnvVars::from([("APP_DB", "pg://SECRET"), ("APP_DB_URL", "pg://host")]);
    let (_, report) = Sibling::parse("APP", &vars);
    assert!(!format!("{report} {report:?} {report:#?}").contains("SECRET"));
    assert_eq!(
        shown(&report),
        [
            ("APP_DB_URL", Some("pg://host"), Some("must use tls")),
            ("APP_DB", Some(SECRET_VALUE), None),
        ]
    );
}

// catches: a flattened secret's variables left unnoted, under a prefix and under none; and a
// sibling hidden with them, by a secret matched as the prefix its section is read under
#[test]
fn a_flattened_secret_hides_its_own_variables_only() {
    let vars = EnvVars::from([("APP_PORT", "1"), ("APP_PASSWORD", "pw-SECRET")]);
    let (_, report) = Flat::parse("APP", &vars);
    assert!(!format!("{report} {report:?} {report:#?}").contains("SECRET"));
    assert_eq!(
        shown(&report),
        [
            ("APP_PORT", Some("1"), Some("too low")),
            ("APP_PASSWORD", Some(SECRET_VALUE), None),
        ]
    );

    let vars = EnvVars::from([("PORT", "1"), ("PASSWORD", "pw-SECRET")]);
    let (_, report) = Flat::parse("", &vars);
    assert!(!format!("{report} {report:?} {report:#?}").contains("SECRET"));
    assert_eq!(
        shown(&report),
        [
            ("PORT", Some("1"), Some("too low")),
            ("PASSWORD", Some(SECRET_VALUE), None),
        ]
    );
}

// catches: a nested secret noted by the name as written in `var`, which differs from the
// variable's spelling, so its variables are not hidden
#[test]
fn a_nested_secret_named_by_var_hides_its_variables() {
    let vars = EnvVars::from([("CREDS_PASSWORD", "pw-SECRET")]);
    let (_, report) = Named::parse("", &vars);
    assert!(!format!("{report} {report:?} {report:#?}").contains("SECRET"));
    assert_eq!(
        shown(&report),
        [("CREDS_PASSWORD", Some(SECRET_VALUE), None)]
    );
}

// catches: a secret noted only once its variable is read, so a default it falls back to is shown;
// and a plain sibling hidden with it
#[test]
fn a_secrets_default_is_hidden_when_its_variable_is_unset() {
    let vars = EnvVars::from([("APP_USER", "nobody")]);
    let (_, report) = Defaulted::parse("APP", &vars);
    assert!(!format!("{report} {report:?} {report:#?}").contains("SECRET"));
    assert_eq!(
        shown(&report),
        [
            ("APP_TOKEN", Some(SECRET_VALUE), None),
            ("APP_USER", Some("nobody"), Some("unknown")),
        ]
    );
}

#[derive(EnvStruct, Debug)]
struct DbSection {
    #[env(secret)]
    password: String,
    host: String,
}

fn dev_db() -> DbSection {
    DbSection {
        password: "dev-SECRET".into(),
        host: "localhost".into(),
    }
}

type SecretToken = Secret<String>;

fn reject_dev_values(cfg: &DevValues, ctx: &mut RefineCtx<'_>) {
    ctx.reject(
        "db.password",
        Some(cfg.db.password.clone()),
        "a development password",
    );
    ctx.reject("db.host", Some(cfg.db.host.clone()), "a development host");
    if let Some(optional) = &cfg.optional {
        let var = ctx.var("optional").unwrap();
        ctx.push(Issue::error(var, Code::Rejected).with_value(optional.expose().clone()));
    }
    let var = ctx.var("aliased").unwrap();
    ctx.push(Issue::error(var, Code::Rejected).with_value(cfg.aliased.expose().clone()));
}

#[derive(EnvStruct, Debug)]
#[env(refine = reject_dev_values)]
struct DevValues {
    port: u16,
    #[env(default_value = dev_db())]
    db: DbSection,
    #[env(default_value = Some(Secret::new(dev_token())))]
    optional: Option<Secret<String>>,
    #[env(default_value = Secret::new(dev_token()))]
    aliased: SecretToken,
}

// catches: a secret noted only as its field is read, so one a section's default, an `Option`'s
// default or an alias's default stands in for is shown; and an `Option` of a `Secret` listed
// unmarked, its usage default shown
#[test]
fn a_secret_a_default_stands_in_for_is_hidden_whatever_holds_it() {
    let vars = EnvVars::from([("APP_PORT", "1")]);
    let (_, report) = DevValues::parse("APP", &vars);
    assert!(!format!("{report} {report:?} {report:#?}").contains("SECRET"));
    assert_eq!(
        shown(&report),
        [
            ("APP_DB_PASSWORD", Some(SECRET_VALUE), None),
            ("APP_DB_HOST", Some("localhost"), Some("a development host")),
            ("APP_OPTIONAL", Some(SECRET_VALUE), None),
            ("APP_ALIASED", Some(SECRET_VALUE), None),
        ]
    );

    #[derive(EnvStruct, Debug)]
    struct Defaulted {
        #[env(default = "dev-SECRET")]
        optional: Option<Secret<String>>,
    }
    let entries = Defaulted::get_env_entries("APP", None);
    assert_eq!(
        entries
            .iter()
            .map(|entry| (entry.name.as_str(), entry.default.as_deref(), entry.secret))
            .collect::<Vec<_>>(),
        [("APP_OPTIONAL", Some(SECRET_VALUE), true)]
    );
}

#[derive(EnvStruct, Debug)]
#[env(refine = reject_early)]
struct Early {
    #[env(shared)]
    token: String,
}

fn reject_early(early: &Early, ctx: &mut RefineCtx<'_>) {
    ctx.reject("token", Some(early.token.clone()), "too short");
}

#[derive(EnvStruct, Debug)]
struct Late {
    #[env(secret, shared)]
    token: String,
}

#[derive(EnvStruct, Debug)]
struct Ordered {
    #[env(flatten)]
    early: Early,
    #[env(flatten)]
    late: Late,
}

// catches: secrets noted as the fields parse, so a check of a section read before the secret
// field shows the variable both read; and the noting left to `parse` alone, so a caller driving
// the sink itself shows a secret its struct's check rejects
#[test]
fn a_secret_is_hidden_whatever_reads_it_first_and_whoever_drives_the_parse() {
    let vars = EnvVars::from([("APP_TOKEN", "tk-SECRET")]);
    let (_, report) = Ordered::parse("APP", &vars);
    assert!(!format!("{report} {report:?} {report:#?}").contains("SECRET"));
    assert_eq!(shown(&report), [("APP_TOKEN", Some(SECRET_VALUE), None)]);

    // the check pushes the token's issue by hand: only the noted name hides it
    let vars = EnvVars::from([
        ("APP_USER", "user"),
        ("APP_PASSWORD", "pw-longer"),
        ("APP_TOKEN", "tk-SEC"),
    ]);
    let mut sink = IssueSink::new();
    let _ = Login::collect_from_env_vars(&vars, "APP", None, &mut sink);
    // a second struct collected into the same sink notes its own
    let other = EnvVars::from([
        ("OTHER_USER", "user"),
        ("OTHER_PASSWORD", "pw-longer"),
        ("OTHER_TOKEN", "tk-SEC"),
    ]);
    let _ = Login::collect_from_env_vars(&other, "OTHER", None, &mut sink);
    let report = sink.into_report();
    assert!(!format!("{report} {report:?} {report:#?}").contains("SEC"));
    assert_eq!(
        shown(&report),
        [
            ("APP_TOKEN", Some(SECRET_VALUE), None),
            ("OTHER_TOKEN", Some(SECRET_VALUE), None),
        ]
    );
}

fn reject_sections(cfg: &Sections, ctx: &mut RefineCtx<'_>) {
    ctx.reject("creds", Some(cfg.creds.password.clone()), "too short");
    ctx.reject("inner", Some(cfg.inner.key.clone()), "too short");
    ctx.reject("plain", Some(cfg.plain.host.clone()), "unknown host");
}

#[derive(EnvStruct, Debug)]
struct PlainSection {
    host: String,
}

#[derive(EnvStruct, Debug)]
#[env(refine = reject_sections)]
struct Sections {
    #[env(flatten, secret)]
    creds: Creds,
    #[env(secret)]
    inner: Inner,
    plain: PlainSection,
}

// catches: a rejection of a secret section hidden only by its variable, so a section's prefix,
// or a flattened section's, which is the struct's own, shows the value; and a plain section
// hidden with them
#[test]
fn a_rejection_of_a_secret_section_is_hidden_by_the_field() {
    let vars = EnvVars::from([
        ("APP_PASSWORD", "pw-SECRET"),
        ("APP_INNER_KEY", "k-SECRET"),
        ("APP_PLAIN_HOST", "example"),
    ]);
    let (_, report) = Sections::parse("APP", &vars);
    assert!(!format!("{report} {report:?} {report:#?}").contains("SECRET"));
    assert_eq!(
        shown(&report),
        [
            ("APP", Some(SECRET_VALUE), None),
            ("APP_INNER", Some(SECRET_VALUE), None),
            ("APP_PLAIN", Some("example"), Some("unknown host")),
        ]
    );
}

fn reject_misspelt_password(cfg: &MisspeltLogin, ctx: &mut RefineCtx<'_>) {
    ctx.reject(
        "pasword",
        Some(cfg.login.password.clone()),
        "shorter than `pw-SECRET`",
    );
}

#[derive(EnvStruct, Debug)]
#[env(refine = reject_misspelt_password)]
struct MisspeltLogin {
    #[env(flatten)]
    login: Login,
}

// catches: a release build's rejection of a field the struct lacks recorded as given, its value
// and words showing whatever the check handed it; and recorded about no variable at all
#[test]
#[cfg(not(debug_assertions))]
fn a_rejection_of_a_field_the_struct_lacks_is_hidden_in_a_release_build() {
    let vars = EnvVars::from([
        ("APP_USER", "user"),
        ("APP_PASSWORD", "pw-SECRET"),
        ("APP_TOKEN", "tk-longer"),
    ]);
    let (_, report) = MisspeltLogin::parse("APP", &vars);
    assert!(!format!("{report} {report:?} {report:#?}").contains("SECRET"));
    assert_eq!(shown(&report), [("APP", Some(SECRET_VALUE), None)]);

    let vars = EnvVars::from([
        ("USER", "user"),
        ("PASSWORD", "pw-SECRET"),
        ("TOKEN", "tk-longer"),
    ]);
    let (_, report) = MisspeltLogin::parse("", &vars);
    assert_eq!(shown(&report), [("pasword", Some(SECRET_VALUE), None)]);
}

#[derive(EnvStruct, Debug)]
#[env(refine = reject_child)]
struct Child {
    #[env(shared)]
    token: String,
}

fn reject_child(child: &Child, ctx: &mut RefineCtx<'_>) {
    ctx.reject("token", Some(child.token.clone()), "too short");
}

fn reject_parent(parent: &Parent, ctx: &mut RefineCtx<'_>) {
    let var = format!("{}_PASSWORD", ctx.prefix());
    ctx.push(Issue::error(var, Code::Rejected).with_value(parent.password.clone()));
    ctx.reject(
        "holder.creds",
        Some(parent.holder.creds.password.clone()),
        "too short",
    );
}

#[derive(EnvStruct, Debug)]
struct Holder {
    #[env(secret)]
    creds: Creds,
}

#[derive(EnvStruct, Debug)]
#[env(refine = reject_parent)]
struct Parent {
    #[env(flatten)]
    child: Child,
    #[env(secret, shared)]
    token: String,
    #[env(secret)]
    password: String,
    holder: Holder,
}

// catches: secrets noted only by `parse`, or only by the struct a check belongs to, so a caller
// driving the sink itself shows a secret a section below rejects, or one an enclosing check
// pushes by hand; and a secret section reached through a plain one rejected by its field shown
#[test]
fn a_caller_driving_the_sink_has_every_secret_below_hidden() {
    let vars = EnvVars::from([
        ("APP_TOKEN", "tk-SECRET"),
        ("APP_PASSWORD", "pw-SECRET"),
        ("APP_HOLDER_CREDS_PASSWORD", "cr-SECRET"),
    ]);
    let mut sink = IssueSink::new();
    let _ = Parent::collect_from_env_vars(&vars, "APP", None, &mut sink);
    let report = sink.into_report();
    assert!(!format!("{report} {report:?} {report:#?}").contains("SECRET"));
    assert_eq!(
        shown(&report),
        [
            ("APP_TOKEN", Some(SECRET_VALUE), None),
            ("APP_PASSWORD", Some(SECRET_VALUE), None),
            ("APP_HOLDER_CREDS", Some(SECRET_VALUE), None),
        ]
    );
}

fn reject_wrapped(cfg: &Wrapped, ctx: &mut RefineCtx<'_>) {
    let var = ctx.var("shared").unwrap();
    ctx.push(Issue::error(var, Code::Rejected).with_value(cfg.shared.expose().clone()));
}

#[derive(EnvStruct, Debug)]
#[env(refine = reject_wrapped)]
struct Wrapped {
    #[env(default = "dev-SECRET")]
    shared: std::sync::Arc<Secret<String>>,
    plain: std::sync::Arc<Option<String>>,
    #[env(parse_with = parse_token)]
    parsed: Option<Secret<String>>,
}

fn parse_token(text: &str) -> Result<Option<Secret<String>>, String> {
    match text.starts_with("tk-") {
        true => Ok(Some(Secret::new(text.to_owned()))),
        false => Err(format!("`{text}` is no token")),
    }
}

// catches: a wrapper of a `Secret` listing its own entry, unmarked, its default shown; a wrapper
// taking its inner type's `required` where its own parse still requires the variable; and a field
// its own parser reads, typed `Option<Secret<..>>`, shown since the derive saw only `Option`
#[test]
fn a_wrapper_of_a_secret_is_listed_secret_and_keeps_its_own_required() {
    let entries = Wrapped::get_env_entries("APP", None);
    assert_eq!(
        entries
            .iter()
            .map(|entry| (
                entry.name.as_str(),
                entry.default.as_deref(),
                entry.required,
                entry.secret
            ))
            .collect::<Vec<_>>(),
        [
            ("APP_SHARED", Some(SECRET_VALUE), false, true),
            ("APP_PLAIN", None, true, false),
            ("APP_PARSED", None, true, true),
        ]
    );

    let vars = EnvVars::from([("APP_PLAIN", "p"), ("APP_PARSED", "x-SECRET")]);
    let (_, report) = Wrapped::parse("APP", &vars);
    assert!(!format!("{report} {report:?} {report:#?}").contains("SECRET"));
    assert_eq!(
        report
            .iter()
            .map(|issue| (issue.var(), issue.value()))
            .collect::<Vec<_>>(),
        [("APP_PARSED", Some(SECRET_VALUE))]
    );

    let vars = EnvVars::from([("APP_PLAIN", "p"), ("APP_PARSED", "tk-1")]);
    let (_, report) = Wrapped::parse("APP", &vars);
    assert!(!format!("{report} {report:?} {report:#?}").contains("SECRET"));
    assert_eq!(shown(&report), [("APP_SHARED", Some(SECRET_VALUE), None)]);
}

/// A value whose parse error quotes the text it was given.
#[derive(Debug)]
struct Quoting(String);

impl EnvParsePrimitive for Quoting {
    fn parse(val: &str) -> Result<Self, envstruct::BoxError> {
        match val.starts_with("ok") {
            true => Ok(Quoting(val.to_owned())),
            false => Err(format!("`{val}` is not ok").into()),
        }
    }
}

fn parse_boxed(text: &str) -> Result<Box<Secret<String>>, String> {
    match text.starts_with("tk-") {
        true => Ok(Box::new(Secret::new(text.to_owned()))),
        false => Err(format!("`{text}` is no token")),
    }
}

#[derive(EnvStruct, Debug)]
struct Pointers {
    quoting: std::sync::Arc<Secret<Quoting>>,
    #[env(parse_with = parse_boxed)]
    boxed: Box<Secret<String>>,
}

// catches: a smart pointer of a `Secret` read by its own type keeping the parser's error, which
// quotes the value, since `Secret`'s own read never runs; and a field its own parser reads, typed
// `Box<Secret<..>>`, shown since the derive did not look through the `Box`
#[test]
fn a_secret_behind_a_smart_pointer_hides_the_parsers_error() {
    let vars = EnvVars::from([("APP_QUOTING", "bad-SECRET"), ("APP_BOXED", "x-SECRET")]);
    let (_, report) = Pointers::parse("APP", &vars);
    let sources: Vec<String> = report
        .iter()
        .filter_map(|issue| issue.source())
        .map(|source| source.to_string())
        .collect();
    let printed = format!("{report} {report:?} {report:#?} {sources:?}");
    assert!(!printed.contains("SECRET"), "{printed}");
    assert_eq!(
        report
            .iter()
            .map(|issue| (issue.var(), issue.value()))
            .collect::<Vec<_>>(),
        [
            ("APP_QUOTING", Some(SECRET_VALUE)),
            ("APP_BOXED", Some(SECRET_VALUE))
        ]
    );
}

#[derive(EnvStruct, Debug)]
#[env(refine = reject_key)]
struct Keyed {
    port: u16,
}

fn reject_key(_: &Keyed, ctx: &mut RefineCtx<'_>) {
    let var = format!("{}_KEY", ctx.prefix().trim_end_matches("_INNER"));
    ctx.push(
        Issue::error(var, Code::Rejected)
            .with_value("key-SECRET")
            .with_message("key-SECRET"),
    );
}

/// A type written by hand: a secret key beside a derived section.
#[derive(Debug)]
struct Hand;

impl EnvParseNested for Hand {
    fn collect_from_env_vars(
        vars: &EnvVars,
        var_name: impl AsRef<str>,
        _: Option<&str>,
        sink: &mut IssueSink,
    ) -> Option<Self> {
        let prefix = var_name.as_ref();
        let _ = <Secret<String> as EnvParsePrimitive>::collect_from_env_vars(
            vars,
            concat_env_name(prefix, "key"),
            None,
            sink,
        );
        let _ = Keyed::collect_from_env_vars(vars, concat_env_name(prefix, "inner"), None, sink);
        Some(Hand)
    }

    fn get_env_entries(prefix: impl AsRef<str>, _: Option<&str>) -> Vec<EnvEntry> {
        let prefix = prefix.as_ref();
        let mut entries = <Secret<String> as EnvParsePrimitive>::get_env_entries(
            concat_env_name(prefix, "key"),
            None,
        );
        entries.extend(Keyed::get_env_entries(
            concat_env_name(prefix, "inner"),
            None,
        ));
        entries
    }
}

// catches: secrets noted only by derived structs, so a type written by hand that `parse` reads
// shows its secret when a derived section below names it
#[test]
fn a_type_written_by_hand_has_its_secrets_noted_by_parse() {
    let vars = EnvVars::from([("APP_KEY", "key-SECRET"), ("APP_INNER_PORT", "1")]);
    let (_, report) = Hand::parse("APP", &vars);
    assert!(!format!("{report} {report:?} {report:#?}").contains("SECRET"));
    assert_eq!(shown(&report), [("APP_KEY", Some(SECRET_VALUE), None)]);
}
