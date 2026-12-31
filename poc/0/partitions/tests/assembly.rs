#![forbid(unsafe_code)]

use kor::{App, CompositionError};
use kor_data::Manage;
use p1_branches::{branches, by_branch};
use p1_domain::support::Ticket;

#[test]
fn duplicate_keys_are_never_implicitly_chosen() {
    let result = App::builder()
        .manage::<Ticket>()
        .with(branches::<Ticket>())
        .with(by_branch::<Ticket>())
        .build();
    let Err(CompositionError::Assembly { source, .. }) = result else {
        panic!("duplicate accepted")
    };
    assert!(source.to_string().contains("branch"));
}
