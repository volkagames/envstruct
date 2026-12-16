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

### Added

These act only in `safe_parse`. The fail-fast `with_prefix`, `from_vars` and `parse_from_env_vars`
still stop at the first failure and run no `refine` and no `gate`.

- `safe_parse` reads every field and returns every issue it found, instead of stopping at the first
  failure; the value is `Some` only when no issue is an error. An issue names its variable, a stable
  code, a severity and the value that does not parse. `Issue` is a trait, so an application can record
  issues of its own type.
- `#[env(gate)]` marks a switch that turns its section off: while it is off, the section's errors
  become warnings and a field that failed takes `Default::default()`, so every field of a gated struct
  implements `Default`.
- `#[env(refine = path)]` on a struct runs a check across fields once every field has parsed.
- `unknown_vars` lists the variables under a namespace that no field reads.

`#[env(secret)]` marks a field whose variables hold secrets, in both parses. Their values are shown
nowhere the library shows a value: not in errors, not in issues, not in the usage table. What the
`refine` of an enclosing struct records, and the struct's own `Debug`, stay the application's.

### Changed

- The errors of the non-zero integers, `HashMap` and `BTreeMap` no longer quote the value, since the
  error that wraps them already shows it. Their cause is no longer an `EnvStructError::InvalidVarFormat`:
  it is std's `ParseIntError` for the non-zero integers and a plain message for a map entry without
  `=`. Code that downcasts `source()` meets the new types.

### Deprecation notice

- `chrono` and `humantime` are no longer maintained (RUSTSEC-2026-0543, RUSTSEC-2026-0542), and no
  release fixes that. Both features stay on by default in 3.x. The `jiff` feature parses the same kinds
  of values and is maintained; prefer it in new code.
