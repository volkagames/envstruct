# EnvStruct

EnvStruct simplifies the process of handling environment variables in Rust applications. It provides tools to parse common types from environment variables and map them into nested structures effortlessly. With derive macros, the crate ensures clean and readable code. EnvStruct offers built-in support for various types, making it easy to get started quickly.

## Installation

Add the following to your Cargo.toml:

```toml
[dependencies]
envstruct = "3.0"
```

EnvStruct needs Rust 1.88 or newer.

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

fn main() -> Result<(), envstruct::EnvStructError> {
    let config = Config::with_prefix("MY_APP")?;
    println!("{:#?}", config);
    println!("{}", Config::usage_with_prefix("MY_APP")?);
    Ok(())
}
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

fn main() -> Result<(), envstruct::EnvStructError> {
    let db = Db::with_prefix_from_vars("MY_APP_DB", [
        ("MY_APP_DB_DSN", "postgres://localhost"),
        ("MY_APP_DB_SECRET", "secret"),
    ])?;
    assert_eq!(db.dsn, "postgres://localhost");
    Ok(())
}
```

`Db::from_vars(...)` does the same without a prefix. To reuse one set across calls, build an `EnvVars` and call `Db::parse_from_env_vars(&vars, "MY_APP_DB", None)`. The `Debug` of an `EnvVars` shows the names of its variables, never their values.

## Collecting every issue

`Config::safe_parse(&vars, "MY_APP")` reads every field instead of stopping at the first failure, and returns the value with every issue it found, like zod's `safeParse`. The value is `Some` only when no issue is an error. An issue names its variable, a stable `code()`, a `severity()` and the `value()` it is about. Its cause, `std::error::Error::source`, is the parser's own error, which may quote the value too.

```rust
use envstruct::prelude::*;

fn refine_ftps(env: &Ftps, ctx: &mut RefineCtx<'_>) {
    if env.pasv_min > env.pasv_max {
        // MY_APP_FTPS_PASV_MIN; `None` only for a field the struct does not have
        let var = ctx.var("pasv_min").expect("Ftps has pasv_min");
        let issue = BasicIssue::new(var, BasicCode::Rejected, Severity::Error)
            .with_value(env.pasv_min.to_string());
        ctx.push(issue);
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

let vars = EnvVars::from([("MY_APP_PORT", "http"), ("MY_APP_FTPS_PASV_MIN", "9")]);
let (config, issues) = Config::safe_parse(&vars, "MY_APP");
assert!(config.is_none());
for issue in &issues {
    // Error invalid: `MY_APP_PORT`: value `http` does not parse
    // Error rejected: `MY_APP_FTPS_PASV_MIN`: value `9` is rejected
    eprintln!("{:?} {}: {issue}", issue.severity(), issue.code());
}
let codes: Vec<&str> = issues.iter().map(|issue| issue.code()).collect();
assert_eq!(codes, ["invalid", "rejected"]);
```

- `#[env(gate)]` marks a switch (`bool`, or `Option<bool>` where unset is on). While it is off nothing reads the section, so what is recorded while the section is parsed is switched off:

  | Recorded while the section is parsed | While a switch is off |
  |---|---|
  | an unset variable | not reported |
  | a default that does not parse | stays an error: a fault of the program |
  | any other error, its own `refine`'s and the gates' included | a warning |

  The struct is still built: a field that failed takes its declared default, else `Default::default()`, so a field of a gated struct without a default implements `Default`. A declared default that cannot build the field is an error, and so is a failure to list the section's variables. A derived struct reads no default of its own, so a `default` on a field that holds one fails its stand-in: leave it off such a field. The checks of a struct a default builds report nothing: they would judge defaults.
- `#[env(refine = path)]` runs `fn(&Self, &mut RefineCtx<'_>)` once every field of the struct parsed: checks across fields, which report through the context. A value that parsed but that the check refuses is `BasicCode::Rejected`. With a field of its own that failed the check does not run, in a section switched off too. It still runs while a section below is off, which may then hold stand-ins: a check that reads such a section looks at its switch first, or it judges stand-ins and reports a false error.

  An error the check records about a variable that only sections switched off read becomes a warning; one about a variable a field still on reads stays an error. The same holds for the prefix `ctx.var` gives for a map or a nested struct: the error becomes a warning when every name under the prefix is switched off. The switch of a section off counts as off for an error about the section's prefix, so a check that rejects the section as a whole (`ctx.var("mail")`) reports a warning while the section is off; an error about the switch's own variable (`ctx.var("mail.enabled")`) stays an error, and so does one about the prefix of a section whose switch is flattened, since that prefix is the switch's variable.

  `ctx.var` takes a field, a dotted path for a field of a nested struct (`"ftps.port"`), and gives the variable it reads (for a nested struct or a map, the prefix it reads under), or `None` for a name the struct does not have: a mistake in the code, which `expect` turns into a panic the check's first run shows.
- `Issue` is a trait: an application records issues of its own type with `RefineCtx::push`. The library's own is `BasicIssue`.
- `Config::unknown_vars(&vars, "MY_APP", "MY_APP_")` lists the variables under a namespace that no field reads.
- An `IssueSink` serves one parse. It remembers the sections switched off, so a second parse recorded into the same sink would have its `refine` errors about those variables softened; `safe_parse` makes its own.

The fail-fast `parse_from_env_vars`, `with_prefix` and `from_vars` keep their behaviour: they stop at the first failure and run no `refine` and no `gate`.

## Empty values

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

## Secret variables

`#[env(secret)]` marks a field whose variables hold secrets; on a nested struct, a map or an `Option` it marks every variable below it. Their values are shown nowhere:

| Where | A secret variable | Any other variable |
|---|---|---|
| `EnvStructError::ParseEnvError`, `ParseDefaultError` | `var_value` is `<secret>` (`SECRET_VALUE`); the parser's error, which may quote the value, is replaced | the value and the parser's error |
| an issue of `safe_parse` | `value()` is `<secret>`; the cause is replaced the same way | the value and the parser's error |
| the usage table | a default is shown as `"<secret>"` | the default |
| the `Debug` of `EnvVars` | the name only | the name only |

A variable not marked is shown everywhere, so mark every field that can hold a secret, and every field that reads the same variable: a variable read by any field not marked is shown. A map reads every name under its prefix: a map `db` next to a secret `db_password` reads `..._DB_PASSWORD` too, and shows it when the value does not parse as the map's. Mark the map, or give the secret a name outside its prefix.

Inside a marked field every issue keeps only its variable, code and severity, and its text is the library's own, whoever records it, a parse type written by hand or a `refine` of a struct below the field included: an application's own message there is replaced too. An issue the `refine` of an enclosing struct records holds whatever the check puts in it, and the struct's own `Debug` is the application's.

## Features

- Nested Structures: Parse environment variables into nested Rust structures.
- Custom Parsing: Create custom parsers for special types.
- Prefix Support: Handle environment variables with a common prefix.
- Default Values: Set default values for environment variables.
- Error Handling: Get detailed error messages for troubleshooting.
- Testing: Well-tested library with many test cases.
- Derive Macros: Clean and readable code with derive macros.

## Complex Types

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

## Macro Attributes

- `name`: Name of the environment variable for a field. Without it a field reads its own name, a raw identifier (`r#type`) without its `r#`.
- `default`: Default value if the environment variable doesn't exist.
- `flatten`: Ignore the field name when collecting the full name of an environment variable.
- `skip`: The field reads no variable and takes `Default::default()`.
- `gate`: The field switches its struct off; see "Collecting every issue".
- `refine` (on the struct): A check across fields for `safe_parse`; see "Collecting every issue".
- `secret`: The field's variables hold secrets: their values are shown nowhere; see "Secret variables".
- `with`: Custom parser for a field; see "A parser of your own".
- `from_str`: Reads the field through its `std::str::FromStr`, for a type the crate does not parse itself (`SocketAddr`, a type of another crate). Not for an `Option`; write a parser of your own for that.

## A parser of your own

A type named in `#[env(with = Type)]` parses its field itself: it provides two associated functions, `parse_from_env_vars(vars: &EnvVars, var_name: impl AsRef<str>, default: Option<&str>) -> Result<Field, EnvStructError>` and `get_env_entries(prefix: impl AsRef<str>, default: Option<&str>) -> Result<Vec<EnvEntry>, EnvStructError>`. The field keeps its own type. The fail-fast parses and `safe_parse` call `parse_from_env_vars`; the usage table and `unknown_vars` take the field's variables from `get_env_entries`, so it lists every name the parser reads.

```rust
use envstruct::prelude::*;
use std::time::Duration;

struct Seconds;

impl Seconds {
    fn parse_from_env_vars(
        vars: &EnvVars,
        var_name: impl AsRef<str>,
        default: Option<&str>,
    ) -> Result<Duration, EnvStructError> {
        u64::parse_from_env_vars(vars, var_name, default).map(Duration::from_secs)
    }

    fn get_env_entries(
        prefix: impl AsRef<str>,
        default: Option<&str>,
    ) -> Result<Vec<EnvEntry>, EnvStructError> {
        u64::get_env_entries(prefix, default)
    }
}

#[derive(EnvStruct)]
struct Config {
    #[env(with = Seconds, default = 30)]
    timeout: Duration,
}

let config = Config::from_vars([("TIMEOUT", "5")]).unwrap();
assert_eq!(config.timeout, Duration::from_secs(5));
let (config, issues) = Config::safe_parse(&EnvVars::from([("TIMEOUT", "soon")]), "");
assert!(config.is_none());
assert_eq!(issues.len(), 1);
assert_eq!(issues[0].code(), "invalid");
assert_eq!(issues[0].var(), "TIMEOUT");
```

## Examples

Every public type and trait carries a runnable example in the API documentation; the programs in `crates/envstruct/example` show whole use cases, one file each.

| Program | Shows | Run |
|---|---|---|
| `basic` | The basic setup: a nested config with defaults, read from the environment, printed with its usage table | `MY_APP_FILE_PATH=/tmp/app.log cargo run -p envstruct --example basic` |
| `usage` | The usage table of a config holding every supported type | `cargo run -p envstruct --example usage` |
| `issues` | Collecting every issue of one parse: `safe_parse`, a `refine`, a `gate` and `unknown_vars` | `APP_PORT=http APP_MAIL_ENABLED=true APP_MAIL_HOST=localhost APP_PROT=1 cargo run -p envstruct --example issues` |
| `custom_types` | The types an application brings: `EnvParsePrimitive`, an enum parsed through `FromStr`, JSON read as `EnvJson` and with `WithJson`, `EnvMap` | `APP_LOAD=75% APP_MODE=remote APP_LIMITS='{"rps":5}' APP_BURST='{"rps":9}' APP_PORTS_HTTP=80 cargo run -p envstruct --example custom_types` |
| `secrets` | `#[env(secret)]`: the values shown nowhere, the usage table and the issues of `safe_parse` included | `APP_DB_DSN=postgres://db APP_DB_PIN=hunter2 cargo run -p envstruct --example secrets` |

## License

This project is licensed under the MPL-2 License. See the LICENSE file for details.
