//! Keep removed records under the original key. A contributor supplies
//! the access decisions. Data combines these with the operation.
use crate::{
    Error, Record, Records,
    provider::{Intent, Rows},
};
use kor::{AppBuilder, Contribution, ScopeError, assemble};
use std::marker::PhantomData;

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

struct Bound<T>(Option<Check>, PhantomData<fn() -> T>);

pub(super) fn install<T: linqr::HasKey>(builder: AppBuilder) -> AppBuilder {
    builder
        .with(assemble(|parts: &[Contribution<'_, Retention<T>>]| {
            let check = match parts {
                [] => None,
                [part] => Some(part.value.0),
                _ => return Err(Error::DuplicateRetention(std::any::type_name::<T>())),
            };
            Ok(Bound::<T>(check, PhantomData))
        }))
        .context_from::<Bound<T>>()
}

fn check<T: linqr::HasKey>() -> Result<Option<Check>, Error> {
    if crate::databases::conventional::<T>().is_some() {
        return Ok(None);
    }
    Ok(crate::assembled::<T, Bound<T>>(Error::Incompatible)?.0)
}

/// Whether this store must preserve removed records. Provisioning needs
/// the declaration alone, never a caller's inspection grant.
pub fn retains<T: linqr::HasKey>() -> Result<bool, Error> {
    Ok(check::<T>()?.is_some())
}

fn require(check: Option<Check>, action: RetentionAction) -> Result<(), Error> {
    check.ok_or(Error::RetentionRequired)?(action).map_err(Error::Scope)
}

// Resolve the ordinary delete and its grant from one declaration. An
// explicit archive or restore always requires that declaration.
pub(super) fn write<T: linqr::HasKey>(intent: Intent) -> Result<(Intent, bool), Error> {
    let check = check::<T>()?;
    match intent {
        Intent::Delete if check.is_some() => require(check, RetentionAction::Retain)?,
        Intent::Archive => require(check, RetentionAction::Retain)?,
        Intent::Restore => require(check, RetentionAction::Release)?,
        _ => {}
    }
    Ok((intent, check.is_some()))
}

pub(super) fn selection<T: linqr::HasKey>(rows: Rows) -> Result<Option<Rows>, Error> {
    let check = check::<T>()?;
    if rows != Rows::Live {
        require(check, RetentionAction::Inspect)?;
    }
    Ok(check.map(|_| rows))
}
