#![cfg(feature = "serde_json")]

use crate::*;

/// A wrapper struct that provides JSON parsing functionality for a given type `T`.
///
/// `T` must implement the `serde::de::Deserialize` trait.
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
/// let config = Config::from_vars([("LIMITS", r#"{"rps": 10}"#)]).unwrap();
/// assert_eq!(config.limits.rps, 10);
/// ```
pub struct WithJson<T: for<'a> serde::de::Deserialize<'a>>(T);

impl<T: for<'a> serde::de::Deserialize<'a>> WithJson<T> {
    /// Parses a JSON string into an instance of `T`.
    ///
    /// # Arguments
    ///
    /// * `val` - A string slice that holds the JSON data.
    ///
    /// # Returns
    ///
    /// * `Ok(T)` if parsing is successful.
    /// * `Err(BoxError)` if parsing fails.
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

    /// Parses a JSON string from an environment variable into an instance of `T`.
    ///
    /// # Arguments
    ///
    /// * `var_name` - The name of the environment variable.
    /// * `default` - An optional default value to use if the environment variable is not set.
    ///
    /// # Returns
    ///
    /// * `Ok(T)` if parsing is successful.
    /// * `Err(EnvStructError)` if parsing fails or the environment variable is not set.
    ///
    /// # Examples
    ///
    /// ```
    /// use envstruct::prelude::*;
    ///
    /// // the variable is set nowhere, so its default is taken
    /// let ports =
    ///     WithJson::<Vec<u16>>::parse_from_env_var("ENVSTRUCT_DOCTEST_UNSET_PORTS", Some("[80]"))
    ///         .unwrap();
    /// assert_eq!(ports, vec![80]);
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

    /// Parses a JSON string from a variable of `vars` into an instance of `T`.
    ///
    /// # Arguments
    ///
    /// * `vars` - The variables to read from.
    /// * `var_name` - The name of the environment variable.
    /// * `default` - An optional default value to use if the environment variable is not set.
    ///
    /// # Returns
    ///
    /// * `Ok(T)` if parsing is successful.
    /// * `Err(EnvStructError)` if parsing fails or the environment variable is not set.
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
    /// let err = WithJson::<Vec<u16>>::parse_from_env_vars(&vars, "MISSING", None).unwrap_err();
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

    /// Retrieves environment variable entries for documentation purposes.
    ///
    /// # Arguments
    ///
    /// * `prefix` - A prefix to use for the environment variable names.
    /// * `default` - An optional default value to use if the environment variable is not set.
    ///
    /// # Returns
    ///
    /// * `Ok(Vec<EnvEntry>)` containing the environment variable entries.
    /// * `Err(EnvStructError)` if an error occurs.
    ///
    /// # Examples
    ///
    /// ```
    /// use envstruct::prelude::*;
    ///
    /// let entries = WithJson::<Vec<u16>>::get_env_entries("APP_PORTS", Some("[]")).unwrap();
    /// assert_eq!(entries.len(), 1);
    /// assert_eq!(entries[0].name, "APP_PORTS");
    /// assert_eq!(entries[0].default.as_deref(), Some("[]"));
    /// assert_eq!(
    ///     entries[0].typ,
    ///     "envstruct::with_json::WithJson<alloc::vec::Vec<u16>>"
    /// );
    /// ```
    pub fn get_env_entries(
        prefix: impl AsRef<str>,
        default: Option<&str>,
    ) -> Result<Vec<EnvEntry>, EnvStructError> {
        Ok(vec![EnvEntry {
            name: prefix.as_ref().to_string(),
            typ: std::any::type_name::<Self>().to_string(),
            default: default.map(|v| v.to_string()),
        }])
    }
}
