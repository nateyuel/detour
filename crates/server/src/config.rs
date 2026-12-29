//! Settings read from the environment.

use std::net::SocketAddr;

use anyhow::{Context, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub database_url: String,
    pub bind_addr: SocketAddr,
}

impl Config {
    /// Read the settings through `var`, which is `std::env::var` outside tests.
    ///
    /// # Errors
    ///
    /// If `DATABASE_URL` is missing or `BIND_ADDR` is not a socket address.
    pub fn read(var: impl Fn(&str) -> Option<String>) -> Result<Self> {
        let database_url = var("DATABASE_URL").context("DATABASE_URL is not set")?;
        let bind_addr = var("BIND_ADDR")
            .unwrap_or_else(|| "0.0.0.0:8200".into())
            .parse()
            .context("BIND_ADDR is not an address such as 0.0.0.0:8200")?;
        Ok(Self {
            database_url,
            bind_addr,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listens_on_the_default_address_when_none_is_given() {
        let config = Config::read(|name| (name == "DATABASE_URL").then(|| "postgres://x".into()))
            .expect("valid settings");

        assert_eq!(config.bind_addr.to_string(), "0.0.0.0:8200");
    }

    #[test]
    fn refuses_to_start_without_a_database() {
        let error = Config::read(|_| None).expect_err("no settings");

        assert_eq!(error.to_string(), "DATABASE_URL is not set");
    }
}
