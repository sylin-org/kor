#![forbid(unsafe_code)]

use kor::{App, CompositionError, Module};
use kor_data::provider::Partition;
use kor_data::{Container, Manage};
use p1_branches::branches;
use p1_domain::support::Ticket;

#[test]
fn duplicate_keys_are_never_implicitly_chosen() {
    let result = App::builder()
        .manage::<Ticket>()
        .with(branches::<Ticket>())
        .with(Container::<Ticket>::discriminator(
            "branch",
            || unreachable!(),
        ))
        .build();
    let Err(CompositionError::Assembly { source, .. }) = result else {
        panic!("duplicate accepted")
    };
    assert!(source.to_string().contains("branch"));
}

#[test]
fn two_retention_declarations_conflict_even_if_they_agree() {
    use p1_archive::archive;
    let result = App::builder()
        .with(archive::<Ticket>())
        .manage::<Ticket>()
        .with(archive::<Ticket>())
        .build();
    let Err(CompositionError::Assembly { source, .. }) = result else {
        panic!("duplicate retention accepted")
    };
    assert!(source.to_string().contains("Ticket"));
}

#[test]
fn check_the_mapping_before_asking_for_membership() {
    let missing = App::builder().build().unwrap();
    missing
        .run(|| {
            assert!(Partition::declared::<Ticket>().is_err());
            assert!(kor_data::uses_containers::<Ticket>().is_err());
        })
        .unwrap();

    let plain = App::builder().manage::<Ticket>().build().unwrap();
    plain
        .run(|| {
            assert!(
                Partition::declared::<Ticket>()
                    .unwrap()
                    .unwrap()
                    .keys
                    .is_empty()
            );
            assert!(!kor_data::uses_containers::<Ticket>().unwrap());
        })
        .unwrap();

    let scoped = App::builder()
        .manage::<Ticket>()
        .with(branches::<Ticket>())
        .with(Module::new().local(Container::<Ticket>::discriminator(
            "hidden",
            || unreachable!(),
        )))
        .build()
        .unwrap();
    scoped
        .run(|| {
            let shape = Partition::declared::<Ticket>().unwrap().unwrap();
            assert_eq!(
                shape.keys.as_ref(),
                [("account", String::new()), ("branch", String::new())]
            );
            assert!(kor_data::uses_containers::<Ticket>().unwrap());
        })
        .unwrap();

    for invalid in [
        Container::<Ticket>::discriminator("", || unreachable!()),
        Container::<Ticket>::by_key("absent", |_| true),
    ] {
        assert!(matches!(
            App::builder().manage::<Ticket>().with(invalid).build(),
            Err(CompositionError::Assembly { .. })
        ));
    }
}
