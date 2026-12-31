# A library of named attachments

A caller knows the name of a report. The host chooses a library and other contributors can require scope facts for that subject.

```rust
use kor::App;
use kor_storage::Library;
use p1_library::{Attach, Attachments};

struct Ticket;

# async fn example(library: Library) -> Result<(), Box<dyn std::error::Error>> {
let app = App::builder().attachments::<Ticket>(library).build()?;
app.scope(async {
    let version = Attachments::<Ticket>::publish("report.pdf", b"draft").await?;
    assert_eq!(Attachments::<Ticket>::read("report.pdf").await?, b"draft");
    Ok::<_, p1_library::Error>(version)
}).await??;
# Ok(())
# }
```

[The consumer](src/lib.rs) uses `use_scope_keys::<T>()` to share the host’s declarations with any other consumer of this subject. At each call it resolves the required facts before looking up a name or accessing [Storage](../../../pillars/kor-storage/README.md). With no declarations, the subject has one shared collection of names.

The host keeps the name index in memory. Each publication claims a fresh immutable version. Publishing the same name again changes the current reference in that scope. Older bytes remain in the library. Canceling a write after publication can leave unreferenced bytes. Closing the host drops the index.
