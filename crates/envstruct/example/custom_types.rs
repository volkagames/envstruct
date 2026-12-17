//! The types an application brings: a primitive of its own through `EnvParsePrimitive`,
//! an enum parsed through a hand-written `FromStr`, JSON read as `EnvJson` or with
//! `WithJson`, and an `EnvMap` under one prefix. Run it with variables of your own, e.g.
//! `APP_LOAD=75% APP_PORTS_HTTP=80 cargo run -p envstruct --example custom_types`.

use envstruct::prelude::*;

/// A share of a whole, written as `75%`.
#[derive(Debug, Clone)]
pub struct Percent(u8);

impl EnvParsePrimitive for Percent {
    fn parse(val: &str) -> Result<Self, BoxError> {
        let digits = val.trim().trim_end_matches('%').trim();
        let value: u8 = digits.parse()?;
        if value > 100 {
            return Err("a percentage is at most 100".into());
        }
        Ok(Self(value))
    }
}

impl std::fmt::Display for Percent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}%", self.0)
    }
}

#[derive(Debug, Clone, EnvStruct)]
pub enum Mode {
    Local,
    Remote,
}

impl std::str::FromStr for Mode {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "local" => Ok(Self::Local),
            "remote" => Ok(Self::Remote),
            other => Err(format!("unknown mode `{other}`, want `local` or `remote`")),
        }
    }
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct Limits {
    pub rps: u32,
}

#[derive(EnvStruct)]
pub struct Config {
    #[env(default = "50%")]
    pub load: Percent,

    #[env(default = "local")]
    pub mode: Mode,

    #[env(default = r#"{"rps": 10}"#)]
    pub limits: EnvJson<Limits>,

    #[env(default = r#"{"rps": 5}"#, with = WithJson::<Limits>)]
    pub burst: Limits,
    // Every `APP_PORTS_*` variable is an entry: `APP_PORTS_HTTP=80` gives one port.
    pub ports: EnvMap<String, u16>,
}

// `EnvJson` carries no `Debug` of its own: the field shows the value it wraps.
impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("load", &self.load)
            .field("mode", &self.mode)
            .field("limits", self.limits.as_ref())
            .field("burst", &self.burst)
            .field("ports", &self.ports)
            .finish()
    }
}

fn main() {
    match Config::with_prefix("APP") {
        Ok(config) => println!("{config:#?}"),
        Err(err) => eprintln!("{err}"),
    }
    match Config::usage_with_prefix("APP") {
        Ok(usage) => println!("{usage}"),
        Err(err) => eprintln!("{err}"),
    }
}
