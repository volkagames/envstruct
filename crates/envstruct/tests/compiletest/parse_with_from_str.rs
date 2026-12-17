use envstruct::EnvStruct;

fn parse_port(text: &str) -> Result<u16, std::num::ParseIntError> {
    text.parse()
}

#[derive(EnvStruct)]
struct Config {
    #[env(from_str, parse_with = parse_port)]
    port: u16,
}

fn main() {}
