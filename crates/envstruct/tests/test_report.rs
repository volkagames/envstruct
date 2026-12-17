//! The public face of a parse's result: `Code`, `Issue`, `Report`, the `EnvStruct` entry points,
//! the `with` protocol and `read_var`.

use envstruct::prelude::*;
use std::error::Error as _;

/// The source text a `#[env(secret)]` issue carries in place of the parser's error.
const SECRET_CAUSE_TEXT: &str = "the parser's error is not shown: it may quote the secret value";

#[derive(EnvStruct, Debug)]
struct Server {
    host: String,
    port: u16,
}

/// A section with a switch: off, its fields' errors are softened.
#[derive(EnvStruct, Debug)]
struct Mail {
    #[env(gate)]
    enabled: bool,
    port: u16,
}

#[derive(EnvStruct, Debug)]
struct WithMail {
    mail: Mail,
}

fn check_range(range: &Range, ctx: &mut RefineCtx<'_>) {
    if range.min > range.max {
        let var = ctx.var("min").expect("Range has `min`");
        ctx.push(Issue::error(var, Code::Rejected).with_message("above `max`"));
    }
}

#[derive(EnvStruct, Debug)]
#[env(refine = check_range)]
struct Range {
    min: u32,
    max: u32,
}

fn warn_legacy(legacy: &Legacy, ctx: &mut RefineCtx<'_>) {
    if legacy.timeout.is_some() {
        let var = ctx.var("timeout").expect("Legacy has `timeout`");
        ctx.push(Issue::warning(var, Code::Custom("deprecated".into())));
    }
}

#[derive(EnvStruct, Debug)]
#[env(refine = warn_legacy)]
struct Legacy {
    timeout: Option<u32>,
    #[env(default = 1)]
    retries: u8,
}

/// A `with` parser written against the protocol: a port, where 0 is refused with a message and a
/// source.
struct Port;

impl Port {
    fn parse_from_env_vars(
        vars: &EnvVars,
        var_name: impl AsRef<str>,
        default: Option<&str>,
    ) -> Result<u16, Issue> {
        let var_name = var_name.as_ref();
        let port: u16 = read_var(vars, var_name, default, |val| Ok(val.trim().parse()?))?;
        if port == 0 {
            return Err(Issue::error(var_name, Code::Rejected)
                .with_value(port.to_string())
                .with_message("port 0 is reserved")
                .with_source("zero picks a random port"));
        }
        Ok(port)
    }

    fn get_env_entries(prefix: impl AsRef<str>, default: Option<&str>) -> Vec<EnvEntry> {
        <u16 as EnvParsePrimitive>::get_env_entries(prefix, default)
    }
}

#[derive(EnvStruct, Debug)]
struct Listen {
    #[env(with = Port)]
    port: u16,
    #[env(secret, with = Port)]
    admin_port: u16,
}

fn text(issue: Issue) -> String {
    issue.to_string()
}

#[test]
fn each_code_has_its_text_without_a_value() {
    // catches: a code's arm in `Issue`'s Display changed or swapped with another's
    let cases = [
        (Code::Missing, "`X` is not set or is empty"),
        (Code::Invalid, "`X` does not parse"),
        (Code::Rejected, "`X` is rejected"),
        (Code::InvalidDefault, "the default of `X` does not parse"),
        (Code::NotUnicode, "`X` is not valid unicode"),
        (Code::InvalidKey, "`X` is not a valid key"),
        (
            Code::DuplicateKey {
                first: "FIRST".into(),
            },
            "`X` gives the same key as `FIRST`",
        ),
        (Code::Unknown, "`X` is read by no setting"),
        (
            Code::Ignored {
                without: "WITHOUT".into(),
            },
            "`X` has no effect while `WITHOUT` is not set",
        ),
        (Code::Custom("deprecated".into()), "`X`: deprecated"),
    ];
    for (code, expected) in cases {
        assert_eq!(text(Issue::error("X", code)), expected);
    }
    assert_eq!(
        text(Issue::ignored("X", "WITHOUT")),
        "`X` has no effect while `WITHOUT` is not set"
    );
}

#[test]
fn a_value_shows_where_its_code_has_room_for_it() {
    // catches: a value dropped from Invalid/Rejected/InvalidDefault, or shown by a code without it
    let cases = [
        (Code::Invalid, "`X`: value `v` does not parse"),
        (Code::Rejected, "`X`: value `v` is rejected"),
        (Code::InvalidDefault, "`X`: default `v` does not parse"),
        (Code::Missing, "`X` is not set or is empty"),
        (Code::NotUnicode, "`X` is not valid unicode"),
        (Code::InvalidKey, "`X` is not a valid key"),
        (Code::Unknown, "`X` is read by no setting"),
        (Code::Custom("deprecated".into()), "`X`: deprecated"),
    ];
    for (code, expected) in cases {
        assert_eq!(text(Issue::error("X", code).with_value("v")), expected);
    }
}

#[test]
fn a_message_replaces_a_custom_word_and_follows_any_other_text() {
    // catches: a message appended to a Custom word, or put in place of a non-Custom code's text
    let custom = || Issue::warning("X", Code::Custom("deprecated".into()));
    assert_eq!(text(custom()), "`X`: deprecated");
    assert_eq!(text(custom().with_message("use `Y`")), "`X`: use `Y`");
    assert_eq!(
        text(
            Issue::error("X", Code::Invalid)
                .with_value("v")
                .with_message("too big")
        ),
        "`X`: value `v` does not parse: too big"
    );
    assert_eq!(
        text(Issue::error("X", Code::Missing)),
        "`X` is not set or is empty"
    );
}

#[test]
fn a_switched_off_section_softens_an_error_and_keeps_its_code_and_value() {
    // catches: softening that drops the gate, changes the code or value, or leaves it an error
    let vars = EnvVars::from([("APP_MAIL_ENABLED", "false"), ("APP_MAIL_PORT", "smtp")]);
    let (config, report) = WithMail::parse("APP", &vars);
    assert!(config.is_some());
    assert_eq!(report.len(), 1);
    let issue = &report[0];
    assert_eq!(issue.severity(), Severity::Warning);
    assert!(!issue.is_error());
    assert_eq!(issue.gate(), Some("APP_MAIL_ENABLED"));
    assert_eq!(issue.code(), &Code::Invalid);
    assert_eq!(issue.value(), Some("smtp"));
    assert_eq!(issue.var(), "APP_MAIL_PORT");
    assert!(issue
        .to_string()
        .ends_with(" (ignored while `APP_MAIL_ENABLED` turns its section off)"));

    // the section on: the same value is an error with no gate
    let vars = EnvVars::from([("APP_MAIL_ENABLED", "true"), ("APP_MAIL_PORT", "smtp")]);
    let (config, report) = WithMail::parse("APP", &vars);
    assert!(config.is_none());
    assert_eq!(report[0].severity(), Severity::Error);
    assert_eq!(report[0].gate(), None);
    assert_eq!(
        report[0].to_string(),
        "`APP_MAIL_PORT`: value `smtp` does not parse"
    );
}

#[test]
fn report_text_is_one_labelled_line_per_issue_with_its_source() {
    // catches: a missing or wrong label, a caption, a trailing newline, or the source left out
    let report = Report::from(vec![
        Issue::error("A", Code::Missing),
        Issue::error("B", Code::Invalid)
            .with_value("x")
            .with_source("bad digit"),
        Issue::warning("C", Code::Unknown),
    ]);
    assert_eq!(
        report.to_string(),
        "error: `A` is not set or is empty\n\
         error: `B`: value `x` does not parse: bad digit\n\
         warning: `C` is read by no setting"
    );
    assert_eq!(Report::default().to_string(), "");
}

#[test]
fn report_debug_is_its_text_and_alternate_debug_lists_the_issues() {
    // catches: `{:?}` derived instead of writing the text, or `{:#?}` writing the text too
    let report = Report::from(vec![Issue::error("A", Code::Missing)]);
    assert_eq!(format!("{report:?}"), report.to_string());
    assert_ne!(format!("{report:#?}"), report.to_string());
    assert!(format!("{report:#?}").starts_with('['));
}

#[test]
fn report_reads_as_a_slice_and_splits_errors_from_warnings() {
    // catches: has_errors counting warnings, errors()/warnings() filtering the wrong severity
    let report = Report::from(vec![
        Issue::warning("W1", Code::Unknown),
        Issue::error("E1", Code::Missing),
        Issue::warning("W2", Code::Unknown),
    ]);
    assert!(report.has_errors());
    assert_eq!(report.len(), 3);
    assert_eq!(report[1].var(), "E1");
    let errors: Vec<&str> = report.errors().map(Issue::var).collect();
    let warnings: Vec<&str> = report.warnings().map(Issue::var).collect();
    assert_eq!(errors, ["E1"]);
    assert_eq!(warnings, ["W1", "W2"]);
    let names: Vec<String> = report
        .into_issues()
        .into_iter()
        .map(|issue| issue.var().to_owned())
        .collect();
    assert_eq!(names, ["W1", "E1", "W2"]);

    let warnings_only = Report::from(vec![Issue::warning("W", Code::Unknown)]);
    assert!(!warnings_only.has_errors());
    assert!(!Report::default().has_errors());
}

#[test]
fn from_vars_runs_refine() {
    // catches: `from_vars` taking a path that skips `#[env(refine)]`
    let range = Range::from_vars("", [("MIN", "1"), ("MAX", "5")]).expect("min <= max");
    assert_eq!((range.min, range.max), (1, 5));

    let Err(report) = Range::from_vars("", [("MIN", "5"), ("MAX", "1")]) else {
        panic!("min > max is refused by the refine");
    };
    assert_eq!(report.len(), 1);
    assert_eq!(
        (report[0].var(), report[0].code()),
        ("MIN", &Code::Rejected)
    );
    assert_eq!(report[0].message(), Some("above `max`"));
}

#[test]
fn from_vars_runs_gate() {
    // catches: `from_vars` taking a path that skips `#[env(gate)]`
    let config = WithMail::from_vars(
        "APP",
        [("APP_MAIL_ENABLED", "false"), ("APP_MAIL_PORT", "smtp")],
    )
    .expect("an invalid variable of a section switched off is no error");
    assert!(!config.mail.enabled);
    assert_eq!(config.mail.port, 0);

    let Err(report) = WithMail::from_vars(
        "APP",
        [("APP_MAIL_ENABLED", "true"), ("APP_MAIL_PORT", "smtp")],
    ) else {
        panic!("the section on: `smtp` is an error");
    };
    assert_eq!(report[0].code(), &Code::Invalid);
}

#[test]
fn from_vars_returns_every_error() {
    // catches: the parse stopping at the first failing field
    let Err(report) = Server::from_vars("APP", [("APP_PORT", "http")]) else {
        panic!("`APP_HOST` is missing and `APP_PORT` invalid");
    };
    let found: Vec<(&str, &Code)> = report.iter().map(|i| (i.var(), i.code())).collect();
    assert_eq!(
        found,
        [("APP_HOST", &Code::Missing), ("APP_PORT", &Code::Invalid)]
    );
}

#[test]
fn from_vars_drops_warnings_and_parse_keeps_them() {
    // catches: `from_vars` failing on a warning, or `parse` losing warnings on success
    let vars = [("TIMEOUT", "5")];
    let legacy = Legacy::from_vars("", vars).expect("a warning is not an error");
    assert_eq!((legacy.timeout, legacy.retries), (Some(5), 1));

    let (legacy, report) = Legacy::parse("", &EnvVars::from(vars));
    assert_eq!(legacy.map(|l| l.timeout), Some(Some(5)));
    assert_eq!(report.len(), 1);
    assert_eq!(report[0].severity(), Severity::Warning);
    assert_eq!(report[0].code().as_str(), "deprecated");
}

#[test]
fn parse_gives_none_exactly_when_the_report_has_an_error() {
    // catches: the value kept beside a refine error, or dropped beside a warning
    let (value, report) = Legacy::parse("", &EnvVars::from([("TIMEOUT", "5")]));
    assert!(!report.is_empty() && !report.has_errors());
    assert!(value.is_some());

    // the refine runs on a struct that was built: its error still takes the value away
    let (value, report) = Range::parse("", &EnvVars::from([("MIN", "5"), ("MAX", "1")]));
    assert!(report.has_errors());
    assert!(value.is_none());

    let (value, report) = Range::parse("", &EnvVars::from([("MIN", "1"), ("MAX", "5")]));
    assert!(report.is_empty());
    assert!(value.is_some());
}

#[test]
fn from_env_reads_the_process_environment() {
    // catches: `from_env` reading an empty fixed set instead of the process
    std::env::set_var("ENVSTRUCT_TEST_REPORT_FROM_ENV_HOST", "db");
    std::env::set_var("ENVSTRUCT_TEST_REPORT_FROM_ENV_PORT", "5432");
    let server = Server::from_env("ENVSTRUCT_TEST_REPORT_FROM_ENV").expect("both are set");
    assert_eq!((server.host.as_str(), server.port), ("db", 5432));

    let Err(report) = Server::from_env("ENVSTRUCT_TEST_REPORT_FROM_ENV_UNSET") else {
        panic!("nothing is set under this prefix");
    };
    assert_eq!(report.errors().count(), 2);
}

#[test]
fn report_converts_into_a_boxed_error_and_issue_is_clone() {
    // catches: `Report` losing `Error + Send + Sync`, or `Issue` losing `Clone`
    fn load(vars: &[(&str, &str)]) -> Result<Server, Box<dyn std::error::Error + Send + Sync>> {
        Ok(Server::from_vars("APP", vars.iter().copied())?)
    }
    assert_eq!(
        load(&[("APP_HOST", "db"), ("APP_PORT", "1")])
            .expect("both are set")
            .port,
        1
    );
    let err = load(&[("APP_HOST", "db")]).expect_err("`APP_PORT` is missing");
    assert_eq!(err.to_string(), "error: `APP_PORT` is not set or is empty");

    let issue = Issue::error("A", Code::Invalid)
        .with_value("v")
        .with_source("bad");
    let copy = issue.clone();
    assert_eq!(copy.to_string(), issue.to_string());
    assert_eq!(
        copy.source().map(ToString::to_string),
        Some("bad".to_owned())
    );
}

#[test]
fn a_with_parser_records_its_issue_and_a_secret_one_is_hidden() {
    // catches: a `with` issue lost or recoded, or a secret one showing its value, message or source
    let listen = Listen::from_vars("APP", [("APP_PORT", "80"), ("APP_ADMIN_PORT", "81")])
        .expect("both ports parse");
    assert_eq!((listen.port, listen.admin_port), (80, 81));

    let Err(report) = Listen::from_vars("APP", [("APP_PORT", "0"), ("APP_ADMIN_PORT", "0")]) else {
        panic!("port 0 is refused");
    };
    assert_eq!(report.len(), 2);

    let plain = &report[0];
    assert_eq!(
        (plain.var(), plain.code(), plain.value()),
        ("APP_PORT", &Code::Rejected, Some("0"))
    );
    assert_eq!(plain.message(), Some("port 0 is reserved"));
    assert_eq!(
        plain.source().map(ToString::to_string),
        Some("zero picks a random port".to_owned())
    );

    let secret = &report[1];
    assert_eq!(
        (secret.var(), secret.code(), secret.value()),
        ("APP_ADMIN_PORT", &Code::Rejected, Some(SECRET_VALUE))
    );
    assert_eq!(secret.message(), None);
    assert_eq!(
        secret.source().map(ToString::to_string),
        Some(SECRET_CAUSE_TEXT.to_owned())
    );
}

#[test]
fn read_var_reports_each_way_a_variable_fails() {
    // catches: read_var's missing, default, invalid-default or invalid branch giving the wrong code
    let parse = |val: &str| -> Result<u16, BoxError> { Ok(val.trim().parse()?) };
    let vars = EnvVars::from([("SET", "8"), ("EMPTY", " "), ("BAD", "http")]);

    assert_eq!(read_var(&vars, "SET", Some("1"), parse).ok(), Some(8));

    let unset = read_var(&vars, "UNSET", None, parse).expect_err("unset, no default");
    assert_eq!((unset.var(), unset.code()), ("UNSET", &Code::Missing));

    assert_eq!(read_var(&vars, "EMPTY", Some("80"), parse).ok(), Some(80));
    let empty = read_var(&vars, "EMPTY", None, parse).expect_err("empty counts as unset");
    assert_eq!(empty.code(), &Code::Missing);

    let default = read_var(&vars, "UNSET", Some("x"), parse).expect_err("`x` is no number");
    assert_eq!(
        (default.code(), default.value()),
        (&Code::InvalidDefault, Some("x"))
    );

    let bad = read_var(&vars, "BAD", Some("1"), parse).expect_err("`http` is no number");
    assert_eq!((bad.code(), bad.value()), (&Code::Invalid, Some("http")));
    assert_eq!(
        bad.source().map(ToString::to_string),
        Some("invalid digit found in string".to_owned())
    );
}

#[test]
fn unknown_vars_and_usage_take_the_prefix_first() {
    // catches: unknown_vars listing a known or out-of-namespace variable, or usage losing a row
    let vars = EnvVars::from([
        ("APP_HOST", "db"),
        ("APP_PORT", "1"),
        ("APP_PROT", "2"),
        ("APP_EMPTY", " "),
        ("OTHER", "3"),
    ]);
    let unknown = Server::unknown_vars("APP", &vars, "APP_");
    let found: Vec<(&str, &Code, Severity)> = unknown
        .iter()
        .map(|i| (i.var(), i.code(), i.severity()))
        .collect();
    assert_eq!(found, [("APP_PROT", &Code::Unknown, Severity::Warning)]);

    assert_eq!(
        Server::usage("APP"),
        concat!(
            " NAME     | TYPE   | DEFAULT | REQUIRED | DESCRIPTION\n",
            "----------+--------+---------+----------+-------------\n",
            " APP_HOST | String |         | yes      |\n",
            " APP_PORT | u16    |         | yes      |\n",
        )
    );
}

/// A `with` parser that refuses its value with a warning.
struct Lenient;

impl Lenient {
    fn parse_from_env_vars(
        _vars: &EnvVars,
        var_name: impl AsRef<str>,
        _default: Option<&str>,
    ) -> Result<u16, Issue> {
        Err(Issue::warning(
            var_name.as_ref(),
            Code::Custom("odd".into()),
        ))
    }

    fn get_env_entries(prefix: impl AsRef<str>, default: Option<&str>) -> Vec<EnvEntry> {
        u16::get_env_entries(prefix, default)
    }
}

#[allow(dead_code)] // read only through its report
#[derive(EnvStruct, Debug)]
struct WithLenient {
    #[env(with = Lenient)]
    port: u16,
}

#[test]
fn a_with_parser_that_refuses_with_a_warning_fails_the_parse() {
    // catches: a parser's `Err` recorded with the severity it came with, which left the field with
    // no value beside a report with no error, so `from_vars` failed on a warning alone
    let vars = EnvVars::from([("PORT", "1")]);
    let (value, report) = WithLenient::parse("", &vars);
    assert!(value.is_none());
    assert!(report.has_errors());
    assert_eq!(report[0].code(), &Code::Custom("odd".into()));
    assert_eq!(report[0].severity(), Severity::Error);

    // the accepted case beside it: a parser that returns a value gives it
    let config =
        Listen::from_vars("", [("PORT", "8080"), ("ADMIN_PORT", "9000")]).expect("both are ports");
    assert_eq!(config.port, 8080);
}

/// A section whose `refine` rejects a value with a message.
fn reject_port(mail: &Checked, ctx: &mut RefineCtx<'_>) {
    if mail.port == 25 {
        let var = ctx.var("port").expect("Checked has port");
        ctx.push(
            Issue::error(var, Code::Rejected)
                .with_value("25")
                .with_message("blocked"),
        );
    }
}

#[allow(dead_code)] // read only through its report
#[derive(EnvStruct, Debug)]
#[env(refine = reject_port)]
struct Checked {
    #[env(gate)]
    enabled: bool,
    port: u16,
}

#[allow(dead_code)] // read only through its report
#[derive(EnvStruct, Debug)]
struct WithChecked {
    mail: Checked,
}

#[test]
fn a_softened_issue_reads_text_then_message_then_the_switch() {
    // catches: the switch's note written before the message, or the message dropped on softening
    let vars = EnvVars::from([("APP_MAIL_ENABLED", "false"), ("APP_MAIL_PORT", "25")]);
    let (config, report) = WithChecked::parse("APP", &vars);
    assert!(config.is_some());
    assert_eq!(
        report[0].to_string(),
        "`APP_MAIL_PORT`: value `25` is rejected: blocked \
         (ignored while `APP_MAIL_ENABLED` turns its section off)"
    );

    // the section on: the same issue is an error, with no note
    let vars = EnvVars::from([("APP_MAIL_ENABLED", "true"), ("APP_MAIL_PORT", "25")]);
    let (config, report) = WithChecked::parse("APP", &vars);
    assert!(config.is_none());
    assert_eq!(
        report[0].to_string(),
        "`APP_MAIL_PORT`: value `25` is rejected: blocked"
    );
}

#[test]
fn a_report_line_puts_the_source_before_the_switch() {
    // catches: the source written after the switch's note, where it reads as the note's cause
    let vars = EnvVars::from([("APP_MAIL_ENABLED", "false"), ("APP_MAIL_PORT", "smtp")]);
    let (_, report) = WithMail::parse("APP", &vars);
    assert_eq!(
        report.to_string(),
        "warning: `APP_MAIL_PORT`: value `smtp` does not parse: invalid digit found in string \
         (ignored while `APP_MAIL_ENABLED` turns its section off)"
    );
}

#[cfg(unix)]
#[test]
fn read_var_reports_a_value_that_is_not_unicode() {
    // catches: read_var taking a value that is not unicode for unset, so the default stood in
    use std::{ffi::OsString, os::unix::ffi::OsStringExt};
    let vars = EnvVars::from([(OsString::from("N"), OsString::from_vec(vec![0x31, 0xff]))]);
    let parse = |val: &str| -> Result<u16, BoxError> { Ok(val.parse()?) };
    let issue = read_var(&vars, "N", Some("1"), parse).expect_err("0xff is not unicode");
    assert_eq!(issue.code(), &Code::NotUnicode);

    // the accepted case beside it: a unicode value parses
    let vars = EnvVars::from([("N", "7")]);
    assert_eq!(read_var(&vars, "N", Some("1"), parse).ok(), Some(7));
}
