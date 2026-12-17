//! The usage table's REQUIRED and DESCRIPTION columns: which variables the service must have
//! to start, and what the field's `///` comment says about each.
#![allow(dead_code)]

use envstruct::prelude::*;

/// The entry `entries` lists for the variable `name`.
fn entry<'a>(entries: &'a [EnvEntry], name: &str) -> &'a EnvEntry {
    entries
        .iter()
        .find(|entry| entry.name == name)
        .unwrap_or_else(|| panic!("`{name}` is not listed: {entries:?}"))
}

// ---- required ----

#[derive(EnvStruct)]
struct Db {
    dsn: String,
    pool: u16,
}

#[derive(EnvStruct)]
struct Config {
    plain: String,
    #[env(default = "here")]
    with_default: String,
    #[env(default_value = 7)]
    with_default_value: u16,
    opt: Option<u16>,
    nested: Db,
    opt_nested: Option<Db>,
    labels: EnvMap<String, String>,
    #[env(parse_with = parse_u16)]
    parsed: u16,
}

fn parse_u16(text: &str) -> Result<u16, String> {
    text.trim().parse::<u16>().map_err(|err| err.to_string())
}

#[test]
fn a_variable_is_required_when_no_default_and_no_option_covers_it() {
    // catches: `required` left `false` for every entry, or kept `true` inside an `Option` or a map
    let entries = Config::get_env_entries("APP", None);
    let required = |name: &str| entry(&entries, name).required;
    assert!(required("APP_PLAIN"));
    assert!(!required("APP_WITH_DEFAULT"));
    // a `default_value` lists a default, so the field is not required
    assert!(!required("APP_WITH_DEFAULT_VALUE"));
    assert!(!required("APP_OPT"));
    assert!(required("APP_NESTED_DSN"));
    assert!(required("APP_NESTED_POOL"));
    assert!(!required("APP_OPT_NESTED_DSN"));
    assert!(!required("APP_OPT_NESTED_POOL"));
    assert!(!required("APP_LABELS_*"));
    assert!(required("APP_PARSED"));
}

#[derive(EnvStruct)]
struct Smtp {
    #[env(gate, default = false)]
    enabled: bool,
    host: String,
}

#[derive(EnvStruct)]
struct Mailer {
    smtp: Smtp,
}

#[test]
fn a_field_of_a_gated_section_is_required_while_the_section_is_on() {
    // catches: `required` cleared on a gated section's fields, which an operator turning the
    // section on has to set
    let entries = Mailer::get_env_entries("APP", None);
    assert!(!entry(&entries, "APP_SMTP_ENABLED").required);
    assert!(entry(&entries, "APP_SMTP_HOST").required);
    // the section off reads nothing, so the unset field fails no parse
    let (value, report) = Mailer::parse("APP", &EnvVars::from([("APP_X", "x")]));
    assert!(value.is_some(), "{report}");
}

// ---- description ----

#[derive(EnvStruct)]
struct Described {
    /// One line only.
    one: String,
    /// Two lines
    /// joined by one space.
    ///
    /// The second paragraph is dropped.
    two: String,
    // what the compiler hands the derive for a `/** */` comment over several lines, and for
    // one that starts with an empty `///` line: written as attributes, since rustfmt here
    // rewrites such comments
    #[doc = "\n     * A block comment\n     * loses its stars.\n     "]
    block: String,
    #[doc = ""]
    #[doc = " Starts after an empty line."]
    late: String,
    bare: String,
}

#[test]
fn a_doc_comment_gives_its_first_paragraph_as_one_line() {
    // catches: a later paragraph joined in, a continuation line left apart, or a missing
    // comment shown as the empty string instead of no description
    let entries = Described::get_env_entries("APP", None);
    assert_eq!(
        entry(&entries, "APP_ONE").description.as_deref(),
        Some("One line only.")
    );
    assert_eq!(
        entry(&entries, "APP_TWO").description.as_deref(),
        Some("Two lines joined by one space.")
    );
    assert_eq!(
        entry(&entries, "APP_BLOCK").description.as_deref(),
        Some("A block comment loses its stars.")
    );
    assert_eq!(
        entry(&entries, "APP_LATE").description.as_deref(),
        Some("Starts after an empty line.")
    );
    assert_eq!(entry(&entries, "APP_BARE").description, None);
}

#[derive(EnvStruct)]
struct Outer {
    /// The outer field's own paragraph.
    inner: Inner,
}

#[derive(EnvStruct)]
struct Inner {
    /// The inner field keeps this.
    documented: String,
    undocumented: String,
}

#[test]
fn an_outer_comment_reaches_nested_entries_that_have_none_of_theirs() {
    // catches: the outer description overwriting a nested field's own, or not reaching an
    // undocumented one
    let entries = Outer::get_env_entries("APP", None);
    assert_eq!(
        entry(&entries, "APP_INNER_DOCUMENTED")
            .description
            .as_deref(),
        Some("The inner field keeps this.")
    );
    assert_eq!(
        entry(&entries, "APP_INNER_UNDOCUMENTED")
            .description
            .as_deref(),
        Some("The outer field's own paragraph.")
    );
}

// ---- the rendered table ----

/// A `with` parser listing one variable with a default and no description.
struct Filled;

impl Filled {
    fn parse_from_env_vars(
        vars: &EnvVars,
        var_name: impl AsRef<str>,
        default: Option<&str>,
    ) -> Result<u16, Issue> {
        read_var(vars, var_name.as_ref(), default, |text| {
            text.trim().parse::<u16>().map_err(Into::into)
        })
    }

    fn get_env_entries(prefix: impl AsRef<str>, _default: Option<&str>) -> Vec<EnvEntry> {
        // an entry of your own sets what it lists: a default beside `required`
        let mut entry = EnvEntry::new(prefix.as_ref(), "u16", Some("7"));
        entry.required = true;
        vec![entry]
    }
}

#[derive(EnvStruct)]
struct Full {
    /// Port.
    #[env(with = Filled)]
    col: u16,
}

#[test]
fn the_table_fills_every_column_of_its_header_and_row() {
    // catches: a REQUIRED or DESCRIPTION column dropped from the header, or left out of a row
    assert_eq!(
        Full::usage("APP"),
        concat!(
            " NAME    | TYPE | DEFAULT | REQUIRED | DESCRIPTION\n",
            "---------+------+---------+----------+-------------\n",
            " APP_COL | u16  | \"7\"     | yes      | Port.\n",
        )
    );
}

// ---- EnvEntry::new ----

#[test]
fn new_sets_required_from_the_default() {
    // catches: `required` keyed on the type instead of the default, or the description filled
    let unset = EnvEntry::new("A", "u16", None);
    assert_eq!(unset.name, "A");
    assert_eq!(unset.typ, "u16");
    assert_eq!(unset.default, None);
    assert!(unset.required);
    assert_eq!(unset.description, None);

    let set = EnvEntry::new("A", "u16", Some("7"));
    assert_eq!(set.default.as_deref(), Some("7"));
    assert!(!set.required);
}
