use anyhow::{bail, Context, Result};
use reqwest::blocking::{Client, RequestBuilder, Response};
use reqwest::Method;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::time::Duration;

pub struct ApiClient {
    base_url: String,
    token: Option<String>,
    http: Client,
}

impl ApiClient {
    pub fn new(base_url: String, token: Option<String>) -> Result<Self> {
        let parsed = reqwest::Url::parse(&base_url)
            .with_context(|| format!("Invalid API URL: {base_url}"))?;
        if !matches!(parsed.scheme(), "http" | "https")
            || parsed.host_str().is_none()
            || !parsed.username().is_empty()
            || parsed.password().is_some()
            || parsed.query().is_some()
            || parsed.fragment().is_some()
        {
            bail!("API URL must be an HTTP(S) origin or base path without credentials, query, or fragment");
        }

        let http = Client::builder()
            .timeout(Duration::from_secs(20))
            .user_agent(concat!("cloudforge-cli/", env!("CARGO_PKG_VERSION")))
            .build()
            .context("Unable to initialize the HTTP client")?;

        Ok(Self {
            base_url: base_url.trim_end_matches('/').to_owned(),
            token,
            http,
        })
    }

    fn request(&self, method: Method, path: &str) -> RequestBuilder {
        let url = format!("{}{}", self.base_url, path);
        let mut request = self.http.request(method, url);
        if let Some(token) = &self.token {
            request = request.bearer_auth(token);
        }
        request
    }

    fn check(response: Response) -> Result<Response> {
        if response.status().is_success() {
            return Ok(response);
        }

        let status = response.status();
        let body = response.text().unwrap_or_default();
        let detail = serde_json::from_str::<Value>(&body)
            .ok()
            .and_then(|value| {
                value
                    .get("error")
                    .or_else(|| value.get("message"))
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| body.trim().to_owned());

        if detail.is_empty() {
            bail!("CloudForge API returned HTTP {status}");
        }
        bail!("CloudForge API returned HTTP {status}: {detail}");
    }

    pub fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        let response = Self::check(self.request(Method::GET, path).send()?)?;
        response
            .json()
            .with_context(|| format!("Invalid JSON response from {path}"))
    }

    pub fn post<T: DeserializeOwned>(&self, path: &str, body: &Value) -> Result<T> {
        let response = Self::check(self.request(Method::POST, path).json(body).send()?)?;
        response
            .json()
            .with_context(|| format!("Invalid JSON response from {path}"))
    }

    pub fn post_empty(&self, path: &str) -> Result<()> {
        Self::check(self.request(Method::POST, path).send()?)?;
        Ok(())
    }
}
