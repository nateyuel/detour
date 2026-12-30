//! Asks a hosted model for a small JSON answer, trying each provider in turn.
//! Groq and Gemini both take the same request.

use std::{fmt, time::Duration};

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

/// Someone is waiting, and there may be a second provider to try.
const PATIENCE: Duration = Duration::from_secs(8);

/// Groq counts a free plan's requests by account and model, so the small one has an
/// allowance that no other project of the same account uses up.
const GROQ_MODEL: &str = "openai/gpt-oss-20b";

#[derive(Clone)]
pub struct Provider {
    pub name: &'static str,
    /// Up to and including the version.
    pub url: String,
    pub model: String,
    pub key: String,
    /// The least thinking the provider allows.
    pub effort: &'static str,
}

impl fmt::Debug for Provider {
    /// Leaves the key out, so that it cannot end up in a log.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Provider")
            .field("name", &self.name)
            .field("model", &self.model)
            .finish_non_exhaustive()
    }
}

/// The providers whose keys are set, in the order to try them.
pub fn providers(var: impl Fn(&str) -> Option<String>) -> Vec<Provider> {
    let set = |name: &str| var(name).filter(|value| !value.trim().is_empty());
    let groq = set("GROQ_API_KEY").map(|key| Provider {
        name: "groq",
        url: "https://api.groq.com/openai/v1".into(),
        model: set("GROQ_MODEL").unwrap_or_else(|| GROQ_MODEL.into()),
        key,
        effort: "low",
    });
    let gemini = set("GEMINI_API_KEY").map(|key| Provider {
        name: "gemini",
        url: "https://generativelanguage.googleapis.com/v1beta/openai".into(),
        model: set("GEMINI_MODEL").unwrap_or_else(|| "gemini-3.5-flash-lite".into()),
        key,
        effort: "minimal",
    });
    groq.into_iter().chain(gemini).collect()
}

#[derive(Debug, Clone, Default)]
pub struct Models {
    client: reqwest::Client,
    providers: Vec<Provider>,
}

impl Models {
    #[must_use]
    pub fn new(providers: Vec<Provider>) -> Self {
        Self {
            client: reqwest::Client::new(),
            providers,
        }
    }

    /// An answer to `prompt` in the shape of `schema`, from the first provider that
    /// gives one.
    ///
    /// # Errors
    ///
    /// If none does.
    pub async fn ask(&self, prompt: &str, schema: &Value) -> Result<Value> {
        for provider in &self.providers {
            match self.ask_one(provider, prompt, schema).await {
                Ok(answer) => return Ok(answer),
                Err(error) => tracing::warn!(?provider, error = format!("{error:#}"), "no answer"),
            }
        }
        bail!("no provider answered")
    }

    async fn ask_one(&self, provider: &Provider, prompt: &str, schema: &Value) -> Result<Value> {
        let format = json!({"name": "answer", "strict": true, "schema": schema});
        let request = json!({
            "model": provider.model,
            "messages": [{"role": "user", "content": prompt}],
            "temperature": 0,
            "max_completion_tokens": 600,
            "reasoning_effort": provider.effort,
            "response_format": {"type": "json_schema", "json_schema": format},
        });
        let response = self
            .client
            .post(format!("{}/chat/completions", provider.url))
            .bearer_auth(&provider.key)
            .timeout(PATIENCE)
            .json(&request)
            .send()
            .await?
            .error_for_status()?;
        let body: Value = response.json().await?;
        let content = body["choices"][0]["message"]["content"].as_str();
        serde_json::from_str(content.context("an empty answer")?).context("not JSON")
    }
}
