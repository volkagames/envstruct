#![cfg(feature = "serde_json")]

use crate::*;

/// Reads a field from a JSON value: `#[env(with = WithJson::<T>)]`, for any `T` that implements
/// `serde::de::Deserialize`.
///
/// # Examples
///
/// ```
/// use envstruct::prelude::*;
///
/// #[derive(serde::Deserialize)]
/// struct Limits {
///     rps: u32,
/// }
///
/// #[derive(EnvStruct)]
/// struct Config {
///     // unlike `EnvJson`, the field keeps the user's own type: a plain `Limits`
///     #[env(with = WithJson::<Limits>)]
///     limits: Limits,
/// }
///
/// let config = Config::from_vars("", [("LIMITS", r#"{"rps": 10}"#)]).unwrap();
/// assert_eq!(config.limits.rps, 10);
/// ```
pub struct WithJson<T: for<'a> serde::de::Deserialize<'a>>(T);

impl<T: for<'a> serde::de::Deserialize<'a>> WithJson<T> {
    /// Parses a JSON string into an instance of `T`.
    ///
    /// # Errors
    ///
    /// The JSON error when the text is not a `T`.
    ///
    /// # Examples
    ///
    /// ```
    /// use envstruct::prelude::*;
    ///
    /// let ports = WithJson::<Vec<u16>>::parse("[80, 443]").unwrap();
    /// assert_eq!(ports, vec![80, 443]);
    /// // a bare `80` is not JSON
    /// assert!(WithJson::<Vec<u16>>::parse("80").is_err());
    /// ```
    pub fn parse(val: &str) -> Result<T, BoxError> {
        Ok(serde_json::from_str(val)?)
    }

    /// Reads the variable `var_name` of `vars` as JSON, as [`read_var`] reads a variable.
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
    /// let vars = EnvVars::from([("PORTS", "[80, 443]")]);
    /// let ports = WithJson::<Vec<u16>>::parse_from_env_vars(&vars, "PORTS", None).unwrap();
    /// assert_eq!(ports, vec![80, 443]);
    ///
    /// let issue = WithJson::<Vec<u16>>::parse_from_env_vars(&vars, "MISSING", None).unwrap_err();
    /// assert_eq!(issue.code(), &Code::Missing);
    /// ```
    pub fn parse_from_env_vars(
        vars: &EnvVars,
        var_name: impl AsRef<str>,
        default: Option<&str>,
    ) -> Result<T, Issue> {
        read_var(vars, var_name.as_ref(), default, Self::parse)
    }

    /// The one variable the field reads under `prefix`, for the usage table.
    ///
    /// # Examples
    ///
    /// ```
    /// use envstruct::prelude::*;
    ///
    /// let entries = WithJson::<Vec<u16>>::get_env_entries("APP_PORTS", Some("[]"));
    /// assert_eq!(entries.len(), 1);
    /// assert_eq!(entries[0].name, "APP_PORTS");
    /// assert_eq!(entries[0].default.as_deref(), Some("[]"));
    /// ```
    pub fn get_env_entries(prefix: impl AsRef<str>, default: Option<&str>) -> Vec<EnvEntry> {
        vec![EnvEntry {
            name: prefix.as_ref().to_string(),
            typ: std::any::type_name::<Self>().to_string(),
            default: default.map(|v| v.to_string()),
        }]
    }
}
