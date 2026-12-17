use envstruct::prelude::*;

// `from_str` and `with` both name the field's parser: the derive refuses the pair
#[derive(EnvStruct)]
struct Config {
    #[env(from_str, with = WithFromStr::<u8>)]
    level: u8,
}

fn main() {}
