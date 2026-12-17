/// A boxed error type that is `Send`, `Sync`, and `'static`.
pub type BoxError = Box<dyn std::error::Error + Send + Sync + 'static>;

/// Stands for the value of a `#[env(secret)]` variable wherever the value would be shown: an
/// issue, the usage table.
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
/// let Err(report) = Config::from_vars("", [("PIN", "hunter2")]) else {
///     panic!("`hunter2` does not parse as a number");
/// };
/// assert_eq!(report[0].code(), &Code::Invalid);
/// assert_eq!(report[0].value(), Some(SECRET_VALUE));
/// assert!(!report.to_string().contains("hunter2"));
/// ```
pub const SECRET_VALUE: &str = "<secret>";

/// The source a secret variable's issue carries instead of the parser's own error.
pub(crate) const SECRET_CAUSE: &str =
    "the parser's error is not shown: it may quote the secret value";
