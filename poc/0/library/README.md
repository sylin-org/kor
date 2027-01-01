# A library of named attachments

A caller knows the name of a report. The host chooses a library. `shared_attachments` gives the subject one directory of names shared by every caller.

```rust
use kor::App;
use kor_storage::Library;
use p1_library::{Attach, Attachments};

struct Ticket;

# async fn example(library: Library) -> Result<(), Box<dyn std::error::Error>> {
let app = App::builder().shared_attachments::<Ticket>(library).build()?;
app.scope(async {
    let object_id = Attachments::<Ticket>::publish("report.pdf", b"draft").await?;
    assert_eq!(Attachments::<Ticket>::read("report.pdf").await?, b"draft");
    Ok::<_, p1_library::Error>(object_id)
}).await??;
# Ok(())
# }
```

For isolated names, `attachments_in::<T>(library, directory)` takes a function returning `Result<Vec<String>, kor::ScopeError>`. Each directory component stays separate. [Branches](../branches/src/lib.rs) uses the confirmed account and membership to choose the directory. [The consumer](src/lib.rs) resolves it before a name lookup or a [Storage](../../../pillars/kor-storage/README.md) call and checks it again after the call. It has no dependency on Data or Branches.

The host keeps the name index in memory. Each publication claims a fresh object ID for immutable bytes. Publishing the same name again changes the current reference in that scope. Older bytes remain in the library. Canceling a write after publication can leave unreferenced bytes. Closing the host drops the index.
