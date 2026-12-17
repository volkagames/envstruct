use crate::*;
use pastey::paste;

/// Trait for parsing nested environment variables.
///
/// The derive reads every field of the struct; its attributes say which variable a field
/// reads. A nested struct contributes its own part to the name: `db` under `"APP"` reads
/// `APP_DSN` for its field `dsn`.
///
/// # Examples
///
/// ```rust doctest
/// use envstruct::prelude::*;
///
/// #[derive(EnvStruct)]
/// struct Config {
///     // reads APP_LISTEN, not APP_PORT
///     #[env(name = "listen")]
///     port: u16,
///     // its own fields are read straight under APP: dsn reads APP_DSN
///     #[env(flatten)]
///     db: Db,
///     // reads no variable at all, and takes `Default::default()`
///     #[env(skip)]
///     cache: Vec<String>,
/// }
///
/// #[derive(EnvStruct)]
/// struct Db {
///     dsn: String,
/// }
///
/// let config = Config::with_prefix_from_vars(
///     "APP",
///     [("APP_LISTEN", "8080"), ("APP_DSN", "postgres://db")],
/// )
/// .unwrap();
/// assert_eq!(config.port, 8080);
/// assert_eq!(config.db.dsn, "postgres://db");
/// assert!(config.cache.is_empty());
/// ```
pub trait EnvParseNested {
    /// Creates a new instance by parsing environment variables.
    ///
    /// # Errors
    ///
    /// Returns an `EnvStructError` if parsing fails.
    fn new() -> Result<Self, EnvStructError>
    where
        Self: Sized,
    {
        Self::parse_from_env_var("", None)
    }

    /// Creates a new instance with a specified prefix by parsing environment variables.
    ///
    /// # Arguments
    ///
    /// * `prefix` - A prefix for the environment variables.
    ///
    /// # Errors
    ///
    /// Returns an `EnvStructError` if parsing fails.
    ///
    /// # Examples
    ///
    /// ```rust doctest
    /// use envstruct::prelude::*;
    ///
    /// #[derive(EnvStruct)]
    /// struct Config {
    ///     #[env(default = 8080)]
    ///     port: u16,
    /// }
    ///
    /// // this reads the process environment: `ENVSTRUCT_DOCTEST_UNSET_PORT` is
    /// // set nowhere, so the field takes its declared default
    /// let config = Config::with_prefix("ENVSTRUCT_DOCTEST_UNSET").unwrap();
    /// assert_eq!(config.port, 8080);
    /// ```
    fn with_prefix(prefix: impl AsRef<str>) -> Result<Self, EnvStructError>
    where
        Self: Sized,
    {
        Self::parse_from_env_var(prefix, None)
    }

    /// Creates a new instance by parsing a fixed set of variables instead of
    /// the process environment.
    ///
    /// # Arguments
    ///
    /// * `vars` - The variables to parse, as `(name, value)` pairs.
    ///
    /// # Errors
    ///
    /// Returns an `EnvStructError` if parsing fails.
    ///
    /// # Examples
    ///
    /// ```rust doctest
    /// use envstruct::prelude::*;
    ///
    /// #[derive(EnvStruct)]
    /// struct Config {
    ///     host: String,
    /// }
    ///
    /// // no prefix: the field `host` reads HOST
    /// let config = Config::from_vars([("HOST", "db")]).unwrap();
    /// assert_eq!(config.host, "db");
    /// ```
    fn from_vars<K, V>(vars: impl IntoIterator<Item = (K, V)>) -> Result<Self, EnvStructError>
    where
        Self: Sized,
        K: Into<std::ffi::OsString>,
        V: Into<std::ffi::OsString>,
    {
        Self::parse_from_env_vars(&vars.into_iter().collect(), "", None)
    }

    /// Creates a new instance with a specified prefix by parsing a fixed set
    /// of variables instead of the process environment.
    ///
    /// # Arguments
    ///
    /// * `prefix` - A prefix for the environment variables.
    /// * `vars` - The variables to parse, as `(name, value)` pairs.
    ///
    /// # Errors
    ///
    /// Returns an `EnvStructError` if parsing fails.
    ///
    /// # Examples
    ///
    /// ```rust doctest
    /// use envstruct::prelude::*;
    ///
    /// #[derive(EnvStruct)]
    /// struct Config {
    ///     host: String,
    /// }
    ///
    /// // under "APP" the field `host` reads APP_HOST
    /// let config = Config::with_prefix_from_vars("APP", [("APP_HOST", "db")]).unwrap();
    /// assert_eq!(config.host, "db");
    /// ```
    fn with_prefix_from_vars<K, V>(
        prefix: impl AsRef<str>,
        vars: impl IntoIterator<Item = (K, V)>,
    ) -> Result<Self, EnvStructError>
    where
        Self: Sized,
        K: Into<std::ffi::OsString>,
        V: Into<std::ffi::OsString>,
    {
        Self::parse_from_env_vars(&vars.into_iter().collect(), prefix, None)
    }

    /// Parses the environment variable with an optional default value.
    ///
    /// # Arguments
    ///
    /// * `var_name` - The name of the environment variable.
    /// * `default` - An optional default value.
    ///
    /// # Errors
    ///
    /// Returns an `EnvStructError` if parsing fails.
    fn parse_from_env_var(
        var_name: impl AsRef<str>,
        default: Option<&str>,
    ) -> Result<Self, EnvStructError>
    where
        Self: Sized;

    /// Parses the variables of `vars` with an optional default value.
    ///
    /// The derive macro implements this method. The default implementation is
    /// for types implemented by hand before `EnvVars` existed: it ignores
    /// `vars` and reads the process environment.
    ///
    /// # Arguments
    ///
    /// * `vars` - The variables to read from.
    /// * `var_name` - The name of the environment variable.
    /// * `default` - An optional default value.
    ///
    /// # Errors
    ///
    /// Returns an `EnvStructError` if parsing fails.
    ///
    /// # Examples
    ///
    /// ```rust doctest
    /// use envstruct::prelude::*;
    ///
    /// #[derive(EnvStruct)]
    /// struct Config {
    ///     port: u16,
    /// }
    ///
    /// // one fixed set read twice, under a different prefix each time
    /// let vars = EnvVars::from([("A_PORT", "1"), ("B_PORT", "2")]);
    /// let a = Config::parse_from_env_vars(&vars, "A", None).unwrap();
    /// let b = Config::parse_from_env_vars(&vars, "B", None).unwrap();
    /// assert_eq!((a.port, b.port), (1, 2));
    /// ```
    fn parse_from_env_vars(
        vars: &EnvVars,
        var_name: impl AsRef<str>,
        default: Option<&str>,
    ) -> Result<Self, EnvStructError>
    where
        Self: Sized,
    {
        let _ = vars;
        Self::parse_from_env_var(var_name, default)
    }

    /// Parses the variables of `vars` like `parse_from_env_vars`, recording every failure in `sink`
    /// and going on instead of stopping at the first. The `sink` serves this one parse (see
    /// [`IssueSink`]).
    ///
    /// The derive implements this method field by field. The default implementation is for types
    /// implemented by hand: it records the one failure `parse_from_env_vars` returns.
    ///
    /// # Returns
    ///
    /// The value, or `None` when it cannot be built. A derived struct may be built while its
    /// `refine` records an error, or a section switched off records one that is never softened;
    /// `safe_parse` decides by the errors recorded, not by this value.
    fn collect_from_env_vars(
        vars: &EnvVars,
        var_name: impl AsRef<str>,
        default: Option<&str>,
        sink: &mut IssueSink,
    ) -> Option<Self>
    where
        Self: Sized,
    {
        let parsed = Self::parse_from_env_vars(vars, var_name, default);
        collected(parsed, sink)
    }

    /// Retrieves the environment entries with a specified prefix and optional default value.
    ///
    /// # Arguments
    ///
    /// * `prefix` - A prefix for the environment variables.
    /// * `default` - An optional default value.
    ///
    /// # Errors
    ///
    /// Returns an `EnvStructError` if retrieval fails.
    fn get_env_entries(
        prefix: impl AsRef<str>,
        default: Option<&str>,
    ) -> Result<Vec<EnvEntry>, EnvStructError>;

    /// The full name of the variable the field `field` reads when the type is read under `prefix`,
    /// as the parse builds it (`name` and `flatten` included); for a field holding a nested struct
    /// or a map, the prefix its variables are read under. A dotted path names a field of a nested
    /// struct: `"ftps.port"`.
    ///
    /// `None` when the type has no such field. The derive implements it for structs; a type written
    /// by hand names no fields unless it implements this method.
    fn env_var(prefix: &str, field: &str) -> Option<String> {
        let _ = (prefix, field);
        None
    }
}

impl<T: EnvParseNested> EnvParseNested for Option<T> {
    fn parse_from_env_var(
        var_name: impl AsRef<str>,
        default: Option<&str>,
    ) -> Result<Self, EnvStructError>
    where
        Self: Sized,
    {
        Self::parse_from_env_vars(&EnvVars::process(), var_name, default)
    }

    fn parse_from_env_vars(
        vars: &EnvVars,
        var_name: impl AsRef<str>,
        default: Option<&str>,
    ) -> Result<Self, EnvStructError>
    where
        Self: Sized,
    {
        let var_name = var_name.as_ref();

        // Defining any environment variable of optional type makes the field required
        // otherwise it is None.
        let entries = T::get_env_entries(var_name, default)?;
        let set = entries.iter().any(|entry| vars.any_read_by(&entry.name));
        if !set {
            return Ok(None);
        }

        Ok(Some(T::parse_from_env_vars(vars, var_name, default)?))
    }

    fn collect_from_env_vars(
        vars: &EnvVars,
        var_name: impl AsRef<str>,
        default: Option<&str>,
        sink: &mut IssueSink,
    ) -> Option<Self>
    where
        Self: Sized,
    {
        let var_name = var_name.as_ref();
        let entries = T::get_env_entries(var_name, default);
        let entries = collected(entries, sink)?;
        let set = entries.iter().any(|entry| vars.any_read_by(&entry.name));
        if !set {
            return Some(None);
        }
        T::collect_from_env_vars(vars, var_name, default, sink).map(Some)
    }

    fn get_env_entries(
        prefix: impl AsRef<str>,
        default: Option<&str>,
    ) -> Result<Vec<EnvEntry>, EnvStructError> {
        T::get_env_entries(prefix, default)
    }

    fn env_var(prefix: &str, field: &str) -> Option<String> {
        T::env_var(prefix, field)
    }
}

/// Concatenates two environment variable names with an underscore.
///
/// # Arguments
///
/// * `lhs` - The left-hand side of the environment variable name.
/// * `rhs` - The right-hand side of the environment variable name.
///
/// # Returns
///
/// A concatenated string of the two environment variable names.
///
/// # Examples
///
/// ```rust doctest
/// use envstruct::prelude::*;
///
/// // both sides are uppercased and meet at a `_`
/// assert_eq!(concat_env_name("APP", "port"), "APP_PORT");
/// // an empty side leaves no `_` behind
/// assert_eq!(concat_env_name("", "port"), "PORT");
/// ```
pub fn concat_env_name(lhs: impl AsRef<str>, rhs: impl AsRef<str>) -> String {
    let (lhs, rhs) = (lhs.as_ref().to_uppercase(), rhs.as_ref().to_uppercase());
    #[cfg(feature = "env_uppercase")]
    let (lhs, rhs) = (lhs.to_uppercase(), rhs.to_uppercase());
    match (lhs.is_empty(), rhs.is_empty()) {
        (false, true) => lhs.to_string(),
        (true, false) => rhs.to_string(),
        _ => format!("{lhs}_{rhs}"),
    }
}

macro_rules! implement_nested_t {
    ($x:ty) => {
        paste! {
            impl<T: EnvParseNested> EnvParseNested for $x::<T> {
                fn parse_from_env_var(var_name: impl AsRef<str>, default: Option<&str>) -> Result<Self, EnvStructError> {
                    Ok(T::parse_from_env_var(var_name, default)?.into())
                }

                fn parse_from_env_vars(vars: &EnvVars, var_name: impl AsRef<str>, default: Option<&str>) -> Result<Self, EnvStructError> {
                    Ok(T::parse_from_env_vars(vars, var_name, default)?.into())
                }

                fn collect_from_env_vars(vars: &EnvVars, var_name: impl AsRef<str>, default: Option<&str>, sink: &mut IssueSink) -> Option<Self> {
                    T::collect_from_env_vars(vars, var_name, default, sink).map(Into::into)
                }

                fn get_env_entries(
                    prefix: impl AsRef<str>,
                    default: Option<&str>,
                ) -> Result<Vec<EnvEntry>, EnvStructError> {
                    T::get_env_entries(prefix, default)
                }

                fn env_var(prefix: &str, field: &str) -> Option<String> {
                    T::env_var(prefix, field)
                }
            }
        }
    };
}

implement_nested_t!(std::cell::Cell);
implement_nested_t!(std::cell::RefCell);
implement_nested_t!(std::rc::Rc);
implement_nested_t!(std::sync::Arc);
