//! `zk-api` binary: load configuration, run the server, report errors.
//! All logic lives in the `zk_api` library crate.

#![forbid(unsafe_code)]

fn main() {
    let result = zk_api::ApiConfig::from_env().and_then(zk_api::run);
    if let Err(err) = result {
        eprintln!("zk-api: {err}");
        std::process::exit(1);
    }
}
