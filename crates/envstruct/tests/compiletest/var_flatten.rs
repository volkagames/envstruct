use envstruct::prelude::*;

#[derive(EnvStruct)]
struct Db {
    host: String,
}

// `var` names the variable in full: the derive refuses `flatten` beside it
#[derive(EnvStruct)]
struct Config {
    #[env(var = "DB", flatten)]
    db: Db,
}

fn main() {}
