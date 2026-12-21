//! One HTTP request and its answer. Tests put their own answers in its place.

use std::{future::Future, pin::Pin, time::Duration};

use serde_json::Value as Json;

use crate::error::{Error, Result};

#[derive(Debug, Clone)]
pub struct Request {
    pub method: &'static str,
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: Option<Json>,
    /// The answer is a file, not JSON (an attachment).
    pub file: bool,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(known, _)| known.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
    }
}

#[derive(Debug, Clone, Default)]
pub struct Answer {
    pub status: u16,
    pub retry_after: Option<String>,
    /// The body; a text when it is not JSON.
    pub data: Json,
    /// The file asked for.
    pub file: Vec<u8>,
}

pub type Pending<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

pub trait Transport: Send + Sync {
    /// `Error::Network` or `Error::Unreachable` when there was no answer at all.
    fn send(&self, request: Request) -> Pending<'_, Result<Answer>>;
}

pub struct Http(reqwest::Client);

impl Http {
    pub fn new() -> Result<Self> {
        // A request that hangs (a dead connection after the computer slept) counts as no answer.
        reqwest::Client::builder().timeout(Duration::from_secs(60)).build().map(Http).map_err(|error| Error::Other(error.to_string()))
    }
}

/// Without the address: it can name a calendar or a person, and errors end up in the log.
fn no_answer(error: reqwest::Error) -> Error {
    let unreachable = error.is_connect();
    let error = error.without_url();
    let mut text = error.to_string();
    let mut source = std::error::Error::source(&error);
    while let Some(deeper) = source {
        text = format!("{text}: {deeper}");
        source = deeper.source();
    }
    if unreachable { Error::Unreachable(text) } else { Error::Network(text) }
}

impl Transport for Http {
    fn send(&self, request: Request) -> Pending<'_, Result<Answer>> {
        Box::pin(async move {
            let method = reqwest::Method::from_bytes(request.method.as_bytes()).map_err(|error| Error::Other(error.to_string()))?;
            let mut builder = self.0.request(method, &request.url);
            for (name, value) in &request.headers {
                builder = builder.header(*name, value);
            }
            if let Some(body) = &request.body {
                builder = builder.body(body.to_string());
            }
            let response = builder.send().await.map_err(no_answer)?;
            let status = response.status().as_u16();
            let retry_after = response.headers().get("retry-after").and_then(|value| value.to_str().ok()).map(str::to_string);
            if request.file && (200..300).contains(&status) {
                let file = response.bytes().await.map_err(no_answer)?.to_vec();
                return Ok(Answer { status, retry_after, file, ..Default::default() });
            }
            let text = response.text().await.map_err(no_answer)?;
            Ok(Answer { status, retry_after, data: serde_json::from_str(&text).unwrap_or(Json::String(text)), file: Vec::new() })
        })
    }
}
