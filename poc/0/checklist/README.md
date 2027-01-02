# A checklist

Call `add("Order paper").await?` to add work. Call `pending().await?` for the open titles in alphabetical order. The host starts with `kor::app!()?.build()?`. The [application](src/lib.rs) uses the shared Todo model and SQLite. Its [standalone test](tests/ordinary.rs) chooses a disposable file and reopens it in a fresh application.

Run `cargo test --locked --manifest-path poc/0/Cargo.toml -p p1-checklist` from the repository root.
