//! Compare a proposal in the current scope under one grant.
use super::*;
use linqr::guard::{GuardedError, Permit};
use linqr::query::IntoSelect;
use linqr::{Plan, Under};

/// Two answers to the same projection, or no disclosable pair.
/// A comparison says nothing about who wrote a value or when it changed.
#[derive(PartialEq, Eq)]
pub enum Conflict<V> {
    Compared { proposed: V, current: V },
    Unavailable,
}

impl<V> fmt::Debug for Conflict<V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Compared { .. } => f.debug_struct("Compared").finish_non_exhaustive(),
            Self::Unavailable => f.write_str("Unavailable"),
        }
    }
}

pub(super) async fn compare<T: Record, P>(
        value: &T,
        permit: &Permit<'_, T>,
        select: impl Fn(&T::Proxy) -> P,
    ) -> Result<Conflict<P::Out>, Error>
    where
        P: IntoSelect<T>,
        P::Out: kor::Projection,
    {
        let Ok(scope) = Scope::current() else {
            return Ok(Conflict::Unavailable);
        };
        let Ok(here) = current::<T>() else { return Ok(Conflict::Unavailable); };
        let original = Arc::new(here);
        let identity = &identity(value)?;
        let question = Plan::<T>::from(lookup::key_rule::<T>(identity)?)
            .select(select)
            .first();
        // Even the proposal must match the original key and the row grant.
        let proposed = match std::slice::from_ref(value)
            .under(permit)
            .ask(&question)
        {
            Ok(Some(value)) => value,
            Err(GuardedError::Source(_)) => return Err(Error::InvalidValue),
            _ => return Ok(Conflict::Unavailable),
        };

        let read = T::records().under(permit).ask(&question);
        let answer = scope.carry(read.into_future()).with(original.clone()).await;
        // The live binding or a guard's context may change during I/O.
        if !current::<T>().is_ok_and(|now| now.same_binding(&original))
            || question.under(permit).is_err()
        {
            return Ok(Conflict::Unavailable);
        }
        match answer {
            Ok(Ok(Some(current))) => Ok(Conflict::Compared { proposed, current }),
            Ok(Err(GuardedError::Source(
                Error::RouteChanged
                | Error::Unavailable
                | Error::StoreDenied
                | Error::Scope(_)
                | Error::NoSource
                | Error::UnknownStore(_)
                | Error::AmbiguousStore,
            ))) => Ok(Conflict::Unavailable),
            Ok(Err(GuardedError::Source(error))) => Err(error),
            _ => Ok(Conflict::Unavailable),
        }
    }
