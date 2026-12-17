use envstruct::prelude::*;

fn parse_level(text: &str) -> Result<u8, std::num::ParseIntError> {
    text.parse()
}

// `parse_with` and `with` both name the field's parser: the derive refuses the pair
#[derive(EnvStruct)]
struct Config {
    #[env(parse_with = parse_level, with = WithFromStr::<u8>)]
    level: u8,
}

fn main() {}
