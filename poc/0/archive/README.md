# A recycle bin for managed records

Use `in_archive(work)` to select the [archive partition](../../../pillars/kor-data/README.md#choose-a-partition). The caller keeps its database, applicable scope and permissions. This selects a destination and leaves existing records in place.

Give a ticket a recycle bin with `.with(archive::<Ticket>())`. The model stays the same. Import `p1_archive::*` where callers need the bin. Its [record extension](src/lib.rs) changes membership while keeping the stored fields intact.

```rust
# use kor_data::{Record, Refused};
use p1_archive::*;

# async fn file<T: Record>(ticket: T) -> Result<T, Box<Refused<T>>> {
let filed = ticket.archive().await?;
# Ok(filed)
# }
```

Ordinary questions then leave that ticket out. Grant `InspectArchive` in a trusted scope to check membership with `Ticket::archived().find(id).await?` or to ask about both lists with `Ticket::including_archived()`. On an existing source, `archived_only()` and `including_archived()` keep the caller's permit. Grant `Restore` separately for `filed.restore().await?`. Neither grant changes the partition.

A caller can also use `item.delete().await?`. With this contributor installed, [the same call](../partitions/tests/archive.rs) keeps the record for an authorized restore. Without retention, a supporting store can delete it permanently. Use `item.archive().await?` to require retention explicitly and keep the returned value.

An import gives callers the methods. It cannot install retention or grant access. The SQL prototype compares the supplied fields with the current record in scope during archive and restore. A mismatch returns `Error::UnsavedChanges` with the proposal. Check the stored value before deciding whether to save or discard an edit. An ordinary save cannot restore an archived record.

This contributor owns the choice to retain records, its vocabulary and its grants. [Data](../../../pillars/kor-data/README.md#give-a-model-a-recycle-bin) passes that choice through reads and writes. The [branch tests](../partitions/tests/archive.rs) exercise both sides, including a failed transaction followed by a successful edit.
