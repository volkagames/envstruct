//! Secret variables: `#[env(secret)]` hides a value everywhere the library shows it,
//! the usage table and the issues of `safe_parse` included. Run it with variables of
//! your own, e.g.
//! `APP_DB_DSN=postgres://db APP_DB_PIN=hunter2 cargo run -p envstruct --example secrets`.

use envstruct::prelude::*;

// no `Debug`: printing the config would show the secrets
#[derive(EnvStruct)]
pub struct Db {
    pub dsn: String,

    #[env(secret)]
    pub password: String,

    // the usage table shows even this default as `"<secret>"`
    #[env(secret, default = "changeme")]
    pub admin_token: String,

    // a secret that does not parse: its parse error hides the value too
    #[env(secret)]
    pub pin: u32,
}

#[derive(EnvStruct)]
pub struct Config {
    pub db: Db,
}

fn main() {
    // The usage table: the user sees which variables exist, never a secret value.
    match Config::usage_with_prefix("APP") {
        Ok(usage) => println!("{usage}"),
        Err(err) => eprintln!("cannot build the usage table: {err}"),
    }

    let (config, issues) = Config::safe_parse(&EnvVars::process(), "APP");
    for issue in &issues {
        // for a secret variable `value()` is `Some("<secret>")` and the text quotes nothing
        let value = issue.value();
        eprintln!(
            "{:?} {}: {issue} [value: {value:?}]",
            issue.severity(),
            issue.code()
        );
    }

    match config {
        Some(_) => println!("the config parsed"),
        None => {
            eprintln!("the config did not parse: fix the issues above and run again");
            std::process::exit(1);
        }
    }
}
