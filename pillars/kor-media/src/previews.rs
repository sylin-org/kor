//! Compose encoders and inherited size limits for callers that share a renderer.

use crate::{GenericImageView, Image, ImageError, thumbnail};
use kor::{Contribution, Module, Scope, ScopeError, assemble, provide};
use std::collections::BTreeMap;
use std::convert::Infallible;
use std::fmt;
use std::sync::Arc;

/// Offer one exact format name and a function that accepts the resized pixels.
#[derive(Clone, Copy)]
pub struct Encoder {
    pub format: &'static str,
    pub encode: fn(&Image) -> Result<Vec<u8>, ImageError>,
}

/// A ceiling projected from a required fact at the point of use.
#[derive(Clone)]
pub struct Limit(Arc<dyn Fn() -> Result<u32, ScopeError> + Send + Sync>);

/// Only installing the returned declaration makes this fact necessary.
pub fn limit<T: Send + Sync + 'static>(read: fn(&T) -> u32) -> Limit {
    Limit(Arc::new(move || Scope::get::<T>().map(|fact| read(&fact))))
}

/// The ceilings and format requirements of this one call.
#[derive(Clone, Debug, Default)]
#[must_use]
pub struct Preview {
    sides: Vec<u32>,
    formats: Vec<String>,
}

impl Preview {
    /// Intersect with earlier requests. With no explicit size, use 1024.
    pub fn max_side(mut self, pixels: u32) -> Self {
        self.sides.push(pixels);
        self
    }

    /// All requirements must agree. An unavailable format fails without fallback.
    pub fn require(mut self, format: impl Into<String>) -> Self {
        self.formats.push(format.into());
        self
    }
}

/// A visible encoder. Join its ID with this host's `App::capabilities()`.
#[derive(Clone, Debug, PartialEq, Eq, linqr::Queryable)]
pub struct Encoding {
    pub id: usize,
    pub format: String,
}

/// Inputs used by a preview. IDs identify installations within the resolving app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    pub encoder: Encoding,
    pub max_side: u32,
    /// Explicit ceilings in request order. Empty means the default applied.
    pub requested: Vec<u32>,
    /// True for an explicit requirement. Otherwise Media chose PNG or the sole offer.
    pub required: bool,
    /// Installation ID and effective pixel ceiling for each scoped contribution.
    pub limits: Vec<(usize, u32)>,
}

/// Actual output dimensions can be smaller than the chosen ceiling.
pub struct Rendered {
    pub decision: Decision,
    pub dimensions: (u32, u32),
    pub bytes: Vec<u8>,
}

/// The dimensions passed to a successful encoder and the size of its result.
#[cfg(feature = "watch")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, linqr::Queryable)]
pub struct Encoded {
    pub width: u32,
    pub height: u32,
    pub bytes: usize,
}

/// Supply a separate source in each rendering scope with a distinct audience.
/// Give listeners only the question returned by [`Self::watch`].
#[cfg(feature = "watch")]
#[derive(Default)]
pub struct Encodings(kor::watch::Diagnostics<Encoded>);

#[cfg(feature = "watch")]
impl Encodings {
    /// Ask about successful encodings. Preparation and publication are separate.
    pub fn watch<R: linqr::query::IntoFilter<Encoded>>(
        &self,
        predicate: impl Fn(&<Encoded as linqr::Queryable>::Proxy) -> R,
    ) -> kor::watch::EventWatch<Encoded> {
        self.0.watch(predicate)
    }

    /// Reports refused or interrupted, including partial deliveries.
    pub fn missed(&self) -> usize {
        self.0.missed()
    }
}

/// A fixed choice of encoder and size. No pixels, host or scope are retained.
pub struct Prepared {
    decision: Decision,
    encoder: Encoder,
}

impl Prepared {
    /// Inspect the choice made at preparation, even after the scope has ended.
    pub fn decision(&self) -> &Decision {
        &self.decision
    }

    /// Fit and encode fresh pixels without looking up the display again.
    pub fn render(&self, image: &Image) -> Result<Rendered, Error> {
        self.encoder.render(image, self.decision.clone())
    }
}

#[derive(Debug)]
pub enum Error {
    Duplicate {
        format: &'static str,
        first: usize,
        second: usize,
    },
    Conflict(String, String),
    Unsupported(String),
    NoEncoder,
    FormatRequired,
    ZeroSize,
    Scope(ScopeError),
    Image(ImageError),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Duplicate {
                format,
                first,
                second,
            } => write!(f, "Encoders {first} and {second} both offer {format}."),
            Self::Conflict(a, b) => write!(f, "A preview cannot be both {a} and {b}."),
            Self::Unsupported(format) => write!(f, "No preview encoder offers {format}."),
            Self::NoEncoder => f.write_str("No preview encoders are available."),
            Self::FormatRequired => f.write_str(
                "Choose a preview format. Several encoders are available and none offers PNG.",
            ),
            Self::ZeroSize => f.write_str("A preview ceiling must be positive."),
            Self::Scope(e) => e.fmt(f),
            Self::Image(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Scope(e) => Some(e),
            Self::Image(e) => Some(e),
            _ => None,
        }
    }
}

type Encoders = Arc<BTreeMap<&'static str, (usize, Encoder)>>;
type Limits = Arc<[(usize, Limit)]>;

fn encoders(parts: &[Contribution<'_, Encoder>]) -> Result<Encoders, Error> {
    let mut catalog = BTreeMap::new();
    for part in parts {
        let format = part.value.format;
        if let Some((first, _)) = catalog.insert(format, (part.id, *part.value)) {
            return Err(Error::Duplicate {
                format,
                first,
                second: part.id,
            });
        }
    }
    Ok(Arc::new(catalog))
}

fn limits(parts: &[Contribution<'_, Limit>]) -> Result<Limits, Infallible> {
    Ok(parts
        .iter()
        .map(|part| (part.id, part.value.clone()))
        .collect())
}

/// Check visible declarations at build. Consumers take an ordinary `&Previews`.
pub fn module() -> Module {
    Module::new()
        .local(assemble(encoders))
        .local(assemble(limits))
        .with(provide(|encoders: &Encoders, limits: &Limits| Previews {
            encoders: encoders.clone(),
            limits: limits.clone(),
        }))
}

/// The catalogs belong to the host. Each operation reads its own display facts.
pub struct Previews {
    encoders: Encoders,
    limits: Limits,
}

impl Encoder {
    fn describe(&self, id: usize) -> Encoding {
        Encoding {
            id,
            format: self.format.to_owned(),
        }
    }

    fn render(&self, image: &Image, decision: Decision) -> Result<Rendered, Error> {
        let small = thumbnail(image, decision.max_side).map_err(Error::Image)?;
        let dimensions = small.dimensions();
        let bytes = (self.encode)(&small).map_err(Error::Image)?;
        #[cfg(feature = "watch")]
        if let Ok(encodings) = Scope::get::<Encodings>() {
            encodings.0.publish(Encoded {
                width: dimensions.0,
                height: dimensions.1,
                bytes: bytes.len(),
            });
        }
        Ok(Rendered {
            decision,
            dimensions,
            bytes,
        })
    }
}

impl Previews {
    /// Inspect visible offers without reading facts or running codecs.
    pub fn encoders(&self) -> Vec<Encoding> {
        self.encoders
            .values()
            .map(|&(id, encoder)| encoder.describe(id))
            .collect()
    }

    /// Resolve the request against the current scope once, before processing pixels.
    /// Prepare again to pick up changed limits.
    pub fn prepare(&self, request: Preview) -> Result<Prepared, Error> {
        let &(id, encoder) = if let Some(format) = request.formats.first() {
            if let Some(other) = request.formats.iter().find(|&other| other != format) {
                return Err(Error::Conflict(format.clone(), other.clone()));
            }
            self.encoders
                .get(format.as_str())
                .ok_or_else(|| Error::Unsupported(format.clone()))?
        } else if let Some(png) = self.encoders.get("image/png") {
            png
        } else {
            let mut offers = self.encoders.values();
            let only = offers.next().ok_or(Error::NoEncoder)?;
            if offers.next().is_some() {
                return Err(Error::FormatRequired);
            }
            only
        };
        let mut max_side = request.sides.iter().copied().min().unwrap_or(1024);
        let mut limits = Vec::with_capacity(self.limits.len());
        for (id, limit) in self.limits.iter() {
            let pixels = (limit.0)().map_err(Error::Scope)?;
            limits.push((*id, pixels));
            max_side = max_side.min(pixels);
        }
        if max_side == 0 {
            return Err(Error::ZeroSize);
        }
        Ok(Prepared {
            decision: Decision {
                encoder: encoder.describe(id),
                max_side,
                requested: request.sides,
                required: !request.formats.is_empty(),
                limits,
            },
            encoder,
        })
    }

    /// Evaluate one request without touching any pixels.
    pub fn resolve(&self, request: Preview) -> Result<Decision, Error> {
        self.prepare(request).map(|p| p.decision)
    }

    /// Resolve once, fit the pixels and run only the selected encoder.
    pub fn render(&self, image: &Image, request: Preview) -> Result<Rendered, Error> {
        let prepared = self.prepare(request)?;
        prepared.encoder.render(image, prepared.decision)
    }
}
