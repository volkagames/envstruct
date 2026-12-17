use envstruct::prelude::*;

// an empty `sep` names nothing to split on: the derive refuses it
#[derive(EnvStruct)]
struct Config {
    #[env(sep = "")]
    hosts: Vec<String>,
}

fn main() {}
