use crate::*;
use std::{collections::HashMap, str::FromStr};

/// A wrapper around `HashMap` to provide environment variable parsing functionality.
///
/// # Examples
///
/// A field of this type gathers every variable under its name into a map, the last part of
/// each name being the key:
///
/// ```
/// use envstruct::prelude::*;
///
/// #[derive(EnvStruct)]
/// struct Config {
///     ports: EnvMap<String, u16>,
/// }
///
/// let config = Config::from_vars("APP", [("APP_PORTS_HTTP", "80"), ("APP_PORTS_HTTPS", "443")])
///     .unwrap();
/// assert_eq!(config.ports.len(), 2);
/// // the key is the part of the name after `APP_PORTS_`
/// assert_eq!(config.ports["HTTP"], 80);
/// assert_eq!(config.ports["HTTPS"], 443);
/// ```
///
/// A key given twice:
///
/// ```
/// use envstruct::prelude::*;
///
/// #[derive(EnvStruct, Debug)]
/// struct Config {
///     ports: EnvMap<u16, String>,
/// }
///
/// // `1` and `01` both parse to the key `1`
/// let report = Config::from_vars("APP", [("APP_PORTS_1", "a"), ("APP_PORTS_01", "b")])
///     .unwrap_err();
/// // in name order, `APP_PORTS_01` comes first: the later one is reported
/// assert_eq!(report[0].var(), "APP_PORTS_1");
/// assert_eq!(
///     report[0].code(),
///     &Code::DuplicateKey {
///         first: "APP_PORTS_01".to_owned()
///     }
/// );
/// ```
#[derive(Debug, Clone)]
pub struct EnvMap<K, V>(pub HashMap<K, V>);

/// An empty map, so that an `EnvMap` field can sit in a struct with a `#[env(gate)]`.
impl<K, V> Default for EnvMap<K, V> {
    fn default() -> Self {
        Self(HashMap::new())
    }
}

impl<K, V> AsRef<HashMap<K, V>> for EnvMap<K, V> {
    /// Returns a reference to the underlying `HashMap`.
    fn as_ref(&self) -> &HashMap<K, V> {
        &self.0
    }
}

impl<K, V> std::ops::Deref for EnvMap<K, V> {
    type Target = HashMap<K, V>;
    /// Dereferences to the underlying `HashMap`.
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<K, V> std::ops::DerefMut for EnvMap<K, V> {
    /// Dereferences to the underlying mutable `HashMap`.
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// One variable of the map as `read_entries` reads it: its name, kept because a key two variables
/// give is reported by both of their names, and its parsed key with its value, or the error that
/// stopped the key. The value is read apart from the key, so a key given twice is found even when
/// one of the two values does not parse.
struct ReadEntry<K, V> {
    name: String,
    parsed: Result<(K, Result<V, Issue>), Issue>,
}

impl<K, V> EnvMap<K, V>
where
    K: FromStr + std::hash::Hash + std::cmp::Eq,
    V: EnvParsePrimitive,
{
    /// Every entry of the map read under `var_name`, parsed, in the order of the variables'
    /// names, so that the first failure and the order of the issues do not hang on the order of
    /// the environment.
    fn read_entries(
        vars: &EnvVars,
        var_name: &str,
        default: Option<&str>,
    ) -> Vec<Result<(K, V), Issue>> {
        // keys start after a `_` separator, so `TEST_MAPPING` is not a key of `TEST_MAP`;
        // a map at the root (empty prefix) takes every variable
        let prefix = if var_name.is_empty() {
            String::new()
        } else {
            format!("{var_name}_")
        };
        // `vars()` panics on any non-UTF-8 name in the process, even one outside the prefix;
        // a variable whose value is empty after trimming counts as unset, so it is no entry
        let mut names: Vec<_> = vars
            .vars_os()
            .filter(|(_, value)| value_is_set(value))
            .filter_map(|(k, _)| match k.into_string() {
                Ok(k) => {
                    let key = k.strip_prefix(&prefix)?.trim_start_matches('_').to_string();
                    Some((k.clone(), Ok((k, key))))
                }
                Err(k) => k
                    .as_encoded_bytes()
                    .starts_with(prefix.as_bytes())
                    .then(|| {
                        let name = k.to_string_lossy().into_owned();
                        (name.clone(), Err(Issue::error(name, Code::InvalidKey)))
                    }),
            })
            .collect();
        names.sort_by(|(a, _), (b, _)| a.cmp(b));
        let entries: Vec<ReadEntry<K, V>> = names
            .into_iter()
            .map(|(name, entry)| {
                let parsed = match entry {
                    Ok((var_name, key)) => Self::parse_entry(vars, &var_name, key, default),
                    Err(err) => Err(err),
                };
                ReadEntry { name, parsed }
            })
            .collect();
        let duplicates = duplicate_keys(&entries);
        // a key given twice is reported in place of the later variable's value
        entries
            .into_iter()
            .zip(duplicates)
            .map(|(entry, duplicate)| match (entry.parsed, duplicate) {
                (Err(err), _) | (Ok(_), Some(err)) => Err(err),
                (Ok((key, value)), None) => value.map(|value| (key, value)),
            })
            .collect()
    }

    /// One entry of the map: its key, and the value of the variable `var_name`, read once the key
    /// parsed.
    fn parse_entry(
        vars: &EnvVars,
        var_name: &str,
        key: String,
        default: Option<&str>,
    ) -> Result<(K, Result<V, Issue>), Issue> {
        let key = K::from_str(&key).map_err(|_| Issue::error(var_name, Code::InvalidKey))?;
        let value = read_var(vars, var_name, default, V::parse);
        Ok((key, value))
    }
}

/// For each entry, the [`Code::DuplicateKey`] issue naming it and the earliest variable that
/// gives the same key, if one does: the map would keep one value and lose the other. `entries` are
/// in name order. A key is compared whether or not its value parsed.
///
/// `K` has nothing but `Eq` to compare by, so each key is met with the keys before it: the
/// variables under one prefix are a handful, not thousands.
fn duplicate_keys<K, V>(entries: &[ReadEntry<K, V>]) -> Vec<Option<Issue>>
where
    K: std::cmp::Eq,
{
    entries
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let Ok((key, _)) = &entry.parsed else {
                return None;
            };
            let first = entries.iter().take(index).find_map(|earlier| {
                let Ok((earlier_key, _)) = &earlier.parsed else {
                    return None;
                };
                (earlier_key == key).then(|| earlier.name.clone())
            });
            first.map(|first| Issue::error(entry.name.clone(), Code::DuplicateKey { first }))
        })
        .collect()
}

impl<K, V> EnvParseNested for EnvMap<K, V>
where
    K: FromStr + std::hash::Hash + std::cmp::Eq,
    V: EnvParsePrimitive,
{
    /// Parses every entry, recording each that fails: a map with three bad entries shows all
    /// three, not only the first.
    fn collect_from_env_vars(
        vars: &EnvVars,
        var_name: impl AsRef<str>,
        default: Option<&str>,
        sink: &mut IssueSink,
    ) -> Option<Self>
    where
        Self: Sized,
    {
        let mut map = HashMap::new();
        let mut failed = false;
        for entry in Self::read_entries(vars, var_name.as_ref(), default) {
            let entry = collected(entry, sink);
            match entry {
                Some((key, value)) => {
                    map.insert(key, value);
                }
                None => failed = true,
            }
        }
        (!failed).then_some(Self(map))
    }

    /// The map's `PREFIX_*` pattern: every variable under its prefix; at the root, every
    /// variable.
    fn get_env_entries(prefix: impl AsRef<str>, default: Option<&str>) -> Vec<EnvEntry> {
        // the pattern names what the parse reads: a map at the root takes every variable
        let prefix = prefix.as_ref();
        let name = if prefix.is_empty() {
            "*".to_owned()
        } else {
            format!("{prefix}_*")
        };
        // which variables exist is the operator's choice: a map never requires one
        let mut entry = EnvEntry::new(name, std::any::type_name::<Self>(), default);
        entry.required = false;
        vec![entry]
    }
}
