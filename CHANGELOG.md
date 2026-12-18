# Changelog

## 3.2.0

### Added

- `RefineCtx::reject(field, value, message)`: a `refine` rejects a field's value in one call, the
  error naming the variable the field reads, `Code::Rejected`, the message, and the value when
  one is given. A field name the struct lacks panics in a debug build; a release build records
  the error, hidden, about the struct's prefix, or about the name as written where the prefix is
  empty.
- `EnvEntry::secret`: the variable holds a secret (a `#[env(secret)]` field, one inside it, or a
  `Secret<T>`), so an application's own usage output or template can tell it.

### Fixed

- An issue a `refine` records about a secret field's variable, with `push` or `reject`, is hidden
  like the field's own issues: its value shows as `<secret>` and its message is dropped. A check
  runs after its fields are parsed, so before this it could show a secret value it was handed.
  `push` matches the variable by its exact name against the usage listing's secret variables,
  which every struct notes before its fields are read, whoever drives the parse: the
  variables of a nested, flattened or `var`-named secret
  section, a secret a default stands in for, and a secret read after the section whose check
  names it are hidden, and a sibling whose name only starts with a secret's (`APP_DB_URL` beside
  a secret `APP_DB`) is shown. `reject` hides by the field: a secret field, one inside it, or a
  secret section, flattened or not.
- An `Option<Secret<T>>` field, or an `Arc`, `Rc`, `Cell` or `RefCell` of a `Secret`, showed its
  declared default in the usage table: its entry is now `Secret`'s, the default `<secret>`.
- A field read by its own parser (`parse_with`, `sep`, `with`) and typed `Option<Secret<T>>`, or a
  `Box`, `Arc`, `Rc`, `Cell` or `RefCell` of a `Secret`, showed its value: the derive looked only
  at the outer type's name. It now looks through those wrappers, as it did at `Secret` itself.
- An `Arc`, `Rc`, `Cell` or `RefCell` of a `Secret`, read by its own type, showed its value and
  the parser's error, which may quote it: the wrapper read the variable itself, so `Secret`'s
  read never ran. Its issues are now hidden whole, the parser's error replaced.

### Changed

- The usage entry of an `Option`, `Arc`, `Rc`, `Cell` or `RefCell` of a type is now built from the
  type's own entry, with the wrapper's type name and, but for `Option`, its own `required`: a type
  whose `get_env_entries` says more than the plain entry (a description, a hidden default) keeps
  it behind the wrapper, where the table showed the plain entry before.

## 3.1.0

### Added

- `EnvParsePrimitive::QUOTES_VALUE`, `true` by default. A type whose errors only name the rule a
  text breaks sets it to `false`, and a `Secret<T>` of it then keeps that error as the issue's
  source: the reader learns why a secret value was refused (`must start with https://`) while the
  value stays hidden, where the error was replaced by a fixed cause before. A `#[env(secret)]`
  field and a `Secret` read by another parser (`with`, `parse_with`, `sep`) still replace it.

### Changed

- An issue's text shows a value of more than 64 characters as its first 64, then `…` and its
  length (`… (262144 characters)`), so a data URI or a JSON document no longer pastes itself whole
  into every line that reports it; the errors of `bool` and `Duration`, which quote the value, cut
  it the same way. `Issue::value` still gives the value whole.
- A control character, a line or paragraph separator (U+2028, U+2029) and a text-direction mark
  (U+202E and its kin) in a value show escaped (`\n`, `\u{2028}`) in an issue's text and in those
  errors, so a value can neither break its issue's line, forge another line of a `Report`, nor
  reorder the text around it.

## 3.0.0 (2026-12-16)

### Migrating from 2.x

Each row is an item of "Breaking" below that needs a change in your code or your deployment. A
compile error shows up at build time; a runtime change builds and behaves differently.

| 2.x | 3.0 | What to do |
|---|---|---|
| `T::new()`, `T::with_prefix`, `T::from_vars`, `T::parse_from_env_vars` and the other entry points | `T::from_env`, `T::from_vars`, `T::parse` and `T::usage` of the trait `EnvStruct`, the prefix first | compile error: rename each call as the table under "Breaking" shows, and drop `use …::EnvStructUsage` |
| `Result<T, EnvStructError>` and its variants | `Result<T, Report>`, each `Issue` with a `Code` | compile error: match on `issue.code()` instead of the error's variants |
| the text of an error | one line per issue, no caption | runtime change: code that matched on the text matches on the `Code` instead |
| a `with` parser returning `Result<_, EnvStructError>` | `parse_from_env_vars` returns `Result<Field, Issue>`, `get_env_entries` the `Vec<EnvEntry>` | compile error: change the two signatures; build on `read_var` where the parser called `u64::parse_from_env_vars` |
| `parse_from_env_var` of a type, `get_env_entries` returning a `Result` | `T::from_env` or `read_var(&EnvVars::process(), ..)`; `get_env_entries` returns the `Vec` | compile error: change the calls |
| `EnvParseNested` implemented by hand | not supported | compile error: read the type through `EnvParsePrimitive` or `#[env(with = …)]` |
| a glob import from another crate, or a trait method, named like a new export (`EnvStruct`, `Issue`, `Report`, `from_env`, `parse`, …) | the crate root and `prelude` export the new names | compile error where the names clash: import by name or rename |
| a field type with an inherent `collect_from_env_vars` or `env_var` | the derive calls those names on every field's type | compile error with another signature; runtime change with the same one, which the parse then calls: rename the function |
| `jiff::Zoned`, types of jiff 0.2 | jiff 1.1: `jiff::ZonedDateTime` | compile error: move to jiff 1.1 and its 1.0 changelog |
| `envstruct_derive` pinned in `Cargo.toml` | pinned to the exact version of `envstruct` | build error on a mismatch: depend on `envstruct` alone |
| an `#[env(...)]` attribute on the struct or enum itself | read; any key other than `refine` is refused | compile error: remove the attribute |
| a map key two variables give (`APP_PORTS_1`, `APP_PORTS_01`), or one variable gives twice | `duplicate_key`, or `invalid` | runtime change: remove the duplicate variable or entry |
| a raw identifier field `r#type` read `PREFIX_R#TYPE` | reads `PREFIX_TYPE` | runtime change: rename the variable |
| a value that is not unicode took the default | `not_unicode` | runtime change: set a unicode value or unset the variable |
| the `env_uppercase` feature | gone | build error: remove it from `features` |
| `HashSet` split on `;` | split on `,`, as `Vec` | runtime change: write the set's items with `,`, or give `sep = ";"` |
| an empty value (`NAME=`) was a value | counts as unset | runtime change: an `Option<String>` is `None`, a required field is `missing`; set a value or a default |
| code that downcasts the `source()` of a non-zero integer's or a map's error to the crate's own error | std's `ParseIntError`, or a plain message for a map entry without `=` | runtime change: downcast to the new types |
| `EnvEntry { .. }` literals | `EnvEntry` is `#[non_exhaustive]`, with `required`, `description` and `shared` | compile error: build it with `EnvEntry::new` and set those fields |

### Breaking

- One parse replaces the entry points of 2.0. Every parse reads every field and reports every issue it
  finds, not only the first. A failed parse returns a
  `Report`: the `Issue`s of the parse, each naming its variable and a `Code`. Its text is the issues'
  own, one line each (``error: `APP_PORT`: value `http` does not parse: invalid digit found in
  string``), with no caption in front: code that matched on the old texts must change. The methods
  come from the trait `EnvStruct`, which every derived type implements, and take the prefix first.

  | 2.0 | 3.0 |
  |---|---|
  | `T::new()` | `T::from_env("")` |
  | `T::with_prefix("APP")`, `T::parse_from_env_var("APP", None)` | `T::from_env("APP")` |
  | `T::from_vars([..])` | `T::from_vars("", [..])` |
  | `T::with_prefix_from_vars("APP", [..])` | `T::from_vars("APP", [..])` |
  | `T::parse_from_env_vars(&vars, "APP", None)` | `T::parse("APP", &vars)`, which returns `(Option<T>, Report)` with the warnings, or `T::from_vars` |
  | `T::usage()`, `T::usage_with_prefix("APP")` of the trait `EnvStructUsage`, returning a `Result` | `T::usage("")`, `T::usage("APP")` of the trait `EnvStruct`, returning the `String` |
  | `Result<T, EnvStructError>` | `Result<T, Report>` |
  | `EnvStructError::MissingEnvVar(name)` | an issue of `Code::Missing` (`missing`) |
  | `EnvStructError::ParseEnvError { var_name, var_value, source }` | `Code::Invalid` (`invalid`), with `var()`, `value()` and `source()` |
  | `EnvStructError::ParseDefaultError { .. }` | `Code::InvalidDefault` (`invalid_default`) |
  | `EnvStructError::InvalidVarFormat(name)` | `Code::NotUnicode` (`not_unicode`) |
  | `EnvStructError::InvalidKeyFormat(key)` | `Code::InvalidKey` (`invalid_key`) |
  | a `with` parser: `parse_from_env_vars(..) -> Result<Field, EnvStructError>` and `get_env_entries(..) -> Result<Vec<EnvEntry>, EnvStructError>` | `parse_from_env_vars(..) -> Result<Field, Issue>` and `get_env_entries(..) -> Vec<EnvEntry>`; the issue of an `Err` is recorded as an error, whatever its severity |
  | `u64::parse_from_env_vars(vars, name, default)` in a parser of your own | `read_var(vars, name.as_ref(), default, <u64 as EnvParsePrimitive>::parse)` |
  | `parse_from_env_var` (the process environment) of `EnvParsePrimitive`, `WithJson` and every other type | `T::from_env`, or `read_var(&EnvVars::process(), ..)` |
  | `get_env_entries` of `EnvParseNested` and `EnvParsePrimitive`, returning a `Result` | returning the `Vec<EnvEntry>`: listing variables cannot fail |
  | `EnvParseNested` implemented by hand | not supported: its parse methods are hidden. Read a type of your own through `EnvParsePrimitive` (one variable) or `#[env(with = …)]` |

- The crate root and `prelude` export new names (the trait `EnvStruct`, `Issue`, `Code`, `Report`,
  `Severity`, `Gate`, `RefineCtx`, `read_var` and others), and every type that implements
  `EnvParseNested` gains `from_env`, `parse` and `unknown_vars`. They can clash with a glob import from
  another crate or with a method of the same name on a trait of your own.
- `EnvParseNested` and `EnvParsePrimitive` gain `collect_from_env_vars` and the associated function
  `env_var`, which the derive calls on every field's type. A field type with an inherent function of
  either name takes that call: one with another signature no longer compiles, and one with the same
  signature is what the parse calls instead of the trait's. Rename it.
- The `jiff` feature moves to jiff 1.1, which needs Rust 1.85. jiff 1.0 renamed `Zoned` to
  `ZonedDateTime`: a field of type `jiff::Zoned` becomes `jiff::ZonedDateTime`, and types from jiff 0.2
  no longer parse. `envstruct::jiff` re-exports the whole crate, so code that uses it meets every
  change in jiff's own 1.0 changelog.
- `envstruct_derive` is pinned to the exact version of `envstruct`, since the code it generates names
  items only that version has. Depend on `envstruct` alone and do not pin `envstruct_derive` yourself.
- An `#[env(...)]` attribute on the struct or enum itself was ignored; it is now read, and any key
  other than `refine` fails to compile.
- A map key two variables give, as `APP_PORTS_1` and `APP_PORTS_01` do for a number key or
  `APP_NAMES_A` and `APP_NAMES__A` for a string key, is an error (`duplicate_key`), and a key given
  twice in one variable read as a `HashMap` or `BTreeMap` makes the value `invalid` ("two entries have
  the same key"). The later value replaced the earlier one before, without a word.
- A field named by a raw identifier (`r#type`) reads `PREFIX_TYPE`, not `PREFIX_R#TYPE`.
- A value that is not valid unicode is an error (`not_unicode`) even when the field has a default; it
  took the default before, without a word.
- The `env_uppercase` feature is gone. Names were always uppercased, with or without it; a
  `features = [...]` list that names it no longer builds: remove it.
- `HashSet` splits its items on `,`, as `Vec` does, instead of `;`: a set read from `a;b` is now one
  item. Maps still split entries on `;`.
- A variable set to an empty value, or to whitespace only, counts as unset: a field takes its default, an
  `Option` is `None`, a required field is `missing`, a map skips the entry. An `Option<String>` read from
  `NAME=` was `Some("")` and is now `None`; a required `String` or `Vec` read from `NAME=` was empty and
  is now `missing`, whose issue says "is not set or is empty". A nested `Option<Struct>` whose
  variables are all empty is `None`, and `unknown_vars` does not list a variable left empty.
- `EnvEntry` is `#[non_exhaustive]` and gains the fields `required`, `description` and `shared`: a
  `get_env_entries` of your own builds its entries with `EnvEntry::new` and sets those fields;
  an `EnvEntry { .. }` literal no longer compiles.

### Added

- `Issue`: what is wrong with one variable. It names the variable, a `Code`, a `Severity`, the value
  it is about, an optional message, the switch that softened it, and the parser's error as its
  `source()`. It is a struct and `Clone`. An application records issues of its own from a `refine`
  with `Issue::error`, `Issue::warning`, `Issue::ignored`, `with_value`, `with_message` and `with_source`; a code of its
  own is `Code::Custom("word".into())`, and a message follows the code's text or, with a custom code,
  replaces the word.
- `Report`: the issues of one parse, in the order found. It reads as a slice, and `has_errors`,
  `errors()` and `warnings()` split it by severity. It prints one line per issue, `error: ` or
  `warning: ` and the issue's text, then `: ` and the parser's error when there is one, then, for a
  softened issue, the note naming its switch, with no caption; its `Debug` writes the same lines, so
  `fn main() -> Result<(), Report>` prints them. It is a `std::error::Error` that is
  `Send + Sync`, so `?` turns it into an `anyhow::Error` or a `Box<dyn Error>`.
- `T::parse("APP", &vars)` returns the value and the whole report, warnings included; the value is
  `None` exactly when the report holds an error. `from_env` and `from_vars` drop the warnings of a
  parse that succeeded.
- `read_var` reads and parses one variable as the library's own types do, for a parser of your own:
  an empty value counts as unset, the default is parsed in its place, and a failure is the issue of
  the matching code.
- The trait `EnvStruct` shares its name with the derive, so `use envstruct::EnvStruct;` imports both:
  the derive compiles, and `Config::from_env("APP")` works, without the prelude.
- `#[env(gate)]` marks a switch that turns its section off: while it is off, an unset variable of the
  section is not reported, a default that does not parse stays an error, and any other error of the
  section becomes a warning that names the switch. The section is still built from stand-ins, its
  declared defaults or `Default::default()`; for the rules on them, see the `EnvStruct` derive's
  documentation.
- `#[env(refine = path)]` on a struct runs a check across fields once its own fields have parsed,
  which records issues through `RefineCtx::push` (`Code::Rejected` for a value it refuses) and finds
  a field's variable with `RefineCtx::var("ftps.port")`. An error it records about a section switched
  off becomes a warning, and the check runs while a section below is off too; for when, see the
  `EnvStruct` derive's documentation.
- `unknown_vars` lists, as `unknown` warnings, the variables under a namespace that no field reads.
- `Severity` and `Code` are `#[non_exhaustive]`, so new kinds of issue are no break.
- `EnvJson` implements `Debug`, `Clone`, `Default`, `PartialEq` and `Eq` when its value does, so a
  struct holding one derives them; `Default` lets it stand in a section a `gate` switches off.
- `#[env(from_str)]` reads a field of any type that implements `FromStr`; `WithFromStr<T>` is the
  same parser for `with`.
- `std::time::Duration` takes units (`30s`, `1h30m`, `250ms`); a bare number is still seconds.
- `bool` takes `1/0`, `yes/no` and `on/off`, in any case.
- `isize`, `BTreeSet`, `VecDeque`, `OsString` (a valid unicode value) and the `std::net` addresses
  parse; `EnvJson::into_inner`.
- `#[env(secret)]` marks a field whose variables hold secrets. Their values are shown nowhere the library
  shows a value: not in issues, not in the usage table. An issue of a secret variable holds `<secret>` as
  its value, its source is replaced and its message dropped. What the `refine` of an enclosing struct
  records, and the struct's own `Debug`, stay the application's. A map reads every name under its
  prefix, so mark a map whose prefix covers a secret too.
- `#[env(var = "PORT")]` reads a variable by its whole name, without the prefix and in the case
  written, for a variable a platform sets outside the application's prefix (Cloud Run's `PORT`,
  `http_proxy`). On a nested struct it replaces the prefix, and the names below it are joined in
  upper case as everywhere (`var = "db"` reads `DB_HOST`); on a map the pattern keeps the case
  written (`labels_*`).
- `#[env(default_value = expr)]` gives a default as a Rust expression of the field's type, for a
  default no text can give. It is evaluated only when none of the field's variables is set; once
  one is, a value that does not parse is an error, not a fall back to the default.
- `#[env(parse_with = path)]` parses the field's one variable with a function
  `fn(&str) -> Result<T, E>`, for a type of your own without writing a parser type for `with`.
- `#[env(sep = "|")]` splits a list or a map on another text than `,` and `;`, for items that hold a
  comma.
- `default` takes a float or a negative number (`default = 1.5`, `default = -3`); a number with a type
  suffix (`8080u16`) means its digits, where the suffix made it fail to parse before.
- `Secret<T>` carries that marking in the type: its `Debug` and `Display` write `<secret>`, its issues
  hold `<secret>` as their value, and its usage entries hide the default, without an attribute to leave
  out, also with a parser of the field's own (`with`, `parse_with`); behind a type alias such a field
  needs `#[env(secret)]`. `expose()` and `into_inner()` give the value; the type has no `PartialEq`.
  Write `Secret<Vec<T>>`, not `Vec<Secret<T>>`: the list's own value shows where the list does not
  parse.
- A variable two fields read is now reported once as a `shared` warning naming it; the parse itself
  succeeds, so `from_env` and `from_vars` drop it. `#[env(shared)]` on a field that reads the variable
  on purpose leaves it out of the count.
- The `missing` issue of a present nested `Option<Struct>` says which variable made the section required:
  `` `APP_DB_HOST` is not set or is empty: required because `APP_DB_PORT` is set ``.
- The usage table gains the `REQUIRED` and `DESCRIPTION` columns. REQUIRED is `yes` for every
  variable the service will not start without while its section is on: no default, and not inside an
  `Option` or an `EnvMap`. DESCRIPTION is the field's first `///` paragraph, as one line.

### Changed

- A map (`EnvMap`, and an `Option` of one) reports every entry that does not parse, not only the
  first.
- The `Debug` of `EnvVars` shows the names of a fixed set, never their values, which may be secrets.
- The crates declare `rust-version = "1.88"`, which 2.0 already needed through darling 0.24, the derive's
  dependency: an older compiler now stops at that message instead of a build error.
- The README is the crate's documentation, its examples run as doctests, and docs.rs builds it with
  every feature. A new section shows which variable each prefix and field reads.
- Every public type and trait carries a runnable example in its documentation, and three new
  programs (`issues`, `custom_types`, `secrets`) show whole use cases; the README lists them with
  the command to run each.
- An `Option` of a map (`Option<EnvMap<_, _>>`) was always `None`; it is now `Some` once a variable
  under its prefix is set. `EnvMap` implements `Default`.
- A map reads its entries in the order of their names, so the order of its issues no longer hangs on
  the order of the environment.
- A map at the root (an empty prefix) is listed as `*` in the usage table instead of `_*`: it reads every
  variable.
- The errors of the non-zero integers, `HashMap` and `BTreeMap` no longer quote the value, since the
  issue already shows it. Their cause is no longer an error of the crate's own: it is std's
  `ParseIntError` for the non-zero integers and a plain message for a map entry without `=`. Code that
  downcasts `source()` meets the new types.
- A non-zero integer is read trimmed, like every other number.

### Fixed

- The crate did not build without the `serde_json` feature, a `jiff`-only build included.
- The derive named `Some`, `None`, `Vec` and other prelude items without their path, and called
  `default`, `to_string` and `into` as methods, so an enum of the application with a variant `None`
  under a glob import, a type of its own named `Vec` or `Default`, or a trait of its own with one of
  those methods broke the build.

### Deprecation notice

- `chrono` and `humantime` are no longer maintained (RUSTSEC-2026-0543, RUSTSEC-2026-0542), and no
  release fixes that. Both features stay on by default in 3.x. The `jiff` feature parses the same kinds
  of values and is maintained; prefer it in new code.
