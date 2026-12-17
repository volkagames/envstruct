use envstruct::EnvStruct;

#[derive(EnvStruct)]
struct Config {
    #[env(var = "")]
    port: u16,
}

fn main() {}
