#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

use linqr::capture::LeafTerm;
use linqr::exec::{After, AllOp, Answer, FirstOp};
use linqr::ir::{LogicalPlan, Scalar, WholeRowMode};
use linqr::query::{ComposeMode, SelectShape};
use linqr::{EvalError, Fetch, LinqSource, Projected, Queryable, Question, Rule};
use linqr_store::{
    PhysicalTemplate, StorageRelation, lower_relation_to_physical, lower_to_physical,
};
use p1_domain::{Todo, TodoId};

// Put private columns first and reorder the public fields to catch positional assumptions.
#[derive(Queryable)]
struct Stored {
    #[linqr(key)]
    tenant: i64,
    revision: i64,
    title: String,
    #[linqr(key)]
    id: TodoId,
    done: bool,
}

fn scope(tenant: i64) -> Rule<Stored> {
    Stored::rule(|s| s.tenant == tenant)
}

struct Visible<P>(P);

impl<P: SelectShape<Out = (TodoId, String, bool)>> SelectShape for Visible<P> {
    type Out = Todo;
    const ARITY: usize = P::ARITY;

    fn terms(&self) -> Vec<LeafTerm> {
        self.0.terms()
    }
}

// Query::ask composes a saved question through the projection. This source
// returns the resulting logical plan to the compiler without executing it.
struct Lower;

impl LinqSource for Lower {
    type Entity = Stored;
    type Family = Lower;
}

impl<K> Answer<Lower, Question<Stored, K>, Lower> for () {
    type Output = LogicalPlan<Stored>;

    fn answer(self, _: Lower, question: Question<Stored, K>) -> Self::Output {
        question.into_parts().0
    }
}

fn mapped<K: After<Projected>>(question: &Question<Todo, K>) -> LogicalPlan<Stored> {
    Lower
        .select(|s| Visible((s.id, s.title, s.done)))
        .ask(question)
}

/// Check the original mode before mapping changes the decoder to projected.
#[diagnostic::on_unimplemented(
    message = "a tracked Todo needs a complete row",
    note = "use all, first or find on the entity, or select a plain value before distinct"
)]
pub trait Complete: After<Projected> {
    const FETCH: Fetch;
}

impl<M: WholeRowMode + ComposeMode<Projected>> Complete for AllOp<Todo, M> {
    const FETCH: Fetch = Fetch::All;
}

impl<M: WholeRowMode + ComposeMode<Projected>> Complete for FirstOp<Todo, M> {
    const FETCH: Fetch = Fetch::First;
}

/// Carry the user's filters, order and window into a single stamped read.
pub fn tracked<K: Complete>(
    tenant: i64,
    question: &Question<Todo, K>,
) -> Result<(PhysicalTemplate, Vec<Scalar>), EvalError> {
    // with_plan imports stages only. The final projection supplies the stamp.
    let relation = StorageRelation::from_table::<Stored>((), Some(&scope(tenant)))
        .with_plan(&mapped(question));
    let output = Stored::plan().select(|s| (s.id, s.title, s.done, s.revision));
    let (template, values, _) = lower_relation_to_physical(&relation, &output, K::FETCH)?;
    Ok((template, values))
}

/// Preserve the user's text projection under the same mandatory scope.
pub fn text(
    tenant: i64,
    question: &Question<Todo, AllOp<String, Projected>>,
) -> Result<(PhysicalTemplate, Vec<Scalar>), EvalError> {
    lower_to_physical(Some(&scope(tenant)), &mapped(question), Fetch::All)
}

#[cfg(test)]
mod tests {
    use super::*;
    use linqr::ir::ExprNode;
    use linqr::{FromRow, Uuid};
    use linqr_store::{ProjectionShape, TerminalDemand};

    #[test]
    fn the_selected_columns_decode_as_one_todo_and_its_revision() {
        let row = Stored {
            tenant: 42,
            revision: 17,
            title: "Ship".into(),
            id: TodoId(Uuid::from_u128(91)),
            done: false,
        };
        let (plan, _) = tracked(row.tenant, &Todo::plan().find(row.id)).unwrap();
        let TerminalDemand::First(ProjectionShape::Exprs(fields)) = &plan.demand else {
            panic!("find must fetch one stamped row")
        };
        let mut values = fields.iter().map(|&id| match plan.node(id) {
            ExprNode::Field(field) => row.field_scalar(*field),
            _ => panic!("each output must be a stored column"),
        });
        let (todo, revision) = <(Todo, i64)>::try_from_row(&mut values).unwrap();
        assert_eq!(todo.id, row.id);
        assert_eq!(todo.title, row.title);
        assert_eq!(todo.done, row.done);
        assert_eq!(revision, row.revision);
        assert!(values.next().is_none());
    }
}
