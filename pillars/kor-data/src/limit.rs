use linqr::HasKey;
use linqr::capture::Val;
use linqr::ir::{ColumnOrigin, FieldId};
use linqr::{CaptureError, ColumnType, Rule};
use std::fmt;
use std::marker::PhantomData;

/// A live child must refer to a live parent. Scope matches by default.
/// A count limit also imposes this requirement on nonempty references.
pub struct Reference<P: HasKey, C: HasKey> {
    owner: FieldId,
    count: Option<(Rule<C>, FieldId)>,
    shared: bool,
    parent: PhantomData<fn() -> P>,
}

impl<P: HasKey, C: HasKey> Reference<P, C> {
    pub(crate) fn new(field: impl Fn(&C::Proxy) -> Val<P::Key>) -> Result<Self, LimitError>
    where
        P::Key: ColumnType,
    {
        validate_key::<P>()?;
        Ok(Self {
            owner: direct::<C, _>(field, LimitError::Owner)?,
            count: None,
            shared: false,
            parent: PhantomData,
        })
    }

    /// Reference one unscoped catalogue across the children's scopes.
    /// The parent must be unscoped and share their transaction owner.
    #[must_use]
    pub fn shared_parent(mut self) -> Self {
        self.shared = true;
        self
    }

    pub fn is_shared(&self) -> bool {
        self.shared
    }
    pub fn owner(&self) -> FieldId {
        self.owner
    }

    /// The counted population and the parent field that limits it, if any.
    pub fn count_limit(&self) -> Option<(&Rule<C>, FieldId)> {
        self.count
            .as_ref()
            .map(|(rows, capacity)| (rows, *capacity))
    }
}

impl<P: HasKey, C: HasKey> From<CountLimit<P, C>> for Reference<P, C> {
    fn from(limit: CountLimit<P, C>) -> Self {
        Self {
            owner: limit.owner,
            count: Some((limit.rows, limit.capacity)),
            shared: false,
            parent: PhantomData,
        }
    }
}

fn validate_key<P: HasKey>() -> Result<(), LimitError>
where
    P::Key: ColumnType,
{
    let [key] = P::KEY_FIELDS else {
        return Err(LimitError::Key);
    };
    if P::Key::NULLABLE || P::KEY_FIELDS != P::schema().key || !matches_field::<P, P::Key>(*key) {
        return Err(LimitError::Key);
    }
    Ok(())
}

/// Each parent limits the number of matching children that refer to it.
/// The same declaration supplies both write checks and audits.
pub struct CountLimit<P: HasKey, C: HasKey> {
    rows: Rule<C>,
    owner: FieldId,
    capacity: FieldId,
    parent: PhantomData<fn() -> P>,
}

impl<P: HasKey, C: HasKey> CountLimit<P, C> {
    /// Capture which rows count, whose allowance they use and where it is stored.
    pub fn new(
        rows: Rule<C>,
        owner: impl Fn(&C::Proxy) -> Val<Option<P::Key>>,
        capacity: impl Fn(&P::Proxy) -> Val<u64>,
    ) -> Result<Self, LimitError>
    where
        P::Key: ColumnType,
    {
        rows.prepare().map_err(LimitError::Capture)?;
        validate_key::<P>()?;
        Ok(Self {
            rows,
            owner: direct::<C, _>(owner, LimitError::Owner)?,
            capacity: direct::<P, _>(capacity, LimitError::Capacity)?,
            parent: PhantomData,
        })
    }

    /// Count all children of the same unscoped parent together.
    pub fn shared_parent(self) -> Reference<P, C> {
        Reference::from(self).shared_parent()
    }

    /// The child condition, including its captured arguments.
    pub fn rows(&self) -> &Rule<C> {
        &self.rows
    }

    /// The optional reference in the child schema.
    pub fn owner(&self) -> FieldId {
        self.owner
    }

    /// The upper bound in the parent schema.
    pub fn capacity(&self) -> FieldId {
        self.capacity
    }
}

fn matches_field<T: HasKey, V: ColumnType>(field: FieldId) -> bool {
    T::schema()
        .columns
        .get(usize::from(field.0))
        .is_some_and(|column| {
            column.ty == V::COL && column.nullable == V::NULLABLE && column.domain == V::DOMAIN
        })
}

fn direct<T: HasKey, V: ColumnType>(
    select: impl Fn(&T::Proxy) -> Val<V>,
    error: LimitError,
) -> Result<FieldId, LimitError> {
    let plan = T::plan().select(select);
    plan.prepare().map_err(LimitError::Capture)?;
    let mut origins = plan.projection_origins();
    match (origins.next(), origins.next()) {
        (Some(ColumnOrigin::Direct { schema, field }), None)
            if std::ptr::eq(schema, T::schema()) && matches_field::<T, V>(field) =>
        {
            Ok(field)
        }
        _ => Err(error),
    }
}

/// Why the two models could not share this count limit.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum LimitError {
    Key,
    Owner,
    Capacity,
    Capture(CaptureError),
}

impl fmt::Display for LimitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Key => f.write_str("The parent needs one required key field."),
            Self::Owner => f.write_str("Select the child field that holds the parent key."),
            Self::Capacity => f.write_str("Select the parent field that holds its capacity."),
            Self::Capture(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for LimitError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Capture(error) => Some(error),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use linqr::Queryable;

    #[derive(Queryable)]
    struct Room {
        seats: u64,
        #[linqr(key)]
        number: i64,
    }

    #[derive(Queryable)]
    struct Booking {
        id: i64,
        requested: Option<i64>,
        confirmed: Option<i64>,
        expires: i64,
    }

    #[test]
    fn the_selected_role_and_the_rule_keep_their_own_fields() {
        let cutoff = 17;
        let active = Booking::rule(|b| b.expires > cutoff);
        let limit = CountLimit::<Room, Booking>::new(active, |b| b.confirmed, |r| r.seats).unwrap();
        assert_eq!(limit.owner(), Booking::F_CONFIRMED);
        assert_eq!(limit.capacity(), Room::F_SEATS);
        let mut fields = Vec::new();
        limit
            .rows()
            .visit_columns(false, |field, _| fields.push(field));
        assert_eq!(fields, [Booking::F_EXPIRES]);
        let mut row = Booking {
            id: 1,
            requested: Some(3),
            confirmed: Some(5),
            expires: cutoff,
        };
        assert!(!limit.rows().matches(&row).unwrap());
        row.expires += 1;
        assert!(limit.rows().matches(&row).unwrap());
    }

    #[test]
    fn a_calculation_cannot_stand_in_for_either_field() {
        let rows = Booking::rule(|b| b.confirmed.is_some());
        assert!(matches!(
            CountLimit::<Room, _>::new(rows.clone(), |b| b.confirmed, |r| r.seats + 1),
            Err(LimitError::Capacity)
        ));
        assert!(matches!(
            CountLimit::<Room, _>::new(rows, |b| b.confirmed.map(|n| n + 1), |r| r.seats),
            Err(LimitError::Owner)
        ));
    }

    #[test]
    fn a_failed_predicate_capture_cannot_become_an_unfiltered_count() {
        let saved = std::cell::Cell::new(None);
        let _ = Booking::plan().select(|row| {
            saved.set(Some(row.expires));
            row.id
        });
        let outside = saved.get().unwrap();
        let refused = Booking::rule(|_| outside > 0);
        assert!(matches!(
            CountLimit::<Room, _>::new(refused, |b| b.confirmed, |r| r.seats),
            Err(LimitError::Capture(CaptureError::ForeignCapture))
        ));
    }

    #[test]
    fn a_handwritten_key_must_agree_with_the_parent_schema() {
        #[derive(Queryable)]
        struct Venue {
            number: i64,
            seats: u64,
        }
        impl HasKey for Venue {
            type Key = i64;
            const KEY_FIELDS: &'static [FieldId] = &[Self::F_SEATS];
            fn key(&self) -> i64 {
                self.number
            }
        }
        assert!(matches!(
            CountLimit::<Venue, Booking>::new(Rule::empty(), |b| b.confirmed, |v| v.seats),
            Err(LimitError::Key)
        ));
    }
}
