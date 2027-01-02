#![forbid(unsafe_code)]
use linqr_store::sql::RelationalDialect::{Postgres, SqliteHeadless};
use p1_questions::{
    Stock::{Catalog, Shelf},
    matching,
};

#[test]
fn every_local_input_needs_an_unambiguous_identity() {
    for dialect in [Postgres, SqliteHeadless] {
        for (left, right) in [
            (Shelf(None), Catalog),
            (Catalog, Shelf(None)),
            (Shelf(Some(1)), Shelf(None)),
        ] {
            assert_eq!(matching(dialect, left, right).unwrap_err(), "missing shelf");
        }
        assert_eq!(
            matching(dialect, Shelf(Some(1)), Shelf(Some(2))).unwrap_err(),
            "different local identities"
        );
        assert!(matching(dialect, Catalog, Catalog).unwrap().1.is_empty());
    }
}
