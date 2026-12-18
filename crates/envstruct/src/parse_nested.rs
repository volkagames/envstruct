use crate::*;
use pastey::paste;

/// A type read from several variables under a prefix: what the derive implements for a struct,
/// and the library for [`EnvMap`], `Option<T>` and `Cell`, `RefCell`, `Rc`, `Arc` of such a type.
///
/// Each field reads its own name under the prefix, and a nested struct adds its field's name:
/// `db` under `"APP"` reads `APP_DB_DSN` for its field `dsn`, and `APP_DSN` with
/// `#[env(flatten)]`. The attributes change the name a field reads, or read none. An
/// `Option<T>` of a nested type is `None` while none of its variables is set.
///
/// A type of one's own is read through [`EnvParsePrimitive`], from one variable, or through
/// `#[env(with = …)]`. Implementing this trait by hand is not supported: its parse methods are
/// hidden plumbing of the derive.
///
/// # Examples
///
/// ```
/// use envstruct::prelude::*;
///
/// #[derive(EnvStruct)]
/// struct Config {
///     #[env(name = "listen")] // APP_LISTEN, not APP_PORT
///     port: u16,
///     primary: Db, // APP_PRIMARY_DSN
///     #[env(flatten)] // APP_DSN
///     replica: Db,
///     #[env(skip)] // reads nothing, takes `Default::default()`
///     cache: Vec<String>,
/// }
///
/// #[derive(EnvStruct)]
/// struct Db {
///     dsn: String,
/// }
///
/// let config = Config::from_vars("APP", [
///     ("APP_LISTEN", "8080"),
///     ("APP_PORT", "1"),
///     ("APP_PRIMARY_DSN", "postgres://primary"),
///     ("APP_DSN", "postgres://replica"),
///     ("APP_CACHE", "x"),
/// ])
/// .unwrap();
/// assert_eq!(config.port, 8080);
/// assert_eq!(config.primary.dsn, "postgres://primary");
/// assert_eq!(config.replica.dsn, "postgres://replica");
/// assert!(config.cache.is_empty());
/// ```
pub trait EnvParseNested {
    /// Parses the variables of `vars` under `var_name`, recording every issue in `sink` and going
    /// on instead of stopping at the first. The `sink` serves this one parse. Called by the
    /// derive.
    ///
    /// The value is `None` when it cannot be built. A derived struct may be built while its
    /// `refine` records an error, or a section switched off records one that is never softened;
    /// `EnvStruct::parse` decides by the errors recorded, not by this value.
    #[doc(hidden)]
    fn collect_from_env_vars(
        vars: &EnvVars,
        var_name: impl AsRef<str>,
        default: Option<&str>,
        sink: &mut IssueSink,
    ) -> Option<Self>
    where
        Self: Sized;

    /// Every variable the type reads under `prefix`, a map's `PREFIX_*` pattern included, in the
    /// order of the fields: the usage table and the unknown-variable check are built from it.
    ///
    /// # Examples
    ///
    /// ```
    /// use envstruct::prelude::*;
    ///
    /// #[derive(EnvStruct)]
    /// struct Config {
    ///     port: u16,
    ///     labels: EnvMap<String, String>,
    /// }
    ///
    /// let names: Vec<String> = Config::get_env_entries("APP", None)
    ///     .into_iter()
    ///     .map(|entry| entry.name)
    ///     .collect();
    /// assert_eq!(names, ["APP_PORT", "APP_LABELS_*"]);
    /// ```
    fn get_env_entries(prefix: impl AsRef<str>, default: Option<&str>) -> Vec<EnvEntry>;

    /// The full name of the variable the field `field` reads when the type is read under `prefix`,
    /// as the parse builds it (`name` and `flatten` included); for a field holding a nested struct
    /// or a map, the prefix its variables are read under. A dotted path names a field of a nested
    /// struct: `"ftps.port"`. `None` when the type has no such field. Called through
    /// `RefineCtx::var`.
    #[doc(hidden)]
    fn env_var(prefix: &str, field: &str) -> Option<String> {
        let _ = (prefix, field);
        None
    }

    /// Whether the variables at `field`, a dotted path as `env_var` takes it, are secret: the
    /// field is marked `#[env(secret)]` or is a `Secret<T>`, or lies inside one. `None` asks
    /// about the type's own value. Called through `RefineCtx::reject`.
    #[doc(hidden)]
    fn secret_at(field: Option<&str>) -> bool {
        let _ = field;
        false
    }
}

/// `None` while none of the variables `T` reads is set; once one is, `T` is read whole and each
/// of its issues reported. A `missing` issue the present section records gets the message naming
/// the first set variable in name order: the reason the section is required.
impl<T: EnvParseNested> EnvParseNested for Option<T> {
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
        // the entries of the section cover the sections below it too, so the set variable named
        // may sit inside one of those; a map's pattern names the actual variable under it
        let entries = T::get_env_entries(var_name, default);
        let set = entries
            .iter()
            .filter_map(|entry| vars.first_read_by(&entry.name))
            .min();
        let Some(set) = set else {
            return Some(None);
        };
        let mark = sink.mark();
        let value = T::collect_from_env_vars(vars, var_name, default, sink);
        let message = format!("required because `{set}` is set");
        sink.explain_missing(mark, &message);
        value.map(Some)
    }

    fn get_env_entries(prefix: impl AsRef<str>, default: Option<&str>) -> Vec<EnvEntry> {
        // while the field is an `Option`, none of its variables is required: unset, the field
        // is simply `None`
        let mut entries = T::get_env_entries(prefix, default);
        for entry in entries.iter_mut() {
            entry.required = false;
        }
        entries
    }

    fn env_var(prefix: &str, field: &str) -> Option<String> {
        T::env_var(prefix, field)
    }

    fn secret_at(field: Option<&str>) -> bool {
        T::secret_at(field)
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
/// ```
/// use envstruct::prelude::*;
///
/// // both sides are uppercased and meet at a `_`
/// assert_eq!(concat_env_name("APP", "port"), "APP_PORT");
/// // an empty side leaves no `_` behind
/// assert_eq!(concat_env_name("", "port"), "PORT");
/// ```
pub fn concat_env_name(lhs: impl AsRef<str>, rhs: impl AsRef<str>) -> String {
    let (lhs, rhs) = (lhs.as_ref().to_uppercase(), rhs.as_ref().to_uppercase());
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
                fn collect_from_env_vars(
                    vars: &EnvVars,
                    var_name: impl AsRef<str>,
                    default: Option<&str>,
                    sink: &mut IssueSink,
                ) -> Option<Self> {
                    T::collect_from_env_vars(vars, var_name, default, sink).map(Into::into)
                }

                fn get_env_entries(
                    prefix: impl AsRef<str>,
                    default: Option<&str>,
                ) -> Vec<EnvEntry> {
                    T::get_env_entries(prefix, default)
                }

                fn env_var(prefix: &str, field: &str) -> Option<String> {
                    T::env_var(prefix, field)
                }

                fn secret_at(field: Option<&str>) -> bool {
                    T::secret_at(field)
                }
            }
        }
    };
}

implement_nested_t!(std::cell::Cell);
implement_nested_t!(std::cell::RefCell);
implement_nested_t!(std::rc::Rc);
implement_nested_t!(std::sync::Arc);
