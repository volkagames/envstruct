use thiserror::Error;

/// A boxed error type that is `Send`, `Sync`, and `'static`.
pub type BoxError = Box<dyn std::error::Error + Send + Sync + 'static>;

const CAPTION: &str = "Configuration from environment variables failed";

/// Represents errors that can occur while processing environment variables.
///
/// # Examples
///
/// ```
/// use envstruct::prelude::*;
///
/// #[derive(EnvStruct, Debug)]
/// struct Config {
///     port: u16,
/// }
///
/// let err = Config::with_prefix_from_vars("APP", [("APP_PORT", "http")]).unwrap_err();
/// match &err {
///     // the failed variable is named with its value and the parser's reason
///     EnvStructError::ParseEnvError { var_name, var_value, .. } => {
///         assert_eq!(var_name, "APP_PORT");
///         assert_eq!(var_value, "http");
///     }
///     _ => panic!("a bad value is reported as a parse error"),
/// }
/// assert_eq!(
///     err.to_string(),
///     "Configuration from environment variables failed. `APP_PORT` unable to parse value `http`, invalid digit found in string"
/// );
/// ```
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum EnvStructError {
    /// Error that occurs when an environment variable cannot be parsed.
    ///
    /// `var_name` is the name of the environment variable.
    /// `var_value` is the value of the environment variable.
    /// `source` is the underlying error that caused this error.
    #[error("{CAPTION}. `{var_name}` unable to parse value `{var_value}`, {source}")]
    ParseEnvError {
        var_name: String,
        var_value: String,
        #[source]
        source: BoxError,
    },

    /// Error that occurs when a default value cannot be parsed.
    ///
    /// `var_name` is the name of the environment variable.
    /// `var_value` is the default value of the environment variable.
    /// `source` is the underlying error that caused this error.
    #[error("{CAPTION}. `{var_name}` unable to parse default value `{var_value}`, {source}")]
    ParseDefaultError {
        var_name: String,
        var_value: String,
        #[source]
        source: BoxError,
    },

    /// Error that occurs when an expected environment variable is missing.
    ///
    /// The string is the name of the missing environment variable.
    #[error("{CAPTION}. Environment variable `{0}` is not present")]
    MissingEnvVar(String),

    /// Error that occurs when an environment variable key has an invalid format.
    ///
    /// The string is the invalid key.
    #[error("{CAPTION}. Invalid key format `{0}`")]
    InvalidKeyFormat(String),

    /// Error that occurs when the value of an environment variable is not valid unicode.
    ///
    /// The string is the name of the variable; its value is not shown, since it cannot be
    /// printed as text.
    #[error("{CAPTION}. Environment variable `{0}` is not valid unicode")]
    InvalidVarFormat(String),

    /// Two variables of a map give the same key, as `APP_PORTS_1` and `APP_PORTS_01` do for a
    /// number key: one of the values would be lost.
    ///
    /// `var_name` is the later variable in name order, `first` the earlier one.
    #[error("{CAPTION}. `{var_name}` gives the same key as `{first}`")]
    DuplicateKey { var_name: String, first: String },
}

/// Stands for the value of a `#[env(secret)]` variable wherever the value would be shown: an
/// error, an issue, the usage table.
///
/// # Examples
///
/// ```
/// use envstruct::prelude::*;
///
/// #[derive(EnvStruct)]
/// struct Config {
///     #[env(secret)]
///     pin: u32,
/// }
///
/// let err = match Config::from_vars([("PIN", "hunter2")]) {
///     Err(err) => err,
///     Ok(_) => panic!("`hunter2` does not parse as a number"),
/// };
/// match &err {
///     // the value is hidden, its name shown
///     EnvStructError::ParseEnvError { var_value, .. } => assert_eq!(var_value, SECRET_VALUE),
///     // the enum is `#[non_exhaustive]`: a match needs a `_` arm
///     _ => panic!(),
/// }
/// assert!(!err.to_string().contains("hunter2"));
/// ```
pub const SECRET_VALUE: &str = "<secret>";

impl EnvStructError {
    /// The same error with the value of a `#[env(secret)]` variable hidden: the value, or the
    /// default, becomes [`SECRET_VALUE`] and the parser's error, which may quote it, is replaced.
    /// Called by the derive.
    #[doc(hidden)]
    #[must_use]
    pub fn into_secret(self) -> Self {
        match self {
            EnvStructError::ParseEnvError { var_name, .. } => EnvStructError::ParseEnvError {
                var_name,
                var_value: SECRET_VALUE.to_owned(),
                source: SECRET_CAUSE.into(),
            },
            EnvStructError::ParseDefaultError { var_name, .. } => {
                EnvStructError::ParseDefaultError {
                    var_name,
                    var_value: SECRET_VALUE.to_owned(),
                    source: SECRET_CAUSE.into(),
                }
            }
            other => other,
        }
    }
}

/// The cause a secret variable's parse error carries instead of the parser's own.
pub(crate) const SECRET_CAUSE: &str =
    "the parser's error is not shown: it may quote the secret value";
