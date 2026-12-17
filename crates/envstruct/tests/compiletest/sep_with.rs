use envstruct::EnvStruct;

fn parse_hosts(text: &str) -> Result<Vec<String>, std::convert::Infallible> {
    Ok(text.split('|').map(str::to_owned).collect())
}

#[derive(EnvStruct)]
struct Config {
    #[env(parse_with = parse_hosts, sep = "|")]
    hosts: Vec<String>,
}

fn main() {}
