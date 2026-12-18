use crate::*;

const HEADERS: [&str; 5] = ["NAME", "TYPE", "DEFAULT", "REQUIRED", "DESCRIPTION"];

/// Represents an environment variable entry: its name, type, declared default, whether it is
/// required, and the description its field's doc comment gives.
///
/// The struct is `#[non_exhaustive]`: build one with [`EnvEntry::new`], then set its fields.
///
/// # Examples
///
/// ```
/// use envstruct::prelude::*;
///
/// #[derive(EnvStruct)]
/// struct Config {
///     #[env(default = 8080)]
///     port: u16,
///     host: String,
/// }
///
/// // a `.env` template: `NAME=default`, empty where an entry has no default
/// let template = Config::get_env_entries("APP", None)
///     .into_iter()
///     .map(|entry| format!("{}={}", entry.name, entry.default.unwrap_or_default()))
///     .collect::<Vec<_>>()
///     .join("\n");
/// assert_eq!(template, "APP_PORT=8080\nAPP_HOST=");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct EnvEntry {
    /// The full name of the variable, or a map's `PREFIX_*` pattern.
    pub name: String,
    /// The name of the field's type, for display only: its form is not stable.
    pub typ: String,
    /// The declared default, as written.
    pub default: Option<String>,
    /// Whether the parse fails while this variable is unset and its section is on: no default,
    /// and not inside an `Option` or an `EnvMap`. A field of a section a `gate` turns off is
    /// still `true`: the operator who turns the section on has to set it.
    pub required: bool,
    /// The field's `///` doc comment, its first paragraph, as one line.
    pub description: Option<String>,
    /// The field is marked `#[env(shared)]`: it reads this variable on purpose together with
    /// another field, so it does not count towards a `shared` warning.
    pub shared: bool,
    /// The variable holds a secret: its field is marked `#[env(secret)]`, lies inside one, or is
    /// a `Secret<T>`. Its value is shown nowhere, and an issue a `refine` records about it is
    /// hidden like the field's own.
    pub secret: bool,
}

impl EnvEntry {
    /// An entry for `name`: required when it has no default; no description.
    pub fn new(name: impl Into<String>, typ: impl Into<String>, default: Option<&str>) -> Self {
        Self {
            name: name.into(),
            typ: typ.into(),
            required: default.is_none(),
            default: default.map(|v| v.to_string()),
            description: None,
            shared: false,
            secret: false,
        }
    }
}

/// The entries of a `#[env(secret)]` field: marked secret, a default shown as [`SECRET_VALUE`].
/// Called by the derive and by `Secret`.
#[doc(hidden)]
pub fn secret_entries(entries: Vec<EnvEntry>) -> Vec<EnvEntry> {
    entries
        .into_iter()
        .map(|entry| EnvEntry {
            default: entry.default.map(|_| SECRET_VALUE.to_owned()),
            secret: true,
            ..entry
        })
        .collect()
}

/// The entries of a `#[env(shared)]` field: none counts towards a `shared` warning. Called by
/// the derive.
#[doc(hidden)]
pub fn shared_entries(entries: Vec<EnvEntry>) -> Vec<EnvEntry> {
    entries
        .into_iter()
        .map(|entry| EnvEntry {
            shared: true,
            ..entry
        })
        .collect()
}

/// The usage table of `entries`: each variable's name, type, declared default quoted so that an
/// empty one shows, whether it is required (`yes`), and its description. `EnvStruct::usage`
/// renders it.
pub(crate) fn usage_table(entries: Vec<EnvEntry>) -> String {
    let mut rows = vec![HEADERS.map(String::from)];
    for entry in entries {
        rows.push([
            entry.name,
            strip_namespace(&entry.typ),
            // quote all default values to distinct it from empty strings
            entry
                .default
                .map(|v| format!(r#""{v}""#))
                .unwrap_or_default(),
            if entry.required {
                "yes".to_owned()
            } else {
                String::new()
            },
            entry.description.unwrap_or_default(),
        ]);
    }
    render_table(&rows)
}

/// Renders rows as a bordless table: cells padded with one space on each side,
/// joined by `|`, with a `-`/`+` separator under the header row. Trailing
/// whitespace is never emitted, so the last column is not right-padded.
fn render_table(rows: &[[String; HEADERS.len()]]) -> String {
    let mut widths = [0usize; HEADERS.len()];
    for row in rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.chars().count());
        }
    }

    let mut out = String::new();
    for (index, row) in rows.iter().enumerate() {
        let line = row
            .iter()
            .zip(widths)
            // padded by char count, not byte length, to keep non-ASCII cells aligned
            .map(|(cell, width)| {
                let padding = " ".repeat(width - cell.chars().count());
                format!(" {cell}{padding} ")
            })
            .collect::<Vec<_>>()
            .join("|");
        out.push_str(line.trim_end());
        out.push('\n');

        if index == 0 {
            let separator = widths
                .iter()
                .map(|width| "-".repeat(width + 2))
                .collect::<Vec<_>>()
                .join("+");
            out.push_str(&separator);
            out.push('\n');
        }
    }
    out
}

#[test]
fn test_render_table() {
    let row = |cells: [&str; 5]| cells.map(String::from);

    // column widths come from the widest cell, header included; the empty
    // trailing cells leave the line ending right after the last separator
    assert_eq!(
        render_table(&[
            row(HEADERS),
            row([
                "TEST_VALUE1",
                "String",
                r#""default value""#,
                "yes",
                "a description"
            ]),
            row(["TEST_V2", "BTreeMap<String, i64>", "", "", ""]),
        ]),
        concat!(
            " NAME        | TYPE                  | DEFAULT         | REQUIRED | DESCRIPTION\n",
            "-------------+-----------------------+-----------------+----------+---------------\n",
            " TEST_VALUE1 | String                | \"default value\" | yes      | a description\n",
            " TEST_V2     | BTreeMap<String, i64> |                 |          |\n",
        )
    );

    // header-only table still emits the separator sized by the headers
    assert_eq!(
        render_table(&[row(HEADERS)]),
        " NAME | TYPE | DEFAULT | REQUIRED | DESCRIPTION\n------+------+---------+----------+-------------\n"
    );

    // padding counts characters, not bytes, so multi-byte cells stay aligned
    assert_eq!(
        render_table(&[
            row(["ключ", "тип", "x", "yes", "значение"]),
            row(["a", "b", "y", "", ""]),
        ]),
        " ключ | тип | x | yes | значение\n------+-----+---+-----+----------\n a    | b   | y |     |\n"
    );
}

/// Strips the namespace from a type name, leaving only the base type.
///
/// # Arguments
///
/// * `name` - A string slice that holds the fully qualified type name.
///
/// # Returns
///
/// A `String` containing the base type name without the namespace.
fn strip_namespace(name: &str) -> String {
    // Off the top of my head
    static SPLITTERS: &[char] = &[
        '(', ')', '[', ']', '<', '>', '{', '}',
        // EDIT: ' ' for `Foo as Bar`, ',' for tuples and
        // `Fn` args, `=` for `dyn` associated types, ...
        ' ', ',', '=',
    ];
    name
        // Split into substrings but preserve the delimiters, and...
        .split_inclusive(SPLITTERS)
        // ...for each substring...
        .flat_map(|component| {
            // ...return the portion after the last "::"
            // (or the entire substring, if there is no "::")...
            component.rsplit("::").next()
        })
        // ...and collect into a `String`
        .collect()
}

#[test]
fn test_strip_namespace() {
    let types = vec![
       ( "String",  "String"),
       ( "i32", "i32"),
       ( "alloc::string::String", "String"),
       ( "primitive_types::Point", "Point"),
       ( "alloc::vec::Vec<alloc::string::String>", "Vec<String>"),
       ( "alloc::vec::Vec<i32>", "Vec<i32>"),
       ( "std::collections::hash::map::HashMap<alloc::string::String, alloc::string::String>", "HashMap<String, String>"),
       ( "alloc::vec::Vec<std::collections::hash::map::HashMap<alloc::string::String, alloc::vec::Vec<i32>>>", "Vec<HashMap<String, Vec<i32>>>"),
       ( "alloc::string::String", "String"),
       ( "std::path::PathBuf", "PathBuf"),
    ];

    for (typ, _expected) in &types {
        println!("{}", strip_namespace(typ));
    }

    for (typ, expected) in types {
        assert_eq!(strip_namespace(typ), expected);
    }
}
