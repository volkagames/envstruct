#![allow(dead_code)]

use envstruct::prelude::*;

#[derive(EnvStruct, Debug, Default)]
struct Ftps {
    #[env(name = "listen")]
    port: u16,
    pasv_max: u16,
}

/// A `with` parser for `App::mirror`: one variable read as a plain port number.
struct Port;

impl Port {
    fn parse_from_env_vars(
        vars: &EnvVars,
        var_name: impl AsRef<str>,
        default: Option<&str>,
    ) -> Result<u16, Issue> {
        read_var(
            vars,
            var_name.as_ref(),
            default,
            <u16 as EnvParsePrimitive>::parse,
        )
    }

    fn get_env_entries(prefix: impl AsRef<str>, default: Option<&str>) -> Vec<EnvEntry> {
        <u16 as EnvParsePrimitive>::get_env_entries(prefix, default)
    }

    /// Names any path below the field, so a derive that delegated a rest past a `with` field
    /// would compile and answer with a name.
    #[allow(dead_code)]
    fn env_var(prefix: &str, field: &str) -> Option<String> {
        Some(format!(
            "{prefix}_{}",
            field.replace('.', "_").to_uppercase()
        ))
    }
}

#[derive(EnvStruct, Debug)]
struct App {
    #[env(name = "min")]
    pasv_min: u16,
    #[env(flatten)]
    enabled: Option<bool>,
    #[env(skip)]
    cache: u16,
    ftps: Ftps,
    replica: Option<Ftps>,
    #[env(with = Port)]
    mirror: u16,
}

#[test]
fn a_renamed_field_names_the_variable_it_reads() {
    // catches: building the name from the identifier (`APP_PASV_MIN`) instead of `name`
    assert_eq!(App::env_var("APP", "pasv_min").as_deref(), Some("APP_MIN"));
}

#[test]
fn a_flattened_field_reads_the_prefix_itself() {
    // catches: concatenating the identifier onto the prefix (`APP_ENABLED`)
    assert_eq!(App::env_var("APP", "enabled").as_deref(), Some("APP"));
}

#[test]
fn an_unknown_or_skipped_field_names_nothing() {
    // catches: a catch-all arm that concatenates whatever it is given
    assert_eq!(App::env_var("APP", "pasv_mni"), None);
    assert_eq!(App::env_var("APP", "cache"), None);
    // a path past a primitive field names nothing either
    assert_eq!(App::env_var("APP", "pasv_min.low"), None);
}

#[test]
fn a_dotted_path_names_the_variable_of_a_nested_field() {
    // catches: a rest that is ignored instead of handed to the field's type
    assert_eq!(
        App::env_var("APP", "ftps.port").as_deref(),
        Some("APP_FTPS_LISTEN")
    );
    // through `Option`: catches `Option<T>` keeping the default `None`
    assert_eq!(
        App::env_var("APP", "replica.pasv_max").as_deref(),
        Some("APP_REPLICA_PASV_MAX")
    );
    assert_eq!(App::env_var("APP", "ftps.nothing"), None);
}

#[test]
fn a_field_read_with_its_own_parser_is_not_entered() {
    assert_eq!(App::env_var("APP", "mirror").as_deref(), Some("APP_MIRROR"));
    // catches: delegating a rest past a `with` field, which would give `APP_MIRROR_PASV_MAX`
    assert_eq!(App::env_var("APP", "mirror.pasv_max"), None);
}

#[derive(EnvStruct, Debug)]
struct Pair(u16, #[env(name = "second")] u16);

#[test]
fn a_tuple_field_is_named_by_its_index() {
    // catches: matching a tuple field by anything but its index
    assert_eq!(Pair::env_var("APP", "1").as_deref(), Some("APP_SECOND"));
    assert_eq!(Pair::env_var("APP", "2"), None);
}

fn refine_range(range: &Range, ctx: &mut RefineCtx<'_>) {
    if range.pasv_min > range.pasv_max {
        let var = ctx.var("pasv_min").unwrap();
        ctx.push(Issue::new(var, Code::Invalid, Severity::Error));
    }
}

#[derive(EnvStruct, Debug)]
#[env(refine = refine_range)]
struct Range {
    #[env(name = "min")]
    pasv_min: u16,
    #[env(name = "max")]
    pasv_max: u16,
}

#[test]
fn a_refine_names_the_variable_a_renamed_field_reads() {
    // catches: `RefineCtx::var` concatenating the field onto the prefix (`APP_PASV_MIN`)
    let vars = EnvVars::from([("APP_MIN", "9"), ("APP_MAX", "2")]);
    let (value, report) = Range::parse("APP", &vars);
    assert!(value.is_none());
    let found: Vec<_> = report
        .iter()
        .map(|issue| (issue.var(), issue.code().as_str(), issue.severity()))
        .collect();
    assert_eq!(found, vec![("APP_MIN", "invalid", Severity::Error)]);
}

#[derive(EnvStruct, Debug)]
struct Shared {
    ftps: std::sync::Arc<Ftps>,
}

// Catches: the `Rc`/`Arc`/`Cell`/`RefCell` wrappers keeping the default `None` instead of asking
// the type they hold.
#[test]
fn a_dotted_path_goes_through_a_wrapper() {
    assert_eq!(
        Shared::env_var("APP", "ftps.port").as_deref(),
        Some("APP_FTPS_LISTEN")
    );
}

#[derive(EnvStruct, Debug)]
struct Raw {
    // `name` wins over the field's own name
    #[env(name = "kind")]
    r#type: u16,
}

#[test]
fn a_raw_identifier_is_named_without_its_prefix() {
    // catches: keying the field by `r#type`, as written, instead of the name Rust gives it
    assert_eq!(Raw::env_var("APP", "type").as_deref(), Some("APP_KIND"));
    assert_eq!(Raw::env_var("APP", "r#type"), None);
}

#[derive(EnvStruct, Debug)]
struct RawRead {
    r#type: u16,
}

#[test]
fn a_raw_identifier_reads_its_plain_name() {
    // catches: building the variable name from the raw identifier, which gives `APP_R#TYPE`
    let read = RawRead::from_vars("APP", [("APP_TYPE", "7")]).unwrap();
    assert_eq!(read.r#type, 7);
    assert_eq!(RawRead::env_var("APP", "type").as_deref(), Some("APP_TYPE"));
    let usage = RawRead::usage("APP");
    assert!(usage.contains("APP_TYPE"), "{usage}");
    assert!(!usage.contains("R#TYPE"), "{usage}");
}

#[derive(EnvStruct, Debug)]
struct Skipped(#[env(skip)] u8, #[env(name = "b")] u16);

#[test]
fn a_tuple_field_keeps_its_index_past_a_skipped_one() {
    // catches: counting the index among the fields that are not skipped
    assert_eq!(Skipped::env_var("APP", "1").as_deref(), Some("APP_B"));
    assert_eq!(Skipped::env_var("APP", "0"), None);
}

#[derive(EnvStruct, Debug)]
struct Mapped {
    labels: EnvMap<String, u16>,
}

#[test]
fn a_path_into_a_map_names_nothing() {
    assert_eq!(
        Mapped::env_var("APP", "labels").as_deref(),
        Some("APP_LABELS")
    );
    // catches: the provided `EnvParseNested::env_var` concatenating the rest onto the prefix
    assert_eq!(Mapped::env_var("APP", "labels.x"), None);
}
