use crate::*;
use std::fmt;

/// A value read from a secret variable that stays out of logs: its `Debug` and `Display` write
/// [`SECRET_VALUE`], and its variables are hidden like a `#[env(secret)]` field's.
///
/// The wrapper carries the marking, so a field of an application's own type that cannot take
/// `#[env(secret)]`, or a `Secret` shared between crates, stays hidden wherever the library shows
/// a value: issues, the usage table, and every `Debug` or `Display` of it. The value itself is
/// there through [`expose`](Secret::expose) and [`into_inner`](Secret::into_inner): comparing or
/// logging it is the application's call, not the library's.
///
/// A field read by a parser of its own (`with`, `parse_with`) is hidden by the type as written: the
/// derive sees the name `Secret`, so behind a type alias such a field needs `#[env(secret)]`.
///
/// A secret inside a collection is not hidden by `Secret`: a `Vec<Secret<String>>` shows the
/// list's value when it does not parse, before its items are read. Hide the whole list: write
/// `Secret<Vec<String>>`.
///
/// # Examples
///
/// ```
/// use envstruct::prelude::*;
///
/// #[derive(EnvStruct, Debug)]
/// struct Config {
///     #[env(default = "hunter2")]
///     token: Secret<String>,
/// }
///
/// // no `Debug` or `Display` of the field shows the value
/// let config = Config::from_vars("APP", [("APP_TOKEN", "s3cret")]).unwrap();
/// assert_eq!(format!("{:?}", config), "Config { token: <secret> }");
/// assert_eq!(format!("{}", config.token), "<secret>");
/// // the application takes the value when it decides to use it
/// assert_eq!(config.token.expose(), "s3cret");
/// // the usage table hides the declared default, and an issue about the variable would
/// // hold `<secret>` as its value: neither ever shows it
/// let usage = Config::usage("APP");
/// assert!(usage.contains(r#""<secret>""#), "{usage}");
/// assert!(!usage.contains("hunter2"), "{usage}");
/// ```
#[derive(Clone, Default)]
pub struct Secret<T>(T);

impl<T> Secret<T> {
    /// Wraps `value`.
    pub fn new(value: T) -> Self {
        Self(value)
    }

    /// The value: for the application that decides to compare it, log it or pass it on.
    pub fn expose(&self) -> &T {
        &self.0
    }

    /// The value, consuming the wrapper.
    pub fn into_inner(self) -> T {
        self.0
    }
}

impl<T> From<T> for Secret<T> {
    fn from(value: T) -> Self {
        Self(value)
    }
}

/// [`SECRET_VALUE`], never the value.
impl<T> fmt::Debug for Secret<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(SECRET_VALUE)
    }
}

/// [`SECRET_VALUE`], never the value.
impl<T> fmt::Display for Secret<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(SECRET_VALUE)
    }
}

impl<T: EnvParsePrimitive> EnvParsePrimitive for Secret<T> {
    fn parse(val: &str) -> Result<Self, BoxError> {
        T::parse(val).map(Self)
    }

    fn collect_from_env_vars(
        vars: &EnvVars,
        var_name: impl AsRef<str>,
        default: Option<&str>,
        sink: &mut IssueSink,
    ) -> Option<Self> {
        sink.note_secret(var_name.as_ref());
        // a `T` whose errors only name its rule keeps them, so the reader learns why
        if T::QUOTES_VALUE {
            sink.enter_secret();
        } else {
            sink.enter_secret_keeping_cause();
        }
        let value = T::collect_from_env_vars(vars, var_name, default, sink);
        sink.leave_secret();
        value.map(Self)
    }

    fn get_env_entries(prefix: impl AsRef<str>, default: Option<&str>) -> Vec<EnvEntry> {
        secret_entries(T::get_env_entries(prefix, default))
    }

    fn env_var(prefix: &str, field: &str) -> Option<String> {
        T::env_var(prefix, field)
    }
}

impl<T: EnvParseNested> EnvParseNested for Secret<T> {
    fn collect_from_env_vars(
        vars: &EnvVars,
        var_name: impl AsRef<str>,
        default: Option<&str>,
        sink: &mut IssueSink,
    ) -> Option<Self> {
        // the section's own prefix, and every variable inside it, set or not
        sink.note_secret(var_name.as_ref());
        sink.note_secret_entries(&T::get_env_entries(var_name.as_ref(), default));
        sink.enter_secret();
        let value = T::collect_from_env_vars(vars, var_name, default, sink);
        sink.leave_secret();
        value.map(Self)
    }

    fn get_env_entries(prefix: impl AsRef<str>, default: Option<&str>) -> Vec<EnvEntry> {
        secret_entries(T::get_env_entries(prefix, default))
    }

    fn env_var(prefix: &str, field: &str) -> Option<String> {
        T::env_var(prefix, field)
    }
}
