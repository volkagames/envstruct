use crate::*;

/// Reads a field of any type that implements `std::str::FromStr`: `#[env(from_str)]`, or
/// `#[env(with = WithFromStr::<T>)]`.
///
/// An application cannot implement the crate's traits for a foreign type (the orphan rule), so
/// without this wrapper every `FromStr` type the crate does not list itself needs a parser of its
/// own. The value is trimmed before it parses, as the crate's own primitives trim. The usage table
/// names the field's type, not the wrapper.
///
/// # Examples
///
/// ```
/// use envstruct::prelude::*;
///
/// #[derive(EnvStruct)]
/// struct Config {
///     // `SocketAddr` parses itself through its `FromStr`
///     #[env(from_str)]
///     addr: std::net::SocketAddr,
/// }
///
/// let config = Config::from_vars([("ADDR", "127.0.0.1:8080")]).unwrap();
/// assert_eq!(config.addr.port(), 8080);
/// ```
pub struct WithFromStr<T>(std::marker::PhantomData<T>);

impl<T> WithFromStr<T>
where
    T: std::str::FromStr,
    T::Err: Into<BoxError>,
{
    /// Parses a string into an instance of `T`, spaces trimmed.
    ///
    /// # Examples
    ///
    /// ```
    /// use envstruct::prelude::*;
    ///
    /// let addr = WithFromStr::<std::net::SocketAddr>::parse(" 127.0.0.1:8080 ").unwrap();
    /// assert_eq!(addr.port(), 8080);
    /// // a `SocketAddr` error arrives as the parser's own error
    /// assert!(WithFromStr::<std::net::SocketAddr>::parse("nowhere").is_err());
    /// ```
    pub fn parse(val: &str) -> Result<T, BoxError> {
        val.trim().parse::<T>().map_err(Into::into)
    }

    /// Parses a variable of the process environment into an instance of `T`.
    ///
    /// # Examples
    ///
    /// ```
    /// use envstruct::prelude::*;
    ///
    /// // the variable is set nowhere, so its default is taken
    /// let addr = WithFromStr::<std::net::SocketAddr>::parse_from_env_var(
    ///     "ENVSTRUCT_DOCTEST_UNSET_ADDR",
    ///     Some("0.0.0.0:80"),
    /// )
    /// .unwrap();
    /// assert_eq!(addr.port(), 80);
    /// ```
    pub fn parse_from_env_var(
        var_name: impl AsRef<str>,
        default: Option<&str>,
    ) -> Result<T, EnvStructError>
    where
        Self: Sized,
    {
        Self::parse_from_env_vars(&EnvVars::process(), var_name, default)
    }

    /// Parses a variable of `vars` into an instance of `T`.
    ///
    /// # Examples
    ///
    /// ```
    /// use envstruct::prelude::*;
    ///
    /// let vars = EnvVars::from([("ADDR", "127.0.0.1:8080")]);
    /// let addr =
    ///     WithFromStr::<std::net::SocketAddr>::parse_from_env_vars(&vars, "ADDR", None).unwrap();
    /// assert_eq!(addr.ip().to_string(), "127.0.0.1");
    ///
    /// let err =
    ///     WithFromStr::<std::net::SocketAddr>::parse_from_env_vars(&vars, "MISSING", None)
    ///         .unwrap_err();
    /// assert!(matches!(err, EnvStructError::MissingEnvVar(_)));
    /// ```
    pub fn parse_from_env_vars(
        vars: &EnvVars,
        var_name: impl AsRef<str>,
        default: Option<&str>,
    ) -> Result<T, EnvStructError>
    where
        Self: Sized,
    {
        let var_name = var_name.as_ref();
        parse_var(var_name, vars.var(var_name), default, Self::parse)
    }

    /// Retrieves environment variable entries for documentation purposes. The type each entry
    /// names is the field's own type, not the wrapper.
    ///
    /// # Examples
    ///
    /// ```
    /// use envstruct::prelude::*;
    ///
    /// let entries = WithFromStr::<std::net::SocketAddr>::get_env_entries("APP_ADDR", None).unwrap();
    /// assert_eq!(entries.len(), 1);
    /// assert_eq!(entries[0].name, "APP_ADDR");
    /// // the usage table shows `SocketAddr`, not `WithFromStr`
    /// assert!(entries[0].typ.ends_with("SocketAddr"), "{}", entries[0].typ);
    /// ```
    pub fn get_env_entries(
        prefix: impl AsRef<str>,
        default: Option<&str>,
    ) -> Result<Vec<EnvEntry>, EnvStructError> {
        Ok(vec![EnvEntry {
            name: prefix.as_ref().to_string(),
            typ: std::any::type_name::<T>().to_string(),
            default: default.map(|v| v.to_string()),
        }])
    }
}
