#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

pub use linqr::Vector;
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use std::fmt;

/// A request for a structured answer. The caller chooses the shape using
/// the same type it will read. A provider must reject malformed output.
pub trait Answer: Send + Sync {
    fn answer<T: JsonSchema + DeserializeOwned + Send + 'static>(
        &self,
        prompt: &str,
        picture: Option<&[u8]>,
    ) -> impl Future<Output = Result<T, Error>> + Send;

    fn ask<T: JsonSchema + DeserializeOwned + Send + 'static>(
        &self,
        prompt: &str,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.answer(prompt, None)
    }

    fn describe<T: JsonSchema + DeserializeOwned + Send + 'static>(
        &self,
        picture: &[u8],
        prompt: &str,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.answer(prompt, Some(picture))
    }
}

/// A separate text embedding role. The intended space supplies N.
pub trait Embed: Send + Sync {
    fn embed<const N: usize>(
        &self,
        text: &str,
    ) -> impl Future<Output = Result<Vector<N>, Error>> + Send;
}

/// Operational failures carry no prompt, reply, input image or credentials.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    InvalidInput,
    Refused,
    Unavailable,
    WrongModel,
    InvalidOutput,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidInput => "Check the model name and the supplied input.",
            Self::Refused => "The provider declined this request.",
            Self::Unavailable => "The model provider could not complete the request.",
            Self::WrongModel => "The provider returned an answer from a different model.",
            Self::InvalidOutput => "The reply does not match the requested shape.",
        })
    }
}

impl std::error::Error for Error {}
