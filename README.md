# EnvStruct

EnvStruct reads environment variables into Rust structs, nested ones included, through a derive that names each variable after its field and parses it into the field's type. A parse reports every wrong variable at once rather than stopping at the first, the derive writes a usage table for the operator who deploys the service, and the values of variables marked secret are kept out of every issue and table.

## Installation

Add the following to your Cargo.toml:

```toml
[dependencies]
envstruct = "3.0"
```

The minimum Rust version and the release policy are under [Versions](#versions).

```rust
use envstruct::prelude::*;

#[derive(EnvStruct, Debug)]
pub struct Config {
    pub db: DB,

    #[env(default = "https://example.com")]
    pub url: url::Url,

    #[env(default = "/var/log/app.log")]
    pub file_path: std::path::PathBuf,

    #[env(default = "1h")]
    pub duration: envstruct::Duration,

    #[env(default = "10Mib")]
    pub bytesize: envstruct::ByteSize,
}

#[derive(EnvStruct, Debug)]
pub struct DB {
    #[env(default = "localhost")]
    pub host: String,

    #[env(default = 8080)]
    pub port: u16,

    #[env(default = false)]
    pub debug: bool,
}

fn main() -> Result<(), envstruct::Report> {
    let config = Config::from_env("MY_APP")?;
    println!("{:#?}", config);
    println!("{}", Config::usage("MY_APP"));
    Ok(())
}
```

There is one parse, reached three ways:

| Call | Reads | Returns |
|---|---|---|
| `Config::from_env("MY_APP")` | the process environment | `Result<Config, Report>`: the value, or every error |
| `Config::from_vars("MY_APP", [..])` | a fixed set of variables | the same |
| `Config::parse("MY_APP", &vars)` | an `EnvVars` | `(Option<Config>, Report)`: the value and every issue, warnings included |

`use envstruct::EnvStruct;` alone is enough too: it imports the derive and the trait that carries these methods.

The usage table that `Config::usage("MY_APP")` returns is meant for the operator who deploys the service: paste it into the service's README, or print it from a `--help` flag (see [Recipes](#recipes)). Put it in a code block: it is plain text, not a Markdown table. Its REQUIRED column is `yes` for the variables the service will not start without. The table cannot know whether a `gate` turns a section on: a field of a gated section without a default shows `yes`, since the service needs it once the section is on. Its DESCRIPTION column shows each field's own summary, taken from the field's `///` comment.

## Prefixes and variable names

A field reads the variable named by the prefix and the field's name, joined by `_` and uppercased. `from_vars`, `parse`, `usage` and `unknown_vars` take the same prefix as `from_env` and use the same names. Pass the prefix without a trailing `_` (`"APP"`): a trailing `_` is kept, which gives `APP__PORT`, on purpose for an application that uses `__` as its namespace separator.

| Call and field | Reads | Why |
|---|---|---|
| `from_env("APP")`, field `port` | `APP_PORT` | prefix and field joined by `_` |
| `from_env("")`, field `port` | `PORT` | no prefix, no `_` |
| `from_env("APP_")`, field `port` | `APP__PORT` | a prefix is kept as given, its own `_` included: an application can use `__` as a namespace separator on purpose |
| `from_env("app")`, field `file_path` | `APP_FILE_PATH` | names are uppercased |
| `from_env("APP")`, field `db: Db` holding `host` | `APP_DB_HOST` | a nested struct adds its field's name |
| `from_env("APP")`, field `#[env(flatten)] db: Db` holding `host` | `APP_HOST` | `flatten` adds nothing |
| `from_env("APP")`, field `#[env(name = "host")] server: String` | `APP_HOST` | `name` replaces the field's part |

```rust
use envstruct::prelude::*;

#[derive(EnvStruct, Debug)]
struct Db {
    host: String,
}

#[derive(EnvStruct, Debug)]
struct Plain {
    port: u16,
}

#[derive(EnvStruct, Debug)]
struct Snake {
    file_path: String,
}

#[derive(EnvStruct, Debug)]
struct Nested {
    db: Db,
}

#[derive(EnvStruct, Debug)]
struct Flat {
    #[env(flatten)]
    db: Db,
}

#[derive(EnvStruct, Debug)]
struct Renamed {
    #[env(name = "host")]
    server: String,
}

assert_eq!(Plain::from_vars("APP", [("APP_PORT", "1")]).unwrap().port, 1);
assert_eq!(Plain::from_vars("", [("PORT", "2")]).unwrap().port, 2);
assert_eq!(Plain::from_vars("APP_", [("APP__PORT", "3")]).unwrap().port, 3);
assert_eq!(Snake::from_vars("app", [("APP_FILE_PATH", "a")]).unwrap().file_path, "a");
assert_eq!(Nested::from_vars("APP", [("APP_DB_HOST", "b")]).unwrap().db.host, "b");
assert_eq!(Flat::from_vars("APP", [("APP_HOST", "c")]).unwrap().db.host, "c");
assert_eq!(Renamed::from_vars("APP", [("APP_HOST", "d")]).unwrap().server, "d");

// the names are not looked up loosely: `APP_PORT` is not read under `APP_`
assert!(Plain::from_vars("APP_", [("APP_PORT", "1")]).is_err());
```

## Defaults, optional and required values

A field with no default is required: an unset variable is a `missing` error. `#[env(default = ...)]` gives the text the field parses when its variable is unset, and `#[env(default_value = ...)]` a Rust expression (see [Macro Attributes](#macro-attributes)). An `Option` is `None` when its variable is unset. A list or a map read from one variable (`Vec`, `HashSet`, `HashMap` and the like) is no exception: without a default it is required, and one that may be empty needs `default = ""`. An `EnvMap` reads a variable per entry and is empty when none is set; it is never required.

A variable set to an empty value, or to whitespace only, counts as unset; compose files and charts set such values to leave a setting out. A field then takes its default, an `Option` is `None`, a required field is `missing`, and a map skips the entry.

| Field | `VAR=` gives |
|---|---|
| a field with a default | the default |
| an `Option` | `None` |
| a required field | `missing` |
| a map entry | skipped |
| every variable of a nested `Option<Struct>` | `None` |
| a variable `unknown_vars` would list | not listed |

A declared `default = ""` is the program's own value and still applies: a field with it takes that empty default, as with any unset variable.

Every type the crate reads takes its value trimmed of surrounding whitespace, a `String` included, and so is each item of a list, an empty item left out: a secret mounted from a file often ends in a newline, which would otherwise end up in the password. A parser of your own (`parse_with`, `with`) gets the value as set, and trims it itself.

A nested `Option<Struct>` is `None` while none of its variables is set; once one is, its required fields are required, and their `missing` issues say which variable made the section present: `` `APP_DB_HOST` is not set or is empty: required because `APP_DB_PORT` is set ``.

```rust
use envstruct::prelude::*;

#[derive(EnvStruct, Debug)]
struct Db {
    host: String,
    #[env(default = 5432)]
    port: u16,
}

#[derive(EnvStruct, Debug)]
struct Config {
    name: String,
    nick: Option<String>,
    tags: Vec<String>,
    #[env(default = "")]
    extra: Vec<String>,
    db: Option<Db>,
}

// a field without a default is required, a list included
let report = Config::from_vars("APP", [("APP_NAME", "x")]).unwrap_err();
assert_eq!((report[0].var(), report[0].code()), ("APP_TAGS", &Code::Missing));
assert_eq!(report.len(), 1);

let config = Config::from_vars("APP", [
    ("APP_NAME", " admin\n"),
    ("APP_NICK", " "),
    ("APP_TAGS", " a, ,b "),
])
.unwrap();
assert_eq!(config.name, "admin"); // trimmed
assert_eq!(config.nick, None); // blank: unset
assert_eq!(config.tags, ["a", "b"]); // each item trimmed, the empty one left out
assert!(config.extra.is_empty()); // `default = ""`: an empty list
assert!(config.db.is_none()); // none of its variables is set

let report = Config::from_vars("APP", [
    ("APP_NAME", "x"),
    ("APP_TAGS", "a"),
    ("APP_DB_PORT", "1"),
])
.unwrap_err();
assert_eq!(
    report.to_string(),
    "error: `APP_DB_HOST` is not set or is empty: required because `APP_DB_PORT` is set"
);
```

## Testing

Setting process variables with `std::env::set_var` is `unsafe` since Rust 2024 and races between tests. Parse a fixed set of variables instead; nothing outside the set is read:

```rust
use envstruct::prelude::*;

#[derive(EnvStruct, Debug)]
pub struct Db {
    pub dsn: String,
    pub secret: String,
}

fn main() -> Result<(), envstruct::Report> {
    let db = Db::from_vars("MY_APP_DB", [
        ("MY_APP_DB_DSN", "postgres://localhost"),
        ("MY_APP_DB_SECRET", "secret"),
    ])?;
    assert_eq!(db.dsn, "postgres://localhost");
    Ok(())
}
```

`Db::from_vars("", ...)` reads the names without a prefix. To reuse one set across calls, build an `EnvVars` and call `Db::parse("MY_APP_DB", &vars)`. The `Debug` of a fixed set shows the names of its variables, never their values.

## Issues and the report

A parse reads every field and records what is wrong with each as an `Issue`, instead of stopping at the first failure, so a configuration with three mistakes shows all three at once. The `Report` holds them in the order found.

| Call | On success | On failure |
|---|---|---|
| `from_env`, `from_vars` | `Ok(value)`; warnings are dropped | `Err(report)`: every error, and the warnings found with them |
| `parse` | `(Some(value), report)`: the report holds the warnings | `(None, report)` |

The value is `None` exactly when the report holds an error.

```rust
use envstruct::prelude::*;

fn refine_ftps(env: &Ftps, ctx: &mut RefineCtx<'_>) {
    if env.pasv_min > env.pasv_max {
        // an error about MY_APP_FTPS_PASV_MIN, with its value and why
        let value = Some(env.pasv_min.to_string());
        ctx.reject("pasv_min", value, "above `MY_APP_FTPS_PASV_MAX`");
    }
}

#[derive(EnvStruct, Debug)]
#[env(refine = refine_ftps)]
pub struct Ftps {
    #[env(flatten, gate)] // MY_APP_FTPS=false turns the section off
    pub pin: Option<bool>,
    #[env(default = 1)]
    pub pasv_min: u16,
    #[env(default = 2)]
    pub pasv_max: u16,
}

#[derive(EnvStruct, Debug)]
pub struct Config {
    pub port: u16,
    pub ftps: Ftps,
}

let report = Config::from_vars(
    "MY_APP",
    [("MY_APP_PORT", "http"), ("MY_APP_FTPS_PASV_MIN", "9")],
)
.unwrap_err();
assert_eq!(
    report.to_string(),
    "error: `MY_APP_PORT`: value `http` does not parse: invalid digit found in string\n\
     error: `MY_APP_FTPS_PASV_MIN`: value `9` is rejected: above `MY_APP_FTPS_PASV_MAX`"
);

let codes: Vec<&Code> = report.iter().map(Issue::code).collect();
assert_eq!(codes, [&Code::Invalid, &Code::Rejected]);
assert_eq!(report[0].var(), "MY_APP_PORT");
assert_eq!(report[0].value(), Some("http"));
assert_eq!(report[1].code().as_str(), "rejected");
```

A report prints one line per issue: `error:` or `warning:`, the issue's text, then `: ` and the parser's own error when there is one, then, for a softened issue, the note naming its switch. There is no caption, and an empty report prints nothing. Its `Debug` writes the same lines, so `fn main() -> Result<(), envstruct::Report>` prints them after Rust's `Error: `; `{:#?}` lists the issues as structs. A `Report` is a `std::error::Error` that is `Send + Sync`, so `?` turns it into an `anyhow::Error` or a `Box<dyn Error>`. It reads as a slice of issues (`len`, `iter`, `report[0]`), and `has_errors`, `errors()` and `warnings()` split it by severity.

An issue names its variable (`var()`), a `code()`, a `severity()`, the `value()` it is about, an optional `message()` and, when a switch softened it, that switch (`gate()`). Its text shows a value of more than 64 characters as its first 64, `…` and its length, and a control character, a line separator or a text-direction mark in it escaped (`\n`, `\u{2028}`), so a data URI or a JSON document stays one short line and a value cannot forge another or reorder its text; `value()` keeps it whole. The library's own parsers quote a value the same way. Its `std::error::Error::source` is the parser's own error, which may quote the value too. A program matches on the `Code`; `code().as_str()` gives its stable word:

| `Code` | Word | Severity | The variable |
|---|---|---|---|
| `Missing` | `missing` | error | has no default and is not set, or is empty |
| `Invalid` | `invalid` | error | does not parse |
| `Rejected` | `rejected` | error | parsed, but a check such as a `refine` refuses it |
| `InvalidDefault` | `invalid_default` | error | is unset and the field's default does not parse: a fault of the program |
| `NotUnicode` | `not_unicode` | error | is not valid unicode |
| `InvalidKey` | `invalid_key` | error | gives a map key that does not parse |
| `DuplicateKey { first }` | `duplicate_key` | error | gives the same map key as `first` |
| `Unknown` | `unknown` | warning | is under the namespace, and no field reads it (`unknown_vars`) |
| `Ignored { without }` | `ignored` | warning | has no effect while `without` is not set: an application records it with `Issue::ignored(var, without)` |
| `Shared` | `shared` | warning | is read by more than one field not marked `#[env(shared)]` |
| `Custom(word)` | the word | as recorded | an issue of the application's own |

`Code` and `Severity` are `#[non_exhaustive]`: a `match` on them needs a `_` arm (see [Versions](#versions)).

An application rejects a field's value from a `refine` with `RefineCtx::reject(field, value, message)`: an error with `Code::Rejected` about the variable the field reads, showing `value` when it is given (`None` for a size or a duration the check sees parsed). About a secret field, a field inside one, or a section marked secret, flattened or not, the value shows as `<secret>` and the message is dropped, whatever is given; so is a rejection of a field the struct lacks. Any other issue it records with `RefineCtx::push`: `Issue::error(var, code)`, `Issue::warning(var, code)` or `Issue::ignored(var, without)`, with a `Code` of the library's or `Code::Custom("deprecated".into())`, and `with_value`, `with_message` and `with_source` to fill it. A message follows the code's text; with a `Custom` code it replaces the word.

`Config::unknown_vars("MY_APP", &vars, "MY_APP_")` lists, as `unknown` warnings, the variables under a namespace that no field reads, such as a typo. The namespace matches the start of a name, so it is given with its `_`: without it, `MY_APPLE_X` would be listed too.

### Switches and checks

`#[env(gate)]` marks a switch (`bool`, or `Option<bool>` where unset is on). While it is off nothing reads the section, so what is recorded while the section is parsed is switched off:

| Recorded while the section is parsed | While a switch is off |
|---|---|
| an unset variable | not reported |
| a default that does not parse | stays an error: a fault of the program |
| any other error, its own `refine`'s and the gates' included | a warning, whose `gate()` names the switch |

`#[env(refine = path)]` on a struct runs a check `fn(&Self, &mut RefineCtx<'_>)` once the struct's fields have parsed, on every parse, and the check records its issues through `RefineCtx::reject` or `RefineCtx::push`; `ctx.var("field")` gives the variable a field reads, for an issue built by hand. An issue a check pushes about a variable a secret field reads is hidden like the field's own: its value shows as `<secret>` and its message is dropped. The variable is matched by its exact name (a map's by its pattern) against the usage listing of the secret variables, taken before anything is read: it holds whether the variable is set or a default stands in, whatever order the fields parse in. A sibling whose name only starts with a secret's (`APP_DB_URL` beside a secret `APP_DB`) is shown, and so is an issue pushed about a section's prefix, which no field reads.

The rules for the stand-ins a section switched off holds, and for when an error a check records about such a section becomes a warning, are in the documentation of the `EnvStruct` derive.

## Secret variables

`#[env(secret)]` marks a field whose variables hold secrets; on a nested struct, a map or an `Option` it marks every variable below it. Their values are shown nowhere:

| Where | A secret variable | Any other variable |
|---|---|---|
| an issue | `value()` is `<secret>` (`SECRET_VALUE`); the parser's error, which may quote the value, is replaced, unless the field is a `Secret<T>` whose `T` sets `QUOTES_VALUE = false`; the message is dropped | the value, the message and the parser's error |
| the usage table | a default is shown as `"<secret>"` | the default |
| the `Debug` of `EnvVars` | the name only | the name only |

A variable not marked is shown everywhere, so mark every field that can hold a secret, and every field that reads the same variable: a variable read by any field not marked is shown by that field's own issues (a check's issue about it is hidden, since a secret field reads it too). A map reads every name under its prefix: a map `db` next to a secret `db_password` reads `..._DB_PASSWORD` too, and shows it when the value does not parse as the map's. Mark the map, or give the secret a name outside its prefix.

Inside a marked field every issue keeps only its variable, code, severity and switch, and its text is the library's own, whoever records it, a parser written by hand or a `refine` of a struct below the field included: an application's own message there is dropped too. An issue the `refine` of an enclosing struct records is hidden the same way when it names a variable the marked field reads, and holds whatever the check puts in it under any other name; the struct's own `Debug` is the application's.

`Secret<T>` carries the marking in the type: its `Debug` and `Display` write `<secret>`, its issues hold `<secret>` as their value, and its usage entries hide the default, all like a `#[env(secret)]` field's, with no attribute to leave out. A field read by its own parser (`with`, `parse_with`) is hidden by the type as written: the derive sees the name `Secret`, through an `Option`, `Box`, `Arc`, `Rc`, `Cell` or `RefCell` around it, so a type alias of it needs `#[env(secret)]` on such a field. The value is there through `expose()` and `into_inner()`: comparing it or logging it is the application's call, and `Secret` has no `PartialEq` to make it by accident. A secret inside a collection is not hidden by the item: a `Vec<Secret<String>>` shows the list's own value when the list does not parse. Write `Secret<Vec<String>>`, which hides the list whole.

A type whose errors only name the rule a text breaks, never the text, says so with `const QUOTES_VALUE: bool = false` in its `EnvParsePrimitive` impl. A `Secret<T>` of it, where `T` itself sets the constant and reads the variable, keeps that error as the issue's source, so the reader learns why a secret value was refused ("must start with https://") while the value stays hidden. The library cannot check the promise: a type that sets it and quotes its text leaks the secret. A `#[env(secret)]` field, a `Secret` read by another parser (`with`, `parse_with`, `sep`) a `Secret` of a wrapper (`Secret<Option<T>>`, `Secret<Vec<T>>`) and a smart pointer of a `Secret` (`Arc`, `Rc`, `Cell`, `RefCell`) hide the error whatever the type says; write `Option<Secret<T>>`.

## Supported types

- Dates and Times: Parse `chrono::DateTime` and `chrono::NaiveDateTime` types.
- jiff (the `jiff` feature, off by default): Parse `jiff::Timestamp`, `jiff::ZonedDateTime`, `jiff::civil::{DateTime, Date, Time}`, `jiff::Span` and `jiff::SignedDuration`. chrono and humantime are no longer maintained; jiff is.
- Durations: `std::time::Duration` takes a number of seconds (`90`) or a number with a unit (`30s`, `1h30m`, `250ms`); `envstruct::Duration` takes humantime's format.
- URLs: Parse `url::Url` to handle and validate URLs.
- Regex Patterns: Parse `regex::Regex` for dynamic regular expressions.
- File Paths: Parse `std::path::PathBuf` for file and directory paths. `OsString` takes a value that is valid unicode, as every variable here must be.
- Network: Parse `std::net` addresses: `IpAddr`, `Ipv4Addr`, `Ipv6Addr`, `SocketAddr`, `SocketAddrV4` and `SocketAddrV6`.
- Byte Sizes: Parse sizes like "10KB", "5MB", or "1GB" into bytes.
- JSON Values: Parse `serde_json::Value` for arbitrary JSON data.
- Booleans: `bool` takes `true`/`false`, `1`/`0`, `yes`/`no` and `on`/`off`, in any case.
- Collections: Maps (`HashMap`, `BTreeMap`, `"key=value;key2=value2"`) split their entries on `;`; a key given twice is an error. Lists (`Vec`, `VecDeque`) and sets (`HashSet`, `BTreeSet`) split their items on `,`; a set keeps a repeated item once.
- EnvMap: Parse variables with a common prefix into a `HashMap`. Two variables that give the same key, such as `APP_PORTS_1` and `APP_PORTS_01` for a number key, are an error (`duplicate_key`): one of the values would be lost.

An `EnvMap`'s key is the rest of the variable's name after the prefix and its `_`, in the case the name has, with any further leading `_` dropped: `APP_LABELS_Team` gives the key `Team` and `APP_LABELS__X` the key `X`. A lookup uses that case. The key parses through its `FromStr`, and a value is a type read from one variable, such as a number or a `String`: there is no map of nested structs.

```rust
use envstruct::prelude::*;

#[derive(EnvStruct, Debug)]
struct Config {
    labels: EnvMap<String, String>,
}

let config = Config::from_vars("APP", [
    ("APP_LABELS_REGION_NAME", "eu"),
    ("APP_LABELS_Team", "core"),
    ("APP_LABELS__X", "1"),
])
.unwrap();
let mut keys: Vec<&str> = config.labels.keys().map(String::as_str).collect();
keys.sort();
assert_eq!(keys, ["REGION_NAME", "Team", "X"]);
assert_eq!(config.labels.get("team"), None); // the case of the name
```

## Macro Attributes

- `name`: Name of the environment variable for a field. Without it a field reads its own name, a raw identifier (`r#type`) without its `r#`; see "Prefixes and variable names".
- `default`: Default value if the environment variable is unset or empty, parsed as a set value would be. A string, a boolean, or a number: `default = 1.5`, `default = -3`; a number means its decimal value, a type suffix dropped (`8080u16` is `8080`, `0xff` is `255`).
- `default_value`: A Rust expression of the field's type, for a default text cannot give (`default_value = Duration::from_secs(30)`). It is evaluated only when none of the field's variables is set (an empty value counts as unset); once one is, the field parses as if it had no default. The usage table shows the expression's source text. Not with `default` or `skip`.
- `var`: The variable's whole name, read as written: no prefix, the case kept (`var = "PORT"`, `var = "http_proxy"`). For a variable a platform sets outside the application's prefix, such as Cloud Run's `PORT`. On a nested struct it replaces the prefix, and the names below it are joined in upper case as everywhere (`var = "db"` reads `DB_HOST`); on a map the pattern is the name as written (`labels_*`). Not empty, not with `name` or `flatten`.
- `parse_with`: A function `fn(&str) -> Result<FieldType, E>`, `E` any error, that parses the field's one variable, for a type the crate does not parse without a parser type of your own. A value it refuses is `invalid` with its error as the source; a `default` goes through it too. Not with `with` or `from_str`, and not for an `Option`.
- `sep`: The text between a list's items (`Vec`, `VecDeque`, `HashSet`, `BTreeSet`) or a map's entries (`HashMap`, `BTreeMap`; `=` still parts a key from its value), for values whose items hold a `,`: `sep = "|"`. On a map it cannot be `=`, which parts every entry. Not with `with`, `from_str` or `parse_with`.
- `flatten`: Ignore the field name when collecting the full name of an environment variable.
- `skip`: The field reads no variable and takes `Default::default()`.
- `gate`: The field switches its struct off; see "Switches and checks".
- `refine` (on the struct): A check across fields, run on every parse; see "Switches and checks".
- `secret`: The field's variables hold secrets: their values are shown nowhere; see "Secret variables".
- `shared`: The field reads a variable another field reads too, on purpose (the raw text of a switch, say), so its variables count towards no `shared` warning. Two other fields that read the same variable are still reported.
- `with`: Custom parser for a field; see "A parser of your own".
- `from_str`: Reads the field through its `std::str::FromStr`, for a type the crate does not parse itself (`SocketAddr`, a type of another crate). Not for an `Option`; write a parser of your own for that.

## A parser of your own

A type named in `#[env(with = Type)]` parses its field itself: it provides two associated functions, `parse_from_env_vars(vars: &EnvVars, var_name: impl AsRef<str>, default: Option<&str>) -> Result<Field, Issue>` and `get_env_entries(prefix: impl AsRef<str>, default: Option<&str>) -> Vec<EnvEntry>`. The field keeps its own type. Every parse calls `parse_from_env_vars`, and records the issue it returns as an error, whatever its severity, since the field then has no value; the usage table and `unknown_vars` take the field's variables from `get_env_entries`, so it lists every name the parser reads.

`read_var(vars, var_name, default, parse)` does the reading the library's own types do: an empty value counts as unset, the default is parsed in its place, and a failure is the issue of the matching code (`missing`, `invalid`, `invalid_default`, `not_unicode`) with the value and the parser's error. A parser builds on it and adds checks of its own:

```rust
use envstruct::prelude::*;
use std::time::Duration;

struct Seconds;

impl Seconds {
    fn parse_from_env_vars(
        vars: &EnvVars,
        var_name: impl AsRef<str>,
        default: Option<&str>,
    ) -> Result<Duration, Issue> {
        let var_name = var_name.as_ref();
        let secs: u64 = read_var(vars, var_name, default, |val| Ok(val.trim().parse()?))?;
        if secs == 0 {
            return Err(Issue::error(var_name, Code::Rejected)
                .with_value(secs.to_string())
                .with_message("a timeout of 0 never fires"));
        }
        Ok(Duration::from_secs(secs))
    }

    fn get_env_entries(prefix: impl AsRef<str>, default: Option<&str>) -> Vec<EnvEntry> {
        u64::get_env_entries(prefix, default)
    }
}

#[derive(EnvStruct, Debug)]
struct Config {
    #[env(with = Seconds, default = 30)]
    timeout: Duration,
}

let config = Config::from_vars("", [("TIMEOUT", "5")]).unwrap();
assert_eq!(config.timeout, Duration::from_secs(5));
let config = Config::from_vars("", [("TIMEOUT", "")]).unwrap();
assert_eq!(config.timeout, Duration::from_secs(30)); // empty: the default

let report = Config::from_vars("", [("TIMEOUT", "soon")]).unwrap_err();
assert_eq!((report[0].var(), report[0].code()), ("TIMEOUT", &Code::Invalid));
let report = Config::from_vars("", [("TIMEOUT", "0")]).unwrap_err();
assert_eq!(
    report.to_string(),
    "error: `TIMEOUT`: value `0` is rejected: a timeout of 0 never fires"
);
```

## Recipes

### A `.env` file over the process environment

An `EnvVars` built from entries keeps the last value given for a name. Chain the file's entries first and the process environment after them, so a variable set in the process wins over the file:

```rust
use envstruct::prelude::*;
use std::ffi::OsString;

#[derive(EnvStruct, Debug)]
struct Config {
    host: String,
    #[env(default = 8080)]
    port: u16,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // stands in for `dotenvy::from_path_iter(".env")?.collect::<Result<Vec<_>, _>>()?`: dotenvy is
    // no dependency of this crate
    let file: Vec<(String, String)> = vec![
        ("MY_DOTENV_APP_HOST".into(), "db.local".into()),
        ("MY_DOTENV_APP_PORT".into(), "9000".into()),
    ];
    // `vars_os`, not `vars`: `vars` panics on any variable of the process that is not unicode
    let vars: EnvVars = file
        .into_iter()
        .map(|(name, value)| (OsString::from(name), OsString::from(value)))
        .chain(std::env::vars_os())
        .collect();

    let (config, report) = Config::parse("MY_DOTENV_APP", &vars);
    let config = config.ok_or(report)?;
    assert_eq!((config.host.as_str(), config.port), ("db.local", 9000));

    // of two entries for one name, the later one is kept
    let vars: EnvVars = [("HOST", "from-file"), ("HOST", "from-process")].into_iter().collect();
    assert_eq!(vars.var("HOST").as_deref(), Ok("from-process"));
    Ok(())
}
```

### Checking every default in a test

A `default = "..."` that does not parse shows only when its variable is unset, which in production may be months later. One test that parses an empty set reads every default and fails CI on a typo instead:

```rust
use envstruct::prelude::*;

#[derive(EnvStruct, Debug)]
struct Config {
    #[env(default = "1h")]
    ttl: std::time::Duration,
    #[env(default = 8080)]
    port: u16,
    host: String, // required: `missing` in an empty set, which the test does not mind
}

fn every_default_parses() {
    let vars: EnvVars = std::iter::empty::<(String, String)>().collect();
    let (_, report) = Config::parse("APP", &vars);
    let bad: Vec<&Issue> = report
        .iter()
        .filter(|issue| issue.code() == &Code::InvalidDefault)
        .collect();
    assert!(bad.is_empty(), "{bad:?}");
}

every_default_parses();
```

In the application's tests the function carries `#[test]`. A nested `Option<Struct>` is `None` in an empty set, so the defaults inside it are not read: give such a struct a test of its own, which parses it alone.

### Printing the usage table from `--help`

```rust
use envstruct::prelude::*;

#[derive(EnvStruct, Debug)]
struct Config {
    /// The port the server listens on.
    #[env(default = 8080)]
    port: u16,
}

fn main() -> Result<(), envstruct::Report> {
    if std::env::args().skip(1).any(|arg| arg == "--help") {
        println!("{}", Config::usage("MY_APP"));
        return Ok(());
    }
    let config = Config::from_env("MY_APP")?;
    println!("listening on {}", config.port);
    Ok(())
}
```

## Examples

Every public type and trait carries a runnable example in the API documentation; the programs in `crates/envstruct/example` show whole use cases, one file each.

| Program | Shows | Run |
|---|---|---|
| `basic` | The basic setup: a nested config with defaults, read from the environment, printed with its usage table | `MY_APP_FILE_PATH=/tmp/app.log cargo run -p envstruct --example basic` |
| `usage` | The usage table of a config holding every supported type | `cargo run -p envstruct --example usage` |
| `issues` | Every issue of one parse: `parse`, a `refine`, a `gate` and `unknown_vars` | `APP_PORT=http APP_MAIL_ENABLED=true APP_MAIL_HOST=localhost APP_PROT=1 cargo run -p envstruct --example issues` |
| `custom_types` | The types an application brings: `EnvParsePrimitive`, an enum parsed through `FromStr`, JSON read as `EnvJson` and with `WithJson`, `EnvMap` | `APP_LOAD=75% APP_MODE=remote APP_LIMITS='{"rps":5}' APP_BURST='{"rps":9}' APP_PORTS_HTTP=80 cargo run -p envstruct --example custom_types` |
| `secrets` | `#[env(secret)]`: the values shown nowhere, the usage table and the issues of a `Report` included | `APP_DB_DSN=postgres://db APP_DB_PIN=hunter2 cargo run -p envstruct --example secrets` |

## Platform notes

On Windows the process environment is case-insensitive: `from_env` finds `APP_PORT` whatever case it was set in. A fixed set (`from_vars`, `EnvVars::from`) and an `EnvMap`'s scan of its prefix compare names case-sensitively, on every platform. A test on a fixed set may therefore pass or fail where the same names in the process environment of a Windows host would do otherwise, and a fixed set built from the process (the `.env` recipe) matches names case-sensitively on Windows too.

## Versions

| Topic | Policy |
|---|---|
| Rust | 1.88 or newer. Raising the minimum is a minor release, never a patch, and the CHANGELOG says so. |
| Semver | The crate follows semantic versioning. |
| Text | The usage table's text and an issue's text are written for people and may change in any release: a program matches on the `Code` and reads the getters (`var()`, `value()`, `severity()`), not the text. |
| `#[non_exhaustive]` | `Code`, `Severity` and `EnvEntry` gain variants or fields in minor releases: a `match` on `Code` or `Severity` needs a `_` arm, and an `EnvEntry` is built with `EnvEntry::new`. |

## License

This project is licensed under the MPL-2 License. See the LICENSE file for details.
