#![cfg(feature = "serde_json")]

use crate::*;

/// Wrapper struct for deserializing JSON environment variables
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
///     limits: EnvJson<Limits>,
/// }
///
/// let config = Config::from_vars("", [("LIMITS", r#"{"rps": 10}"#)]).unwrap();
/// // the wrapper derefs to the deserialized value
/// assert_eq!(config.limits.rps, 10);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EnvJson<T: for<'a> serde::de::Deserialize<'a>>(T);

/// Implementation of the inherent accessors of EnvJson
impl<T: for<'a> serde::de::Deserialize<'a>> EnvJson<T> {
    /// The deserialized value, out of its wrapper.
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
    ///     limits: EnvJson<Limits>,
    /// }
    ///
    /// let config = Config::from_vars("", [("LIMITS", r#"{"rps": 10}"#)]).unwrap();
    /// let limits = config.limits.into_inner();
    /// assert_eq!(limits.rps, 10);
    /// ```
    pub fn into_inner(self) -> T {
        self.0
    }
}

/// Implementation of EnvParsePrimitive for EnvJson
impl<T: for<'a> serde::de::Deserialize<'a>> EnvParsePrimitive for EnvJson<T> {
    /// Parses a JSON string into an EnvJson instance
    ///
    /// # Arguments
    ///
    /// * `val` - A string slice that holds the JSON data
    ///
    /// # Returns
    ///
    /// * `Result<Self, BoxError>` - An instance of EnvJson or an error
    fn parse(val: &str) -> Result<Self, BoxError> {
        Ok(EnvJson(serde_json::from_str(val)?))
    }
}

/// Implementation of AsRef to get a reference to the inner value
impl<T: for<'a> serde::de::Deserialize<'a>> AsRef<T> for EnvJson<T> {
    /// Returns a reference to the inner value
    ///
    /// # Returns
    ///
    /// * `&T` - A reference to the inner value
    fn as_ref(&self) -> &T {
        &self.0
    }
}

/// Implementation of Deref to allow dereferencing to the inner value
impl<T: for<'a> serde::de::Deserialize<'a>> std::ops::Deref for EnvJson<T> {
    type Target = T;
    /// Dereferences to the inner value
    ///
    /// # Returns
    ///
    /// * `&Self::Target` - A reference to the inner value
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// Implementation of DerefMut to allow mutable dereferencing to the inner value
impl<T: for<'a> serde::de::Deserialize<'a>> std::ops::DerefMut for EnvJson<T> {
    /// Mutably dereferences to the inner value
    ///
    /// # Returns
    ///
    /// * `&mut Self::Target` - A mutable reference to the inner value
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
