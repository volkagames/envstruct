use envstruct::prelude::*;

// `var` names the variable in full: the derive refuses `name` beside it
#[derive(EnvStruct)]
struct Config {
    #[env(var = "PORT", name = "listen")]
    port: u16,
}

fn main() {}
