//! Settings read from the environment.

use std::net::SocketAddr;

use anyhow::{Context, Result};

use crate::{
    limits::Limits,
    models::{Provider, providers},
};

#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub bind_addr: SocketAddr,
    /// Web pages on other addresses that may read what the API answers.
    pub web_origins: Vec<String>,
    /// Who can read typed messages. Empty turns that off and nothing else.
    pub providers: Vec<Provider>,
    pub limits: Limits,
}

/// Where the web app runs during development.
pub const LOCAL_WEB: &str = "http://localhost:3200,http://127.0.0.1:3200";

/// Just under what a free Groq key allows.
const MESSAGES_A_DAY: &str = "90";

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
        let web_origins = origins(&var("WEB_ORIGINS").unwrap_or_else(|| LOCAL_WEB.into()));
        let on = |name| var(name).is_some_and(|value| value == "true");
        let limits = if on("DEMO_MODE") {
            let most = var("DEMO_MESSAGES_PER_DAY").filter(|value| !value.is_empty());
            let most = most.as_deref().unwrap_or(MESSAGES_A_DAY).parse();
            Limits::demo(
                most.context("DEMO_MESSAGES_PER_DAY is not a number")?,
                on("TRUST_PROXY"),
            )
        } else {
            Limits::default()
        };
        Ok(Self {
            database_url,
            bind_addr,
            web_origins,
            providers: providers(var),
            limits,
        })
    }
}

/// A comma-separated list of origins.
#[must_use]
pub fn origins(list: &str) -> Vec<String> {
    let each = list.split(',').map(str::trim);
    each.filter(|o| !o.is_empty()).map(str::to_string).collect()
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
    fn an_empty_key_is_no_key_and_a_real_one_is_never_printed() {
        let config = Config::read(|name| match name {
            "DATABASE_URL" => Some("postgres://x".into()),
            "GROQ_API_KEY" => Some(String::new()),
            "GEMINI_API_KEY" => Some("hush".into()),
            _ => None,
        })
        .expect("valid settings");

        assert_eq!(config.providers.len(), 1);
        assert_eq!(config.providers[0].name, "gemini");
        assert!(!format!("{:?}", config.providers).contains("hush"));
    }

    #[test]
    fn refuses_to_start_without_a_database() {
        let error = Config::read(|_| None).expect_err("no settings");

        assert_eq!(error.to_string(), "DATABASE_URL is not set");
    }
}
