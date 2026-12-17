// catches: the derive naming a prelude item by a bare name. `mod shadowed` puts its own `Option`,
// `Vec`, `Result`, `Default`, `AsRef`, `vec!` and the `Level::{None, Some, Ok, Err}` variants in
// scope around the derived items, and a glob import outranks the std prelude: any bare name in the
// generated code then resolves to these instead of the prelude and the crate does not compile.
#![allow(dead_code)]

use envstruct::prelude::*;

mod shadowed {
    use envstruct::prelude::*;

    #[allow(dead_code)]
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub enum Level {
        None,
        Some,
        Ok,
        Err,
    }

    #[allow(unused_imports)]
    use Level::*;

    #[allow(dead_code)]
    pub struct Vec;
    #[allow(dead_code)]
    pub struct Option;
    #[allow(dead_code)]
    pub struct Result;
    #[allow(dead_code)]
    pub struct Default;
    #[allow(dead_code)]
    pub trait AsRef {}

    #[allow(unused_macros)]
    macro_rules! vec {
        () => {};
    }

    /// Modules named like the standard crates: a path without its leading `::` would land here.
    pub mod std {}
    pub mod core {}

    /// A trait of the application whose methods share their names with `Default::default`,
    /// `ToString::to_string` and `Into::into` on the types the fields use: a method call the
    /// derive makes by name is then ambiguous (E0034), so it must call std's by full path.
    pub trait Rival: Sized {
        fn default() -> Self;
        fn to_string(&self) -> ::std::string::String;
        fn into(self) -> Self {
            self
        }
    }

    macro_rules! rival {
        ($($ty:ty),*) => {$(
            impl Rival for $ty {
                fn default() -> Self {
                    <$ty as ::core::default::Default>::default()
                }
                fn to_string(&self) -> ::std::string::String {
                    ::std::string::String::new()
                }
            }
        )*};
    }
    rival!(bool, u16, i32, ::std::string::String);

    impl Rival for Mode {
        fn default() -> Self {
            Mode::Local
        }
        fn to_string(&self) -> ::std::string::String {
            ::std::string::String::new()
        }
    }

    /// A derived enum: its `parse` names the result type and the `Ok` variant. `FromStr` and
    /// `Display` are written out, not derived with `strum`: `strum::EnumString` emits a bare `Ok`,
    /// so it is the one derive that cannot be used in this module at all.
    #[derive(EnvStruct, Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Mode {
        Local,
        Remote,
    }

    impl ::core::fmt::Display for Mode {
        fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
            let name = match self {
                Mode::Local => "local",
                Mode::Remote => "remote",
            };
            f.write_str(name)
        }
    }

    impl ::core::str::FromStr for Mode {
        type Err = &'static str;

        fn from_str(s: &str) -> ::core::result::Result<Self, Self::Err> {
            match s {
                "local" => ::core::result::Result::Ok(Mode::Local),
                "remote" => ::core::result::Result::Ok(Mode::Remote),
                _ => ::core::result::Result::Err("not a mode"),
            }
        }
    }

    /// The type of a `#[env(skip)]` field: the derive builds it from its `Default` only.
    #[derive(Debug, Default, PartialEq)]
    pub struct Cache(pub u8);

    /// A nested derived struct whose field takes a literal default.
    #[derive(EnvStruct, Debug, PartialEq)]
    pub struct Inner {
        /// The description reaches the usage table under the shadowed names.
        #[env(default = 5)]
        pub port: u16,
    }

    /// A gated section: a field that fails while the gate is off takes its type's default.
    #[derive(EnvStruct, Debug, PartialEq)]
    #[env(refine = check_gated)]
    pub struct Gated {
        #[env(gate)]
        pub on: bool,
        pub port: u16,
    }

    fn check_gated(gated: &Gated, ctx: &mut RefineCtx<'_>) {
        if gated.port > 9000 {
            let var = ctx.var("port");
            ctx.push(Issue::new(
                var.unwrap_or_default(),
                Code::Invalid,
                Severity::Error,
            ));
        }
    }

    fn check_cfg(cfg: &Cfg, ctx: &mut RefineCtx<'_>) {
        if cfg.inner.port > 9000 {
            let var = ctx.var("inner.port");
            ctx.push(Issue::new(
                var.unwrap_or_default(),
                Code::Invalid,
                Severity::Error,
            ));
        }
    }

    /// Every arm of the generated code at once: the three kinds of default, a `String` field, a
    /// `#[env(skip)]` field, a nested struct, a `#[env(secret)]` field, a gated section below a
    /// struct with a `refine`, and a derived enum as a field.
    #[derive(EnvStruct, Debug, PartialEq)]
    #[env(refine = check_cfg)]
    pub struct Cfg {
        pub name: ::std::string::String,
        pub inner: Inner,
        #[env(skip)]
        pub cache: Cache,
        #[env(secret)]
        pub token: ::std::string::String,
        #[env(default = Mode::Local)]
        pub mode: Mode,
        #[env(default)]
        pub flag: bool,
        pub gated: Gated,
        #[env(var = "SHADOW_PORT", default_value = 7)]
        pub port: u16,
        #[env(parse_with = word, default = "a")]
        pub word: ::std::string::String,
        #[env(sep = "|", default = "x|y")]
        pub items: ::std::vec::Vec<::std::string::String>,
        #[env(shared, name = "name")]
        pub name_again: ::std::string::String,
    }

    /// A `parse_with` function whose types are named in full, the prelude being shadowed here.
    pub fn word(
        text: &str,
    ) -> ::core::result::Result<::std::string::String, ::core::convert::Infallible> {
        ::core::result::Result::Ok(::std::string::ToString::to_string(text))
    }
}

#[test]
fn the_derive_compiles_where_the_prelude_is_shadowed() {
    // catches: a bare `Some`/`None`/`Ok`/`Err`/`Option`/`Vec`/`Result`/`Default`/`AsRef`/`vec!` in
    // the generated code: the module's own items win over the prelude, so the crate would not
    // compile and no assertion here could even run
    let cfg = shadowed::Cfg::from_vars(
        "APP",
        [
            ("APP_NAME", "node-1"),
            ("APP_TOKEN", "s3cret"),
            ("APP_GATED_ON", "true"),
            ("APP_GATED_PORT", "9"),
        ],
    )
    .unwrap();
    assert_eq!(cfg.name, "node-1");
    assert_eq!(cfg.token, "s3cret");
    // the literal default of the nested field, the enum default and the type default
    assert_eq!(cfg.inner.port, 5);
    assert_eq!(cfg.mode, shadowed::Mode::Local);
    assert!(!cfg.flag);
    // a `#[env(skip)]` field comes from `Default`, not from the environment
    assert_eq!(cfg.cache, shadowed::Cache(0));
    assert_eq!(cfg.gated, shadowed::Gated { on: true, port: 9 });
    // the attributes `var`, `default_value`, `parse_with` and `sep`
    assert_eq!(cfg.port, 7);
    assert_eq!(cfg.word, "a");
    assert_eq!(cfg.items, ["x", "y"]);

    // the usage table is built by the generated `get_env_entries`
    let usage = shadowed::Cfg::usage("APP");
    assert!(usage.contains("APP_INNER_PORT"), "{usage}");
    assert!(usage.contains("APP_GATED_PORT"), "{usage}");

    // the same full set through `parse`
    let vars = EnvVars::from([
        ("APP_NAME", "node-2"),
        ("APP_INNER_PORT", "8080"),
        ("APP_TOKEN", "s3cret"),
        ("APP_MODE", "remote"),
        ("APP_FLAG", "true"),
        ("APP_GATED_ON", "true"),
        ("APP_GATED_PORT", "9"),
    ]);
    let (value, report) = shadowed::Cfg::parse("APP", &vars);
    let cfg = value.unwrap_or_else(|| panic!("parsed: {report:?}"));
    assert_eq!(cfg.name, "node-2");
    assert_eq!(cfg.inner.port, 8080);
    assert_eq!(cfg.mode, shadowed::Mode::Remote);
    assert!(cfg.flag);
    assert_eq!(report.len(), 0, "{report:?}");

    // a `refine` that fires is recorded by the variable the field reads
    let vars = EnvVars::from([
        ("APP_NAME", "node-3"),
        ("APP_INNER_PORT", "60000"),
        ("APP_TOKEN", "s3cret"),
        ("APP_GATED_ON", "true"),
        ("APP_GATED_PORT", "9"),
    ]);
    let (value, report) = shadowed::Cfg::parse("APP", &vars);
    assert!(value.is_none());
    let found: Vec<_> = report
        .iter()
        .map(|issue| (issue.var(), issue.code().as_str(), issue.severity()))
        .collect();
    assert_eq!(found, vec![("APP_INNER_PORT", "invalid", Severity::Error)]);
}

#[test]
fn a_gated_section_under_a_shadowed_prelude_stands_its_failed_field_in() {
    // catches: a bare `Default::default()` in the stand-in the derive emits for a field that failed
    // in a section whose gate is off
    let vars = EnvVars::from([
        ("APP_NAME", "node-1"),
        ("APP_TOKEN", "s3cret"),
        ("APP_GATED_ON", "false"),
        ("APP_GATED_PORT", "not-a-port"),
    ]);
    let (value, report) = shadowed::Cfg::parse("APP", &vars);
    assert!(!report.has_errors(), "{report:?}");
    let cfg = value.unwrap_or_else(|| panic!("built while the gate is off: {report:?}"));
    assert_eq!(cfg.gated, shadowed::Gated { on: false, port: 0 });
}
