#![forbid(unsafe_code)]

use kor::{App, CompositionError, Module, Scope, ScopeError, new};
use kor_data::{Manage, rules};
use linqr::policy::{Policy, RuleError};
use p1_domain::{Country, Todo};

fn untitled() -> Todo {
    new!(Todo {
        title: String::new(),
        done: true
    })
}

#[test]
fn a_managed_model_can_have_no_rules_but_a_missing_model_is_an_error() {
    use kor_data::AccessError;

    let builder = App::builder().manage::<Todo>();
    use std::task::{Context, Poll, Waker};
    let mut pending = Box::pin(builder.scope(async { rules::<Todo>() }));
    assert!(matches!(
        pending
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop())),
        Poll::Ready(Ok(Err(AccessError::Unbuilt)))
    ));
    let host = builder.build().unwrap();
    assert!(matches!(
        rules::<Todo>(),
        Err(AccessError::Scope(ScopeError::Outside))
    ));
    let scope = host
        .run(|| {
            assert!(rules::<Todo>().unwrap().validate(untitled()).is_ok());
            assert!(matches!(rules::<Country>(), Err(AccessError::Unmanaged(_))));
            Scope::current().unwrap()
        })
        .unwrap();
    assert!(matches!(
        scope.enter(rules::<Todo>),
        Err(AccessError::Scope(ScopeError::Closed))
    ));
}

#[test]
fn two_registrations_cannot_choose_a_winner_by_order() {
    assert!(
        App::builder()
            .manage::<Todo>()
            .manage::<Todo>()
            .build()
            .is_err()
    );
}

#[test]
fn an_unrelated_factory_cannot_make_the_assembled_rules_ambiguous() {
    let factory = kor::provide(|| -> kor_data::Rules<Todo> {
        panic!("validation must leave factories idle")
    });
    let host = App::builder().manage::<Todo>().with(factory);
    let Err(error) = host.build() else {
        panic!("an ambiguous Rules input escaped startup")
    };
    let message = error.to_string();
    assert!(
        message.contains("Rules") && message.contains("Todo"),
        "{message}"
    );
}

#[test]
fn local_declarations_stay_in_their_own_module() {
    let local = Policy::<Todo>::new()
        .must("local", "Needs a title", |t| !t.title.is_empty())
        .unwrap();
    let host = App::builder()
        .with(Module::new().local(local))
        .manage::<Todo>()
        .build()
        .unwrap();
    assert!(host.run(|| rules::<Todo>().unwrap().is_empty()).unwrap());
}

#[test]
fn a_collision_rejects_the_host_at_composition() {
    for same_code in [false, true] {
        let first = Policy::<Todo>::new()
            .must("needed", "Title", |t| !t.title.is_empty())
            .unwrap();
        let other = if same_code {
            Policy::<Todo>::new().must("needed", "Pending", |t| !t.done)
        } else {
            Policy::<Todo>::new().must("also_needed", "Also title", |t| !t.title.is_empty())
        }
        .unwrap();
        let host = App::builder()
            .with(first)
            .manage::<Todo>()
            .with(other)
            .build();
        let Err(CompositionError::Assembly { source, .. }) = host else {
            panic!("ambiguous rule was accepted or the cause was lost")
        };
        let expected = if same_code {
            RuleError::DuplicateCode
        } else {
            RuleError::DuplicatePredicate
        };
        assert_eq!(source.downcast_ref::<RuleError>(), Some(&expected));
    }
}

#[cfg(feature = "completion")]
mod contribution {
    use super::*;
    use kor::prelude::*;
    use std::sync::Arc;

    fn accepts<T: HasKey>(value: &T) -> bool {
        rules::<T>().unwrap().validate(value).is_ok()
    }

    #[test]
    fn a_generic_check_and_an_independent_audit_share_the_installed_rule() {
        let host = App::builder()
            .manage::<Todo>()
            .with(p1_records::completion().unwrap())
            .with(
                Policy::<Todo>::new()
                    .warn("draft", "Still open", |t| t.done)
                    .unwrap(),
            )
            .build()
            .unwrap();
        host.run(|input: &kor_data::Rules<Todo>| {
            let policy = rules::<Todo>().unwrap();
            assert!(std::ptr::eq(&*policy, &**input));
            assert_eq!(policy.len(), 2);
            assert!(Arc::ptr_eq(&policy, &rules::<Todo>().unwrap()));
            let mut bad = untitled();
            assert!(!accepts(&bad));
            assert!(policy.validate(&bad).is_err());
            let id = bad.id;
            let mut draft = untitled();
            draft.done = false;
            assert!(accepts(&draft));
            let audit = policy.failing();
            let rows = vec![draft, bad];
            assert_eq!(rows.query(audit.test()).count().unwrap(), 1);
            assert_eq!(rows.query(audit.test()).first().unwrap().unwrap().id, id);
            bad = rows.into_iter().next_back().unwrap();
            bad.title = "Packed".into();
            assert!(accepts(&bad));
        })
        .unwrap();
    }

    #[test]
    fn a_separate_policy_for_a_preview_cannot_replace_the_managed_input() {
        let host = App::builder()
            .manage::<Todo>()
            .with(p1_records::completion().unwrap())
            .with(Arc::new(Policy::<Todo>::new()))
            .build()
            .unwrap();
        host.run(
            |input: &kor_data::Rules<Todo>, preview: &Arc<Policy<Todo>>| {
                assert!(preview.is_empty());
                assert!(input.validate(untitled()).is_err());
                assert!(std::ptr::eq(&*rules::<Todo>().unwrap(), &**input));
            },
        )
        .unwrap();
    }

    #[test]
    fn the_same_type_can_have_two_concurrent_hosts() {
        let strict = App::builder()
            .with(p1_records::completion().unwrap())
            .manage::<Todo>()
            .build()
            .unwrap();
        let loose = App::builder().manage::<Todo>().build().unwrap();
        let gate = std::sync::Barrier::new(2);
        std::thread::scope(|threads| {
            for (host, expected) in [(&strict, false), (&loose, true)] {
                let gate = &gate;
                threads.spawn(move || {
                    host.run(|| {
                        gate.wait();
                        assert_eq!(accepts(&untitled()), expected);
                    })
                    .unwrap()
                });
            }
        });
        strict
            .run(|| {
                assert!(!accepts(&untitled()));
                assert!(loose.run(|| accepts(&untitled())).unwrap());
                assert!(!accepts(&untitled()));
            })
            .unwrap();
    }
}
