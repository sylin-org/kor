#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

use base64::prelude::{BASE64_STANDARD, Engine as _};
use kor_ai::{Answer, Embed, Error, Vector};
use schemars::{JsonSchema, schema_for};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::time::Duration;

/// Choose an installed model. No connection opens until a caller asks for work.
pub fn ollama(model: impl Into<String>) -> Ollama {
    let agent = ureq::Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(3)))
        .timeout_global(Some(Duration::from_secs(180)))
        .build()
        .into();
    Ollama {
        model: model.into(),
        port: 11434,
        agent,
    }
}

/// One model on the local Ollama service.
#[derive(Clone)]
pub struct Ollama {
    model: String,
    port: u16,
    agent: ureq::Agent,
}

impl Ollama {
    pub fn model(&self) -> &str {
        &self.model
    }

    /// Select another local daemon while keeping the address on IPv4 loopback.
    pub fn at_port(mut self, port: u16) -> Self {
        self.port = port;
        self
    }

    fn validate(&self, text: &str) -> Result<(), Error> {
        if self.model.trim().is_empty() || text.trim().is_empty() {
            return Err(Error::InvalidInput);
        }
        Ok(())
    }

    fn post<T: DeserializeOwned>(&self, endpoint: &'static str, body: Value) -> Result<T, Error> {
        let mut response = self
            .agent
            .post(format!("http://127.0.0.1:{}/api/{endpoint}", self.port))
            .send_json(body)
            .map_err(|_| Error::Unavailable)?;
        // With redirects disabled, ureq returns the redirect as a response.
        if !response.status().is_success() {
            return Err(Error::Refused);
        }
        response
            .body_mut()
            .with_config()
            .limit(2 * 1024 * 1024)
            .read_json()
            .map_err(|e| match e {
                ureq::Error::Io(_) | ureq::Error::Timeout(_) => Error::Unavailable,
                _ => Error::InvalidOutput,
            })
    }
}

#[derive(Deserialize)]
struct Chat {
    model: String,
    done: bool,
    done_reason: Option<String>,
    message: Message,
}

#[derive(Deserialize)]
struct Message {
    role: String,
    content: String,
}

impl Chat {
    fn decode<T: DeserializeOwned>(self, model: &str) -> Result<T, Error> {
        if self.model != model {
            return Err(Error::WrongModel);
        }
        if !self.done
            || self.done_reason.is_some_and(|reason| reason != "stop")
            || self.message.role != "assistant"
        {
            return Err(Error::InvalidOutput);
        }
        serde_json::from_str(&self.message.content).map_err(|_| Error::InvalidOutput)
    }
}

impl Answer for Ollama {
    async fn answer<T: JsonSchema + DeserializeOwned + Send + 'static>(
        &self,
        prompt: &str,
        picture: Option<&[u8]>,
    ) -> Result<T, Error> {
        self.validate(prompt)?;
        if picture.is_some_and(<[u8]>::is_empty) {
            return Err(Error::InvalidInput);
        }
        let provider = self.clone();
        let prompt = prompt.to_owned();
        let picture = picture.map(<[u8]>::to_vec);
        blocking::unblock(move || {
            let mut body = json!({
                "model": provider.model,
                "messages": [{"role": "user", "content": prompt}],
                "format": schema_for!(T),
                "stream": false,
                "options": {"temperature": 0, "num_predict": 512}
            });
            if let Some(bytes) = picture {
                body["messages"][0]["images"] =
                    Value::Array(vec![Value::String(BASE64_STANDARD.encode(bytes))]);
            }
            provider
                .post::<Chat>("chat", body)?
                .decode(provider.model())
        })
        .await
    }
}

#[derive(Deserialize)]
struct Embedding {
    model: String,
    embeddings: [Vec<f32>; 1],
}

impl Embedding {
    fn decode<const N: usize>(self, model: &str) -> Result<Vector<N>, Error> {
        if self.model != model {
            return Err(Error::WrongModel);
        }
        let [point] = self.embeddings;
        if point.iter().all(|&x| x == 0.0) {
            return Err(Error::InvalidOutput);
        }
        Vector::from_slice(&point).map_err(|_| Error::InvalidOutput)
    }
}

impl Embed for Ollama {
    async fn embed<const N: usize>(&self, text: &str) -> Result<Vector<N>, Error> {
        self.validate(text)?;
        let provider = self.clone();
        let body = json!({"model": self.model, "input": text, "truncate": false});
        blocking::unblock(move || {
            provider
                .post::<Embedding>("embed", body)?
                .decode(provider.model())
        })
        .await
    }
}

#[cfg(test)]
mod tests;
