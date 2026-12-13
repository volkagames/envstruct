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
struct Secrets {
    token: u64,
}

#[test]
fn an_issue_never_holds_the_value() {
    let vars = EnvVars::from([("APP_TOKEN", "s3cr3t-value")]);
    let (_, issues) = Secrets::safe_parse(&vars, "APP");
    assert_eq!(issues.len(), 1);
    let issue = &issues[0];
    // the cause stays a link: the type's own refusal
    assert!(std::error::Error::source(&**issue).is_some());
    let text = format!("{issue:?} {}", chain(&**issue).join(" / "));
    assert!(!text.contains("s3cr3t"), "{text}");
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
    assert_eq!(
        summary(&issues),
        vec![
            issue("APP_FTPS_PORT", "invalid", Severity::Warning),
            issue("APP_FTPS_PASV_MIN", "invalid", Severity::Warning),
        ]
    );
    // the field that failed took its type's default; the refine ran on the built struct
    let ftps = value.unwrap();
    assert_eq!(ftps.port, 0);
    assert_eq!((ftps.pasv_min, ftps.pasv_max), (9, 2));
    // the softened warning names the gate and keeps the original issue as its cause
    let messages = chain(&*issues[0]);
    assert!(messages[0].contains("`APP_FTPS`"), "{messages:?}");
    assert_eq!(messages[1], "`APP_FTPS_PORT` does not parse");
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
