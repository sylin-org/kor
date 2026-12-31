#![forbid(unsafe_code)]

use kor::prelude::*;

mod support {
    use super::*;

    #[value]
    pub struct Draft {
        pub summary: String,
        pub body: String,
    }

    pub type Reply = Option<Draft>;

    #[entity]
    pub struct Ticket {
        pub subject: String,
        pub draft: Reply,
        pub queue: String,
    }
}

mod desk {
    use super::*;

    #[view(super::support::Ticket)]
    pub struct AttentionItem {
        pub queue: String,
        #[select(draft.summary)]
        pub draft_summary: Option<String>,
        pub subject: String,
        #[cfg(any())]
        pub removed: String,
    }
}

#[test]
fn fields_follow_names_and_keep_the_optional_draft_boundary() -> Result<(), kor::linqr::EvalError> {
    use support::{Draft, Ticket};
    let tickets = vec![
        new!(Ticket {
            subject: "Reset password".into(),
            draft: Some(Draft {
                summary: "Check the reset link".into(),
                body: "Full reply".into(),
            }),
            queue: "Accounts".into()
        }),
        new!(Ticket {
            subject: "Receipt".into(),
            draft: None,
            queue: "Billing".into()
        }),
    ];
    let items = tickets.select(desk::AttentionItem::project).all()?;
    assert_eq!(items[0].queue, "Accounts");
    assert_eq!(items[0].subject, "Reset password");
    assert_eq!(
        items[0].draft_summary.as_deref(),
        Some("Check the reset link")
    );
    assert_eq!(items[1].draft_summary, None);
    Ok(())
}

#[test]
fn a_view_can_project_an_imported_model() -> Result<(), kor::linqr::EvalError> {
    use p1_domain::Todo;

    #[view(p1_domain::Todo)]
    struct Card {
        id: Id<Todo>,
        title: String,
        done: bool,
    }

    let todos = vec![new!(Todo {
        title: "Test a view".into(),
        done: false
    })];
    let cards = todos.select(Card::project).all()?;
    assert_eq!(cards[0].id, todos[0].id);
    assert_eq!(cards[0].title, todos[0].title);
    assert!(!cards[0].done);
    Ok(())
}
