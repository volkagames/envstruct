use std::{
    collections::BTreeMap,
    env::VarError,
    ffi::{OsStr, OsString},
};

/// The environment variables a configuration is parsed from: either the
/// process environment or a fixed set of variables.
///
/// A fixed set lets tests parse a configuration without `std::env::set_var`,
/// which is `unsafe` since Rust 2024. Variables outside the set are not read,
/// even when the process has them.
///
/// ```
/// use envstruct::prelude::*;
///
/// #[derive(EnvStruct)]
/// struct Config {
///     port: u16,
/// }
///
/// let config = Config::from_vars("APP", [("APP_PORT", "8080")]).unwrap();
/// assert_eq!(config.port, 8080);
/// ```
#[derive(Clone)]
pub struct EnvVars(Source);

#[derive(Clone)]
enum Source {
    Process,
    Fixed(BTreeMap<OsString, OsString>),
}

/// Shows where the variables come from and, for a fixed set, their names only: a value may be a
/// secret, and a log line or a test failure that prints the set must not show it.
impl std::fmt::Debug for EnvVars {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.0 {
            Source::Process => f
                .debug_struct("EnvVars")
                .field("source", &"process")
                .finish(),
            Source::Fixed(vars) => f
                .debug_struct("EnvVars")
                .field("source", &"fixed")
                .field("names", &vars.keys().collect::<Vec<_>>())
                .finish_non_exhaustive(),
        }
    }
}

impl EnvVars {
    /// The environment of the current process.
    pub fn process() -> Self {
        Self(Source::Process)
    }

    /// Returns `true` if the variables are read from the process environment.
    ///
    /// # Examples
    ///
    /// ```
    /// use envstruct::prelude::*;
    ///
    /// assert!(EnvVars::process().is_process());
    /// assert!(!EnvVars::from([("A", "1")]).is_process());
    /// ```
    pub fn is_process(&self) -> bool {
        matches!(self.0, Source::Process)
    }

    /// Fetches the variable `name`, like `std::env::var`.
    ///
    /// # Errors
    ///
    /// Returns `VarError::NotPresent` if the variable is not set and
    /// `VarError::NotUnicode` if its value is not valid unicode.
    ///
    /// # Examples
    ///
    /// ```
    /// use envstruct::prelude::*;
    ///
    /// let vars = EnvVars::from([("A", "1")]);
    /// assert_eq!(vars.var("A"), Ok("1".to_string()));
    /// // a variable outside the set is not present, even if the process has it
    /// assert_eq!(vars.var("B"), Err(std::env::VarError::NotPresent));
    /// ```
    pub fn var(&self, name: impl AsRef<OsStr>) -> Result<String, VarError> {
        match &self.0 {
            Source::Process => std::env::var(name),
            Source::Fixed(vars) => match vars.get(name.as_ref()) {
                Some(value) => value.clone().into_string().map_err(VarError::NotUnicode),
                None => Err(VarError::NotPresent),
            },
        }
    }

    /// Fetches the variable `name`, like `std::env::var_os`.
    ///
    /// # Examples
    ///
    /// ```
    /// use envstruct::prelude::*;
    ///
    /// let vars = EnvVars::from([("A", "1")]);
    /// assert_eq!(vars.var_os("A"), Some("1".into()));
    /// // a variable outside the set is not present, even one the process has
    /// assert_eq!(vars.var_os("PATH"), None);
    /// ```
    pub fn var_os(&self, name: impl AsRef<OsStr>) -> Option<OsString> {
        match &self.0 {
            Source::Process => std::env::var_os(name),
            Source::Fixed(vars) => vars.get(name.as_ref()).cloned(),
        }
    }

    /// Iterates over all variables, like `std::env::vars_os`.
    ///
    /// A fixed set is iterated in the order of its names.
    ///
    /// # Examples
    ///
    /// ```
    /// use envstruct::prelude::*;
    ///
    /// let vars = EnvVars::from([("B", "2"), ("A", "1")]);
    /// let names: Vec<_> = vars.vars_os().map(|(name, _)| name).collect();
    /// assert_eq!(names, ["A", "B"]);
    /// ```
    pub fn vars_os(&self) -> Box<dyn Iterator<Item = (OsString, OsString)> + '_> {
        match &self.0 {
            Source::Process => Box::new(std::env::vars_os()),
            Source::Fixed(vars) => Box::new(vars.iter().map(|(k, v)| (k.clone(), v.clone()))),
        }
    }

    /// Whether any variable is set that the field name `pattern` reads: a map's `PREFIX_*` reads
    /// every name under its prefix, a plain name only itself.
    ///
    /// A name that is not valid unicode is matched through its lossy form, so one under a map's
    /// prefix counts as set and the map reports it. A variable whose value is empty after
    /// trimming does not count as set, so a nested optional struct whose variables are all empty
    /// reads as absent.
    pub(crate) fn any_read_by(&self, pattern: &str) -> bool {
        if !pattern.ends_with('*') {
            let value = self.var_os(pattern);
            return value.is_some_and(|value| value_is_set(&value));
        }
        self.vars_os()
            .any(|(name, value)| reads(pattern, &name.to_string_lossy()) && value_is_set(&value))
    }

    /// The lowest name of the set variables that the field name `pattern` reads, `None` when
    /// none is set: a map's `PREFIX_*` names the actual variable, not the pattern.
    pub(crate) fn first_read_by(&self, pattern: &str) -> Option<String> {
        if !pattern.ends_with('*') {
            let value = self.var_os(pattern);
            let set = value.as_deref().is_some_and(value_is_set);
            return set.then(|| pattern.to_owned());
        }
        self.vars_os()
            .filter(|(_, value)| value_is_set(value))
            .map(|(name, _)| name.to_string_lossy().into_owned())
            .filter(|name| reads(pattern, name))
            .min()
    }
}

/// Whether any of `entries` reads a variable of `vars` that is set, a map's `PREFIX_*` reading
/// every name under its prefix. Called by the derive for a field with `#[env(default_value = …)]`,
/// which takes its default only while none of its variables is set.
#[doc(hidden)]
pub fn any_var_set(vars: &EnvVars, entries: &[crate::EnvEntry]) -> bool {
    entries.iter().any(|entry| vars.any_read_by(&entry.name))
}

/// Whether a variable's value counts as set: compose files and Helm charts leave a variable
/// empty, or to whitespace, to mean unset, so such a value is not a value read.
pub(crate) fn value_is_set(value: &OsStr) -> bool {
    !value.to_string_lossy().trim().is_empty()
}

/// Whether the field name `pattern` reads `var`: a map's `PREFIX_*` reads every name under its
/// prefix.
pub(crate) fn reads(pattern: &str, var: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => var.starts_with(prefix),
        None => pattern == var,
    }
}

impl<K: Into<OsString>, V: Into<OsString>> FromIterator<(K, V)> for EnvVars {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iter: I) -> Self {
        Self(Source::Fixed(
            iter.into_iter()
                .map(|(k, v)| (k.into(), v.into()))
                .collect(),
        ))
    }
}

impl<K: Into<OsString>, V: Into<OsString>, const N: usize> From<[(K, V); N]> for EnvVars {
    fn from(vars: [(K, V); N]) -> Self {
        vars.into_iter().collect()
    }
}
