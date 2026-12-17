//! Collecting every issue of a parse instead of stopping at the first one.
//!
//! `safe_parse` reads every field, records what is wrong with each as an [`Issue`] and goes on, so
//! a configuration with three mistakes shows all three at once. An issue shows the value that does
//! not parse, and its cause, the parser's own error, may quote it too. The value of a
//! `#[env(secret)]` variable is shown nowhere: the issue holds [`SECRET_VALUE`] instead, and the
//! parser's error is replaced.
//!
//! Two attributes shape the result:
//! - `#[env(gate)]` on a switch field: while the switch is off nothing reads its section, so what
//!   was recorded while the section was parsed is switched off: an unset variable is not reported,
//!   any other error becomes a [`Severity::Warning`] ([`Softened`]), and a default that does not
//!   parse stays an error. The section is still built, a field that failed taking its declared
//!   default, else `Default::default()`; a declared default that cannot build the field is an
//!   error;
//! - `#[env(refine = path)]` on a struct: a check across its fields, run once each of its own
//!   fields parsed, that reports through a [`RefineCtx`]. A section below that is off may hold
//!   stand-ins, so a check that reads one looks at its switch. An error a `refine` records about a
//!   variable, or a prefix, that only sections switched off read becomes a warning; a variable a
//!   field still on reads stays an error (under `safe_parse`, which lists the fields). The switch
//!   of a section off counts as off for an error about the section's prefix, but an error about the
//!   switch's own variable stays an error, and so does one about the prefix of a section whose
//!   switch is flattened, since that prefix is the switch's variable.

use crate::*;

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
/// let (_, issues) = Config::safe_parse(&EnvVars::from([("APP_PORT", "http")]), "APP");
/// let name = match issues[0].severity() {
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

/// One finding of a parse.
///
/// The library reads an issue only through these methods, never by downcasting it, so an
/// application may record issues of its own type (see [`RefineCtx::push`]). Its cause, when it has
/// one, is [`std::error::Error::source`].
///
/// # Examples
///
/// An application records an issue of its own type from a `refine` check.
///
/// ```rust
/// use envstruct::prelude::*;
///
/// #[derive(Debug)]
/// struct Deprecated {
///     var: String,
/// }
/// impl std::fmt::Display for Deprecated {
///     fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
///         write!(f, "`{}` is deprecated", self.var)
///     }
/// }
/// impl std::error::Error for Deprecated {}
/// impl Issue for Deprecated {
///     fn var(&self) -> &str {
///         &self.var
///     }
///     fn code(&self) -> &str {
///         "deprecated"
///     }
///     fn severity(&self) -> Severity {
///         Severity::Warning
///     }
/// }
/// fn refine_config(config: &Config, ctx: &mut RefineCtx<'_>) {
///     if config.timeout.is_some() {
///         ctx.push(Deprecated {
///             var: ctx.var("timeout").unwrap(),
///         });
///     }
/// }
/// #[derive(EnvStruct, Debug)]
/// #[env(refine = refine_config)]
/// struct Config {
///     timeout: Option<u32>, // deprecated: set means a warning
/// }
/// let (config, issues) = Config::safe_parse(&EnvVars::from([("APP_TIMEOUT", "5")]), "APP");
/// assert!(config.is_some()); // a warning does not fail the parse
/// assert_eq!(issues.len(), 1);
/// assert_eq!(
///     (
///         issues[0].var(),
///         issues[0].code(),
///         issues[0].severity(),
///         issues[0].to_string()
///     ),
///     (
///         "APP_TIMEOUT",
///         "deprecated",
///         Severity::Warning,
///         "`APP_TIMEOUT` is deprecated".to_owned()
///     )
/// );
/// ```
pub trait Issue: std::error::Error + Send + Sync + 'static {
    /// The full name of the variable the issue is about.
    fn var(&self) -> &str;

    /// A stable machine-readable word for the kind of issue, e.g. `missing`, `invalid`.
    fn code(&self) -> &str;

    /// Whether the issue fails the parse.
    fn severity(&self) -> Severity;

    /// The value the issue is about, when it has one: the value that does not parse, or
    /// [`SECRET_VALUE`] for a `#[env(secret)]` variable.
    fn value(&self) -> Option<&str> {
        None
    }
}

/// The issues of one parse, in the order they were found.
pub type Issues = Vec<Box<dyn Issue>>;

/// Returns `true` if any of `issues` is an error.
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
/// let (_, issues) = Config::safe_parse(&EnvVars::from([("APP_PORT", "http")]), "APP");
/// assert!(has_errors(&issues)); // `http` does not parse
///
/// let (_, issues) = Config::safe_parse(&EnvVars::from([("APP_PORT", "80")]), "APP");
/// assert!(issues.is_empty());
/// assert!(!has_errors(&issues));
/// ```
pub fn has_errors(issues: &[Box<dyn Issue>]) -> bool {
    issues
        .iter()
        .any(|issue| issue.severity() == Severity::Error)
}

/// The kinds of [`BasicIssue`].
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
/// let (_, issues) = Config::safe_parse(&EnvVars::from([("OTHER", "1")]), "APP");
/// assert_eq!(issues[0].code(), BasicCode::Missing.as_str()); // `APP_HOST` is not set
/// assert_eq!(BasicCode::Missing.as_str(), "missing"); // the stable word it reports
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum BasicCode {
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
}

impl BasicCode {
    /// The word [`Issue::code`] returns for this kind.
    pub fn as_str(&self) -> &'static str {
        match self {
            BasicCode::Missing => "missing",
            BasicCode::Invalid => "invalid",
            BasicCode::Rejected => "rejected",
            BasicCode::InvalidDefault => "invalid_default",
            BasicCode::NotUnicode => "not_unicode",
            BasicCode::InvalidKey => "invalid_key",
            BasicCode::DuplicateKey { .. } => "duplicate_key",
            BasicCode::Unknown => "unknown",
            BasicCode::Ignored { .. } => "ignored",
        }
    }
}

/// The library's own issue: what the derive, the parse types and [`EnvStructIssues::unknown_vars`]
/// find.
///
/// # Examples
///
/// ```rust
/// use envstruct::prelude::*;
///
/// let issue = BasicIssue::new("APP_PORT", BasicCode::Rejected, Severity::Error).with_value("0");
/// assert_eq!(issue.var(), "APP_PORT");
/// assert_eq!(issue.code(), "rejected");
/// assert_eq!(issue.severity(), Severity::Error);
/// assert_eq!(issue.value(), Some("0"));
/// assert_eq!(issue.kind(), &BasicCode::Rejected);
/// assert_eq!(issue.to_string(), "`APP_PORT`: value `0` is rejected");
/// ```
#[derive(Debug)]
pub struct BasicIssue {
    var: String,
    code: BasicCode,
    severity: Severity,
    value: Option<String>,
    source: Option<BoxError>,
}

impl BasicIssue {
    /// An issue about `var`, with no value and no cause.
    pub fn new(var: impl Into<String>, code: BasicCode, severity: Severity) -> Self {
        Self {
            var: var.into(),
            code,
            severity,
            value: None,
            source: None,
        }
    }

    /// A warning that `var` is set but has no effect while `without` is not.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use envstruct::prelude::*;
    ///
    /// let issue = BasicIssue::ignored("APP_TLS_CERT", "APP_TLS_ENABLED");
    /// assert_eq!(issue.code(), "ignored");
    /// assert_eq!(issue.severity(), Severity::Warning);
    /// assert_eq!(
    ///     issue.to_string(),
    ///     "`APP_TLS_CERT` has no effect while `APP_TLS_ENABLED` is not set"
    /// );
    /// ```
    pub fn ignored(var: impl Into<String>, without: impl Into<String>) -> Self {
        Self::new(
            var,
            BasicCode::Ignored {
                without: without.into(),
            },
            Severity::Warning,
        )
    }

    /// The same issue about `value`.
    pub fn with_value(mut self, value: impl Into<String>) -> Self {
        self.value = Some(value.into());
        self
    }

    /// The same issue with `source` as its cause.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use envstruct::prelude::*;
    ///
    /// let err = "x".parse::<u16>().unwrap_err();
    /// let text = err.to_string();
    /// let issue = BasicIssue::new("APP_PORT", BasicCode::Invalid, Severity::Error)
    ///     .with_value("x")
    ///     .with_source(err);
    /// let source = std::error::Error::source(&issue).expect("the issue keeps its cause");
    /// assert_eq!(source.to_string(), text); // the ParseIntError's own text
    /// ```
    pub fn with_source(mut self, source: impl Into<BoxError>) -> Self {
        self.source = Some(source.into());
        self
    }

    /// The kind of the issue.
    pub fn kind(&self) -> &BasicCode {
        &self.code
    }
}

impl std::fmt::Display for BasicIssue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let var = &self.var;
        match &self.code {
            BasicCode::Missing => write!(f, "`{var}` is not set or is empty"),
            BasicCode::Invalid => match &self.value {
                Some(value) => write!(f, "`{var}`: value `{value}` does not parse"),
                None => write!(f, "`{var}` does not parse"),
            },
            BasicCode::Rejected => match &self.value {
                Some(value) => write!(f, "`{var}`: value `{value}` is rejected"),
                None => write!(f, "`{var}` is rejected"),
            },
            BasicCode::InvalidDefault => match &self.value {
                Some(value) => write!(f, "`{var}`: default `{value}` does not parse"),
                None => write!(f, "the default of `{var}` does not parse"),
            },
            BasicCode::NotUnicode => write!(f, "`{var}` is not valid unicode"),
            BasicCode::InvalidKey => write!(f, "`{var}` is not a valid key"),
            BasicCode::DuplicateKey { first } => {
                write!(f, "`{var}` gives the same key as `{first}`")
            }
            BasicCode::Unknown => write!(f, "`{var}` is read by no setting"),
            BasicCode::Ignored { without } => {
                write!(f, "`{var}` has no effect while `{without}` is not set")
            }
        }
    }
}

impl std::error::Error for BasicIssue {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source
            .as_deref()
            .map(|source| source as &(dyn std::error::Error + 'static))
    }
}

impl Issue for BasicIssue {
    fn var(&self) -> &str {
        &self.var
    }

    fn code(&self) -> &str {
        self.code.as_str()
    }

    fn severity(&self) -> Severity {
        self.severity
    }

    fn value(&self) -> Option<&str> {
        self.value.as_deref()
    }
}

/// The value is kept; recorded inside a `#[env(secret)]` field, it is hidden by the
/// [`IssueSink`].
impl From<EnvStructError> for BasicIssue {
    fn from(err: EnvStructError) -> Self {
        match err {
            EnvStructError::ParseEnvError {
                var_name,
                var_value,
                source,
            } => Self::new(var_name, BasicCode::Invalid, Severity::Error)
                .with_value(var_value)
                .with_source(source),
            EnvStructError::ParseDefaultError {
                var_name,
                var_value,
                source,
            } => Self::new(var_name, BasicCode::InvalidDefault, Severity::Error)
                .with_value(var_value)
                .with_source(source),
            EnvStructError::MissingEnvVar(var_name) => {
                Self::new(var_name, BasicCode::Missing, Severity::Error)
            }
            EnvStructError::InvalidKeyFormat(var_name) => {
                Self::new(var_name, BasicCode::InvalidKey, Severity::Error)
            }
            EnvStructError::InvalidVarFormat(var_name) => {
                Self::new(var_name, BasicCode::NotUnicode, Severity::Error)
            }
            EnvStructError::DuplicateKey { var_name, first } => {
                Self::new(var_name, BasicCode::DuplicateKey { first }, Severity::Error)
            }
        }
    }
}

/// An issue recorded inside a `#[env(secret)]` field. Only its variable, code and severity are
/// kept, and its text is the library's own: the original's value, cause and text, any of which
/// may quote the secret, are dropped. It has [`SECRET_VALUE`] for a value and a fixed cause where
/// the original had them.
#[derive(Debug)]
struct Hidden {
    var: String,
    code: String,
    severity: Severity,
    had_value: bool,
    had_source: bool,
}

impl Hidden {
    fn of(issue: &dyn Issue) -> Self {
        Self {
            var: issue.var().to_owned(),
            code: issue.code().to_owned(),
            severity: issue.severity(),
            had_value: issue.value().is_some(),
            had_source: issue.source().is_some(),
        }
    }
}

impl std::fmt::Display for Hidden {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let var = &self.var;
        let code = self.code.as_str();
        // the word of a code that holds a name; a `Hidden` issue keeps only the word, so its text
        // cannot name the earlier variable
        let duplicate_key = BasicCode::DuplicateKey {
            first: String::new(),
        };
        if code == BasicCode::Missing.as_str() {
            write!(f, "`{var}` is not set or is empty")
        } else if code == BasicCode::Invalid.as_str() && self.had_value {
            write!(f, "`{var}`: value `{SECRET_VALUE}` does not parse")
        } else if code == BasicCode::Invalid.as_str() {
            write!(f, "`{var}` does not parse")
        } else if code == BasicCode::InvalidDefault.as_str() && self.had_value {
            write!(f, "`{var}`: default `{SECRET_VALUE}` does not parse")
        } else if code == BasicCode::InvalidDefault.as_str() {
            write!(f, "the default of `{var}` does not parse")
        } else if code == BasicCode::Rejected.as_str() && self.had_value {
            write!(f, "`{var}`: value `{SECRET_VALUE}` is rejected")
        } else if code == BasicCode::Rejected.as_str() {
            write!(f, "`{var}` is rejected")
        } else if code == duplicate_key.as_str() {
            write!(f, "`{var}` gives the same key as another variable")
        } else if code == BasicCode::NotUnicode.as_str() {
            write!(f, "`{var}` is not valid unicode")
        } else {
            write!(f, "`{var}`: {code}")
        }
    }
}

/// The cause of a [`Hidden`] issue, in place of the original one.
#[derive(Debug)]
struct SecretCause;

impl std::fmt::Display for SecretCause {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(SECRET_CAUSE)
    }
}

impl std::error::Error for SecretCause {}

impl std::error::Error for Hidden {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.had_source
            .then_some(&SecretCause as &(dyn std::error::Error + 'static))
    }
}

impl Issue for Hidden {
    fn var(&self) -> &str {
        &self.var
    }

    fn code(&self) -> &str {
        &self.code
    }

    fn severity(&self) -> Severity {
        self.severity
    }

    fn value(&self) -> Option<&str> {
        self.had_value.then_some(SECRET_VALUE)
    }
}

/// An error recorded while its section, switched off, was parsed, or an error a `refine` of an
/// enclosing struct recorded about a variable of that section: a warning, its original issue the
/// cause.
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
/// let (config, issues) = Config::safe_parse(&vars, "APP");
/// assert_eq!(
///     config.expect("the off section is still built").mail.port,
///     25
/// );
/// assert_eq!(issues.len(), 1);
/// assert_eq!(
///     (issues[0].var(), issues[0].code(), issues[0].severity()),
///     ("APP_MAIL_PORT", "invalid", Severity::Warning)
/// );
/// assert_eq!(
///     issues[0].to_string(),
///     "`APP_MAIL_PORT` is ignored while `APP_MAIL_ENABLED` turns its section off"
/// );
/// assert!(std::error::Error::source(&*issues[0]).is_some()); // the original error
/// ```
#[derive(Debug)]
pub struct Softened {
    inner: Box<dyn Issue>,
    gate: String,
}

impl Softened {
    /// The issue as it was recorded.
    pub fn inner(&self) -> &dyn Issue {
        &*self.inner
    }

    /// The switch that turned the section off.
    pub fn gate(&self) -> &str {
        &self.gate
    }
}

impl std::fmt::Display for Softened {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "`{}` is ignored while `{}` turns its section off",
            self.inner.var(),
            self.gate
        )
    }
}

impl std::error::Error for Softened {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&*self.inner)
    }
}

impl Issue for Softened {
    fn var(&self) -> &str {
        self.inner.var()
    }

    fn code(&self) -> &str {
        self.inner.code()
    }

    fn severity(&self) -> Severity {
        Severity::Warning
    }

    fn value(&self) -> Option<&str> {
        self.inner.value()
    }
}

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
/// let (config, issues) = Config::safe_parse(&EnvVars::from([("OTHER", "1")]), "APP");
/// assert!(config.is_none());
/// assert_eq!(
///     (issues[0].var(), issues[0].code()),
///     ("APP_FTPS_PORT", "missing")
/// );
///
/// // the section off: its unset variables are not reported
/// let (config, issues) = Config::safe_parse(&EnvVars::from([("APP_FTPS", "false")]), "APP");
/// assert_eq!(config.expect("the off section is still built").ftps.port, 0);
/// assert!(issues.is_empty());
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

/// Where a parse records its issues.
///
/// A sink serves one parse: it remembers the sections it switched off, so a second parse recorded
/// into the same sink would have `refine` errors about those variables softened. Use a new sink
/// for each parse.
///
/// A section switched off is softened by scope: what was recorded while it was parsed is switched
/// off once it is done. Its variables are then remembered, so an error a `refine` of an enclosing
/// struct records about one of them is softened too, unless a field still on reads that variable;
/// only `safe_parse` lists the fields, so a sink a parse is called with directly cannot tell.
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
/// let issues = sink.into_issues(); // the issues, in the order found
/// assert_eq!(issues[0].code(), "invalid");
/// ```
#[derive(Debug, Default)]
pub struct IssueSink {
    issues: Issues,
    /// The variables of the sections switched off so far, for a `refine` of an enclosing struct.
    inactive: Vec<Inactive>,
    /// The variables every field reads, a map's `PREFIX_*` included, listed by `safe_parse`: an
    /// error a `refine` records about a variable is softened only when every name listed that
    /// covers it belongs to a section switched off, so a variable a field still on reads stays an
    /// error.
    listed: Vec<String>,
    /// How many `#[env(secret)]` fields enclose the one being parsed: while any does, an error
    /// recorded hides its value.
    secret: usize,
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
fn is_invalid_default(issue: &dyn Issue) -> bool {
    issue.severity() == Severity::Error && issue.code() == BasicCode::InvalidDefault.as_str()
}

/// Whether two issues say the same: severity, code, text and cause.
fn same_issue(a: &dyn Issue, b: &dyn Issue) -> bool {
    a.severity() == b.severity()
        && a.code() == b.code()
        && a.to_string() == b.to_string()
        && a.source().map(ToString::to_string) == b.source().map(ToString::to_string)
}

impl IssueSink {
    /// An empty sink.
    pub fn new() -> Self {
        Self::default()
    }

    /// Records `issue`.
    pub fn push(&mut self, issue: impl Issue) {
        self.push_boxed(Box::new(issue));
    }

    /// Records `issue`.
    ///
    /// Inside a `#[env(secret)]` field every issue is recorded by its variable, code and severity
    /// only, with the library's own text, whoever records it: the derive, a parse type written by
    /// hand, or a `refine` of a struct below the field. Its value, cause and text may quote the
    /// secret.
    pub fn push_boxed(&mut self, issue: Box<dyn Issue>) {
        let issue = self.hidden(issue);
        self.issues.push(issue);
    }

    /// `issue` as recorded: inside a `#[env(secret)]` field, its variable, code and severity only.
    fn hidden(&self, issue: Box<dyn Issue>) -> Box<dyn Issue> {
        if self.secret > 0 {
            Box::new(Hidden::of(&*issue))
        } else {
            issue
        }
    }

    /// Records `issue` for a `refine`: an error about a variable, or a prefix, that only sections
    /// switched off read is recorded as [`Softened`], except a default that does not parse. A
    /// variable a field still on reads stays an error, and so does one about a switch's own
    /// variable, even where the fields are not listed.
    fn push_refined(&mut self, issue: Box<dyn Issue>) {
        let issue = self.hidden(issue);
        let about_switch = self
            .inactive
            .iter()
            .any(|inactive| inactive.switch && inactive.name == issue.var());
        let softens = issue.severity() == Severity::Error
            && !is_invalid_default(&*issue)
            && !about_switch
            && self.only_inactive_cover(issue.var());
        let gate = self
            .inactive
            .iter()
            .find(|inactive| softens && covers(&inactive.name, issue.var()))
            .map(|inactive| inactive.gate.clone());
        match gate {
            Some(gate) => self.issues.push(Box::new(Softened { inner: issue, gate })),
            None => self.issues.push(issue),
        }
    }

    /// Whether every field `safe_parse` listed that covers `var` is switched off: no field still on
    /// reads it. A name listed several times must be inactive as many times.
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

    /// Starts the parse of a `#[env(secret)]` field. Called by the derive.
    #[doc(hidden)]
    pub fn enter_secret(&mut self) {
        self.secret += 1;
    }

    /// Ends the parse of a `#[env(secret)]` field. Called by the derive.
    #[doc(hidden)]
    pub fn leave_secret(&mut self) {
        self.secret = self.secret.saturating_sub(1);
    }

    /// The position of the sink now, where a struct's parse starts. Called by the derive.
    #[doc(hidden)]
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
    #[doc(hidden)]
    pub fn keep_stand_in(
        &mut self,
        stand_in: IssueSink,
        var: &str,
        default: Option<&str>,
        built: bool,
    ) {
        let before = self.issues.len();
        let kept = stand_in
            .into_issues()
            .into_iter()
            .filter(|issue| is_invalid_default(&**issue));
        for issue in kept {
            self.push_boxed(issue);
        }
        if !built && self.issues.len() == before {
            let issue = BasicIssue::new(var, BasicCode::InvalidDefault, Severity::Error);
            let issue = match default {
                Some(default) => issue.with_value(default),
                None => issue,
            };
            self.push(issue);
        }
    }

    /// Drops each issue recorded since `since` that repeats one recorded between `earlier` and
    /// `since`: the same severity, code, text and cause. A stand-in parsing a default its field
    /// already failed on records the same error again. Called by the derive.
    #[doc(hidden)]
    pub fn drop_repeats(&mut self, earlier: SinkMark, since: SinkMark) {
        let start = since.issues.min(self.issues.len());
        let recorded = self.issues.split_off(start);
        let first = earlier.issues.min(start);
        for issue in recorded {
            let before = self.issues.get(first..start).unwrap_or_default();
            let repeated = before.iter().any(|kept| same_issue(&**kept, &*issue));
            if !repeated {
                self.issues.push(issue);
            }
        }
    }

    /// Switches off what was recorded since `mark` for the section `gate` turned off: an error
    /// with code `missing` is dropped; an error with code `invalid_default` stays an error; any
    /// other error becomes [`Softened`]; a warning stays as it is. Then remembers the
    /// variables of `entries` as inactive, `gates` as the section's switches, for issues a `refine`
    /// of an enclosing struct records later. Called by the derive.
    #[doc(hidden)]
    pub fn switch_off(
        &mut self,
        mark: SinkMark,
        entries: Vec<EnvEntry>,
        gates: &[String],
        gate: &str,
    ) {
        let recorded = self.issues.split_off(mark.issues.min(self.issues.len()));
        for issue in recorded {
            if issue.severity() == Severity::Warning || is_invalid_default(&*issue) {
                self.issues.push(issue);
            } else if issue.code() != BasicCode::Missing.as_str() {
                self.issues.push(Box::new(Softened {
                    inner: issue,
                    gate: gate.to_owned(),
                }));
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
    pub fn issues(&self) -> &[Box<dyn Issue>] {
        &self.issues
    }

    /// The issues recorded, in order.
    pub fn into_issues(self) -> Issues {
        self.issues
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
///         ctx.push(BasicIssue::ignored(
///             ctx.var("cert").unwrap(),
///             ctx.var("enabled").unwrap(),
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
/// let (tls, issues) = Tls::safe_parse(&vars, "APP");
/// assert!(tls.is_some()); // a warning does not fail the parse
/// assert_eq!(issues.len(), 1);
/// assert_eq!(
///     (issues[0].var(), issues[0].code(), issues[0].severity()),
///     ("APP_CERT", "ignored", Severity::Warning)
/// );
/// ```
pub struct RefineCtx<'a> {
    prefix: &'a str,
    sink: &'a mut IssueSink,
    env_var: fn(&str, &str) -> Option<String>,
}

impl<'a> RefineCtx<'a> {
    /// A context for the struct read under `prefix`, naming its fields' variables with `env_var`,
    /// the struct's `EnvParseNested::env_var`. Called by the derive.
    #[doc(hidden)]
    pub fn new(
        prefix: &'a str,
        sink: &'a mut IssueSink,
        env_var: fn(&str, &str) -> Option<String>,
    ) -> Self {
        Self {
            prefix,
            sink,
            env_var,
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
    ///         ctx.push(BasicIssue::ignored(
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
    /// let (_, issues) = Config::safe_parse(&vars, "APP");
    /// assert_eq!(
    ///     issues[0].to_string(),
    ///     "`APP_S3_PORT` has no effect while `APP_HOST` is not set"
    /// );
    /// ```
    pub fn var(&self, field: &str) -> Option<String> {
        (self.env_var)(self.prefix, field)
    }

    /// Records `issue`; an error about a variable, or a prefix, that only sections switched off
    /// read is softened, except a default that does not parse. A variable a field still on reads
    /// stays an error (under `safe_parse`, which lists the fields).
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
    ///         ctx.push(BasicIssue::new(
    ///             ctx.var("mail").expect("Config has mail"),
    ///             BasicCode::Rejected,
    ///             Severity::Error,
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
    /// let (config, issues) = Config::safe_parse(&vars, "APP");
    /// assert!(config.is_some());
    /// assert_eq!(
    ///     (issues[0].var(), issues[0].code(), issues[0].severity()),
    ///     ("APP_MAIL", "rejected", Severity::Warning)
    /// );
    ///
    /// // the section is on: the same issue is an error
    /// let vars = EnvVars::from([("APP_MAIL_ENABLED", "true"), ("APP_MAIL_HOST", "localhost")]);
    /// let (config, issues) = Config::safe_parse(&vars, "APP");
    /// assert!(config.is_none());
    /// assert_eq!(
    ///     (issues[0].var(), issues[0].code(), issues[0].severity()),
    ///     ("APP_MAIL", "rejected", Severity::Error)
    /// );
    /// ```
    pub fn push(&mut self, issue: impl Issue) {
        self.sink.push_refined(Box::new(issue));
    }
}

/// Parsing that collects every issue, for every type the derive implements.
pub trait EnvStructIssues: EnvParseNested {
    /// Parses every field of `vars` under `prefix`, recording each issue and going on.
    ///
    /// Returns the value only when no issue is an error, with every issue found, warnings included.
    /// The fields' variables are listed first, so that an error a `refine` records about a variable
    /// a field still on reads is not softened; a failure to list them is an error.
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
    ///     #[env(default = 4)]
    ///     workers: u8,
    /// }
    ///
    /// // every issue is reported, not only the first failure
    /// let vars = EnvVars::from([("APP_PORT", "http")]);
    /// let (config, issues) = Config::safe_parse(&vars, "APP");
    /// assert!(config.is_none()); // an error fails the parse
    /// let found: Vec<(&str, &str)> = issues
    ///     .iter()
    ///     .map(|issue| (issue.var(), issue.code()))
    ///     .collect();
    /// assert_eq!(found, [("APP_HOST", "missing"), ("APP_PORT", "invalid")]);
    ///
    /// let vars = EnvVars::from([("APP_HOST", "db"), ("APP_PORT", "5432")]);
    /// let (config, issues) = Config::safe_parse(&vars, "APP");
    /// assert_eq!(config.expect("no errors").workers, 4); // the declared default applies
    /// assert!(issues.is_empty());
    /// ```
    fn safe_parse(vars: &EnvVars, prefix: impl AsRef<str>) -> (Option<Self>, Issues)
    where
        Self: Sized,
    {
        let prefix = prefix.as_ref();
        let mut sink = IssueSink::new();
        let entries = Self::get_env_entries(prefix, None);
        let entries = collected(entries, &mut sink);
        if let Some(entries) = entries {
            sink.listed = entries.into_iter().map(|entry| entry.name).collect();
        }
        let value = Self::collect_from_env_vars(vars, prefix, None, &mut sink);
        let issues = sink.into_issues();
        let value = value.filter(|_| !has_errors(&issues));
        (value, issues)
    }

    /// The variables of `vars` whose name starts with `namespace` and that no field under `prefix`
    /// reads, each a [`BasicCode::Unknown`] warning. A map's `PREFIX_*` reads every name under
    /// its prefix.
    ///
    /// # Errors
    ///
    /// Returns an `EnvStructError` if the fields' names cannot be listed.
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
    /// let vars = EnvVars::from([
    ///     ("APP_PORT", "80"),
    ///     ("APP_PROT", "81"), // a typo: no field reads it
    ///     ("OTHER", "1"),     // outside the namespace, so not listed
    /// ]);
    /// let unknown = Config::unknown_vars(&vars, "APP", "APP_").unwrap();
    /// assert_eq!(unknown.len(), 1);
    /// assert_eq!(
    ///     (unknown[0].var(), unknown[0].code(), unknown[0].severity()),
    ///     ("APP_PROT", "unknown", Severity::Warning)
    /// );
    /// ```
    fn unknown_vars(
        vars: &EnvVars,
        prefix: impl AsRef<str>,
        namespace: &str,
    ) -> Result<Vec<BasicIssue>, EnvStructError> {
        let known: Vec<String> = Self::get_env_entries(prefix, None)?
            .into_iter()
            .map(|entry| entry.name)
            .collect();
        let unknown = vars
            .vars_os()
            // an empty value counts as unset: a variable left empty by compose or Helm is not a
            // variable the program was meant to read, so it is not unknown either
            .filter(|(_, value)| value_is_set(value))
            .map(|(name, _)| name.to_string_lossy().into_owned())
            .filter(|name| name.starts_with(namespace))
            .filter(|name| !known.iter().any(|pattern| reads(pattern, name)))
            .map(|name| BasicIssue::new(name, BasicCode::Unknown, Severity::Warning))
            .collect();
        Ok(unknown)
    }
}

impl<T: EnvParseNested> EnvStructIssues for T {}
