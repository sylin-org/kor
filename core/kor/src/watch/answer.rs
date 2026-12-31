use super::time::Episodes;
use std::sync::Arc;
use std::time::Duration;

use linqr::{Queryable, Rule};
use linqr_stream::{KeyedChange, KeyedError, KeyedView, SnapshotIdentity};

use super::WatchError;

pub(super) type Key<T, K> = Arc<dyn Fn(&T) -> K + Send + Sync>;

// One listener, one selection and one grant. The source can share reads,
// but a change is meaningful only after this listener's projection.
pub(super) struct Answer<T: Queryable, K, V> {
    rule: Rule<T>,
    key: Key<T, K>,
    identity: SnapshotIdentity,
    view: KeyedView<K, V>,
    limit: usize,
    episodes: Option<Episodes<K, V>>,
}

impl<T: Queryable, K: Ord + Clone, V: PartialEq + Clone> Answer<T, K, V> {
    pub(super) fn new(rule: Rule<T>, key: Key<T, K>, limit: usize) -> Self {
        Self {
            rule,
            key,
            // LinqR allocates a fresh selection identity on every call. A
            // replacement grant gets a new Answer, even on the same source.
            identity: SnapshotIdentity::new(0, 0),
            view: KeyedView::new(limit),
            limit,
            episodes: None,
        }
    }

    pub(super) fn for_at_least(&mut self, duration: Duration) {
        self.episodes = Some(Episodes::new(duration));
    }

    pub(super) fn revision(&self) -> u64 {
        self.view
            .last_revision()
            .expect("a tick follows the baseline")
    }

    pub(super) fn tick(&mut self, now: Duration) -> Result<Option<KeyedChange<K, V>>, WatchError> {
        let rows = self
            .episodes
            .as_ref()
            .expect("only timed listeners tick")
            .ready(now);
        self.refresh(self.revision(), rows)
    }

    /// Accept the complete final state of one read or commit. Only a refresh
    /// may skip intermediate revisions. A silent commit still moves the cursor.
    pub(super) fn observe(
        &mut self,
        revision: u64,
        rows: &[T],
        ordered: bool,
        now: Duration,
        mut project: impl FnMut(&T) -> Result<V, WatchError>,
    ) -> Result<Option<KeyedChange<K, V>>, WatchError> {
        if ordered && let Some(last) = self.view.last_revision() {
            let expected = last
                .checked_add(1)
                .ok_or_else(|| WatchError::Source("revision exhausted".into()))?;
            if revision != expected {
                return Err(WatchError::Gap {
                    expected,
                    observed: revision,
                });
            }
        }

        let eval = |error: linqr::EvalError| WatchError::Eval(error.to_string());
        self.rule.validate().map_err(eval)?;
        let mut visible = Vec::new();
        for row in rows {
            if self.rule.matches(row).map_err(eval)? {
                if visible.len() == self.limit {
                    return Err(WatchError::Capacity { limit: self.limit });
                }
                visible.push(((self.key)(row), project(row)?));
            }
        }
        if let Some(episodes) = &mut self.episodes {
            episodes.update(now, visible)?;
            visible = episodes.ready(now);
        }
        self.refresh(revision, visible)
    }

    fn refresh(
        &mut self,
        revision: u64,
        visible: Vec<(K, V)>,
    ) -> Result<Option<KeyedChange<K, V>>, WatchError> {
        self.view
            .refresh(self.identity.assert_complete(visible, Some(revision)))
            .map_err(|error| match error {
                KeyedError::CapacityExceeded { max_rows } => {
                    WatchError::Capacity { limit: max_rows }
                }
                other => WatchError::Source(other.to_string()),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use linqr::Delta::{Entered, Exited, Modified};
    use linqr_stream::KeyedChange::{Baseline, Batch};

    #[derive(Queryable)]
    struct Reading {
        id: i64,
        visible: bool,
        value: i64,
        detail: i64,
    }

    fn reading(id: i64, detail: i64) -> Reading {
        Reading {
            id,
            visible: true,
            value: 10,
            detail,
        }
    }

    fn readings(limit: usize) -> Answer<Reading, i64, i64> {
        Answer::new(Reading::rule(|r| r.visible), Arc::new(|r| r.id), limit)
    }

    #[test]
    fn a_commit_replaces_a_key_at_capacity_and_canceled_work_is_silent() {
        let mut answer = readings(1);
        assert_eq!(
            answer
                .observe(5, &[reading(1, 0)], true, Duration::ZERO, |r| Ok(r.value))
                .unwrap(),
            Some(Baseline(vec![(1, 10)]))
        );
        assert_eq!(
            answer
                .observe(6, &[reading(2, 0)], true, Duration::ZERO, |r| Ok(r.value))
                .unwrap(),
            Some(Batch(vec![Exited((1, 10)), Entered((2, 10))]))
        );
        let mut commit = vec![reading(2, 0)];
        commit.push(reading(3, 0));
        commit.retain(|r| r.id != 3);
        assert_eq!(
            answer
                .observe(7, &commit, true, Duration::ZERO, |r| Ok(r.value))
                .unwrap(),
            None
        );
        assert_eq!(
            answer
                .observe(8, &[], true, Duration::ZERO, |r| Ok(r.value))
                .unwrap(),
            Some(Batch(vec![Exited((2, 10))]))
        );
    }

    #[test]
    fn each_projection_has_its_own_baseline_and_cursor() {
        let mut public = readings(1);
        let mut detailed = Answer::new(public.rule.clone(), public.key.clone(), 1);
        assert_ne!(public.identity, detailed.identity);
        let mut hidden = reading(2, 0);
        hidden.visible = false;
        public
            .observe(3, &[hidden, reading(1, 1)], true, Duration::ZERO, |r| {
                Ok(r.value)
            })
            .unwrap();
        assert_eq!(
            public
                .observe(4, &[reading(1, 2)], true, Duration::ZERO, |r| Ok(r.value))
                .unwrap(),
            None
        );
        assert_eq!(
            detailed
                .observe(4, &[reading(1, 2)], true, Duration::ZERO, |r| Ok(r.detail))
                .unwrap(),
            Some(Baseline(vec![(1, 2)]))
        );
        let next = [reading(1, 3)];
        assert_eq!(
            public
                .observe(5, &next, true, Duration::ZERO, |r| Ok(r.value))
                .unwrap(),
            None
        );
        assert_eq!(
            detailed
                .observe(5, &next, true, Duration::ZERO, |r| Ok(r.detail))
                .unwrap(),
            Some(Batch(vec![Modified {
                before: (1, 2),
                after: (1, 3)
            }]))
        );
        assert_eq!(public.view.last_revision(), Some(5));
    }

    #[test]
    fn an_invalid_snapshot_never_becomes_a_batch_of_exits() {
        let mut answer = readings(2);
        answer
            .observe(1, &[reading(1, 0)], true, Duration::ZERO, |r| Ok(r.value))
            .unwrap();
        let duplicate = [reading(2, 0), reading(2, 1)];
        assert!(matches!(
            answer.observe(2, &duplicate, true, Duration::ZERO, |r| Ok(r.value)),
            Err(WatchError::Source(_))
        ));
        assert!(matches!(
            readings(1).observe(
                1,
                &[reading(1, 0), reading(2, 0)],
                true,
                Duration::ZERO,
                |r| Ok(r.value)
            ),
            Err(WatchError::Capacity { limit: 1 })
        ));
    }

    #[test]
    fn a_refresh_can_skip_revisions_but_an_ordered_answer_cannot() {
        let mut answer = readings(1);
        assert_eq!(
            answer
                .observe(7, &[], true, Duration::ZERO, |r| Ok(r.value))
                .unwrap(),
            Some(Baseline(vec![]))
        );
        assert!(matches!(
            answer.observe(9, &[], true, Duration::ZERO, |r| Ok(r.value)),
            Err(WatchError::Gap {
                expected: 8,
                observed: 9
            })
        ));
        assert_eq!(
            answer
                .observe(9, &[], false, Duration::ZERO, |r| Ok(r.value))
                .unwrap(),
            None
        );
        assert!(
            answer
                .observe(8, &[reading(1, 0)], false, Duration::ZERO, |r| Ok(r.value))
                .is_err()
        );
    }
}
