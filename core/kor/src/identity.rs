use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use linqr::Uuid;

/// The actual key type, including a business key supplied by the author.
pub type Id<T> = <T as linqr::HasKey>::Key;

#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no generated identity for `new!`",
    note = "use a struct literal for a supplied ID or business key"
)]
pub trait GeneratedIdentity: linqr::HasKey {
    fn fresh_id() -> Self::Key;
}

/// The UUIDs reserved by one logical operation across its attempts.
///
/// Use a separate sequence for each operation. Each attempt reuses the same
/// prefix, in allocation order. A retry must make the same requests in the
/// same order. Racing independent tasks need separate sequences.
#[derive(Default)]
pub struct RetryIds(Arc<Mutex<Vec<Uuid>>>);

struct Attempt {
    ids: Arc<Mutex<Vec<Uuid>>>,
    next: AtomicUsize,
}

impl RetryIds {
    /// Supply this value to `app.scope(work).with(ids.attempt())` for each
    /// try. Nested work shares the cursor unless given its own attempt.
    pub fn attempt(&self) -> impl Send + Sync + 'static + use<> {
        Attempt {
            ids: self.0.clone(),
            next: AtomicUsize::new(0),
        }
    }
}

#[doc(hidden)]
pub fn __fresh_id() -> Uuid {
    let generate = || Uuid::from_bytes(uuid::Uuid::now_v7().into_bytes());
    let Ok(attempt) = crate::Scope::get::<Attempt>() else {
        return generate();
    };
    let mut ids = attempt.ids.lock().unwrap();
    let index = attempt.next.fetch_add(1, Ordering::Relaxed);
    if index == ids.len() {
        ids.push(generate());
    }
    ids[index]
}

/// Construct a new entity with a fresh conventional identity. Use a struct
/// literal instead when supplying an existing identity or a business key.
#[macro_export]
macro_rules! new {
    ($($ty:ident)::+ { $($field:ident $(: $value:expr)?),* $(,)? }) => {
        $($ty)::+ {
            id: <$($ty)::+ as $crate::GeneratedIdentity>::fresh_id(),
            $($field $(: $value)?),*
        }
    };
}
