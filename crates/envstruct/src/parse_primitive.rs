use crate::*;
use pastey::paste;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

/// A type read from the text of one variable: implement [`parse`](EnvParsePrimitive::parse), the
/// rest is provided.
///
/// An unset variable, or one whose value is empty after trimming, takes the field's declared
/// default through `parse` too, and is [`Code::Missing`] without one. A value `parse` refuses is
/// [`Code::Invalid`], with the value and the parser's error as its source.
///
/// # Examples
///
/// ## A type of your own
///
/// ```
/// use envstruct::prelude::*;
///
/// struct Percent(u8);
///
/// impl EnvParsePrimitive for Percent {
///     fn parse(val: &str) -> Result<Self, BoxError> {
///         let n: u8 = val.trim().trim_end_matches('%').parse()?;
///         if n > 100 {
///             return Err("above 100".into());
///         }
///         Ok(Percent(n))
///     }
/// }
///
/// #[derive(EnvStruct)]
/// struct Config {
///     #[env(default = "50%")]
///     load: Percent,
/// }
///
/// // an unset variable takes the declared default through `parse` too
/// let config = Config::from_vars::<&str, &str>("", []).unwrap();
/// assert_eq!(config.load.0, 50);
///
/// // a value the parser refuses is an invalid value of the variable
/// let Err(report) = Config::from_vars("", [("LOAD", "120%")]) else {
///     panic!("120% is above 100");
/// };
/// assert_eq!(report[0].code(), &Code::Invalid);
/// assert_eq!(
///     report.to_string(),
///     "error: `LOAD`: value `120%` does not parse: above 100"
/// );
/// ```
///
/// ## Built-in formats
///
/// ```
/// use envstruct::prelude::*;
/// use std::collections::{BTreeMap, HashSet};
///
/// #[derive(EnvStruct)]
/// struct Config {
///     ports: Vec<u16>,
///     limits: BTreeMap<String, u32>,
///     tags: HashSet<String>,
///     debug: bool,
///     retries: Option<u8>,
/// }
///
/// let config = Config::from_vars("", [
///     ("PORTS", "80,443"),
///     ("LIMITS", "a=1;b=2"),
///     ("TAGS", "x,y"), // lists and sets split on `,`, maps on `;`
///     ("DEBUG", "true"),
/// ])
/// .unwrap();
/// assert_eq!(config.ports, vec![80, 443]);
/// assert_eq!(config.limits, BTreeMap::from([("a".into(), 1), ("b".into(), 2)]));
/// assert_eq!(config.tags, HashSet::from(["x".to_owned(), "y".to_owned()]));
/// assert!(config.debug);
/// // an unset `Option` field is `None`
/// assert_eq!(config.retries, None);
/// ```
///
/// ## An enum
///
/// The derive on an enum reads its value with its own `std::str::FromStr`.
///
/// ```
/// use envstruct::prelude::*;
///
/// #[derive(EnvStruct, Debug, PartialEq)]
/// enum Mode {
///     Local,
///     Remote,
/// }
///
/// impl std::str::FromStr for Mode {
///     type Err = String;
///
///     fn from_str(val: &str) -> Result<Self, Self::Err> {
///         match val {
///             "local" => Ok(Self::Local),
///             "remote" => Ok(Self::Remote),
///             other => Err(format!("unknown mode `{other}`")),
///         }
///     }
/// }
///
/// #[derive(EnvStruct)]
/// struct Config {
///     mode: Mode,
/// }
///
/// let config = Config::from_vars("", [("MODE", "remote")]).unwrap();
/// assert_eq!(config.mode, Mode::Remote);
/// ```
pub trait EnvParsePrimitive {
    /// Whether an error of [`parse`](Self::parse) may quote the text it refuses. A type whose
    /// errors only name the rule the text breaks sets it to `false`: inside a `Secret<Self>` its
    /// error is then kept as the issue's source, so the reader learns why the value was refused
    /// while the value stays hidden. `true` by default, which hides the error of a `Secret`.
    ///
    /// `false` is a promise the type keeps for every text, including a value that holds a
    /// secret: the library cannot check it. A `#[env(secret)]` field hides the error whatever the
    /// type says.
    ///
    /// # Examples
    ///
    /// ```
    /// use envstruct::prelude::*;
    ///
    /// struct HttpUrl(String);
    ///
    /// impl EnvParsePrimitive for HttpUrl {
    ///     const QUOTES_VALUE: bool = false;
    ///
    ///     fn parse(val: &str) -> Result<Self, BoxError> {
    ///         if !val.starts_with("https://") {
    ///             return Err("must start with https://".into());
    ///         }
    ///         Ok(Self(val.to_owned()))
    ///     }
    /// }
    ///
    /// #[derive(EnvStruct)]
    /// struct Hook {
    ///     url: Secret<HttpUrl>,
    /// }
    ///
    /// let Err(report) = Hook::from_vars("", [("URL", "http://user:hunter2@host")]) else {
    ///     panic!("an http URL parsed");
    /// };
    /// let text = report.to_string();
    /// assert!(text.contains("must start with https://"), "{text}");
    /// assert!(!text.contains("hunter2"), "{text}");
    /// ```
    const QUOTES_VALUE: bool = true;

    /// Parses the text of a variable, or a declared default, into the type.
    ///
    /// # Errors
    ///
    /// The reason the text is not a value of the type; it becomes the issue's source.
    fn parse(val: &str) -> Result<Self, BoxError>
    where
        Self: Sized;

    /// Reads the variable `var_name` of `vars`, recording an issue in `sink` instead of
    /// returning it. Called by the derive.
    #[doc(hidden)]
    fn collect_from_env_vars(
        vars: &EnvVars,
        var_name: impl AsRef<str>,
        default: Option<&str>,
        sink: &mut IssueSink,
    ) -> Option<Self>
    where
        Self: Sized,
    {
        let parsed = read_var(vars, var_name.as_ref(), default, Self::parse);
        collected(parsed, sink)
    }

    /// The one variable the type reads under `prefix`, for the usage table.
    ///
    /// # Examples
    ///
    /// ```
    /// use envstruct::prelude::*;
    ///
    /// let entries = <u16 as EnvParsePrimitive>::get_env_entries("APP_PORT", Some("80"));
    /// assert_eq!(entries.len(), 1);
    /// assert_eq!(entries[0].name, "APP_PORT");
    /// assert_eq!(entries[0].default.as_deref(), Some("80"));
    /// ```
    fn get_env_entries(prefix: impl AsRef<str>, default: Option<&str>) -> Vec<EnvEntry> {
        vec![EnvEntry::new(
            prefix.as_ref(),
            std::any::type_name::<Self>(),
            default,
        )]
    }

    /// A primitive has no fields: always `None`. See `EnvParseNested::env_var`.
    #[doc(hidden)]
    fn env_var(prefix: &str, field: &str) -> Option<String> {
        let _ = (prefix, field);
        None
    }

    /// Whether the value is secret: a `Secret<T>`, or a wrapper of one. See
    /// `EnvParseNested::secret_at`.
    #[doc(hidden)]
    fn secret_at(field: Option<&str>) -> bool {
        let _ = field;
        false
    }
}

/// The value of `parsed`, or `None` with its issue recorded in `sink` as an error: the field has no
/// value, so the parse fails, whatever severity the parser gave the issue. Called by the derive for
/// a field read `with` a parser of its own.
#[doc(hidden)]
pub fn collected<T>(parsed: Result<T, Issue>, sink: &mut IssueSink) -> Option<T> {
    match parsed {
        Ok(value) => Some(value),
        Err(issue) => {
            sink.push(issue.into_error());
            None
        }
    }
}

/// Reads `var_name` from `vars` and parses it with `parse`. A value empty after trimming counts as
/// unset: `default`, when given, is parsed instead ([`Code::InvalidDefault`] if it does not
/// parse), else [`Code::Missing`]. A value that is not unicode is [`Code::NotUnicode`]; one that
/// does not parse is [`Code::Invalid`] with the value and the parser's error as source.
///
/// An empty value counts as unset because compose files and Helm charts leave a variable empty
/// to mean unset. It is the reader a `#[env(with = …)]` parser builds on.
///
/// # Errors
///
/// The issue of the variable, as above.
///
/// # Examples
///
/// ```
/// use envstruct::prelude::*;
///
/// let vars = EnvVars::from([("APP_PORT", "http"), ("APP_HOST", " ")]);
/// let parse = |val: &str| -> Result<u16, BoxError> { Ok(val.trim().parse()?) };
///
/// let issue = read_var(&vars, "APP_PORT", None, parse).unwrap_err();
/// assert_eq!((issue.code(), issue.value()), (&Code::Invalid, Some("http")));
///
/// // a blank value is unset: the default is parsed instead, or the variable is missing
/// assert_eq!(read_var(&vars, "APP_HOST", Some("80"), parse).unwrap(), 80);
/// let issue = read_var(&vars, "APP_HOST", None, parse).unwrap_err();
/// assert_eq!(issue.code(), &Code::Missing);
/// ```
pub fn read_var<T>(
    vars: &EnvVars,
    var_name: &str,
    default: Option<&str>,
    parse: impl Fn(&str) -> Result<T, BoxError>,
) -> Result<T, Issue> {
    // `NotPresent` carries no data, so an empty value can become it unchanged: from here the
    // variable reads as unset, taking its default or reporting it missing
    let value = vars.var(var_name).and_then(|v| {
        if v.trim().is_empty() {
            Err(std::env::VarError::NotPresent)
        } else {
            Ok(v)
        }
    });
    match value {
        Ok(value) => parse(&value).map_err(|source| {
            Issue::error(var_name, Code::Invalid)
                .with_value(value)
                .with_source(source)
        }),
        Err(std::env::VarError::NotUnicode(_)) => Err(Issue::error(var_name, Code::NotUnicode)),
        Err(std::env::VarError::NotPresent) => match default {
            Some(default) => parse(default).map_err(|source| {
                Issue::error(var_name, Code::InvalidDefault)
                    .with_value(default)
                    .with_source(source)
            }),
            None => Err(Issue::error(var_name, Code::Missing)),
        },
    }
}

macro_rules! implement_primitive {
    ($x:ty) => {
        impl EnvParsePrimitive for $x {
            fn parse(val: &str) -> Result<Self, BoxError> {
                Ok(val.trim().parse::<$x>()?)
            }
        }
    };
}

impl EnvParsePrimitive for bool {
    fn parse(val: &str) -> Result<Self, BoxError> {
        // k8s and compose pass `1` and `TRUE`, so the words, the digits and any case are accepted
        const TRUE_WORDS: [&str; 4] = ["true", "1", "yes", "on"];
        const FALSE_WORDS: [&str; 4] = ["false", "0", "no", "off"];
        let word = val.trim();
        for accepted in TRUE_WORDS {
            if word.eq_ignore_ascii_case(accepted) {
                return Ok(true);
            }
        }
        for accepted in FALSE_WORDS {
            if word.eq_ignore_ascii_case(accepted) {
                return Ok(false);
            }
        }
        Err(format!(
            "`{}` is not a boolean: expected true/false, 1/0, yes/no or on/off",
            Shown(val)
        )
        .into())
    }
}

implement_primitive!(usize);
implement_primitive!(isize);
implement_primitive!(char);
implement_primitive!(u8);
implement_primitive!(u16);
implement_primitive!(u32);
implement_primitive!(u64);
implement_primitive!(u128);

implement_primitive!(i8);
implement_primitive!(i16);
implement_primitive!(i32);
implement_primitive!(i64);
implement_primitive!(i128);

implement_primitive!(f32);
implement_primitive!(f64);

implement_primitive!(std::path::PathBuf);

implement_primitive!(std::net::IpAddr);
implement_primitive!(std::net::Ipv4Addr);
implement_primitive!(std::net::Ipv6Addr);
implement_primitive!(std::net::SocketAddr);
implement_primitive!(std::net::SocketAddrV4);
implement_primitive!(std::net::SocketAddrV6);

#[cfg(feature = "serde_json")]
implement_primitive!(serde_json::Value);

#[cfg(feature = "humantime")]
implement_primitive!(humantime::Duration); // "60s"

#[cfg(feature = "bytesize")]
implement_primitive!(bytesize::ByteSize); // "1.50MB"

#[cfg(feature = "url")]
implement_primitive!(url::Url); // "https://user:password@example.com/path?query=arg#hash"

#[cfg(feature = "regex")]
implement_primitive!(regex::Regex);

#[cfg(feature = "chrono")]
impl EnvParsePrimitive for chrono::DateTime<chrono::Utc> {
    fn parse(val: &str) -> Result<Self, BoxError> {
        Ok(chrono::DateTime::parse_from_rfc3339(val.trim())?.to_utc())
    }
}

#[cfg(feature = "chrono")]
impl EnvParsePrimitive for chrono::DateTime<chrono::FixedOffset> {
    fn parse(val: &str) -> Result<Self, BoxError> {
        Ok(chrono::DateTime::parse_from_rfc3339(val.trim())?)
    }
}

#[cfg(feature = "chrono")]
impl EnvParsePrimitive for chrono::NaiveDateTime {
    fn parse(val: &str) -> Result<Self, BoxError> {
        Ok(chrono::NaiveDateTime::parse_from_str(
            val.trim(),
            "%Y-%m-%d %H:%M:%S",
        )?)
    }
}

#[cfg(feature = "jiff")]
implement_primitive!(jiff::Timestamp); // "2024-01-01T00:00:00Z"

// "2024-01-01T00:00:00+01:00[Europe/Berlin]" or a bare offset "2024-01-01T00:00:00+01:00"
#[cfg(feature = "jiff")]
impl EnvParsePrimitive for jiff::ZonedDateTime {
    fn parse(val: &str) -> Result<Self, BoxError> {
        let val = val.trim();
        let pieces = jiff::fmt::temporal::Pieces::parse(val)?;

        // `ZonedDateTime::from_str` rejects anything without a time zone annotation, so
        // fall back to a fixed zone built from the offset the value carries
        let Some(offset) = pieces.offset() else {
            if pieces.time_zone_annotation().is_some() {
                return Ok(val.parse()?);
            }
            return Err("datetime has neither a time zone nor an offset".into());
        };
        if pieces.time_zone_annotation().is_some() {
            return Ok(val.parse()?);
        }

        let offset = match offset {
            jiff::fmt::temporal::PiecesOffset::Zulu => jiff::tz::Offset::UTC,
            other => other.to_numeric_offset(),
        };
        let time = pieces.time().unwrap_or(jiff::civil::Time::midnight());
        Ok(pieces
            .date()
            .to_datetime(time)
            .to_zoned_datetime(jiff::tz::TimeZone::fixed(offset))?)
    }
}

#[cfg(feature = "jiff")]
implement_primitive!(jiff::civil::DateTime); // "2024-01-01 00:00:00"

#[cfg(feature = "jiff")]
implement_primitive!(jiff::civil::Date); // "2024-01-01"

#[cfg(feature = "jiff")]
implement_primitive!(jiff::civil::Time); // "13:45:00"

// accepts both the friendly syntax ("1h 30m") and ISO-8601 ("PT1H30M")
#[cfg(feature = "jiff")]
implement_primitive!(jiff::Span);

/// Gregorian averages, matching how `humantime` expands the same units, so that
/// one string means the same in both duration types this crate supports.
#[cfg(feature = "jiff")]
const SECS_PER_MONTH: i64 = 2_630_016; // 30.44 days

#[cfg(feature = "jiff")]
const SECS_PER_YEAR: i64 = 31_557_600; // 365.25 days

#[cfg(feature = "jiff")]
impl EnvParsePrimitive for jiff::SignedDuration {
    fn parse(val: &str) -> Result<Self, BoxError> {
        let val = val.trim();
        if let Ok(duration) = val.parse() {
            return Ok(duration);
        }

        // `SignedDuration` is an exact span of time, so its own parser rejects
        // calendar units; a config value is never relative to a moment, which
        // makes them plain duration units here, as they are in humantime
        let span = val.parse::<jiff::Span>()?;
        let calendar = jiff::SignedDuration::from_secs(
            span.get_years() as i64 * SECS_PER_YEAR
                + span.get_months() as i64 * SECS_PER_MONTH
                + span.get_weeks() as i64 * 7 * 24 * 60 * 60,
        );

        // days and below are exact, so the reference date cannot affect them
        let exact = jiff::Span::new()
            .try_days(span.get_days())?
            .try_hours(span.get_hours())?
            .try_minutes(span.get_minutes())?
            .try_seconds(span.get_seconds())?
            .try_milliseconds(span.get_milliseconds())?
            .try_microseconds(span.get_microseconds())?
            .try_nanoseconds(span.get_nanoseconds())?
            .to_duration(jiff::civil::date(1970, 1, 1))?;

        Ok(calendar
            .checked_add(exact)
            .ok_or("duration is out of range")?)
    }
}

/// The units of a duration and the nanoseconds each holds. Longest names first: a scanner must not
/// read the `m` of `ms` as minutes. The micro sign (U+00B5) and the Greek mu (U+03BC) look the
/// same, so both spell microseconds.
const DURATION_UNITS: [(&str, u128); 9] = [
    ("µs", 1_000),
    ("μs", 1_000),
    ("ns", 1),
    ("us", 1_000),
    ("ms", 1_000_000),
    ("s", 1_000_000_000),
    ("m", 60_000_000_000),
    ("h", 3_600_000_000_000),
    ("d", 86_400_000_000_000),
];

/// The most fraction digits a group keeps: a nanosecond of a day is 14 digits, so more change
/// nothing.
const DURATION_FRACTION_DIGITS: usize = 18;

fn duration_error(val: &str) -> BoxError {
    format!(
        "`{}` is not a duration: expected seconds (`90`) or a number with a unit (`30s`, `1h30m`, `250ms`)",
        Shown(val)
    )
    .into()
}

/// A leading number, ASCII digits with an optional `.digits`, as its whole part and its fraction
/// digits, and the text after it. A `.` with no digit behind it is not part of the number.
fn duration_number(val: &str) -> Option<(&str, &str, &str)> {
    let whole_end = val.find(|c: char| !c.is_ascii_digit()).unwrap_or(val.len());
    if whole_end == 0 {
        return None;
    }
    let (whole, tail) = val.split_at(whole_end);
    let Some(after_dot) = tail.strip_prefix('.') else {
        return Some((whole, "", tail));
    };
    let fraction_end = after_dot
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(after_dot.len());
    if fraction_end == 0 {
        return None;
    }
    let (fraction, tail) = after_dot.split_at(fraction_end);
    Some((whole, fraction, tail))
}

/// The nanoseconds of a leading unit and the text after it.
fn duration_unit(val: &str) -> Option<(u128, &str)> {
    DURATION_UNITS
        .iter()
        .find_map(|(name, nanos)| val.strip_prefix(name).map(|tail| (*nanos, tail)))
}

/// The nanoseconds of `whole.fraction` units of `unit` nanoseconds each, exact down to a
/// nanosecond, the rest dropped; `None` past `u128`.
fn duration_group(whole: &str, fraction: &str, unit: u128) -> Option<u128> {
    let whole = whole.parse::<u128>().ok()?.checked_mul(unit)?;
    let fraction = fraction.get(..DURATION_FRACTION_DIGITS).unwrap_or(fraction);
    if fraction.is_empty() {
        return Some(whole);
    }
    let scale = 10u128.checked_pow(u32::try_from(fraction.len()).ok()?)?;
    let part = fraction.parse::<u128>().ok()?.checked_mul(unit)? / scale;
    whole.checked_add(part)
}

/// Seconds (`90`, any number `f64` reads) or one or more `<number><unit>` groups (`30s`, `1h30m`,
/// `250ms`), whitespace allowed between the groups and between a number and its unit. Groups add
/// up in whole nanoseconds, so `1h30m` is exact.
fn parse_duration(val: &str) -> Result<std::time::Duration, BoxError> {
    let trimmed = val.trim();
    let seconds = trimmed.parse::<f64>();
    if let Ok(seconds) = seconds {
        // a bare number is seconds, as before units; `try_from_secs_f64` refuses what would panic
        return std::time::Duration::try_from_secs_f64(seconds).map_err(|_| duration_error(val));
    }

    let mut total: u128 = 0;
    let mut rest = trimmed;
    while !rest.is_empty() {
        let Some((whole, fraction, tail)) = duration_number(rest) else {
            return Err(duration_error(val));
        };
        let Some((unit, tail)) = duration_unit(tail.trim_start()) else {
            return Err(duration_error(val));
        };
        let group = duration_group(whole, fraction, unit);
        let Some(sum) = group.and_then(|group| total.checked_add(group)) else {
            return Err(duration_error(val));
        };
        total = sum;
        rest = tail.trim_start();
    }

    // an empty value has no group, and `f64` refused it above
    if trimmed.is_empty() {
        return Err(duration_error(val));
    }
    let secs = u64::try_from(total / 1_000_000_000).map_err(|_| duration_error(val))?;
    let nanos = u32::try_from(total % 1_000_000_000).map_err(|_| duration_error(val))?;
    Ok(std::time::Duration::new(secs, nanos))
}

impl EnvParsePrimitive for std::time::Duration {
    fn parse(val: &str) -> Result<Self, BoxError> {
        parse_duration(val)
    }
}

impl EnvParsePrimitive for String {
    fn parse(val: &str) -> Result<Self, BoxError> {
        Ok(val.trim().to_owned())
    }
}

impl EnvParsePrimitive for std::ffi::OsString {
    fn parse(val: &str) -> Result<Self, BoxError> {
        let text = <String as EnvParsePrimitive>::parse(val)?;
        Ok(text.into())
    }
}

/// A collection read from one variable whose items, or entries, are split on a separator.
#[doc(hidden)]
pub trait EnvParseSeparated: Sized {
    fn parse_separated(val: &str, sep: &str) -> Result<Self, BoxError>;
}

/// The items of a list, or the entries of a list map, split on `sep`, empty ones dropped.
fn parts_of<'a>(val: &'a str, sep: &'a str) -> impl Iterator<Item = &'a str> {
    val.split(sep).map(|s| s.trim()).filter(|s| !s.is_empty())
}

/// Lists and sets split their items on `,`, unless the field names its own `sep`.
macro_rules! implement_list {
    ($x:ident, $($bound:tt)*) => {
        impl<V> EnvParseSeparated for $x<V>
        where
            V: EnvParsePrimitive $($bound)*,
        {
            fn parse_separated(val: &str, sep: &str) -> Result<Self, BoxError> {
                parts_of(val, sep)
                    .map(|s| V::parse(s))
                    .collect::<Result<Self, _>>()
            }
        }

        impl<V> EnvParsePrimitive for $x<V>
        where
            V: EnvParsePrimitive $($bound)*,
        {
            fn parse(val: &str) -> Result<Self, BoxError> {
                Self::parse_separated(val, ",")
            }
        }
    };
}

implement_list!(Vec,);
implement_list!(VecDeque,);
implement_list!(HashSet, + std::hash::Hash + std::cmp::Eq);
implement_list!(BTreeSet, + std::cmp::Ord);

/// Maps split their entries on `;`, unless the field names its own `sep`; `=` parts a key from its
/// value either way.
macro_rules! implement_map {
    ($x:ident, $($bound:tt)*) => {
        impl<K, V> EnvParseSeparated for $x<K, V>
        where
            K: EnvParsePrimitive $($bound)*,
            V: EnvParsePrimitive,
        {
            fn parse_separated(val: &str, sep: &str) -> Result<Self, BoxError> {
                let mut map = $x::new();
                for entry in parts_of(val, sep) {
                    let (key, value) = parse_map_entry(entry)?;
                    let previous = map.insert(key, value);
                    if previous.is_some() {
                        // the error shows the whole value, so the entry is not repeated here
                        return Err(BoxError::from("two entries have the same key"));
                    }
                }
                Ok(map)
            }
        }

        impl<K, V> EnvParsePrimitive for $x<K, V>
        where
            K: EnvParsePrimitive $($bound)*,
            V: EnvParsePrimitive,
        {
            fn parse(val: &str) -> Result<Self, BoxError> {
                Self::parse_separated(val, ";")
            }
        }
    };
}

implement_map!(HashMap, + std::hash::Hash + std::cmp::Eq);
implement_map!(BTreeMap, + std::cmp::Ord);

/// The key and the value of one `k=v` entry of a list map.
fn parse_map_entry<K, V>(entry: &str) -> Result<(K, V), BoxError>
where
    K: EnvParsePrimitive,
    V: EnvParsePrimitive,
{
    let Some((key, value)) = entry.split_once('=') else {
        // the error shows the whole value, so the entry is not repeated here
        return Err(BoxError::from(
            "an entry has no `=` between its key and value",
        ));
    };
    let key = K::parse(key)?;
    let value = V::parse(value)?;
    Ok((key, value))
}

/// An unset variable is `None`, with nothing recorded; a set one that does not parse is still an
/// issue. The read of a set variable is `T`'s own, so the issue of a `Secret<T>` value is hidden
/// the way `Secret` hides it.
impl<T: EnvParsePrimitive> EnvParsePrimitive for Option<T> {
    fn parse(val: &str) -> Result<Self, BoxError> {
        Ok(Some(T::parse(val)?))
    }

    fn get_env_entries(prefix: impl AsRef<str>, default: Option<&str>) -> Vec<EnvEntry> {
        // a field inside an `Option` never fails the parse while its variable is unset: the
        // variable is not required. The entry is `T`'s, so a `Secret<T>`'s stays marked and its
        // default hidden, naming `Option<T>` as its type.
        let mut entries = T::get_env_entries(prefix, default);
        for entry in entries.iter_mut() {
            entry.typ = std::any::type_name::<Self>().to_owned();
            entry.required = false;
        }
        entries
    }

    fn collect_from_env_vars(
        vars: &EnvVars,
        var_name: impl AsRef<str>,
        default: Option<&str>,
        sink: &mut IssueSink,
    ) -> Option<Self> {
        // an unset variable without a declared default is `None` before anything is read, so
        // nothing is recorded for it; a value that is not unicode counts as set, so its issue
        // is still recorded
        let var_name = var_name.as_ref();
        let unset = default.is_none() && !vars.any_read_by(var_name);
        if unset {
            return Some(None);
        }
        T::collect_from_env_vars(vars, var_name, default, sink).map(Some)
    }

    fn secret_at(field: Option<&str>) -> bool {
        T::secret_at(field)
    }
}

macro_rules! implement_primitive_t {
    ($x:ty) => {
        paste! {
            impl<T: EnvParsePrimitive> EnvParsePrimitive for $x::<T> {
                fn parse(val: &str) -> Result<Self, BoxError> {
                    Ok(T::parse(val.trim())?.into())
                }

                // the wrapper's own read, trimmed; around a `Secret` it is hidden whole, the
                // parser's error with it, since `Secret`'s own read, which may keep it, never runs
                fn collect_from_env_vars(
                    vars: &EnvVars,
                    var_name: impl AsRef<str>,
                    default: Option<&str>,
                    sink: &mut IssueSink,
                ) -> Option<Self> {
                    let secret = T::secret_at(None);
                    if secret {
                        sink.enter_secret();
                    }
                    let parsed = read_var(vars, var_name.as_ref(), default, Self::parse);
                    let value = collected(parsed, sink);
                    if secret {
                        sink.leave_secret();
                    }
                    value
                }

                // `T`'s entry, so a `Secret<T>`'s stays marked and its default hidden; required
                // is the wrapper's own, as its parse decides it
                fn get_env_entries(prefix: impl AsRef<str>, default: Option<&str>) -> Vec<EnvEntry> {
                    let mut entries = T::get_env_entries(prefix, default);
                    for entry in entries.iter_mut() {
                        entry.typ = std::any::type_name::<Self>().to_owned();
                        entry.required = default.is_none();
                    }
                    entries
                }

                fn secret_at(field: Option<&str>) -> bool {
                    T::secret_at(field)
                }
            }
        }
    };
}

implement_primitive_t!(std::cell::Cell);
implement_primitive_t!(std::cell::RefCell);
implement_primitive_t!(std::rc::Rc);
implement_primitive_t!(std::sync::Arc);

macro_rules! implement_non_zero {
    ($x:ty) => {
        impl EnvParsePrimitive for $x {
            fn parse(val: &str) -> Result<Self, BoxError> {
                // std's `ParseIntError` says what is wrong, and the error shows the value
                let value: $x = val.trim().parse()?;
                Ok(value)
            }
        }
    };
}

implement_non_zero!(std::num::NonZeroU8);
implement_non_zero!(std::num::NonZeroU16);
implement_non_zero!(std::num::NonZeroU32);
implement_non_zero!(std::num::NonZeroU64);
implement_non_zero!(std::num::NonZeroU128);
implement_non_zero!(std::num::NonZeroUsize);
implement_non_zero!(std::num::NonZeroI8);
implement_non_zero!(std::num::NonZeroI16);
implement_non_zero!(std::num::NonZeroI32);
implement_non_zero!(std::num::NonZeroI64);
implement_non_zero!(std::num::NonZeroI128);
implement_non_zero!(std::num::NonZeroIsize);
