//! Collecting every issue of one parse: `safe_parse` reads every field instead of
//! stopping at the first failure, and `Config::unknown_vars` lists the variables no
//! field reads, e.g. a typo like `APP_PROT`. The program exits with 1 while an error
//! stands, else it prints the config. Run it with variables of your own, e.g.
//! `APP_PORT=http APP_MAIL_ENABLED=true APP_MAIL_HOST=localhost APP_PROT=1 cargo run -p envstruct
//! --example issues` (an invalid port, a rejected host, a typo), or with the mail off, where its
//! errors are warnings: `APP_PORT=8080 APP_MAIL_PORT=x cargo run -p envstruct --example issues`.

use envstruct::prelude::*;

/// Refuse a mail server left on localhost: with every service on one host it is wrong.
fn refuse_local_host(mail: &Mail, ctx: &mut RefineCtx<'_>) {
    if mail.enabled && mail.host == "localhost" {
        // `None` only for a field the struct does not have
        let var = ctx.var("host").expect("Mail has host");
        let issue = BasicIssue::new(var, BasicCode::Rejected, Severity::Error)
            .with_value(mail.host.clone());
        ctx.push(issue);
    }
}

#[derive(EnvStruct, Debug)]
#[env(refine = refuse_local_host)]
pub struct Mail {
    // `APP_MAIL_ENABLED=false` switches the section off: its errors become warnings
    #[env(gate, default = false)]
    pub enabled: bool,

    // required while the mail is on; unset while it is off, it is not reported
    pub host: String,

    #[env(default = 25)]
    pub port: u16,
}

#[derive(EnvStruct, Debug)]
pub struct Config {
    pub port: u16,

    #[env(default = "info")]
    pub log_level: String,

    pub mail: Mail,
}

fn main() {
    let vars = EnvVars::process();
    let (config, mut issues) = Config::safe_parse(&vars, "APP");

    // The variables under `APP_` that no field of `Config` reads.
    match Config::unknown_vars(&vars, "APP", "APP_") {
        Ok(unknown) => {
            let boxed = unknown
                .into_iter()
                .map(|issue| Box::new(issue) as Box<dyn Issue>);
            issues.extend(boxed);
        }
        Err(err) => eprintln!("cannot list the variables: {err}"),
    }

    for issue in &issues {
        // the text names the variable
        eprintln!("{:?} {}: {issue}", issue.severity(), issue.code());
    }

    match config {
        Some(config) => println!("{config:#?}"),
        None => std::process::exit(1),
    }
}
