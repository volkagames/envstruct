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
/// let config = Config::from_vars("", [("ADDR", "127.0.0.1:8080")]).unwrap();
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
    /// # Errors
    ///
    /// The error of `T`'s own `FromStr`.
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

    /// Reads the variable `var_name` of `vars` into an instance of `T`, as [`read_var`] reads a
    /// variable.
    ///
    /// # Errors
    ///
    /// The issue of the variable: [`Code::Missing`], [`Code::Invalid`], [`Code::InvalidDefault`]
    /// or [`Code::NotUnicode`].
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
    /// let issue =
    ///     WithFromStr::<std::net::SocketAddr>::parse_from_env_vars(&vars, "MISSING", None)
    ///         .unwrap_err();
    /// assert_eq!(issue.code(), &Code::Missing);
    /// ```
    pub fn parse_from_env_vars(
        vars: &EnvVars,
        var_name: impl AsRef<str>,
        default: Option<&str>,
    ) -> Result<T, Issue> {
        read_var(vars, var_name.as_ref(), default, Self::parse)
    }

    /// The one variable the field reads under `prefix`, for the usage table. The type it names is
    /// the field's own type, not the wrapper.
    ///
    /// # Examples
    ///
    /// ```
    /// use envstruct::prelude::*;
    ///
    /// let entries = WithFromStr::<std::net::SocketAddr>::get_env_entries("APP_ADDR", None);
    /// assert_eq!(entries.len(), 1);
    /// assert_eq!(entries[0].name, "APP_ADDR");
    /// // the usage table shows `SocketAddr`, not `WithFromStr`
    /// assert!(entries[0].typ.ends_with("SocketAddr"), "{}", entries[0].typ);
    /// ```
    pub fn get_env_entries(prefix: impl AsRef<str>, default: Option<&str>) -> Vec<EnvEntry> {
        vec![EnvEntry {
            name: prefix.as_ref().to_string(),
            typ: std::any::type_name::<T>().to_string(),
            default: default.map(|v| v.to_string()),
        }]
    }
}
