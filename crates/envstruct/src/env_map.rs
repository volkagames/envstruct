use crate::*;
use std::{collections::HashMap, str::FromStr};

/// A wrapper around `HashMap` to provide environment variable parsing functionality.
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

/// One entry as `read_entries` builds it: the variable it came from beside its parsed key and
/// value, or the error that stopped it. The name is kept because a key two variables give is
/// reported by both of their names.
type ReadEntry<K, V> = (String, Result<(K, V), EnvStructError>);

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
    ) -> Vec<Result<(K, V), EnvStructError>> {
        // keys start after a `_` separator, so `TEST_MAPPING` is not a key of `TEST_MAP`;
        // a map at the root (empty prefix) takes every variable
        let prefix = if var_name.is_empty() {
            String::new()
        } else {
            format!("{var_name}_")
        };
        // `vars()` panics on any non-UTF-8 name in the process, even one outside the prefix
        let mut names: Vec<_> = vars
            .vars_os()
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
                        (name.clone(), Err(EnvStructError::InvalidKeyFormat(name)))
                    }),
            })
            .collect();
        names.sort_by(|(a, _), (b, _)| a.cmp(b));
        // the variable kept beside its entry, since a key two variables give is reported by both
        // of their names
        let mut entries: Vec<ReadEntry<K, V>> = names
            .into_iter()
            .map(|(name, entry)| match entry {
                Ok((var_name, key)) => (name, Self::parse_entry(vars, &var_name, key, default)),
                Err(err) => (name, Err(err)),
            })
            .collect();
        mark_duplicate_keys(&mut entries);
        entries.into_iter().map(|(_, entry)| entry).collect()
    }

    /// One entry of the map: its key and its value, both read from the variable `var_name`.
    fn parse_entry(
        vars: &EnvVars,
        var_name: &str,
        key: String,
        default: Option<&str>,
    ) -> Result<(K, V), EnvStructError> {
        let key =
            K::from_str(&key).map_err(|_| EnvStructError::InvalidKeyFormat(var_name.to_owned()))?;
        let value = V::parse_from_env_vars(vars, var_name, default)?;
        Ok((key, value))
    }
}

/// Makes every entry whose key an earlier entry already gives an
/// [`EnvStructError::DuplicateKey`] naming both variables: the map would keep one value and lose
/// the other. `entries` are in name order, so the earlier variable found is the earliest one.
///
/// `K` has nothing but `Eq` to compare by, so each key is met with the keys before it: the
/// variables under one prefix are a handful, not thousands.
fn mark_duplicate_keys<K, V>(entries: &mut [ReadEntry<K, V>])
where
    K: std::cmp::Eq,
{
    let duplicates: Vec<Option<EnvStructError>> = entries
        .iter()
        .enumerate()
        .map(|(index, (name, entry))| {
            let Ok((key, _value)) = entry else {
                return None;
            };
            let first = entries
                .iter()
                .take(index)
                .find_map(|(earlier_name, earlier_entry)| {
                    let Ok((earlier_key, _value)) = earlier_entry else {
                        return None;
                    };
                    (earlier_key == key).then(|| earlier_name.clone())
                });
            first.map(|first| EnvStructError::DuplicateKey {
                var_name: name.clone(),
                first,
            })
        })
        .collect();
    // the replacements are computed first, so a third variable naming the same key still names
    // the earliest one
    for ((_, entry), duplicate) in entries.iter_mut().zip(duplicates) {
        if let Some(err) = duplicate {
            *entry = Err(err);
        }
    }
}

impl<K, V> EnvParseNested for EnvMap<K, V>
where
    K: FromStr + std::hash::Hash + std::cmp::Eq,
    V: EnvParsePrimitive,
{
    /// Parses the environment variables into an `EnvMap`.
    ///
    /// # Arguments
    ///
    /// * `var_name` - The prefix of the environment variables to parse.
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
        Self: Sized,
    {
        Self::parse_from_env_vars(&EnvVars::process(), var_name, default)
    }

    /// Parses the variables of `vars` into an `EnvMap`.
    ///
    /// # Arguments
    ///
    /// * `vars` - The variables to read from.
    /// * `var_name` - The prefix of the environment variables to parse.
    /// * `default` - An optional default value.
    ///
    /// # Errors
    ///
    /// Returns an `EnvStructError` if parsing fails.
    fn parse_from_env_vars(
        vars: &EnvVars,
        var_name: impl AsRef<str>,
        default: Option<&str>,
    ) -> Result<Self, EnvStructError>
    where
        Self: Sized,
    {
        Self::read_entries(vars, var_name.as_ref(), default)
            .into_iter()
            .collect::<Result<HashMap<_, _>, _>>()
            .map(Self)
    }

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

    /// Gets the environment entries for the `EnvMap`.
    ///
    /// # Arguments
    ///
    /// * `prefix` - The prefix for the environment entries.
    /// * `default` - An optional default value.
    ///
    /// # Returns
    ///
    /// A vector of `EnvEntry` objects.
    ///
    /// # Errors
    ///
    /// Returns an `EnvStructError` if retrieval fails.
    fn get_env_entries(
        prefix: impl AsRef<str>,
        default: Option<&str>,
    ) -> Result<Vec<EnvEntry>, EnvStructError> {
        // the pattern names what the parse reads: a map at the root takes every variable
        let prefix = prefix.as_ref();
        let name = if prefix.is_empty() {
            "*".to_owned()
        } else {
            format!("{prefix}_*")
        };
        Ok(vec![EnvEntry {
            name,
            typ: std::any::type_name::<Self>().to_string(),
            default: default.map(|v| v.to_string()),
        }])
    }
}
