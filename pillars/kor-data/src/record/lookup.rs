//! Reuse one LinqR key predicate per distinct identity. Only Data knows
//! which output positions must receive independent observations.
use super::*;
use linqr::Rule;
use std::collections::BTreeMap;

/// An ordered, lazy lookup. Absent and out-of-scope records both yield None.
#[must_use = "a lookup does no work until awaited"]
pub struct FindMany<T: Record> {
    positions: BTreeMap<Vec<Scalar>, Vec<usize>>,
    len: usize,
    model: std::marker::PhantomData<fn() -> T>,
}

type Answer<T> = Vec<Option<Tracked<T>>>;

// Reuse find's typed field mapping after taking ownership of a borrowed key.
struct Encoded<'a>(&'a [Scalar]);

impl<K> KeyArg<K> for Encoded<'_> {
    fn push_key_scalars(self, out: &mut Vec<Scalar>) {
        out.extend_from_slice(self.0);
    }
}

impl<T: Record> FindMany<T> {
    pub(super) fn new(keys: impl IntoIterator<Item = impl KeyArg<T::Key>>) -> Self {
        let mut positions = BTreeMap::<_, Vec<_>>::new();
        let mut len = 0;
        for key in keys {
            let mut values = Vec::with_capacity(T::KEY_FIELDS.len());
            key.push_key_scalars(&mut values);
            positions.entry(values).or_default().push(len);
            len += 1;
        }
        Self {
            positions,
            len,
            model: std::marker::PhantomData,
        }
    }

    fn filters(&self) -> Result<Box<[Rule<T>]>, Error> {
        self.positions
            .keys()
            .map(|values| {
                if values.is_empty()
                    || values.len() != T::KEY_FIELDS.len()
                    || !T::KEY_FIELDS
                        .iter()
                        .zip(values)
                        .all(|(&field, value)| T::schema().col(field).domain.contains(value))
                {
                    return Err(Error::InvalidValue);
                }
                let (plan, _) = T::plan().find(Encoded(values)).into_parts();
                Rule::try_from(plan).map_err(|_| Error::InvalidValue)
            })
            .collect()
    }

    fn arrange(mut self, rows: Vec<Tracked<T>>) -> Result<Answer<T>, Error> {
        let mut ordered = std::iter::repeat_with(|| None)
            .take(self.len)
            .collect::<Vec<_>>();
        for row in rows {
            let receipt = &row.receipt;
            let key = match &receipt.stamp.baseline {
                Baseline::Key(key) => key,
                Baseline::Retained { values, .. } => &key::<T>(values).ok_or(Error::Decode)?,
            };
            let indices = self.positions.remove(key).ok_or(Error::Decode)?;
            let (&first, rest) = indices.split_first().ok_or(Error::Decode)?;
            for &index in rest {
                ordered[index] = Some(Tracked {
                    value: row.value.duplicate(),
                    receipt: Receipt {
                        stamp: receipt.stamp.clone(),
                        source: receipt.source.clone(),
                        partition: receipt.partition.clone(),
                    },
                });
            }
            ordered[first] = Some(row);
        }
        Ok(ordered)
    }

    /// Check the complete lookup, including each key's use as a filter.
    #[cfg(feature = "guard")]
    pub async fn under(
        self,
        permit: &linqr::guard::Permit<'_, T>,
    ) -> Result<Answer<T>, linqr::guard::GuardedError<Error>> {
        use linqr::{Under, guard::GuardedError};
        let keys = self.filters().map_err(GuardedError::Source)?;
        let Some(filter) = crate::provider::any_key(&keys) else {
            return Ok(Vec::new());
        };
        let rows = Records::lookup(keys)
            .under(permit)
            .ask(&filter.all())
            .await?;
        self.arrange(rows).map_err(GuardedError::Source)
    }
}

impl<T: Record> IntoFuture for FindMany<T> {
    type Output = Result<Answer<T>, Error>;
    type IntoFuture = BoxFuture<'static, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let keys = self.filters()?;
            let Some(filter) = crate::provider::any_key(&keys) else {
                return Ok(Vec::new());
            };
            let rows = Records::lookup(keys).ask(&filter.all()).await?;
            self.arrange(rows)
        })
    }
}
