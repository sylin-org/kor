//! Keep removed records under the original key. A contributor supplies
//! the access decisions. Data combines these with the operation.
use crate::{
    Error, Record, Records,
    provider::{Intent, Rows},
};
use kor::{AppBuilder, Contribution, Scope, ScopeError, assemble};
use std::marker::PhantomData;
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetentionAction {
    Inspect,
    Retain,
    Release,
}

type Check = fn(RetentionAction) -> Result<(), ScopeError>;

/// Contribute one retention choice for a model. The check runs in the
/// scope performing the operation, including for a previously built query.
pub struct Retention<T>(Check, PhantomData<fn() -> T>);

impl<T> Retention<T> {
    pub fn new(check: Check) -> Self {
        Self(check, PhantomData)
    }
}

impl<T: Record> Retention<T> {
    /// Set membership on a query. The executing scope must authorize the
    /// selection before the provider receives it.
    pub fn select(mut records: Records<T>, rows: Rows) -> Records<T> {
        records.rows = rows;
        records
    }
}

struct Bound<T>(Arc<OnceLock<Option<Check>>>, PhantomData<fn() -> T>);

pub(super) fn install<T: 'static>(builder: AppBuilder) -> AppBuilder {
    let slot = Arc::new(OnceLock::new());
    builder
        .context(Bound::<T>(slot.clone(), PhantomData))
        .with(assemble(
            move |parts: &[Contribution<'_, Retention<T>>]| {
                let check = match parts {
                    [] => None,
                    [part] => Some(part.value.0),
                    _ => return Err(Error::DuplicateRetention(std::any::type_name::<T>())),
                };
                assert!(slot.set(check).is_ok(), "assembled twice");
                Ok(Bound::<T>(slot.clone(), PhantomData))
            },
        ))
}

fn check<T: 'static>() -> Result<Option<Check>, Error> {
    Scope::get::<Bound<T>>()
        .map_err(Error::Scope)?
        .0
        .get()
        .copied()
        .ok_or(Error::Incompatible)
}

/// Whether this store must preserve removed records. Provisioning needs
/// the declaration alone, never a caller's inspection grant.
pub fn retains<T: 'static>() -> Result<bool, Error> {
    Ok(check::<T>()?.is_some())
}

fn require(check: Option<Check>, action: RetentionAction) -> Result<(), Error> {
    check.ok_or(Error::RetentionRequired)?(action).map_err(Error::Scope)
}

// Resolve the ordinary delete and its grant from one declaration. An
// explicit archive or restore always requires that declaration.
pub(super) fn write<T: 'static>(intent: Intent) -> Result<(Intent, bool), Error> {
    let check = check::<T>()?;
    let intent = match intent {
        Intent::Delete(n) if check.is_some() => Intent::Archive(n),
        other => other,
    };
    match intent {
        Intent::Archive(_) => require(check, RetentionAction::Retain)?,
        Intent::Restore(_) => require(check, RetentionAction::Release)?,
        _ => {}
    }
    Ok((intent, check.is_some()))
}

pub(super) fn selection<T: 'static>(rows: Rows) -> Result<Option<Rows>, Error> {
    let check = check::<T>()?;
    if rows != Rows::Live {
        require(check, RetentionAction::Inspect)?;
    }
    Ok(check.map(|_| rows))
}
