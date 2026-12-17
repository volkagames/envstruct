use envstruct::EnvStruct;

#[derive(EnvStruct)]
struct Config {
    #[env(skip, default_value = 42)]
    port: u16,
}

fn main() {}
