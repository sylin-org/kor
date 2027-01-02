#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

use kor::prelude::*;
use kor_data::{Error, Record, manage};
use p1_domain::Todo;

pub fn app() -> Result<kor::AppBuilder, kor::CompositionError> {
    kor::app!(using = [manage::<Todo>()])
}

pub async fn add(title: &str) -> Result<(), Error> {
    new!(Todo {
        title: title.into(),
        done: false
    })
    .save()
    .await?;
    Ok(())
}

pub async fn pending() -> Result<Vec<String>, Error> {
    Todo::pending()
        .on(Todo::records())
        .order_by(|t| t.title)
        .select(|t| t.title)
        .all()
        .await
}
