#![forbid(unsafe_code)]

use kor::prelude::*;

#[value]
struct Credit {
    author: String,
    #[linqr(skip)]
    #[protected]
    r#type: String,
}

type Byline = Option<Credit>;

#[value]
struct Draft {
    #[protected]
    #[linqr(note("relational", "column", "body_text"))]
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
                r#type: "Contributor".into()
            })
        })
    });
    assert_eq!(a.draft.unwrap().credit.unwrap().r#type, "Contributor");
    let paths = Article::declared_paths();
    assert_eq!(
        paths,
        [
            vec!["id"],
            vec!["title"],
            vec!["draft", "text"],
            vec!["draft", "credit", "author"],
            vec!["draft", "credit", "type"]
        ]
    );
    assert_eq!(Article::schema().columns.len(), 4);
}

#[test]
fn protection_follows_declared_names_through_optional_values() {
    assert!(Article::is_protected(&["draft", "text"]));
    assert!(Article::is_protected(&["draft", "credit", "type"]));
    assert!(!Article::is_protected(&["draft", "credit", "author"]));
    assert!(!Article::is_protected(&["draft", "credit"]));
    assert!(!Article::is_protected(&["draft"]));
    assert!(!Article::is_protected(&[]));
    assert!(!Article::is_protected(&["draft", "text", "unknown"]));
    assert!(!Article::is_protected(&["draft", "body_text"]));

    let columns = &Article::schema().columns;
    let text = &columns[2];
    assert_eq!(text.path, ["draft", "text"]);
    assert!(Article::is_protected(&text.path));
    assert_eq!(text.required_in(), Some(1));
    assert_eq!(text.notes.len(), 1);
    assert_eq!(text.note("relational", "column"), Some("body_text"));
    assert_eq!(columns[3].path, ["draft", "credit", "author"]);
    assert!(columns[3].notes.is_empty());
}
