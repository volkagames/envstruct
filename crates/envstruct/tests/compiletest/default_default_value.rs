use envstruct::prelude::*;

// `default` and `default_value` both give the field's default: the derive refuses the pair
#[derive(EnvStruct)]
struct Config {
    #[env(default = 80, default_value = 8080)]
    port: u16,
}

fn main() {}
