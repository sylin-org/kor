#![forbid(unsafe_code)]

use kor::Entity;
use kor::prelude::*;

#[value]
struct Credit {
    author: String,
    #[linqr(skip)]
    notes: String,
}

type Byline = Option<Credit>;

#[value]
struct Draft {
    text: String,
    credit: Byline,
}

#[entity]
struct Article {
    title: String,
    draft: Option<Draft>,
}

#[test]
fn declaration_retains_skipped_fields_through_optional_value_aliases() {
    let a = new!(Article {
        title: "Preview".into(),
        draft: Some(Draft {
            text: "Hello".into(),
            credit: Some(Credit {
                author: "Lee".into(),
                notes: "Keep".into()
            })
        })
    });
    assert_eq!(a.draft.unwrap().credit.unwrap().notes, "Keep");
    let paths = Article::declared_paths();
    assert_eq!(
        paths,
        [
            vec!["id"],
            vec!["title"],
            vec!["draft", "text"],
            vec!["draft", "credit", "author"],
            vec!["draft", "credit", "notes"]
        ]
    );
    assert_eq!(Article::schema().columns.len(), 4);
}
