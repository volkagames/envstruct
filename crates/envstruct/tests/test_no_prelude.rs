// catches: generated code that resolves a trait function only through the user's prelude import
#![allow(dead_code)]

// `mod user` stands for a user of the crate who imports nothing but the derive: the generated
// code must compile with no trait of envstruct in scope, and parse when the test function below
// brings in the traits its own calls need.
mod user {
    // the whole of the user's imports
    use envstruct::EnvStruct;

    #[derive(EnvStruct, Debug, Default)]
    pub struct Db {
        pub dsn: String,
    }

    /// A derived unit enum whose `FromStr` is written by hand: the derive's `parse` calls it.
    #[derive(EnvStruct, Debug, Default, PartialEq)]
    pub enum Mode {
        #[default]
        Local,
        Remote,
    }

    impl std::str::FromStr for Mode {
        type Err = String;

        fn from_str(s: &str) -> Result<Self, Self::Err> {
            match s {
                "local" => Ok(Mode::Local),
                "remote" => Ok(Mode::Remote),
                _ => Err(format!("unknown mode `{s}`")),
            }
        }
    }

    fn check(_: &Root, _: &mut envstruct::RefineCtx<'_>) {}

    /// Every arm of the generated code at once: a primitive, a `String` with a default, an
    /// `Option`, a `Vec`, an `EnvMap`, a nested derived struct, a `#[env(gate)]` section, a
    /// `#[env(refine = ...)]` struct, a `#[env(secret)]` field, a `with` field and a derived enum.
    #[derive(EnvStruct, Debug)]
    #[env(refine = check)]
    pub struct Root {
        pub port: u16,
        #[env(default = "x")]
        pub name: String,
        pub opt: Option<u32>,
        pub ports: Vec<u16>,
        pub labels: envstruct::EnvMap<String, u16>,
        pub db: Db,
        #[env(gate)]
        pub on: bool,
        #[env(secret)]
        pub token: String,
        #[env(with = envstruct::WithJson::<Vec<u8>>)]
        pub blob: Vec<u8>,
        pub mode: Mode,
    }
}

#[test]
fn the_derive_compiles_and_parses_with_only_the_derive_imported() {
    // catches: generated code that resolves a trait function only through the user's prelude
    // import: `mod user` would not compile, and nothing here could run
    use envstruct::{EnvParseNested, EnvStructIssues};

    let root = user::Root::with_prefix_from_vars(
        "APP",
        [
            ("APP_PORT", "8080"),
            ("APP_NAME", "node-1"),
            ("APP_OPT", "7"),
            ("APP_PORTS", "80,443"),
            ("APP_LABELS_HTTP", "80"),
            ("APP_DB_DSN", "postgres://db"),
            ("APP_ON", "true"),
            ("APP_TOKEN", "s3cret"),
            ("APP_BLOB", "[1,2]"),
            ("APP_MODE", "remote"),
        ],
    )
    .unwrap();
    assert_eq!(root.port, 8080);
    assert_eq!(root.name, "node-1");
    assert_eq!(root.opt, Some(7));
    assert_eq!(root.ports, vec![80, 443]);
    assert_eq!(root.labels.0.get("HTTP"), Some(&80));
    assert_eq!(root.db.dsn, "postgres://db");
    assert!(root.on);
    assert_eq!(root.token, "s3cret");
    assert_eq!(root.blob, vec![1, 2]);
    assert_eq!(root.mode, user::Mode::Remote);

    // the same full set through the issue-collecting parse
    let vars = envstruct::EnvVars::from([
        ("APP_PORT", "8080"),
        ("APP_NAME", "node-1"),
        ("APP_OPT", "7"),
        ("APP_PORTS", "80,443"),
        ("APP_LABELS_HTTP", "80"),
        ("APP_DB_DSN", "postgres://db"),
        ("APP_ON", "true"),
        ("APP_TOKEN", "s3cret"),
        ("APP_BLOB", "[1,2]"),
        ("APP_MODE", "remote"),
    ]);
    let (root, issues) = user::Root::safe_parse(&vars, "APP");
    assert!(root.is_some(), "{issues:?}");
}

// catches: a public type reachable only through the prelude, which a user who imports by path
// cannot name
#[allow(dead_code)]
type RootPaths = (
    envstruct::EnvJson<Vec<u8>>,
    envstruct::WithJson<Vec<u8>>,
    envstruct::EnvMap<String, u16>,
    envstruct::WithFromStr<u16>,
    envstruct::EnvVars,
);
