//! Collecting every issue of a parse instead of stopping at the first one.
//!
//! `safe_parse` reads every field, records what is wrong with each as an [`Issue`] and goes on, so
//! a configuration with three mistakes shows all three at once. An issue shows the value that does
//! not parse, and its cause, the parser's own error, may quote it too. The value of a
//! `#[env(secret)]` variable is shown nowhere: the issue holds [`SECRET_VALUE`] instead, and the
//! parser's error is replaced.
//!
//! Two attributes shape the result:
//! - `#[env(gate)]` on a switch field: while the switch is off, the issues of its section are
//!   softened to [`Severity::Warning`], since nothing reads the section, and the section is still
//!   built, a field that failed taking `Default::default()`;
//! - `#[env(refine = path)]` on a struct: a check across its fields, run once the struct is built,
//!   that reports through a [`RefineCtx`].

use crate::*;

/// How much an issue weighs: an error fails the parse, a warning only reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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
pub fn has_errors(issues: &[Box<dyn Issue>]) -> bool {
    issues
        .iter()
        .any(|issue| issue.severity() == Severity::Error)
}

/// The kinds of [`BasicIssue`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BasicCode {
    /// A variable with no default is not set.
    Missing,
    /// A variable's value does not parse.
    Invalid,
    /// A field's default does not parse: a fault of the program, never softened.
    InvalidDefault,
    /// A variable's value is not valid unicode.
    NotUnicode,
    /// A map's key does not parse.
    InvalidKey,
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
            BasicCode::InvalidDefault => "invalid_default",
            BasicCode::NotUnicode => "not_unicode",
            BasicCode::InvalidKey => "invalid_key",
            BasicCode::Unknown => "unknown",
            BasicCode::Ignored { .. } => "ignored",
        }
    }
}

/// The library's own issue: what the derive, the parse types and [`EnvStructIssues::unknown_vars`]
/// find.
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
            BasicCode::Missing => write!(f, "`{var}` is not set"),
            BasicCode::Invalid => match &self.value {
                Some(value) => write!(f, "`{var}`: value `{value}` does not parse"),
                None => write!(f, "`{var}` does not parse"),
            },
            BasicCode::InvalidDefault => match &self.value {
                Some(value) => write!(f, "`{var}`: default `{value}` does not parse"),
                None => write!(f, "the default of `{var}` does not parse"),
            },
            BasicCode::NotUnicode => write!(f, "`{var}` is not valid unicode"),
            BasicCode::InvalidKey => write!(f, "`{var}` is not a valid key"),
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
        if code == BasicCode::Missing.as_str() {
            write!(f, "`{var}` is not set")
        } else if code == BasicCode::Invalid.as_str() && self.had_value {
            write!(f, "`{var}`: value `{SECRET_VALUE}` does not parse")
        } else if code == BasicCode::Invalid.as_str() {
            write!(f, "`{var}` does not parse")
        } else if code == BasicCode::InvalidDefault.as_str() && self.had_value {
            write!(f, "`{var}`: default `{SECRET_VALUE}` does not parse")
        } else if code == BasicCode::InvalidDefault.as_str() {
            write!(f, "the default of `{var}` does not parse")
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

/// An error recorded while its section was switched off: a warning, its original issue the cause.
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
/// It also knows which variables lie in a section switched off, so an error about one of them is
/// softened when it is recorded, whoever records it: the field's own parse, or a `refine` of an
/// enclosing struct.
#[derive(Debug, Default)]
pub struct IssueSink {
    issues: Issues,
    inactive: Vec<Inactive>,
    /// Variables more than one field reads: an error about one is never softened, since a field
    /// outside the section switched off may be the one that reported it.
    shared: Vec<String>,
    /// How many `#[env(secret)]` fields enclose the one being parsed: while any does, an error
    /// recorded hides its value.
    secret: usize,
}

#[derive(Debug)]
struct Inactive {
    /// A variable name, or a map's `PREFIX_*` pattern.
    name: String,
    gate: String,
}

/// Whether the field name `pattern` reads `var`: a map's `PREFIX_*` reads every name under its
/// prefix.
fn reads(pattern: &str, var: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => var.starts_with(prefix),
        None => pattern == var,
    }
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

    /// Records `issue`; an error about a variable of a section switched off is recorded as
    /// [`Softened`]. A default that does not parse is a fault of the program and stays an
    /// error.
    ///
    /// Inside a `#[env(secret)]` field every issue is recorded by its variable, code and severity
    /// only, with the library's own text, whoever records it: the derive, a parse type written by
    /// hand, or a `refine` of a struct below the field. Its value, cause and text may quote the
    /// secret.
    pub fn push_boxed(&mut self, issue: Box<dyn Issue>) {
        let issue = if self.secret > 0 {
            Box::new(Hidden::of(&*issue))
        } else {
            issue
        };
        let softens = issue.severity() == Severity::Error
            && issue.code() != BasicCode::InvalidDefault.as_str()
            && !self.shared.iter().any(|name| reads(name, issue.var()));
        let gate = self
            .inactive
            .iter()
            .find(|inactive| softens && reads(&inactive.name, issue.var()))
            .map(|inactive| inactive.gate.clone());
        match gate {
            Some(gate) => self.issues.push(Box::new(Softened { inner: issue, gate })),
            None => self.issues.push(issue),
        }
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

    /// Marks the variables of `entries` but `gates` as switched off by `gate`. Called by the
    /// derive.
    #[doc(hidden)]
    pub fn mark_inactive(&mut self, entries: Vec<EnvEntry>, gates: &[String], gate: &str) {
        let inactive = entries
            .into_iter()
            .filter(|entry| !gates.contains(&entry.name))
            .map(|entry| Inactive {
                name: entry.name,
                gate: gate.to_owned(),
            });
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
/// with every field parsed; a struct with a field that failed is not built, and its check does not
/// run.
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
    pub fn var(&self, field: &str) -> Option<String> {
        (self.env_var)(self.prefix, field)
    }

    /// Records `issue`; an error about a variable of a section switched off is softened.
    pub fn push(&mut self, issue: impl Issue) {
        self.sink.push(issue);
    }
}

/// Parsing that collects every issue, for every type the derive implements.
pub trait EnvStructIssues: EnvParseNested {
    /// Parses every field of `vars` under `prefix`, recording each issue and going on.
    ///
    /// Returns the value only when no issue is an error, with every issue found, warnings included.
    fn safe_parse(vars: &EnvVars, prefix: impl AsRef<str>) -> (Option<Self>, Issues)
    where
        Self: Sized,
    {
        let prefix = prefix.as_ref();
        let mut sink = IssueSink::new();
        let entries = Self::get_env_entries(prefix, None);
        let entries = collected(entries, &mut sink);
        if let Some(entries) = entries {
            let mut names: Vec<String> = entries.into_iter().map(|entry| entry.name).collect();
            names.sort();
            let shared = names.windows(2).filter_map(|pair| match pair {
                [first, second] if first == second => Some(first.clone()),
                _ => None,
            });
            sink.shared.extend(shared);
            sink.shared.dedup();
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
            .map(|(name, _)| name.to_string_lossy().into_owned())
            .filter(|name| name.starts_with(namespace))
            .filter(|name| !known.iter().any(|pattern| reads(pattern, name)))
            .map(|name| BasicIssue::new(name, BasicCode::Unknown, Severity::Warning))
            .collect();
        Ok(unknown)
    }
}

impl<T: EnvParseNested> EnvStructIssues for T {}
