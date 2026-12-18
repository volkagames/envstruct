use crate::*;

/// Reading a configuration from environment variables: what the derive gives every struct.
///
/// Every method collects: a parse reads every field and reports every issue it finds, not only
/// the first. `from_env` and `from_vars` return the value or the [`Report`] of its errors; a
/// caller who wants the warnings of a successful parse too calls [`parse`](EnvStruct::parse).
/// The prefix comes first in every method; `""` reads the fields' names bare.
///
/// The trait shares its name with the derive, so `use envstruct::EnvStruct;` brings both, and the
/// methods work with no prelude.
///
/// # Examples
///
/// ```rust
/// use envstruct::EnvStruct;
///
/// #[derive(EnvStruct, Debug)]
/// struct Config {
///     host: String,
///     #[env(default = 5432)]
///     port: u16,
/// }
///
/// let config = Config::from_vars("APP", [("APP_HOST", "db")]).unwrap();
/// assert_eq!((config.host.as_str(), config.port), ("db", 5432));
/// ```
pub trait EnvStruct: EnvParseNested {
    /// Reads the process environment under `prefix`.
    ///
    /// # Errors
    ///
    /// The [`Report`] of the parse when any issue is an error, warnings included.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use envstruct::prelude::*;
    ///
    /// #[derive(EnvStruct)]
    /// struct Config {
    ///     #[env(default = 8080)]
    ///     port: u16,
    /// }
    ///
    /// // nothing is set under this prefix, so `port` takes its default; tests use `from_vars`,
    /// // which reads no process variable
    /// let config = Config::from_env("ENVSTRUCT_DOCTEST_UNSET").unwrap();
    /// assert_eq!(config.port, 8080);
    /// ```
    fn from_env(prefix: impl AsRef<str>) -> Result<Self, Report>
    where
        Self: Sized,
    {
        let (value, report) = Self::parse(prefix, &EnvVars::process());
        value.ok_or(report)
    }

    /// Reads `vars` under `prefix` (`""` for none): tests and fixed sets.
    ///
    /// # Errors
    ///
    /// The [`Report`] of the parse when any issue is an error, warnings included.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use envstruct::prelude::*;
    ///
    /// #[derive(EnvStruct, Debug)]
    /// struct Config {
    ///     host: String,
    /// }
    ///
    /// // under "APP" the field `host` reads APP_HOST; with no prefix, HOST
    /// let config = Config::from_vars("APP", [("APP_HOST", "db")]).unwrap();
    /// assert_eq!(config.host, "db");
    /// let config = Config::from_vars("", [("HOST", "db")]).unwrap();
    /// assert_eq!(config.host, "db");
    ///
    /// let report = Config::from_vars("APP", [("HOST", "db")]).unwrap_err();
    /// assert_eq!(report.to_string(), "error: `APP_HOST` is not set or is empty");
    /// ```
    fn from_vars<K, V>(
        prefix: impl AsRef<str>,
        vars: impl IntoIterator<Item = (K, V)>,
    ) -> Result<Self, Report>
    where
        Self: Sized,
        K: Into<std::ffi::OsString>,
        V: Into<std::ffi::OsString>,
    {
        let vars: EnvVars = vars.into_iter().collect();
        let (value, report) = Self::parse(prefix, &vars);
        value.ok_or(report)
    }

    /// The full result: the value when no issue is an error, and every issue, warnings included.
    /// The value is `None` exactly when the report has an error.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use envstruct::prelude::*;
    ///
    /// #[derive(EnvStruct, Debug)]
    /// struct Config {
    ///     host: String,
    ///     port: u16,
    ///     #[env(default = 4)]
    ///     workers: u8,
    /// }
    ///
    /// // every issue is reported, not only the first failure
    /// let vars = EnvVars::from([("APP_PORT", "http")]);
    /// let (config, report) = Config::parse("APP", &vars);
    /// assert!(config.is_none()); // an error fails the parse
    /// let found: Vec<(&str, &Code)> = report
    ///     .iter()
    ///     .map(|issue| (issue.var(), issue.code()))
    ///     .collect();
    /// assert_eq!(found, [("APP_HOST", &Code::Missing), ("APP_PORT", &Code::Invalid)]);
    ///
    /// // one fixed set read twice, under a different prefix each time
    /// let vars = EnvVars::from([
    ///     ("A_HOST", "a"),
    ///     ("A_PORT", "1"),
    ///     ("B_HOST", "b"),
    ///     ("B_PORT", "2"),
    /// ]);
    /// let (a, report) = Config::parse("A", &vars);
    /// assert!(report.is_empty());
    /// let (b, _) = Config::parse("B", &vars);
    /// let (a, b) = (a.expect("no errors"), b.expect("no errors"));
    /// assert_eq!((a.port, b.port, a.workers), (1, 2, 4)); // the declared default applies
    /// ```
    fn parse(prefix: impl AsRef<str>, vars: &EnvVars) -> (Option<Self>, Report)
    where
        Self: Sized,
    {
        let prefix = prefix.as_ref();
        let mut sink = IssueSink::new();
        let entries = Self::get_env_entries(prefix, None);
        // a variable two fields read is one name held more than once by the listing
        let shared = shared_names(&entries);
        sink.note_secrets(&entries);
        let listed: Vec<String> = entries.into_iter().map(|entry| entry.name).collect();
        sink.set_listed(listed);
        for name in shared {
            sink.push(Issue::warning(name, Code::Shared));
        }
        let value = Self::collect_from_env_vars(vars, prefix, None, &mut sink);
        let report = sink.into_report();
        let value = value.filter(|_| !report.has_errors());
        (value, report)
    }

    /// The variables of `vars` whose name starts with `namespace` that no field under `prefix`
    /// reads, each a [`Code::Unknown`] warning. A map's `PREFIX_*` reads every name under its
    /// prefix. A variable whose value is empty after trimming is skipped: it counts as unset.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use envstruct::prelude::*;
    ///
    /// #[derive(EnvStruct, Debug)]
    /// struct Config {
    ///     port: u16,
    /// }
    ///
    /// let vars = EnvVars::from([
    ///     ("APP_PORT", "80"),
    ///     ("APP_PROT", "81"), // a typo: no field reads it
    ///     ("OTHER", "1"),     // outside the namespace, so not listed
    /// ]);
    /// let unknown = Config::unknown_vars("APP", &vars, "APP_");
    /// assert_eq!(unknown.len(), 1);
    /// assert_eq!(
    ///     (unknown[0].var(), unknown[0].code(), unknown[0].severity()),
    ///     ("APP_PROT", &Code::Unknown, Severity::Warning)
    /// );
    /// ```
    fn unknown_vars(prefix: impl AsRef<str>, vars: &EnvVars, namespace: &str) -> Vec<Issue> {
        let known: Vec<String> = Self::get_env_entries(prefix, None)
            .into_iter()
            .map(|entry| entry.name)
            .collect();
        vars.vars_os()
            // an empty value counts as unset: a variable left empty by compose or Helm is not a
            // variable the program was meant to read, so it is not unknown either
            .filter(|(_, value)| value_is_set(value))
            .map(|(name, _)| name.to_string_lossy().into_owned())
            .filter(|name| name.starts_with(namespace))
            .filter(|name| !known.iter().any(|pattern| reads(pattern, name)))
            .map(|name| Issue::warning(name, Code::Unknown))
            .collect()
    }

    /// The usage table of the fields' variables under `prefix`: each variable's name, type,
    /// declared default quoted so that an empty default shows, whether it is required (`yes`),
    /// and the description its field's doc comment gives.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use envstruct::prelude::*;
    ///
    /// #[derive(EnvStruct)]
    /// struct Config {
    ///     #[env(default = 8080)]
    ///     port: u16,
    ///     host: String,
    /// }
    ///
    /// assert_eq!(
    ///     Config::usage("APP"),
    ///     concat!(
    ///         " NAME     | TYPE   | DEFAULT | REQUIRED | DESCRIPTION\n",
    ///         "----------+--------+---------+----------+-------------\n",
    ///         " APP_PORT | u16    | \"8080\"  |          |\n",
    ///         " APP_HOST | String |         | yes      |\n",
    ///     ),
    /// );
    /// ```
    fn usage(prefix: impl AsRef<str>) -> String {
        usage_table(Self::get_env_entries(prefix, None))
    }
}

impl<T: EnvParseNested> EnvStruct for T {}

/// The plain variable names `entries` holds more than once, each once and in the order first
/// listed: a map's `PREFIX_*` reads a whole prefix, so it is never named here, and a name under
/// one map's prefix beside the map is read by the map too but is not compared with the pattern.
/// An entry of a `#[env(shared)]` field is not counted: it reads the name on purpose.
fn shared_names(entries: &[EnvEntry]) -> Vec<String> {
    let mut seen: Vec<&str> = Vec::new();
    let mut shared: Vec<&str> = Vec::new();
    let counted = entries.iter().filter(|entry| !entry.shared);
    for name in counted.map(|entry| entry.name.as_str()) {
        if name.ends_with('*') || !seen.contains(&name) {
            seen.push(name);
            continue;
        }
        if !shared.contains(&name) {
            shared.push(name);
        }
    }
    shared.into_iter().map(str::to_owned).collect()
}
