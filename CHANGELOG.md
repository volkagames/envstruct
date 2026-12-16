# Changelog

## 3.0.0 (unreleased)

### Breaking

- The `jiff` feature moves to jiff 1.1. jiff 1.0 renamed `Zoned` to `ZonedDateTime`: a field of type
  `jiff::Zoned` becomes `jiff::ZonedDateTime`, and types from jiff 0.2 no longer parse. The other
  jiff types keep their names.
- `envstruct_derive` is pinned to the exact version of `envstruct`, since the code it generates names
  items only that version has. Depend on `envstruct` alone and do not pin `envstruct_derive` yourself.

### Added

- `safe_parse` reads every field and returns the value together with every issue it found, instead of
  stopping at the first failure. An issue names its variable, a stable code, a severity and the value
  that does not parse. `Issue` is a trait, so an application can record issues of its own type.
- `#[env(gate)]` marks a switch that turns its section off: while it is off, the section's errors
  become warnings.
- `#[env(refine = path)]` on a struct runs a check across fields once every field has parsed.
- `unknown_vars` lists the variables under a namespace that no field reads.
- `#[env(secret)]` marks a field whose variables hold secrets. Their values are shown nowhere: not in
  errors, not in issues, not in the usage table.

### Changed

- The errors of the non-zero integers, `HashMap` and `BTreeMap` no longer quote the value: the error
  that wraps them already shows it.

### Deprecation notice

- `chrono` and `humantime` are no longer maintained (RUSTSEC-2026-0543, RUSTSEC-2026-0542), and no
  release fixes that. Both features stay on by default in 3.x. The `jiff` feature parses the same kinds
  of values and is maintained; prefer it in new code.
