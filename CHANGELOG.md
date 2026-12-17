# Changelog

## 3.0.0 (2026-12-16)

### Breaking

- The `jiff` feature moves to jiff 1.1, which needs Rust 1.85. jiff 1.0 renamed `Zoned` to
  `ZonedDateTime`: a field of type `jiff::Zoned` becomes `jiff::ZonedDateTime`, and types from jiff 0.2
  no longer parse. `envstruct::jiff` re-exports the whole crate, so code that uses it meets every
  change in jiff's own 1.0 changelog.
- `envstruct_derive` is pinned to the exact version of `envstruct`, since the code it generates names
  items only that version has. Depend on `envstruct` alone and do not pin `envstruct_derive` yourself.
- An `#[env(...)]` attribute on the struct or enum itself was ignored; it is now read, and any key
  other than `refine` fails to compile.
- The crate root and `prelude` export new names (`Issue`, `Issues`, `BasicIssue`, `Severity`, `Gate`,
  `RefineCtx`, `IssueSink`, `EnvStructIssues` and others), and every type that implements
  `EnvParseNested` gains `safe_parse` and `unknown_vars`. They can clash with a glob import from another
  crate or with a method of the same name on a trait of your own.
- `EnvParseNested` and `EnvParsePrimitive` gain `collect_from_env_vars` and the associated function
  `env_var`, which the derive calls on every field's type. A field type with an inherent function of
  either name takes that call: one with another signature no longer compiles, and one with the same
  signature is what `safe_parse` calls instead of the trait's. Rename it.
- `EnvStructError` is `#[non_exhaustive]` and gains `DuplicateKey`: a `match` on it needs a `_` arm.
- A map key two variables give, as `APP_PORTS_1` and `APP_PORTS_01` do for a number key or
  `APP_NAMES_A` and `APP_NAMES__A` for a string key, is an error (`DuplicateKey`, code
  `duplicate_key`), and so is a key a list map (`HashMap`, `BTreeMap`) gives twice. The later value
  replaced the earlier one before, without a word.
- A field named by a raw identifier (`r#type`) reads `PREFIX_TYPE`, not `PREFIX_R#TYPE`.
- A value that is not valid unicode is an error even when the field has a default; it took the default
  before, without a word. `EnvStructError::InvalidVarFormat`, which holds the variable's name, now reads
  "Environment variable `NAME` is not valid unicode" instead of calling the name a value.
- The `env_uppercase` feature is gone. Names were always uppercased, with or without it; a
  `features = [...]` list that names it no longer builds: remove it.
- `HashSet` splits its items on `,`, as `Vec` does, instead of `;`: a set read from `a;b` is now one
  item. Maps still split entries on `;`.
- A variable set to an empty value, or to whitespace only, counts as unset: a field takes its default, an
  `Option` is `None`, a required field is `missing`, a map skips the entry. An `Option<String>` read from
  `NAME=` was `Some("")` and is now `None`; a required `String` or `Vec` read from `NAME=` was empty and
  is now `missing`. A nested `Option<Struct>` whose variables are all empty is `None`, and
  `unknown_vars` does not list a variable left empty. The `EnvStructError::MissingEnvVar` text now
  ends "is not set or is empty" instead of "is not present", and the `missing` issue says "is not
  set or is empty".

### Added

These act only in `safe_parse`. The fail-fast `with_prefix`, `from_vars` and `parse_from_env_vars`
still stop at the first failure and run no `refine` and no `gate`.

- `safe_parse` reads every field and returns every issue it found, instead of stopping at the first
  failure; the value is `Some` only when no issue is an error. An issue names its variable, a stable
  code, a severity and the value that does not parse. `Issue` is a trait, so an application can record
  issues of its own type.
- `#[env(gate)]` marks a switch that turns its section off. While it is off, an unset variable of the
  section is not reported, a default that does not parse stays an error, and any other error of the
  section becomes a warning. The section is still built: a field that failed takes its declared
  default, else `Default::default()`, so a field of a gated struct without a default implements
  `Default`; a declared default that cannot build the field is an error.
- `#[env(refine = path)]` on a struct runs a check across fields once each of its own fields has
  parsed. It runs while a section below is off too, and such a section may hold stand-ins, so a check
  that reads it looks at its switch. An error it records about a variable that only sections switched
  off read, or about the prefix of a map or a nested struct whose every name is switched off, becomes a
  warning; one about a variable a field still on reads stays an error. The switch of a section off
  counts as off for an error about the section's prefix, but an error about the switch's own variable
  stays an error, and so does one about the prefix of a section whose switch is flattened, since that
  prefix is the switch's variable. A value that parsed but that the check refuses has the code
  `BasicCode::Rejected`. `RefineCtx::var("ftps.port")` gives the variable a field reads, following
  `name`, `flatten` and nested structs, or `None` for a field the struct does not have.
- A map (`EnvMap`, and an `Option` of one) reports every entry that does not parse, not only the
  first.
- `unknown_vars` lists the variables under a namespace that no field reads.
- `Severity` and `BasicCode` are `#[non_exhaustive]`, so new kinds of issue are no break.
- `EnvJson` implements `Debug`, `Clone`, `Default`, `PartialEq` and `Eq` when its value does, so a
  struct holding one derives them; `Default` lets it stand in a section a `gate` switches off.
- `#[env(from_str)]` reads a field of any type that implements `FromStr`; `WithFromStr<T>` is the
  same parser for `with`.
- The derive compiles without the prelude: `use envstruct::EnvStruct;` is enough to derive it.
- `std::time::Duration` takes units (`30s`, `1h30m`, `250ms`); a bare number is still seconds.
- `bool` takes `1/0`, `yes/no` and `on/off`, in any case.
- `isize`, `BTreeSet`, `VecDeque`, `OsString` (a valid unicode value) and the `std::net` addresses
  parse; `EnvJson::into_inner`.

`#[env(secret)]` marks a field whose variables hold secrets, in both parses. Their values are shown
nowhere the library shows a value: not in errors, not in issues, not in the usage table. What the
`refine` of an enclosing struct records, and the struct's own `Debug`, stay the application's. A map
reads every name under its prefix, so mark a map whose prefix covers a secret too.

### Changed

- The `Debug` of `EnvVars` shows the names of a fixed set, never their values, which may be secrets.
- The crates declare `rust-version = "1.88"`, which 2.0 already needed through darling 0.24, the derive's
  dependency: an older compiler now stops at that message instead of a build error.
- The README is the crate's documentation, its examples run as doctests, and docs.rs builds it with
  every feature.
- Every public type and trait carries a runnable example in its documentation, and three new
  programs (`issues`, `custom_types`, `secrets`) show whole use cases; the README lists them with
  the command to run each.
- An `Option` of a map (`Option<EnvMap<_, _>>`) was always `None`; it is now `Some` once a variable
  under its prefix is set. `EnvMap` implements `Default`.
- A map reads its entries in the order of their names, so the error the fail-fast parse returns for a
  map with several bad entries no longer hangs on the order of the environment.
- A map at the root (an empty prefix) is listed as `*` in the usage table instead of `_*`: it reads every
  variable.
- The errors of the non-zero integers, `HashMap` and `BTreeMap` no longer quote the value, since the
  error that wraps them already shows it. Their cause is no longer an `EnvStructError::InvalidVarFormat`:
  it is std's `ParseIntError` for the non-zero integers and a plain message for a map entry without
  `=`. Code that downcasts `source()` meets the new types.

### Fixed

- The crate did not build without the `serde_json` feature, a `jiff`-only build included.
- The derive named `Some`, `None`, `Vec` and other prelude items without their path, and called
  `default`, `to_string` and `into` as methods, so an enum of the application with a variant `None`
  under a glob import, a type of its own named `Vec` or `Default`, or a trait of its own with one of
  those methods broke the build.
- The README called `Config::usage("MY_APP")`, which does not exist; it is `usage_with_prefix`.

### Deprecation notice

- `chrono` and `humantime` are no longer maintained (RUSTSEC-2026-0543, RUSTSEC-2026-0542), and no
  release fixes that. Both features stay on by default in 3.x. The `jiff` feature parses the same kinds
  of values and is maintained; prefer it in new code.
