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

/// Every message of `err`'s chain, outermost first.
fn chain(err: &dyn std::error::Error) -> Vec<String> {
    let mut messages = vec![err.to_string()];
    let mut source = err.source();
    while let Some(cause) = source {
        messages.push(cause.to_string());
        source = cause.source();
    }
    messages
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
    let (value, issues) = App::safe_parse(&vars, "APP");
    assert!(value.is_none());
    assert_eq!(
        summary(&issues),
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
    let (value, issues) = App::safe_parse(&vars, "APP");
    assert!(issues.is_empty(), "{issues:?}");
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
    let (_, issues) = Token::safe_parse(&vars, "APP");
    assert_eq!(issues.len(), 1);
    let issue = &issues[0];
    assert_eq!(issue.value(), Some("12x"));
    assert_eq!(issue.to_string(), "`APP_TOKEN`: value `12x` does not parse");
    // the cause stays a link: the type's own refusal
    assert!(std::error::Error::source(&**issue).is_some());
}

fn refine_ftps(env: &Ftps, ctx: &mut RefineCtx<'_>) {
    if env.pasv_min > env.pasv_max {
        let var = ctx.var("pasv_min");
        ctx.push(BasicIssue::new(var, BasicCode::Invalid, Severity::Error));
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
    let (value, issues) = Ftps::safe_parse(&vars, "APP_FTPS");
    // the refine judges only parsed values, so with the port broken it does not run
    assert_eq!(
        summary(&issues),
        vec![issue("APP_FTPS_PORT", "invalid", Severity::Warning)]
    );
    // the field that failed took its declared default; catches a stand-in of `Default::default()`
    // for a field that declares a default (0)
    let ftps = value.unwrap();
    assert_eq!(ftps.port, 21);
    assert_eq!((ftps.pasv_min, ftps.pasv_max), (9, 2));
    // the softened warning names the gate and keeps the original issue as its cause
    let messages = chain(&*issues[0]);
    assert!(messages[0].contains("`APP_FTPS`"), "{messages:?}");
    assert_eq!(
        messages[1],
        "`APP_FTPS_PORT`: value `nowhere` does not parse"
    );

    // every field parsed: the refine runs, and its error is softened too
    let vars = EnvVars::from([("APP_FTPS", "false"), ("APP_FTPS_PASV_MIN", "9")]);
    let (value, issues) = Ftps::safe_parse(&vars, "APP_FTPS");
    assert!(value.is_some());
    assert_eq!(
        summary(&issues),
        vec![issue("APP_FTPS_PASV_MIN", "invalid", Severity::Warning)]
    );
}

#[test]
fn a_gate_on_or_unset_keeps_errors() {
    for pin in [Some("true"), None] {
        let mut vars = vec![("APP_FTPS_PORT", "nowhere"), ("APP_FTPS_PASV_MIN", "9")];
        vars.extend(pin.map(|pin| ("APP_FTPS", pin)));
        let (value, issues) = Ftps::safe_parse(&vars.into_iter().collect(), "APP_FTPS");
        assert!(value.is_none());
        assert_eq!(
            summary(&issues),
            vec![issue("APP_FTPS_PORT", "invalid", Severity::Error)],
            "pin {pin:?}"
        );
    }
}

#[test]
fn a_refine_reports_under_the_struct_prefix() {
    let vars = EnvVars::from([("APP_FTPS_PASV_MIN", "9")]);
    let (value, issues) = Ftps::safe_parse(&vars, "APP_FTPS");
    assert!(value.is_none());
    assert_eq!(
        summary(&issues),
        vec![issue("APP_FTPS_PASV_MIN", "invalid", Severity::Error)]
    );
}

#[test]
fn a_gate_that_does_not_parse_is_an_error_and_softens_nothing() {
    let vars = EnvVars::from([("APP_FTPS", "maybe"), ("APP_FTPS_PORT", "nowhere")]);
    let (value, issues) = Ftps::safe_parse(&vars, "APP_FTPS");
    assert!(value.is_none());
    assert_eq!(
        summary(&issues),
        vec![
            issue("APP_FTPS", "invalid", Severity::Error),
            issue("APP_FTPS_PORT", "invalid", Severity::Error),
        ]
    );
}

fn refine_server(env: &Server, ctx: &mut RefineCtx<'_>) {
    if env.ftps.port != 21 && env.public_host.is_empty() {
        let var = ctx.var("ftps_port");
        ctx.push(BasicIssue::ignored(var, ctx.var("public_host")));
    }
    if env.ftps.pasv_max > env.port {
        let var = ctx.var("ftps_pasv_max");
        ctx.push(BasicIssue::new(var, BasicCode::Invalid, Severity::Error));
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
    let (value, issues) = Server::safe_parse(&vars, "APP");
    assert!(value.is_some(), "{issues:?}");
    assert_eq!(
        summary(&issues),
        vec![issue("APP_FTPS_PASV_MAX", "invalid", Severity::Warning)]
    );

    let vars = EnvVars::from([("APP_FTPS_PASV_MAX", "9000")]);
    let (value, issues) = Server::safe_parse(&vars, "APP");
    assert!(value.is_none());
    assert_eq!(
        summary(&issues),
        vec![issue("APP_FTPS_PASV_MAX", "invalid", Severity::Error)]
    );
}

#[test]
fn a_warning_alone_does_not_fail_the_parse() {
    let vars = EnvVars::from([("APP_FTPS_PORT", "2121")]);
    let (value, issues) = Server::safe_parse(&vars, "APP");
    assert!(value.is_some());
    assert_eq!(
        summary(&issues),
        vec![issue("APP_FTPS_PORT", "ignored", Severity::Warning)]
    );
    assert_eq!(
        issues[0].to_string(),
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
    let (value, issues) = Server::safe_parse(&vars, "APP");
    assert!(value.is_none());
    assert_eq!(
        summary(&issues),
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
    let (value, issues) = BrokenDefault::safe_parse(&vars, "APP");
    assert!(value.is_none());
    assert_eq!(
        summary(&issues),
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
    let unknown = WithMap::unknown_vars(&vars, "APP", "APP_").unwrap();
    let unknown: Vec<_> = unknown
        .iter()
        .map(|issue| (issue.var(), issue.code(), issue.severity()))
        .collect();
    assert_eq!(unknown, vec![("APP_POTR", "unknown", Severity::Warning)]);
}

#[test]
fn the_fail_fast_parse_is_unchanged() {
    let vars = EnvVars::from([("APP_PORT", "http"), ("APP_WORKERS", "-1")]);
    let err = App::parse_from_env_vars(&vars, "APP", None).unwrap_err();
    assert!(matches!(
        err,
        EnvStructError::ParseEnvError { var_name, .. } if var_name == "APP_PORT"
    ));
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
    let (value, issues) = Counted::safe_parse(&vars, "APP");
    assert!(value.is_some());
    assert_eq!(
        summary(&issues),
        vec![issue("APP_PORT", "invalid", Severity::Warning)]
    );
    assert_eq!(REFINED.load(std::sync::atomic::Ordering::SeqCst), before);

    let vars = EnvVars::from([("APP", "false"), ("APP_PORT", "1")]);
    let (value, _) = Counted::safe_parse(&vars, "APP");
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
    let (value, issues) = Shared::safe_parse(&vars, "APP");
    assert!(value.is_none());
    assert_eq!(
        summary(&issues),
        vec![
            issue("APP_SEC_PORT", "invalid", Severity::Warning),
            issue("APP_SEC_PORT", "invalid", Severity::Error),
        ]
    );
}

#[test]
fn a_direct_collect_softens_only_the_section_off() {
    // catches softening by name in `push_boxed`: the active field's error would become a warning,
    // since nothing but `safe_parse` guarded a variable two fields read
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
    let (value, issues) = Outer::safe_parse(&vars, "APP");
    assert!(value.is_some(), "{issues:?}");
    assert_eq!(
        summary(&issues),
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
    let (value, issues) = Outer::safe_parse(&vars, "APP");
    assert!(value.is_none());
    assert_eq!(
        summary(&issues),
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
        let (_, issues) = TwoGates::safe_parse(&vars, "APP");
        assert_eq!(
            summary(&issues),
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
    let (value, issues) = Pair::safe_parse(&vars, "APP");
    assert!(value.is_none());
    assert_eq!(
        summary(&issues),
        vec![
            issue("APP_A", "invalid", Severity::Error),
            issue("APP_B", "invalid", Severity::Error),
        ]
    );

    let vars = EnvVars::from([("APP_VALUE", "x"), ("APP_OTHER", "y")]);
    let (value, issues) = Generic::<u16>::safe_parse(&vars, "APP");
    assert!(value.is_none());
    assert_eq!(issues.len(), 2, "{issues:?}");
}

fn refine_root(env: &Root, ctx: &mut RefineCtx<'_>) {
    if env.ftps.port == env.http_port {
        ctx.push(BasicIssue::new(
            "APP_HTTP_PORT",
            BasicCode::Invalid,
            Severity::Error,
        ));
    }
}

#[derive(EnvStruct, Debug)]
#[env(refine = refine_root)]
struct Root {
    ftps: Ftps,
    // the same as the stand-in of the FTPS port, so a check run on the stand-in would fire
    #[env(default = 21)]
    http_port: u16,
}

#[test]
fn an_enclosing_refine_does_not_run_on_a_section_built_with_a_stand_in() {
    // catches dropping `defaulted_since` from the enclosing struct's completeness: its refine would
    // compare the port's stand-in and record a false error
    let vars = EnvVars::from([("APP_FTPS", "false"), ("APP_FTPS_PORT", "x")]);
    let (value, issues) = Root::safe_parse(&vars, "APP");
    assert!(value.is_some(), "{issues:?}");
    assert_eq!(
        summary(&issues),
        vec![issue("APP_FTPS_PORT", "invalid", Severity::Warning)]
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
    // catches softening by name in `push_boxed`: the map's `APP_LABELS_*` would soften the
    // active `APP_LABELS_LIMIT`, and the parse would return no value and no error
    let vars = EnvVars::from([("APP_ENABLED", "false"), ("APP_LABELS_LIMIT", "x")]);
    let (value, issues) = Labelled::safe_parse(&vars, "APP");
    assert!(value.is_none());
    assert_eq!(
        summary(&issues),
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
    let (value, issues) = TwoGates::safe_parse(&vars, "APP");
    assert!(value.is_some(), "{issues:?}");
    assert_eq!(
        summary(&issues),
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
    let (value, issues) = Mailer::safe_parse(&vars, "APP");
    assert!(issues.is_empty(), "{issues:?}");
    let mailer = value.unwrap();
    assert_eq!((mailer.host.as_str(), mailer.port), ("", 0));
}

#[test]
fn a_failed_field_whose_default_does_not_parse_fails_the_section_off() {
    // catches a stand-in of `Default::default()` for a field that declares a default: the default
    // would never be parsed, and the section would be built
    let vars = EnvVars::from([("APP", "false"), ("APP_LIMIT", "x")]);
    let (value, issues) = BrokenDefault::safe_parse(&vars, "APP");
    assert!(value.is_none());
    assert_eq!(
        summary(&issues),
        vec![
            issue("APP_LIMIT", "invalid", Severity::Warning),
            issue("APP_LIMIT", "invalid_default", Severity::Error),
        ]
    );
}

fn refine_site(env: &Site, ctx: &mut RefineCtx<'_>) {
    if env.ftps.port == 21 {
        ctx.push(BasicIssue::new(
            "APP_FTPS_PORT",
            BasicCode::Invalid,
            Severity::Error,
        ));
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
    let (value, issues) = Site::safe_parse(&vars, "APP");
    assert!(value.is_some(), "{issues:?}");
    assert_eq!(
        summary(&issues),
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
fn a_stand_in_that_cannot_be_built_is_an_error() {
    // catches switching the section off after its stand-ins: the stand-in's `missing` would be
    // dropped, and the section would be `None` with no error
    let vars = EnvVars::from([("APP", "false"), ("APP_PAIR_A", "x")]);
    let (value, issues) = StandIn::safe_parse(&vars, "APP");
    assert!(value.is_none());
    assert_eq!(
        summary(&issues),
        vec![
            issue("APP_PAIR_A", "invalid", Severity::Warning),
            issue("APP_PAIR_A", "missing", Severity::Error),
        ]
    );
}

/// A type written by hand whose variables cannot be listed.
#[derive(Debug, Default)]
struct Unlisted;

impl EnvParseNested for Unlisted {
    fn parse_from_env_var(
        _var_name: impl AsRef<str>,
        _default: Option<&str>,
    ) -> Result<Self, EnvStructError> {
        Ok(Unlisted)
    }

    fn get_env_entries(
        prefix: impl AsRef<str>,
        _default: Option<&str>,
    ) -> Result<Vec<EnvEntry>, EnvStructError> {
        Err(EnvStructError::InvalidKeyFormat(prefix.as_ref().to_owned()))
    }
}

#[derive(EnvStruct, Debug)]
struct WithUnlisted {
    #[env(flatten, gate)]
    pin: Option<bool>,
    unlisted: Unlisted,
}

#[test]
fn an_error_listing_the_variables_of_a_section_off_stays_an_error() {
    // catches recording the listing's error before the switch-off, which softened it
    let vars = EnvVars::from([("APP", "false")]);
    let (value, issues) = WithUnlisted::safe_parse(&vars, "APP");
    assert!(value.is_none());
    assert_eq!(
        summary(&issues),
        vec![issue("APP_UNLISTED", "invalid_key", Severity::Error)]
    );
}
