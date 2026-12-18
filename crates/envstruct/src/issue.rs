//! Every issue of a parse, collected instead of stopping at the first one.
//!
//! A parse reads every field, records what is wrong with each as an [`Issue`] and goes on, so a
//! configuration with three mistakes shows all three at once; the [`Report`] holds them in the
//! order found. An issue shows the value that does not parse, its first 64 characters when it is
//! longer and its control, line-separator and text-direction characters escaped, and its source,
//! the parser's own error, may quote it too: the library's own parsers quote it the same way. The
//! value of a `#[env(secret)]` variable is shown nowhere: the issue holds [`SECRET_VALUE`] instead,
//! its source is replaced, unless a `Secret<T>` whose `T` never quotes the value keeps it, and its
//! message dropped.
//!
//! Two attributes shape the result:
//! - `#[env(gate)]` on a switch field: while the switch is off nothing reads its section, so what
//!   was recorded while the section was parsed is switched off: an unset variable is not reported,
//!   any other error becomes a [`Severity::Warning`] that names the switch ([`Issue::gate`]), and a
//!   default that does not parse stays an error. The section is still built, a field that failed
//!   taking its declared default, else `Default::default()`; a declared default that cannot build
//!   the field is an error;
//! - `#[env(refine = path)]` on a struct: a check across its fields, run once each of its own
//!   fields parsed, that reports through a [`RefineCtx`]. A section below that is off may hold
//!   stand-ins, so a check that reads one looks at its switch. An error a `refine` records about a
//!   variable, or a prefix, that only sections switched off read becomes a warning; a variable a
//!   field still on reads stays an error. The switch of a section off counts as off for an error
//!   about the section's prefix, but an error about the switch's own variable stays an error, and
//!   so does one about the prefix of a section whose switch is flattened, since that prefix is the
//!   switch's variable.

use crate::*;
use std::{borrow::Cow, fmt, sync::Arc};

/// The most characters of a value an issue's text shows. A longer value, such as a data URI or a
/// JSON document, is cut there and marked with `…` and its length, so one issue stays one line a
/// person reads; [`Issue::value`] keeps the value whole.
pub(crate) const SHOWN_VALUE_CHARS: usize = 64;

/// A value as an issue's text, or a parser's own error, shows it: whole up to
/// [`SHOWN_VALUE_CHARS`], else cut there and marked. A control character, a line or paragraph
/// separator and a text-direction mark are written escaped (`\n`, `\u{2028}`, `\u{202e}`), so a
/// value cannot break its issue's line, forge another one, or reorder the text a reader sees.
pub(crate) struct Shown<'a>(pub(crate) &'a str);

/// Whether `c` is written escaped in a shown value: it could break a line where the text is read
/// (a terminal, a log viewer, a browser) or reorder the text around it.
fn is_escaped(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{2028}'
                | '\u{2029}'
                | '\u{061c}'
                | '\u{200e}'
                | '\u{200f}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2066}'..='\u{2069}'
        )
}

impl fmt::Display for Shown<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut chars = self.0.chars();
        for c in chars.by_ref().take(SHOWN_VALUE_CHARS) {
            if is_escaped(c) {
                write!(f, "{}", c.escape_default())?;
            } else {
                write!(f, "{c}")?;
            }
        }
        if chars.next().is_none() {
            return Ok(());
        }
        let total = self.0.chars().count();
        write!(f, "… ({total} characters)")
    }
}

/// How much an issue weighs: an error fails the parse, a warning only reports.
///
/// # Examples
///
/// ```rust
/// use envstruct::prelude::*;
///
/// #[derive(EnvStruct, Debug)]
/// struct Config {
///     port: u16,
/// }
///
/// let (_, report) = Config::parse("APP", &EnvVars::from([("APP_PORT", "http")]));
/// let name = match report[0].severity() {
///     Severity::Error => "error",
///     Severity::Warning => "warning",
///     _ => "other", // the enum is `#[non_exhaustive]`
/// };
/// assert_eq!(name, "error"); // a value that does not parse is an error
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Severity {
    /// The configuration cannot be used.
    Error,
    /// The configuration is used; something in it has no effect or was ignored.
    Warning,
}

/// The kind of an [`Issue`]: what went wrong, as a stable word a program can match on.
///
/// # Examples
///
/// ```rust
/// use envstruct::prelude::*;
///
/// #[derive(EnvStruct, Debug)]
/// struct Config {
///     host: String,
/// }
///
/// let report = Config::from_vars("APP", [("OTHER", "1")]).unwrap_err();
/// assert_eq!(report[0].code(), &Code::Missing); // `APP_HOST` is not set
/// assert_eq!(Code::Missing.as_str(), "missing"); // the stable word of the code
/// assert_eq!(Code::Custom("deprecated".into()).as_str(), "deprecated");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Code {
    /// A variable with no default is not set or is empty.
    Missing,
    /// A variable's value does not parse.
    Invalid,
    /// A value that parsed, but that a check, such as a `refine`, refuses.
    Rejected,
    /// A field's default does not parse: a fault of the program, never softened.
    InvalidDefault,
    /// A variable's value is not valid unicode.
    NotUnicode,
    /// A map's key does not parse.
    InvalidKey,
    /// A map's variable gives the same key as an earlier one, named here.
    DuplicateKey {
        /// The earlier variable that gives this key.
        first: String,
    },
    /// A variable under the configuration's namespace that no field reads.
    Unknown,
    /// A variable that has no effect without another one, named here.
    Ignored {
        /// The variable it needs.
        without: String,
    },
    /// A variable two fields read.
    Shared,
    /// A code of the application's own, for an issue a `refine` records; the word is the code.
    Custom(Cow<'static, str>),
}

impl Code {
    /// The stable word of the code; a `Custom` code's own word.
    pub fn as_str(&self) -> &str {
        match self {
            Code::Missing => "missing",
            Code::Invalid => "invalid",
            Code::Rejected => "rejected",
            Code::InvalidDefault => "invalid_default",
            Code::NotUnicode => "not_unicode",
            Code::InvalidKey => "invalid_key",
            Code::DuplicateKey { .. } => "duplicate_key",
            Code::Unknown => "unknown",
            Code::Ignored { .. } => "ignored",
            Code::Shared => "shared",
            Code::Custom(word) => word,
        }
    }
}

/// The stable word of the code, as [`Code::as_str`] gives it.
impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One finding of a parse: the variable it is about, its [`Code`] and [`Severity`], and, when it
/// has them, the value, a message and the source, the error that caused it.
///
/// Its text, `Display`, is the only text an error of this crate has. The source is not part of
/// it, as is the convention for `std::error::Error`; a [`Report`] prints it.
///
/// The texts, `X` standing for the variable and `v` for the value, the one without a value
/// second; a value longer than 64 characters shows as its first 64, `…` and its length, and a
/// control, line-separator or text-direction character in it shows escaped:
///
/// ```text
/// Missing         `X` is not set or is empty
/// Invalid         `X`: value `v` does not parse      `X` does not parse
/// Rejected        `X`: value `v` is rejected         `X` is rejected
/// InvalidDefault  `X`: default `v` does not parse    the default of `X` does not parse
/// NotUnicode      `X` is not valid unicode
/// InvalidKey      `X` is not a valid key
/// DuplicateKey    `X` gives the same key as `FIRST`
/// Unknown         `X` is read by no setting
/// Ignored         `X` has no effect while `WITHOUT` is not set
/// Shared          `X` is read by more than one field
/// Custom          `X`: word
/// ```
///
/// A message follows the text after `: `; a `Custom` code shows the message in place of its word.
/// An issue a switched-off section softened ends with
/// `` (ignored while `SWITCH` turns its section off) ``.
///
/// # Examples
///
/// An application records an issue of its own from a `refine` check.
///
/// ```rust
/// use envstruct::prelude::*;
///
/// fn refine_config(config: &Config, ctx: &mut RefineCtx<'_>) {
///     if config.timeout.is_some() {
///         let var = ctx.var("timeout").expect("Config has timeout");
///         ctx.push(
///             Issue::warning(var, Code::Custom("deprecated".into()))
///                 .with_message("use `APP_DEADLINE`"),
///         );
///     }
/// }
/// #[derive(EnvStruct, Debug)]
/// #[env(refine = refine_config)]
/// struct Config {
///     timeout: Option<u32>, // deprecated: set means a warning
/// }
///
/// let (config, report) = Config::parse("APP", &EnvVars::from([("APP_TIMEOUT", "5")]));
/// assert!(config.is_some()); // a warning does not fail the parse
/// assert_eq!(report.len(), 1);
/// let issue = &report[0];
/// assert_eq!(
///     (issue.var(), issue.code().as_str(), issue.severity()),
///     ("APP_TIMEOUT", "deprecated", Severity::Warning)
/// );
/// assert_eq!(issue.to_string(), "`APP_TIMEOUT`: use `APP_DEADLINE`");
/// ```
#[derive(Debug, Clone)]
pub struct Issue {
    // `Box<str>`, not `String`: an issue is the error of every `with` parser, and below 128 bytes
    // a `Result<T, Issue>` passes clippy's `result_large_err` in the application's code too
    var: Box<str>,
    code: Code,
    severity: Severity,
    value: Option<Box<str>>,
    message: Option<Box<str>>,
    gate: Option<Box<str>>,
    source: Option<Arc<dyn std::error::Error + Send + Sync + 'static>>,
}

impl Issue {
    /// An issue about `var`, with no value, message or source.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use envstruct::prelude::*;
    ///
    /// let issue = Issue::new("APP_PORT", Code::Rejected, Severity::Error).with_value("0");
    /// assert_eq!(issue.var(), "APP_PORT");
    /// assert_eq!(issue.code(), &Code::Rejected);
    /// assert!(issue.is_error());
    /// assert_eq!(issue.value(), Some("0"));
    /// assert_eq!(issue.to_string(), "`APP_PORT`: value `0` is rejected");
    /// ```
    pub fn new(var: impl Into<String>, code: Code, severity: Severity) -> Self {
        Self {
            var: var.into().into_boxed_str(),
            code,
            severity,
            value: None,
            message: None,
            gate: None,
            source: None,
        }
    }

    /// An error about `var`: it fails the parse.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use envstruct::prelude::*;
    ///
    /// let issue = Issue::error("APP_PORT", Code::Missing);
    /// assert_eq!(issue.severity(), Severity::Error);
    /// assert_eq!(issue.to_string(), "`APP_PORT` is not set or is empty");
    /// ```
    pub fn error(var: impl Into<String>, code: Code) -> Self {
        Self::new(var, code, Severity::Error)
    }

    /// A warning about `var`: it is reported, the parse goes on.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use envstruct::prelude::*;
    ///
    /// let issue = Issue::warning("APP_PROT", Code::Unknown);
    /// assert!(!issue.is_error());
    /// assert_eq!(issue.to_string(), "`APP_PROT` is read by no setting");
    /// ```
    pub fn warning(var: impl Into<String>, code: Code) -> Self {
        Self::new(var, code, Severity::Warning)
    }

    /// A warning that `var` has no effect while `without` is not set ([`Code::Ignored`]).
    ///
    /// # Examples
    ///
    /// ```rust
    /// use envstruct::prelude::*;
    ///
    /// let issue = Issue::ignored("APP_TLS_CERT", "APP_TLS_ENABLED");
    /// assert_eq!(issue.code().as_str(), "ignored");
    /// assert_eq!(issue.severity(), Severity::Warning);
    /// assert_eq!(
    ///     issue.to_string(),
    ///     "`APP_TLS_CERT` has no effect while `APP_TLS_ENABLED` is not set"
    /// );
    /// ```
    pub fn ignored(var: impl Into<String>, without: impl Into<String>) -> Self {
        Self::warning(
            var,
            Code::Ignored {
                without: without.into(),
            },
        )
    }

    /// The same issue about `value`.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use envstruct::prelude::*;
    ///
    /// let issue = Issue::error("APP_PORT", Code::Invalid).with_value("http");
    /// assert_eq!(issue.value(), Some("http"));
    /// assert_eq!(issue.to_string(), "`APP_PORT`: value `http` does not parse");
    /// ```
    #[must_use]
    pub fn with_value(mut self, value: impl Into<String>) -> Self {
        self.value = Some(value.into().into_boxed_str());
        self
    }

    /// The same issue with `message`, a sentence that says more than the code.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use envstruct::prelude::*;
    ///
    /// let issue = Issue::error("APP_PORT", Code::Rejected)
    ///     .with_value("0")
    ///     .with_message("a port is above 0");
    /// assert_eq!(issue.message(), Some("a port is above 0"));
    /// assert_eq!(
    ///     issue.to_string(),
    ///     "`APP_PORT`: value `0` is rejected: a port is above 0"
    /// );
    /// ```
    #[must_use]
    pub fn with_message(mut self, message: impl Into<String>) -> Self {
        self.message = Some(message.into().into_boxed_str());
        self
    }

    /// The same issue with `source` as its cause, [`std::error::Error::source`].
    ///
    /// # Examples
    ///
    /// ```rust
    /// use envstruct::prelude::*;
    ///
    /// let err = "x".parse::<u16>().unwrap_err();
    /// let text = err.to_string();
    /// let issue = Issue::error("APP_PORT", Code::Invalid)
    ///     .with_value("x")
    ///     .with_source(err);
    /// let source = std::error::Error::source(&issue).expect("the issue keeps its cause");
    /// assert_eq!(source.to_string(), text); // the ParseIntError's own text
    /// ```
    #[must_use]
    pub fn with_source(mut self, source: impl Into<BoxError>) -> Self {
        self.source = Some(Arc::from(source.into()));
        self
    }

    /// The full name of the variable the issue is about, or the prefix of a section.
    pub fn var(&self) -> &str {
        &self.var
    }

    /// The kind of the issue.
    pub fn code(&self) -> &Code {
        &self.code
    }

    /// Whether the issue fails the parse.
    pub fn severity(&self) -> Severity {
        self.severity
    }

    /// Whether the issue is an error, one that fails the parse.
    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }

    /// The value the issue is about, when it has one: the value that does not parse, or
    /// [`SECRET_VALUE`] for a `#[env(secret)]` variable.
    pub fn value(&self) -> Option<&str> {
        self.value.as_deref()
    }

    /// The message the issue was given, when it has one.
    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    /// The switch that turned this issue's section off; `Some` means an error was softened to a
    /// warning.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use envstruct::prelude::*;
    ///
    /// #[derive(EnvStruct, Debug)]
    /// struct Mail {
    ///     #[env(gate)]
    ///     enabled: bool,
    ///     #[env(default = 25)]
    ///     port: u16,
    /// }
    /// #[derive(EnvStruct, Debug)]
    /// struct Config {
    ///     mail: Mail,
    /// }
    ///
    /// let vars = EnvVars::from([("APP_MAIL_ENABLED", "false"), ("APP_MAIL_PORT", "smtp")]);
    /// let (config, report) = Config::parse("APP", &vars);
    /// assert_eq!(config.expect("the off section is still built").mail.port, 25);
    /// assert_eq!(report.len(), 1);
    /// let issue = &report[0];
    /// assert_eq!(
    ///     (issue.var(), issue.code(), issue.severity()),
    ///     ("APP_MAIL_PORT", &Code::Invalid, Severity::Warning)
    /// );
    /// assert_eq!(issue.gate(), Some("APP_MAIL_ENABLED"));
    /// assert_eq!(
    ///     issue.to_string(),
    ///     "`APP_MAIL_PORT`: value `smtp` does not parse \
    ///      (ignored while `APP_MAIL_ENABLED` turns its section off)"
    /// );
    /// ```
    pub fn gate(&self) -> Option<&str> {
        self.gate.as_deref()
    }

    /// The issue as recorded inside a secret field: the value becomes [`SECRET_VALUE`] where it
    /// had one, and the message, which may quote the secret, is dropped. The source becomes a
    /// fixed cause unless `keeps_cause`: the parser said its errors never quote the value. Names
    /// are not secret, so the rest is kept.
    pub(crate) fn hidden(self, keeps_cause: bool) -> Self {
        let source = if keeps_cause {
            self.source
        } else {
            self.source.map(|_| {
                Arc::new(SecretCause) as Arc<dyn std::error::Error + Send + Sync + 'static>
            })
        };
        Self {
            value: self.value.map(|_| SECRET_VALUE.into()),
            message: None,
            source,
            ..self
        }
    }

    /// The issue as a section that `gate` switched off records it: a warning naming the switch.
    pub(crate) fn softened(self, gate: &str) -> Self {
        Self {
            severity: Severity::Warning,
            gate: Some(gate.into()),
            ..self
        }
    }

    /// The text of the code and the message, before a switch.
    fn write_text(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (&self.code, &self.message) {
            (Code::Custom(_), Some(message)) => write!(f, "`{}`: {message}", self.var),
            (_, Some(message)) => {
                self.write_code(f)?;
                write!(f, ": {message}")
            }
            (_, None) => self.write_code(f),
        }
    }

    /// The note of the switch that softened the issue, if one did.
    fn write_gate(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.gate {
            Some(gate) => write!(f, " (ignored while `{gate}` turns its section off)"),
            None => Ok(()),
        }
    }

    /// The issue as a `with` parser returns it: its `Err` gives the field no value, so it is an
    /// error whatever severity the parser gave it.
    pub(crate) fn into_error(self) -> Self {
        Self {
            severity: Severity::Error,
            ..self
        }
    }

    /// The text of the code, before a message and a switch.
    fn write_code(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let var = &self.var;
        match (&self.code, &self.value) {
            (Code::Missing, _) => write!(f, "`{var}` is not set or is empty"),
            (Code::Invalid, Some(value)) => {
                write!(f, "`{var}`: value `{}` does not parse", Shown(value))
            }
            (Code::Invalid, None) => write!(f, "`{var}` does not parse"),
            (Code::Rejected, Some(value)) => {
                write!(f, "`{var}`: value `{}` is rejected", Shown(value))
            }
            (Code::Rejected, None) => write!(f, "`{var}` is rejected"),
            (Code::InvalidDefault, Some(value)) => {
                write!(f, "`{var}`: default `{}` does not parse", Shown(value))
            }
            (Code::InvalidDefault, None) => write!(f, "the default of `{var}` does not parse"),
            (Code::NotUnicode, _) => write!(f, "`{var}` is not valid unicode"),
            (Code::InvalidKey, _) => write!(f, "`{var}` is not a valid key"),
            (Code::DuplicateKey { first }, _) => {
                write!(f, "`{var}` gives the same key as `{first}`")
            }
            (Code::Unknown, _) => write!(f, "`{var}` is read by no setting"),
            (Code::Ignored { without }, _) => {
                write!(f, "`{var}` has no effect while `{without}` is not set")
            }
            (Code::Shared, _) => write!(f, "`{var}` is read by more than one field"),
            (Code::Custom(word), _) => write!(f, "`{var}`: {word}"),
        }
    }
}

impl fmt::Display for Issue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write_text(f)?;
        self.write_gate(f)
    }
}

impl std::error::Error for Issue {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source
            .as_deref()
            .map(|source| source as &(dyn std::error::Error + 'static))
    }
}

/// The source of an issue recorded inside a `#[env(secret)]` field, in place of the original one.
#[derive(Debug)]
struct SecretCause;

impl fmt::Display for SecretCause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(SECRET_CAUSE)
    }
}

impl std::error::Error for SecretCause {}

/// The issues of one parse, in the order they were found, warnings included.
///
/// It reads as a slice of [`Issue`] (`len`, `iter`, `report[0]`). Its text is one line per issue,
/// `error: …` or `warning: …`: the issue's text, then `: ` and its source when it has one, then the
/// note of the switch that softened it; an empty report has no text. `{:?}` writes the same text,
/// so `fn main() -> Result<(), Report>` prints readable lines; `{:#?}` lists the issues' fields. It
/// is a `std::error::Error`, so `?` turns it into a `Box<dyn Error>` or an `anyhow::Error`.
///
/// # Examples
///
/// ```rust
/// use envstruct::prelude::*;
///
/// #[derive(EnvStruct, Debug)]
/// struct Config {
///     host: String,
///     port: u16,
/// }
///
/// let report = Config::from_vars("APP", [("APP_PORT", "http")]).unwrap_err();
/// assert!(report.has_errors());
/// assert_eq!(report.len(), 2); // every issue, not only the first
/// assert_eq!(
///     report.to_string(),
///     "error: `APP_HOST` is not set or is empty\n\
///      error: `APP_PORT`: value `http` does not parse: invalid digit found in string"
/// );
///
/// fn load() -> Result<Config, Box<dyn std::error::Error>> {
///     Ok(Config::from_vars("APP", [("APP_HOST", "db"), ("APP_PORT", "5432")])?)
/// }
/// assert_eq!(load().expect("both are set").port, 5432);
/// ```
#[derive(Clone, Default)]
pub struct Report {
    issues: Vec<Issue>,
}

impl Report {
    /// Whether any issue is an error: a parse with one returns no value.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use envstruct::prelude::*;
    ///
    /// #[derive(EnvStruct, Debug)]
    /// struct Config {
    ///     port: u16,
    /// }
    ///
    /// let (_, report) = Config::parse("APP", &EnvVars::from([("APP_PORT", "http")]));
    /// assert!(report.has_errors()); // `http` does not parse
    ///
    /// let (_, report) = Config::parse("APP", &EnvVars::from([("APP_PORT", "80")]));
    /// assert!(report.is_empty());
    /// assert!(!report.has_errors());
    /// ```
    pub fn has_errors(&self) -> bool {
        self.issues.iter().any(Issue::is_error)
    }

    /// The errors, in the order found.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use envstruct::prelude::*;
    ///
    /// let report = Report::from(vec![
    ///     Issue::error("APP_HOST", Code::Missing),
    ///     Issue::warning("APP_PROT", Code::Unknown),
    /// ]);
    /// let errors: Vec<&str> = report.errors().map(Issue::var).collect();
    /// let warnings: Vec<&str> = report.warnings().map(Issue::var).collect();
    /// assert_eq!((errors, warnings), (vec!["APP_HOST"], vec!["APP_PROT"]));
    /// ```
    pub fn errors(&self) -> impl Iterator<Item = &Issue> {
        self.issues.iter().filter(|issue| issue.is_error())
    }

    /// The warnings, in the order found.
    pub fn warnings(&self) -> impl Iterator<Item = &Issue> {
        self.issues
            .iter()
            .filter(|issue| issue.severity() == Severity::Warning)
    }

    /// The issues, out of the report.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use envstruct::prelude::*;
    ///
    /// let report = Report::from(vec![Issue::warning("APP_PROT", Code::Unknown)]);
    /// let issues: Vec<Issue> = report.into_issues();
    /// assert_eq!(issues[0].var(), "APP_PROT");
    /// ```
    pub fn into_issues(self) -> Vec<Issue> {
        self.issues
    }
}

impl std::ops::Deref for Report {
    type Target = [Issue];

    fn deref(&self) -> &Self::Target {
        &self.issues
    }
}

impl IntoIterator for Report {
    type Item = Issue;
    type IntoIter = std::vec::IntoIter<Issue>;

    fn into_iter(self) -> Self::IntoIter {
        self.issues.into_iter()
    }
}

impl<'a> IntoIterator for &'a Report {
    type Item = &'a Issue;
    type IntoIter = std::slice::Iter<'a, Issue>;

    fn into_iter(self) -> Self::IntoIter {
        self.issues.iter()
    }
}

impl From<Vec<Issue>> for Report {
    fn from(issues: Vec<Issue>) -> Self {
        Self { issues }
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, issue) in self.issues.iter().enumerate() {
            if index > 0 {
                f.write_str("\n")?;
            }
            let label = match issue.severity {
                Severity::Error => "error",
                Severity::Warning => "warning",
            };
            // the source belongs to the text it explains, so a switch's note comes after it
            write!(f, "{label}: ")?;
            issue.write_text(f)?;
            if let Some(source) = &issue.source {
                write!(f, ": {source}")?;
            }
            issue.write_gate(f)?;
        }
        Ok(())
    }
}

/// `{:?}` writes the report's text, `{:#?}` the list of its issues.
impl fmt::Debug for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if f.alternate() {
            f.debug_list().entries(&self.issues).finish()
        } else {
            fmt::Display::fmt(self, f)
        }
    }
}

impl std::error::Error for Report {}

/// A switch for `#[env(gate)]`: `bool` is off at `false`, `Option<T>` when it holds an off `T`, so
/// an unset `Option<bool>` is not off.
///
/// # Examples
///
/// ```rust
/// use envstruct::prelude::*;
///
/// #[derive(EnvStruct, Debug)]
/// struct Ftps {
///     #[env(flatten, gate)] // APP_FTPS is the switch of the section
///     pin: Option<bool>,
///     port: u16,
/// }
/// #[derive(EnvStruct, Debug)]
/// struct Config {
///     ftps: Ftps,
/// }
///
/// // unset is on: the missing `port` is an error
/// let (config, report) = Config::parse("APP", &EnvVars::from([("OTHER", "1")]));
/// assert!(config.is_none());
/// assert_eq!(
///     (report[0].var(), report[0].code()),
///     ("APP_FTPS_PORT", &Code::Missing)
/// );
///
/// // the section off: its unset variables are not reported
/// let (config, report) = Config::parse("APP", &EnvVars::from([("APP_FTPS", "false")]));
/// assert_eq!(config.expect("the off section is still built").ftps.port, 0);
/// assert!(report.is_empty());
///
/// assert!(false.is_off());
/// assert!(!true.is_off());
/// assert!(!None::<bool>.is_off()); // an unset switch is on
/// assert!(Some(false).is_off());
/// ```
pub trait Gate {
    /// Whether the switch turns its section off.
    fn is_off(&self) -> bool;
}

impl Gate for bool {
    fn is_off(&self) -> bool {
        !*self
    }
}

impl<T: Gate> Gate for Option<T> {
    fn is_off(&self) -> bool {
        self.as_ref().is_some_and(Gate::is_off)
    }
}

/// Where a parse records its issues. Called by the derive.
///
/// A sink serves one parse: it remembers the sections it switched off, so a second parse recorded
/// into the same sink would have `refine` errors about those variables softened. Use a new sink
/// for each parse.
///
/// A section switched off is softened by scope: what was recorded while it was parsed is switched
/// off once it is done. Its variables are then remembered, so an error a `refine` of an enclosing
/// struct records about one of them is softened too, unless a field still on reads that variable;
/// [`EnvStruct::parse`] lists the fields first, so a sink a parse is called with directly cannot
/// tell.
///
/// # Examples
///
/// ```rust
/// use envstruct::prelude::*;
///
/// #[derive(EnvStruct, Debug)]
/// struct Config {
///     port: u16,
/// }
///
/// let mut sink = IssueSink::new();
/// let vars = EnvVars::from([("APP_PORT", "http")]);
/// let value = Config::collect_from_env_vars(&vars, "APP", None /* no default */, &mut sink);
/// assert!(value.is_none());
/// assert_eq!(sink.issues().len(), 1);
///
/// let report = sink.into_report(); // the issues, in the order found
/// assert_eq!(report[0].code(), &Code::Invalid);
/// ```
#[doc(hidden)]
#[derive(Debug, Default)]
pub struct IssueSink {
    issues: Vec<Issue>,
    /// The variables of the sections switched off so far, for a `refine` of an enclosing struct.
    inactive: Vec<Inactive>,
    /// The variables every field reads, a map's `PREFIX_*` included, listed by
    /// `EnvStruct::parse`: an error a `refine` records about a variable is softened only when
    /// every name listed that covers it belongs to a section switched off, so a variable a field
    /// still on reads stays an error.
    listed: Vec<String>,
    /// The secret fields that enclose the one being parsed, innermost last: while any does, an
    /// issue recorded is hidden. Each says whether it keeps the cause (`true` for a `Secret<T>`
    /// whose `T` never quotes the value); the cause is kept only when every one does.
    secret: Vec<bool>,
    /// The variables secret fields read, noted from the listing before the outermost struct
    /// parses: a `refine` runs outside their scope, so an issue it records about one of them is
    /// hidden by name.
    secret_vars: Vec<String>,
    /// How many derived structs are being collected into the sink, one inside another: the
    /// outermost notes the secret variables of its whole listing.
    depth: usize,
}

#[derive(Debug)]
struct Inactive {
    /// A variable name, or a map's `PREFIX_*` pattern.
    name: String,
    gate: String,
    /// The name is a switch of the section: it stands off for an error about a prefix above it,
    /// the section's, but an error about the switch's own variable is about a variable that was
    /// read and decided, and stays an error.
    switch: bool,
}

/// A position in the sink, taken where a struct's parse starts. Called by the derive.
#[doc(hidden)]
#[derive(Debug, Clone, Copy)]
pub struct SinkMark {
    issues: usize,
    inactive: usize,
}

/// Whether the field name `name` reads `var`, or lies under `var` taken as a prefix: a map's or a
/// nested struct's prefix, as `RefineCtx::var` gives it, covers every name below it. The empty
/// prefix, a flattened section at the root, covers every name.
fn covers(name: &str, var: &str) -> bool {
    if reads(name, var) || var.is_empty() {
        return true;
    }
    let prefix = format!("{var}_");
    let name = name.strip_suffix('*').unwrap_or(name);
    name.starts_with(&prefix)
}

/// Whether `issue` is a default that does not parse: a fault of the program, never softened.
fn is_invalid_default(issue: &Issue) -> bool {
    issue.is_error() && issue.code == Code::InvalidDefault
}

/// Whether two issues say the same: severity, code, variable, value, message, switch and the
/// source's text.
fn same_issue(a: &Issue, b: &Issue) -> bool {
    a.severity == b.severity
        && a.code == b.code
        && a.var == b.var
        && a.value == b.value
        && a.message == b.message
        && a.gate == b.gate
        && a.source.as_ref().map(ToString::to_string) == b.source.as_ref().map(ToString::to_string)
}

impl IssueSink {
    /// An empty sink.
    pub fn new() -> Self {
        Self::default()
    }

    /// Records `issue`.
    ///
    /// Inside a secret field every issue is hidden, whoever records it: the derive, a parse type,
    /// or a `refine` of a struct below the field. Its value and message may quote the secret, and
    /// so may its source, which is replaced unless every enclosing secret scope keeps it.
    pub fn push(&mut self, issue: Issue) {
        let issue = self.recorded(issue);
        self.issues.push(issue);
    }

    /// The variables every field reads, listed by `EnvStruct::parse` before it parses.
    pub(crate) fn set_listed(&mut self, listed: Vec<String>) {
        self.listed = listed;
    }

    /// `issue` as recorded: hidden inside a secret field, its cause kept only where every
    /// enclosing secret field keeps it.
    fn recorded(&self, issue: Issue) -> Issue {
        if self.secret.is_empty() {
            return issue;
        }
        let keeps_cause = self.secret.iter().all(|keeps| *keeps);
        issue.hidden(keeps_cause)
    }

    /// Records `issue` for a `refine`: an error about a variable, or a prefix, that only sections
    /// switched off read is softened, except a default that does not parse. A variable a field
    /// still on reads stays an error, and so does one about a switch's own variable, even where
    /// the fields are not listed.
    fn push_refined(&mut self, issue: Issue) {
        let issue = self.recorded(issue);
        // a refine runs after the secret fields, outside their scope: an issue about one is
        // hidden by its variable, the check's own words with it, since they may quote the value
        let issue = if self.is_secret_var(&issue.var) {
            issue.hidden(false)
        } else {
            issue
        };
        let about_switch = self
            .inactive
            .iter()
            .any(|inactive| inactive.switch && *inactive.name == *issue.var);
        let softens = issue.is_error()
            && !is_invalid_default(&issue)
            && !about_switch
            && self.only_inactive_cover(&issue.var);
        let gate = self
            .inactive
            .iter()
            .find(|inactive| softens && covers(&inactive.name, &issue.var))
            .map(|inactive| inactive.gate.clone());
        let issue = match gate {
            Some(gate) => issue.softened(&gate),
            None => issue,
        };
        self.issues.push(issue);
    }

    /// Whether every field `EnvStruct::parse` listed that covers `var` is switched off: no field
    /// still on reads it. A name listed several times must be inactive as many times.
    fn only_inactive_cover(&self, var: &str) -> bool {
        let mut checked: Vec<&str> = Vec::new();
        for name in &self.listed {
            let name = name.as_str();
            if !covers(name, var) || checked.contains(&name) {
                continue;
            }
            checked.push(name);
            let listed = self
                .listed
                .iter()
                .filter(|other| other.as_str() == name)
                .count();
            let off = self
                .inactive
                .iter()
                .filter(|other| other.name == name)
                .count();
            if listed > off {
                return false;
            }
        }
        true
    }

    /// Starts the parse of a `#[env(secret)]` field: what it records is hidden, its cause
    /// included. Called by the derive.
    pub fn enter_secret(&mut self) {
        self.secret.push(false);
    }

    /// Starts the parse of a `Secret<T>` whose `T` never quotes the value in its errors: what it
    /// records is hidden but keeps its cause. Called by `Secret`.
    pub fn enter_secret_keeping_cause(&mut self) {
        self.secret.push(true);
    }

    /// Ends the parse of a secret field. Called by the derive and by `Secret`.
    pub fn leave_secret(&mut self) {
        self.secret.pop();
    }

    /// Starts collecting a derived struct; `true` for the outermost one, which notes the secrets
    /// of its listing before any field parses. Called by the derive.
    #[doc(hidden)]
    pub fn enter_struct(&mut self) -> bool {
        let outermost = self.depth == 0;
        self.depth = self.depth.saturating_add(1);
        outermost
    }

    /// Ends collecting the struct [`enter_struct`](Self::enter_struct) started. Called by the
    /// derive.
    #[doc(hidden)]
    pub fn leave_struct(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    /// Notes the names of the entries marked secret, a variable or a map's `PREFIX_*` pattern, so
    /// an issue a `refine` records about one is hidden. Taken from the listing before anything
    /// is read, so the order the fields parse in, a section's default and a field's type alias
    /// change nothing. Called by the outermost derived struct.
    #[doc(hidden)]
    pub fn note_secrets(&mut self, entries: &[crate::EnvEntry]) {
        for entry in entries.iter().filter(|entry| entry.secret) {
            if !self.secret_vars.contains(&entry.name) {
                self.secret_vars.push(entry.name.clone());
            }
        }
    }

    /// Whether `var` is a variable a secret field reads: matched exactly, or by a map's pattern, so
    /// a sibling whose name only starts with a secret's (`APP_DB_URL` beside `APP_DB`) is not.
    fn is_secret_var(&self, var: &str) -> bool {
        self.secret_vars.iter().any(|name| reads(name, var))
    }

    /// Gives `message` to every `Code::Missing` issue recorded since `mark` that has none: why an
    /// optional section that is present is required. An inner optional section explains its own
    /// issues first, so one already carrying a message is left alone. Called by the library for
    /// an `Option<Struct>`.
    #[doc(hidden)]
    pub fn explain_missing(&mut self, mark: SinkMark, message: &str) {
        let start = mark.issues.min(self.issues.len());
        for issue in self.issues.iter_mut().skip(start) {
            if issue.code == Code::Missing && issue.message.is_none() {
                issue.message = Some(message.into());
            }
        }
    }

    /// The position of the sink now, where a struct's parse starts. Called by the derive.
    pub fn mark(&self) -> SinkMark {
        SinkMark {
            issues: self.issues.len(),
            inactive: self.inactive.len(),
        }
    }

    /// Records what the stand-in of the field `var` recorded into its own sink `stand_in`: only a
    /// default that does not parse, since the rest is about variables nobody set and checks run on
    /// defaults. A stand-in not `built` with no such error records one for the field: its default
    /// does not build it. Called by the derive.
    pub fn keep_stand_in(
        &mut self,
        stand_in: IssueSink,
        var: &str,
        default: Option<&str>,
        built: bool,
    ) {
        let before = self.issues.len();
        let kept = stand_in.issues.into_iter().filter(is_invalid_default);
        for issue in kept {
            self.push(issue);
        }
        if !built && self.issues.len() == before {
            let issue = Issue::error(var, Code::InvalidDefault);
            let issue = match default {
                Some(default) => issue.with_value(default),
                None => issue,
            };
            self.push(issue);
        }
    }

    /// Drops each issue recorded since `since` that repeats one recorded between `earlier` and
    /// `since`: the same severity, code, variable, value, message, switch and source. A stand-in
    /// parsing a default its field already failed on records the same error again. Called by the
    /// derive.
    pub fn drop_repeats(&mut self, earlier: SinkMark, since: SinkMark) {
        let start = since.issues.min(self.issues.len());
        let recorded = self.issues.split_off(start);
        let first = earlier.issues.min(start);
        for issue in recorded {
            let before = self.issues.get(first..start).unwrap_or_default();
            let repeated = before.iter().any(|kept| same_issue(kept, &issue));
            if !repeated {
                self.issues.push(issue);
            }
        }
    }

    /// Switches off what was recorded since `mark` for the section `gate` turned off: an error
    /// with [`Code::Missing`] is dropped; one with [`Code::InvalidDefault`] stays an error; any
    /// other error is softened to a warning naming `gate`; a warning stays as it is. Then
    /// remembers the variables of `entries` as inactive, `gates` as the section's switches, for
    /// issues a `refine` of an enclosing struct records later. Called by the derive.
    pub fn switch_off(
        &mut self,
        mark: SinkMark,
        entries: Vec<EnvEntry>,
        gates: &[String],
        gate: &str,
    ) {
        let recorded = self.issues.split_off(mark.issues.min(self.issues.len()));
        for issue in recorded {
            if !issue.is_error() || is_invalid_default(&issue) {
                self.issues.push(issue);
            } else if issue.code != Code::Missing {
                self.issues.push(issue.softened(gate));
            }
        }
        let inactive = entries.into_iter().map(|entry| Inactive {
            switch: gates.contains(&entry.name),
            name: entry.name,
            gate: gate.to_owned(),
        });
        // The section's entries include every entry of the sections below it, so the names those
        // sections remembered are replaced, never counted twice.
        self.inactive
            .truncate(mark.inactive.min(self.inactive.len()));
        self.inactive.extend(inactive);
    }

    /// The issues recorded so far.
    pub fn issues(&self) -> &[Issue] {
        &self.issues
    }

    /// The issues recorded, in order, as a report.
    pub fn into_report(self) -> Report {
        Report::from(self.issues)
    }
}

/// What a `#[env(refine = path)]` check reports through.
///
/// The check has the signature `fn(&Self, &mut RefineCtx<'_>)` and runs once the struct is built,
/// with each of its own fields parsed; otherwise it does not run. A section below that is off may
/// hold stand-ins for fields that failed, so a check that reads one looks at its switch.
///
/// # Examples
///
/// A check across two fields: a certificate set while TLS is off has no effect.
///
/// ```rust
/// use envstruct::prelude::*;
///
/// fn refine_tls(tls: &Tls, ctx: &mut RefineCtx<'_>) {
///     if !tls.enabled && !tls.cert.is_empty() {
///         ctx.push(Issue::ignored(
///             ctx.var("cert").expect("Tls has cert"),
///             ctx.var("enabled").expect("Tls has enabled"),
///         ));
///     }
/// }
///
/// #[derive(EnvStruct, Debug)]
/// #[env(refine = refine_tls)]
/// struct Tls {
///     #[env(default = false)]
///     enabled: bool,
///     #[env(default = "")]
///     cert: String,
/// }
///
/// let vars = EnvVars::from([("APP_CERT", "/etc/cert.pem")]);
/// let (tls, report) = Tls::parse("APP", &vars);
/// assert!(tls.is_some()); // a warning does not fail the parse
/// assert_eq!(report.len(), 1);
/// assert_eq!(
///     (report[0].var(), report[0].code().as_str(), report[0].severity()),
///     ("APP_CERT", "ignored", Severity::Warning)
/// );
/// ```
pub struct RefineCtx<'a> {
    prefix: &'a str,
    sink: &'a mut IssueSink,
    env_var: fn(&str, &str) -> Option<String>,
    secret_at: fn(Option<&str>) -> bool,
}

impl<'a> RefineCtx<'a> {
    /// A context for the struct read under `prefix`, naming its fields' variables with `env_var`
    /// and telling a secret field with `secret_at`, the struct's `EnvParseNested::env_var` and
    /// `EnvParseNested::secret_at`. Called by the derive.
    #[doc(hidden)]
    pub fn new(
        prefix: &'a str,
        sink: &'a mut IssueSink,
        env_var: fn(&str, &str) -> Option<String>,
        secret_at: fn(Option<&str>) -> bool,
    ) -> Self {
        Self {
            prefix,
            sink,
            env_var,
            secret_at,
        }
    }

    /// The prefix the struct was read under.
    pub fn prefix(&self) -> &str {
        self.prefix
    }

    /// The full name of the variable the struct's field `field` reads, as the parse builds it (for
    /// a field holding a nested struct or a map, the prefix its variables are read under):
    /// the field `domain` under `APP_S3` is `APP_S3_DOMAIN`, and with `#[env(name = "host")]` it
    /// is `APP_S3_HOST`.
    ///
    /// A dotted path names a field of a nested struct: `"ftps.port"` is the variable of the field
    /// `port` of the field `ftps`. A tuple field is named by its index, `"0"`.
    ///
    /// # Returns
    ///
    /// `None` for a field the struct does not have, a skipped one, or a path that goes on past a
    /// field that is not a derived struct (a primitive, a map, a type written by hand, or a field
    /// read `with` a parser of its own). Since field names are fixed in the code, `None` means the
    /// name is wrong there.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use envstruct::prelude::*;
    ///
    /// fn refine_config(config: &Config, ctx: &mut RefineCtx<'_>) {
    ///     // `ctx.var("s3")` is `APP_S3`, the prefix of the nested struct; `ctx.var("nope")` is
    ///     // `None`: no such field, a mistake in the code
    ///     if config.domain.is_none() && config.s3.port.is_some() {
    ///         ctx.push(Issue::ignored(
    ///             ctx.var("s3.port").expect("Config has s3.port"), // a dotted path
    ///             ctx.var("domain").expect("Config has domain"),   // renamed to `host`
    ///         ));
    ///     }
    /// }
    ///
    /// #[derive(EnvStruct, Debug)]
    /// struct S3 {
    ///     port: Option<u16>,
    /// }
    /// #[derive(EnvStruct, Debug)]
    /// #[env(refine = refine_config)]
    /// struct Config {
    ///     #[env(name = "host")]
    ///     domain: Option<String>,
    ///     s3: S3,
    /// }
    ///
    /// let vars = EnvVars::from([("APP_S3_PORT", "9000")]);
    /// let (_, report) = Config::parse("APP", &vars);
    /// assert_eq!(
    ///     report[0].to_string(),
    ///     "`APP_S3_PORT` has no effect while `APP_HOST` is not set"
    /// );
    /// ```
    pub fn var(&self, field: &str) -> Option<String> {
        (self.env_var)(self.prefix, field)
    }

    /// Records `issue`; an error about a variable, or a prefix, that only sections switched off
    /// read is softened, except a default that does not parse. A variable a field still on reads
    /// stays an error.
    ///
    /// # Examples
    ///
    /// A check that rejects the section as a whole, without looking at its switch: its error is
    /// softened while the section is off.
    ///
    /// ```rust
    /// use envstruct::prelude::*;
    ///
    /// fn refine_config(config: &Config, ctx: &mut RefineCtx<'_>) {
    ///     if config.mail.host == "localhost" {
    ///         ctx.push(Issue::error(
    ///             ctx.var("mail").expect("Config has mail"),
    ///             Code::Rejected,
    ///         ));
    ///     }
    /// }
    ///
    /// #[derive(EnvStruct, Debug)]
    /// struct Mail {
    ///     #[env(gate)]
    ///     enabled: bool,
    ///     host: String,
    /// }
    /// #[derive(EnvStruct, Debug)]
    /// #[env(refine = refine_config)]
    /// struct Config {
    ///     mail: Mail,
    /// }
    ///
    /// // the section is off: the error about `APP_MAIL` becomes a warning
    /// let vars = EnvVars::from([
    ///     ("APP_MAIL_ENABLED", "false"),
    ///     ("APP_MAIL_HOST", "localhost"),
    /// ]);
    /// let (config, report) = Config::parse("APP", &vars);
    /// assert!(config.is_some());
    /// assert_eq!(
    ///     (report[0].var(), report[0].code(), report[0].severity()),
    ///     ("APP_MAIL", &Code::Rejected, Severity::Warning)
    /// );
    ///
    /// // the section is on: the same issue is an error
    /// let vars = EnvVars::from([("APP_MAIL_ENABLED", "true"), ("APP_MAIL_HOST", "localhost")]);
    /// let (config, report) = Config::parse("APP", &vars);
    /// assert!(config.is_none());
    /// assert_eq!(
    ///     (report[0].var(), report[0].code(), report[0].severity()),
    ///     ("APP_MAIL", &Code::Rejected, Severity::Error)
    /// );
    /// ```
    pub fn push(&mut self, issue: Issue) {
        self.sink.push_refined(issue);
    }

    /// Records that the value of `field` is rejected, `message` saying why: an error with
    /// [`Code::Rejected`] about the variable `field` reads, softened like any issue
    /// [`push`](Self::push) records. `value` is shown with it; pass `None` for a value that would
    /// not read as it was set (a size or a duration the check sees parsed). About a secret field,
    /// a field inside one or a section marked secret, flattened or not, the issue is hidden like
    /// any its parse records: the value shows as [`SECRET_VALUE`] and the message is dropped,
    /// since it may quote the value.
    ///
    /// A name the struct has no field for is a bug of the check: a debug build panics on it, and a
    /// release build records the rejection, hidden since nothing tells what it is about, about
    /// the struct's prefix, or about `field` as written where the prefix is empty, so it still
    /// stands.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use envstruct::prelude::*;
    ///
    /// fn refine_pool(pool: &Pool, ctx: &mut RefineCtx<'_>) {
    ///     if pool.size == 0 {
    ///         ctx.reject("size", Some(pool.size.to_string()), "must be greater than zero");
    ///     }
    /// }
    ///
    /// #[derive(EnvStruct, Debug)]
    /// #[env(refine = refine_pool)]
    /// struct Pool {
    ///     size: usize,
    /// }
    ///
    /// let vars = EnvVars::from([("APP_SIZE", "0")]);
    /// let (pool, report) = Pool::parse("APP", &vars);
    /// assert!(pool.is_none());
    /// assert_eq!(
    ///     (report[0].var(), report[0].code(), report[0].value()),
    ///     ("APP_SIZE", &Code::Rejected, Some("0"))
    /// );
    /// assert_eq!(report[0].message(), Some("must be greater than zero"));
    /// ```
    pub fn reject(&mut self, field: &str, value: Option<String>, message: impl Into<String>) {
        let var = self.var(field);
        debug_assert!(var.is_some(), "the refined struct has no field `{field}`");
        // hidden by the field, not only by its variable: a section's prefix or a flattened
        // section's, which is the struct's own, is no variable the listing marks
        let secret = var.is_none() || (self.secret_at)(Some(field));
        let var = var.unwrap_or_else(|| match self.prefix {
            "" => field.to_owned(),
            prefix => prefix.to_owned(),
        });
        let issue = Issue::error(var, Code::Rejected).with_message(message);
        let issue = match value {
            Some(value) => issue.with_value(value),
            None => issue,
        };
        let issue = if secret { issue.hidden(false) } else { issue };
        self.push(issue);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_issue_is_small_enough_to_be_an_error_clippy_accepts() {
        // clippy's `result_large_err` flags an error of 128 bytes or more in every `with` parser
        assert!(std::mem::size_of::<Issue>() < 128);
    }

    /// A value up to the limit is shown whole, one character past it is cut and marked, and
    /// `value()` still gives it whole. Catches the limit moved by one either way, the cut
    /// dropped, and the cut taken from `value()` instead of only the text.
    #[test]
    fn a_long_value_is_cut_in_the_text_and_kept_whole_in_value() {
        let at_limit = "a".repeat(SHOWN_VALUE_CHARS);
        let issue = Issue::error("V", Code::Invalid).with_value(at_limit.clone());
        assert_eq!(
            issue.to_string(),
            format!("`V`: value `{at_limit}` does not parse")
        );

        let past = "b".repeat(SHOWN_VALUE_CHARS + 1);
        let issue = Issue::error("V", Code::Rejected).with_value(past.clone());
        let head = "b".repeat(SHOWN_VALUE_CHARS);
        let expected = format!(
            "`V`: value `{head}… ({} characters)` is rejected",
            SHOWN_VALUE_CHARS + 1
        );
        assert_eq!(issue.to_string(), expected);
        assert_eq!(issue.value(), Some(past.as_str()));

        let default = Issue::error("V", Code::InvalidDefault).with_value(past);
        assert!(
            default.to_string().contains(&format!("{head}…")),
            "{default}"
        );
    }

    /// The cut counts characters, not bytes, and lands between two of them: a value of
    /// two-byte characters keeps as many characters as one of ASCII. Catches a byte count,
    /// which would show half as many or cut inside a character.
    #[test]
    fn a_long_value_is_cut_by_characters() {
        let value = "é".repeat(SHOWN_VALUE_CHARS + 10);
        let text = Issue::error("V", Code::Invalid)
            .with_value(value)
            .to_string();
        let head = "é".repeat(SHOWN_VALUE_CHARS);
        assert!(
            text.contains(&format!(
                "`{head}… ({} characters)`",
                SHOWN_VALUE_CHARS + 10
            )),
            "{text}"
        );
    }

    /// A newline in a value shows escaped, so the issue stays one line and a value cannot forge
    /// a line of a `Report`. Catches the escape dropped.
    #[test]
    fn a_control_character_in_a_value_shows_escaped() {
        let issue = Issue::error("V", Code::Invalid).with_value("1\nerror: forged");
        let text = issue.to_string();
        assert_eq!(text, "`V`: value `1\\nerror: forged` does not parse");
        assert_eq!(issue.value(), Some("1\nerror: forged"));
    }

    /// A line separator, a paragraph separator and a text-direction mark show escaped: a log
    /// viewer may break a line at the first two, and the last reorders what a reader sees.
    /// Catches each dropped from the escaped set, which `is_control` alone does not cover.
    #[test]
    fn a_line_separator_and_a_direction_mark_show_escaped() {
        let cases = [
            ("a\u{2028}b", "a\\u{2028}b"),
            ("a\u{2029}b", "a\\u{2029}b"),
            ("a\u{202e}b", "a\\u{202e}b"),
            ("a\u{2066}b", "a\\u{2066}b"),
            ("a\u{200f}b", "a\\u{200f}b"),
            ("a\u{61c}b", "a\\u{61c}b"),
        ];
        for (value, shown) in cases {
            let text = Issue::error("V", Code::Invalid)
                .with_value(value)
                .to_string();
            assert_eq!(text, format!("`V`: value `{shown}` does not parse"));
        }
        // a printable character outside ASCII is shown as it is
        assert_eq!(Shown("é").to_string(), "é");
    }

    #[test]
    fn issue_text_follows_the_table() {
        let cases = [
            (
                Issue::error("V", Code::Missing),
                "`V` is not set or is empty",
            ),
            (
                Issue::error("V", Code::Invalid).with_value("x"),
                "`V`: value `x` does not parse",
            ),
            (Issue::error("V", Code::Invalid), "`V` does not parse"),
            (Issue::error("V", Code::Rejected), "`V` is rejected"),
            (
                Issue::error("V", Code::InvalidDefault).with_value("d"),
                "`V`: default `d` does not parse",
            ),
            (
                Issue::error("V", Code::InvalidDefault),
                "the default of `V` does not parse",
            ),
            (
                Issue::error("V", Code::NotUnicode),
                "`V` is not valid unicode",
            ),
            (
                Issue::error("V", Code::InvalidKey),
                "`V` is not a valid key",
            ),
            (
                Issue::error(
                    "V",
                    Code::DuplicateKey {
                        first: "W".to_owned(),
                    },
                ),
                "`V` gives the same key as `W`",
            ),
            (
                Issue::warning("V", Code::Unknown),
                "`V` is read by no setting",
            ),
            (
                Issue::ignored("V", "W"),
                "`V` has no effect while `W` is not set",
            ),
            (Issue::warning("V", Code::Custom("odd".into())), "`V`: odd"),
            (
                Issue::warning("V", Code::Custom("odd".into())).with_message("says more"),
                "`V`: says more",
            ),
            (
                Issue::error("V", Code::Rejected).with_message("says more"),
                "`V` is rejected: says more",
            ),
            (
                Issue::error("V", Code::Invalid).softened("G"),
                "`V` does not parse (ignored while `G` turns its section off)",
            ),
        ];
        for (issue, text) in cases {
            assert_eq!(issue.to_string(), text);
        }
    }

    #[test]
    fn a_hidden_issue_keeps_names_and_drops_what_may_quote_the_secret() {
        let issue = Issue::error(
            "V",
            Code::DuplicateKey {
                first: "W".to_owned(),
            },
        )
        .with_value("hunter2")
        .with_message("hunter2 again")
        .with_source("hunter2 in the cause")
        .softened("G")
        .hidden(false);
        assert_eq!(issue.value(), Some(SECRET_VALUE));
        assert_eq!(issue.message(), None);
        assert_eq!(issue.gate(), Some("G"));
        assert_eq!(issue.severity(), Severity::Warning);
        assert_eq!(
            issue.code(),
            &Code::DuplicateKey {
                first: "W".to_owned()
            }
        );
        let source = std::error::Error::source(&issue).map(ToString::to_string);
        assert_eq!(source.as_deref(), Some(SECRET_CAUSE));
        assert!(!format!("{} {:?}", issue, issue).contains("hunter2"));

        let bare = Issue::error("V", Code::Invalid).hidden(false);
        assert_eq!(bare.value(), None);
        assert!(std::error::Error::source(&bare).is_none());
    }

    #[test]
    fn report_text_is_one_line_per_issue_with_its_source() {
        let report = Report::from(vec![
            Issue::error("A", Code::Invalid)
                .with_value("x")
                .with_source("bad digit"),
            Issue::warning("B", Code::Unknown),
        ]);
        let text =
            "error: `A`: value `x` does not parse: bad digit\nwarning: `B` is read by no setting";
        assert_eq!(report.to_string(), text);
        assert_eq!(format!("{report:?}"), text);
        assert!(format!("{report:#?}").starts_with('['));
        assert_eq!(Report::default().to_string(), "");
        assert!(report.has_errors());
        assert_eq!(report.errors().count(), 1);
        assert_eq!(report.warnings().count(), 1);
        assert!(!Report::from(vec![Issue::warning("B", Code::Unknown)]).has_errors());
    }

    #[test]
    fn switch_off_drops_missing_softens_errors_and_keeps_invalid_defaults() {
        let mut sink = IssueSink::new();
        let mark = sink.mark();
        sink.push(Issue::error("A", Code::Missing));
        sink.push(Issue::error("B", Code::Invalid));
        sink.push(Issue::error("C", Code::InvalidDefault));
        sink.push(Issue::warning("D", Code::Unknown));
        sink.switch_off(mark, Vec::new(), &[], "G");
        let found: Vec<_> = sink
            .issues()
            .iter()
            .map(|issue| (issue.var(), issue.severity(), issue.gate()))
            .collect();
        assert_eq!(
            found,
            [
                ("B", Severity::Warning, Some("G")),
                ("C", Severity::Error, None),
                ("D", Severity::Warning, None),
            ]
        );
    }

    #[test]
    fn drop_repeats_compares_the_message_too() {
        let mut sink = IssueSink::new();
        let earlier = sink.mark();
        sink.push(Issue::error("A", Code::Rejected).with_message("one"));
        let since = sink.mark();
        sink.push(Issue::error("A", Code::Rejected).with_message("one"));
        sink.push(Issue::error("A", Code::Rejected).with_message("two"));
        sink.drop_repeats(earlier, since);
        let messages: Vec<_> = sink.issues().iter().map(Issue::message).collect();
        assert_eq!(messages, [Some("one"), Some("two")]);
    }
}
