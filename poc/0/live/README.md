# P6 · Follow the preview queue

A support agent wants to see the filenames they can work on. The [attachment](../attachments/README.md) supplies the rule. The [preview worker](../previews/README.md) uses the same rule to request durable work. Closing the screen should leave the worker's job alone.

```rust
let pending = Attachment::records()
    .under(&staff)
    .query(Attachment::awaiting_preview().test())
    .watch();

let names = pending.select(|a| a.filename.clone());
names.when(show).otherwise(remove);
```

If both handlers want the attachment, write `pending.when(show_file).otherwise(hide_file);`. The model needs no extra derives. Choose a projection when the handler only needs a name.

Declare the watch in the application's scope. The first listener reads the current queue as a silent baseline. For the initial list and a handle you keep yourself, use `let desk = names.on(Entered, show)?` and `desk.initial()?`. Use `Modified` for changes to visible names. Projection determines which values matter for comparison. This caller needs permission to read whole attachments. The SQL question checks that permission before the projection runs. No image payload is needed to compare filenames.

The [running application](tests/queue.rs) pauses the first SELECT, commits from another host and resumes the read. Its listener catches up. The compatibility fixture puts one attachment in another partition and excludes a second key with a rule. Both stay out of the answer. An internal note changes only the note listener. A late listener starts quietly. A column restriction refuses the whole-row watch, even if its local projection uses only the filename.

The application revokes one listener during a read. A different listener continues. A write interrupted just after recording work leaves no record, job or entry. A completed preview removes a row. The final listener detaches while a real read is in flight and a new save records work without starting another read. A deliberate read failure stops the observation. Attaching again establishes a fresh baseline that matches a newly authorized query.

The [supervisor test](tests/restricted_watch.rs) reads an authorized `AttentionItem` projection on SQLite and PostgreSQL and uses the same view to [compare an edit](../../../pillars/kor-data/README.md#compare-an-edit). The supervisor cannot compare private descriptions. A local `watch().select(...)` still needs the whole ticket. With no grant for its description the watch refuses registration. Projecting inside the store for a restricted watch remains [planned](../../../docs/plans/delivery.md#what-m04-inherits).

The [recycle bin example](tests/archive.rs) follows two answers under the same staff permit and branch. A visible ticket leaves one list and enters the other. Restoring it reverses both changes. A private ticket stays out of both lists. Each list is compared with a fresh authorized query.

The relational binding samples complete answers. A record that enters and leaves between samples can go unseen. Use a [durable request](../../../families/kor-data-relational/README.md#commit-work-with-the-record) for required work. The [foundation tests](../../../docs/plans/foundation.md#watch-acceptance-cases) cover ordered sources and individual occurrences separately.

```sh
cargo test --frozen --manifest-path poc/0/Cargo.toml -p p6-live
python -B scripts/check_postgres.py cargo test --frozen --manifest-path poc/0/Cargo.toml -p p6-live --all-features
```
