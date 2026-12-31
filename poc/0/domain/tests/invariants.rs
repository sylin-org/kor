#![forbid(unsafe_code)]
#![deny(dead_code)]

use kor::linqr::policy::{Policy, RuleError, RuleSeverity};
use kor::prelude::*;
use p1_domain::{
    Country,
    support::{Stage, Ticket},
};

fn rules<T: Entity>() -> Result<Policy<T>, RuleError> {
    T::model_policy()
}

#[entity]
struct Stock {
    id: i64,
    units: i64,
}

#[entity]
impl Stock {
    fn available(&self) -> bool {
        self.units > 0
    }
}

#[test]
fn neither_a_struct_alone_nor_a_query_predicate_declares_a_requirement() {
    assert!(rules::<Country>().unwrap().is_empty());
    assert!(rules::<Stock>().unwrap().is_empty());
    let stock = Stock { id: 1, units: 0 };
    assert!(!stock.available());
    assert_eq!(vec![stock].query(|s| s.available()).count().unwrap(), 0);
}

#[entity]
impl Order {
    /// This comment does not replace an explicit description.
    #[must("positive", "Order at least one unit.")]
    fn has_quantity(&self) -> bool {
        self.units > 0
    }

    /// Most packages hold
    /// at most twelve units.
    #[should]
    fn fits_one_box(&self) -> bool {
        self.units <= 12
    }

    #[must]
    #[cfg(test)]
    fn has_order_number(&self) -> bool {
        self.id > 0
    }

    #[cfg(any())]
    #[must]
    fn disabled(&self) -> bool {
        self.discontinued
    }

    #[should]
    #[cfg_attr(test, cfg(any()))]
    fn ships_today(&self) -> bool {
        self.expedited
    }
}

#[entity]
struct Order {
    id: i64,
    units: i64,
}

#[test]
fn an_earlier_impl_keeps_codes_descriptions_and_severities() {
    let policy = rules::<Order>().unwrap();
    assert_eq!(policy.len(), 3);
    let empty = Order { id: 1, units: 0 };
    assert!(policy.validate(&empty).is_err());
    let [error] = policy.explain(&empty).try_into().unwrap();
    assert_eq!(error.code, "positive");
    assert_eq!(error.description, "Order at least one unit.");
    assert_eq!(error.severity, RuleSeverity::Must);

    let large = Order { id: 2, units: 13 };
    assert!(policy.validate(&large).is_ok());
    let [advice] = policy.explain(&large).try_into().unwrap();
    assert_eq!(advice.code, "fits_one_box");
    assert_eq!(
        advice.description,
        "Most packages hold at most twelve units."
    );
    assert_eq!(advice.severity, RuleSeverity::Warn);

    let unnumbered = Order { id: 0, units: 1 };
    let [missing] = policy.explain(&unnumbered).try_into().unwrap();
    assert_eq!(missing.code, "has_order_number");
    assert_eq!(missing.description, "Rule has_order_number");
}

#[test]
fn generic_retrieval_keeps_a_private_invariant_from_another_crate() {
    let policy = rules::<Ticket>().unwrap();
    let ticket = new!(Ticket {
        subject: "Login".into(),
        description: String::new(),
        priority: 8,
        stage: Stage::Assigned,
        assignee: None
    });
    assert!(policy.validate(&ticket).is_err());
    let [error] = policy.explain(&ticket).try_into().unwrap();
    assert_eq!(error.code, "assigned_has_owner");
    assert_eq!(error.description, "An assigned ticket must name its owner.");
}

#[entity]
struct RepeatedCode {
    id: i64,
}

#[entity]
impl RepeatedCode {
    #[must]
    fn positive(&self) -> bool {
        self.id > 0
    }

    #[should("positive")]
    fn small(&self) -> bool {
        self.id < 10
    }
}

#[entity]
struct RepeatedPredicate {
    id: i64,
}

#[entity]
impl RepeatedPredicate {
    #[must]
    fn positive(&self) -> bool {
        self.id > 0
    }

    #[should]
    fn allowed(&self) -> bool {
        self.id > 0
    }
}

#[test]
fn ambiguous_declarations_return_the_original_errors() {
    assert!(matches!(
        rules::<RepeatedCode>(),
        Err(RuleError::DuplicateCode)
    ));
    assert!(matches!(
        rules::<RepeatedPredicate>(),
        Err(RuleError::DuplicatePredicate)
    ));
}

#[test]
fn a_predicate_can_work_on_a_value_but_exceed_the_capture_limit() {
    use kor::linqr::{CaptureError, ir::MAX_ARENA_NODES};

    // LinqR offers contains_at_least on query expressions. Supply the
    // ordinary str operation so the same predicate runs on the value.
    trait TextSearch {
        fn contains_at_least(&self, words: &[&str], minimum: usize) -> bool;
    }
    impl TextSearch for str {
        fn contains_at_least(&self, words: &[&str], minimum: usize) -> bool {
            words.iter().filter(|&&word| self.contains(word)).count() >= minimum
        }
    }

    #[entity]
    struct Article {
        id: i64,
        title: String,
    }

    #[entity]
    impl Article {
        #[must]
        fn mentions_topic(&self) -> bool {
            self.title
                .contains_at_least(&["rain"; MAX_ARENA_NODES + 1], 1)
        }
    }

    let article = Article {
        id: 1,
        title: "Spring rain".into(),
    };
    assert!(article.mentions_topic());
    assert!(matches!(
        rules::<Article>(),
        Err(RuleError::Capture(CaptureError::ArenaNodes))
    ));
}
