# What we showed and what readers suggested

[Findings](README.md) · [Method and session letters](readings.md) · [Public names](surface.md)

This cross-reference covers the 15 sessions on 31 December 2026. The [inventory notes](surface.md#what-changed-after-the-review) identify APIs retired since that review. The left column excerpts the calls or abbreviates a longer example. Links lead to source examples, including setup and explanations readers did not see. The temporary packets were discarded. The examples below are reconstructed excerpts.

Single letters refer to review sessions, including the letter I. The last column records reviewer suggestions as **unverified pseudocode**. Different answers to the same question are valuable here. “No replacement” means the reader raised a question and left the spelling open. J, K and L wrote an initial attempt before seeing KoR.

## Two corrections from the design discussion

### What does the environment supply?

We showed [this embedding example](../../../pillars/kor-data/README.md#use-the-database-i-added) to A, E, K, M and O in full or in part.

```rust
let app = kor::app!(using = [manage::<Todo>()])?
    .with(Database::new("sqlite", "todos.sqlite").create_if_missing())
    .build()?;
let todo = new!(Todo { title: "Ship it".into() });
let saved = app.scope(todo.save()).await??;
```

E tried `app.run(async { todo.save().await }).await?`. A suggested one `app.launch(async |_| { … })` around the work. K expected to select a database for an exceptional write. O noticed the double error boundary.

**Correction.** We made a host entering KoR for a single operation stand in for an author already working inside KoR. In an environment scope the application author can already write the following.

```rust
let saved = todo.save().await?;
```

[Launch](../../../core/kor/src/compose/lifecycle.rs#L62-L79) establishes the environment for the whole body. [An actual create and edit](../../../poc/0/relational/tests/ongoing.rs#L64-L78) use ordinary saves within one scope. [`app.run`](../../../core/kor/src/compose/demand.rs#L241-L245) runs a synchronous call. Returning a future from that call does not scope its later polls. The [host boundary](../../../core/kor/src/scope.rs#L422-L432) and [independent task handoff](../../../core/kor/tests/scope.rs#L110-L131) deserve their own examples. Test the ordinary body, embedding and overrides separately.

### What exactly is shared?

D and F saw the [catalogue reference](../../../pillars/kor-data/README.md#refer-to-a-shared-catalogue) and [capacity declaration](../../../pillars/kor-data/README.md#limit-related-records) as separate examples.

```rust
let countries = Country::reference::<Address>(|a| a.country)?.shared_parent();
let pair = db.tables(countries)?;
```

| Reader | First reading | After learning the intent |
| --- | --- | --- |
| D | Many addresses per country, delete behavior or storage? | `parent_global_across_branches()` |
| F | Many-to-one already seemed implied. Could this mean crossing tenants? | `shared_across_child_partitions()` |

**Direction from the discussion.** Name the scope relationship. A reference can use a matching parent scope or an unscoped parent. Its cardinality stays the same. A candidate for another blind test is `.unscoped_parent()`. This is our synthesis. Neither reader proposed those exact words.

The [declaration](../../../pillars/kor-data/src/limit.rs#L8-L36) requires a common transaction owner. [Child visibility stays scoped](../../../poc/0/partitions/tests/catalogue.rs#L70-L82). A [shared capacity](../../../pillars/kor-data/src/limit.rs#L107-L110) counts matching live children together per parent. “Global” could imply sharing across independent databases. Test the meaning with [two branches](../../../poc/0/partitions/tests/shared_capacity.rs). If East takes the last slot, can West still take it?

## Application and host

| Shown | First reading or hesitation | Reader suggestion |
| --- | --- | --- |
| [`kor::main!()`](../../../core/kor/README.md#start-an-application), [`app.launch(…)`](../../../core/kor/README.md#use-your-own-runtime), `start` | A expected startup and cleanup but wondered what kept an empty app alive. I hesitated between start and launch. | A placed ordinary work inside one launch body. I wanted the lifetime owner visible. |
| [`app.run(\|db: &Databases\| db.clone())?` then `app.scope(home.make_available::<Todo>()).await??`](../../../pillars/kor-data/README.md#make-storage-available) | E asked why a resource leaves the host just to reenter it. K wondered if the clone was a different registry. | E tried `app.databases().at(…).ensure::<Todo>().await?`. K tried `app.databases().add(work_db).await?`. |
| [`Database::new("sqlite", …).create_if_missing()`](../../../pillars/kor-data/README.md#use-the-database-i-added) and `make_available` | A could not tell which missing resources could be created. K wondered when connectivity was checked. | A separated `initialize_once::<Todo>()` from `verify::<Todo>()` and kept creation authority explicit. |
| [`db.add(…)`](../../../poc/0/databases/tests/choice.rs), `app.scope(another.save()).with(work).await??` | K assumed the original file stayed the default and correctly expected no fallback on explicit selection. | Before seeing KoR, K tried `todo.save_to(app.database(choice)?)`. Afterward, `app.on("work").save(another)`. K wanted the rule for a sole eligible store made clear. |
| [`Placement::Prefer(LOCAL)`, `Require(REMOTE)`, `Deny`](../../../pillars/kor-data/README.md#choose-the-store-for-this-operation) | E expected the preferred write could fall back on failure. | `Placement::DefaultTo(LOCAL)`. Show both a caller override and an unavailable store. |
| [`partition("archive").scope(…)`](../../../pillars/kor-data/README.md#choose-a-partition), [`Container::<Entry>::by_key("branch", …)`](../../../pillars/kor-data/README.md#choose-a-partition) | E could not tell if a name nested or replaced the path, or what was separated. | No replacement. E liked the archive and restore verbs. |
| [`.with(by_branch).use_scope_keys::<Ticket>()`](surface.md#per-model-scope-keys) | A and M wondered why they had to declare the key and enable it. | M wanted missing prerequisites reported at build time. Data already enrolled the model in the reviewed implementation. |
| [`app.of::<RetryEnabled>().providers()[0].setting_source`](../../../core/kor/README.md#resolve-a-setting) | A understood the pin but initially looked on the setting itself. I saw `SettingSource` and `SettingOrigin` as duplicates. | A tried `app.setting(RETRY)?.source`. I wanted one obvious starting point. |

## Modules and contributors

| Shown | First reading or hesitation | Reader suggestion |
| --- | --- | --- |
| [`kor::app!()?`](../../../core/kor/README.md#choose-what-participates), [`.package(kor::package!())`](../../../core/kor/README.md#publish-a-contributor), [Cargo keys](../../../poc/0/databases/Cargo.toml) | H could not tell what participates. M expected `module()` alone to be enough and was surprised that a Cargo alias mattered. | M suggested deriving metadata and showing one package under `kor-inventory` and `inventory` side by side. |
| [`kor::module! { … from Index::build; impl Count … impl Health … }`](../../../core/kor/README.md#L257-L297) | B expected one shared index but wondered where `module()` came from. | B tried `provide(Index::build).as_role::<dyn Count>().as_role::<dyn Health>()`. Keep publication explicit. |
| [`suite.named::<Module>("admin")?`](../../../core/kor/README.md#L346-L367), [`app.bind(url)?.run()` in two steps](../../../core/kor/README.md#L416-L438) | B hesitated over builder lookup, binding and what building adds. | `suite.named("admin")?.get::<Port>()?` and `app.run(url)?`. Reserve binding for reuse. |
| [`.defer::<i32>()` then `app.select::<i32>("west")?.bind(read)?.run()`](../../../core/kor/README.md#L501-L515) | B and I could predict the values. Both wondered why they had to anticipate choosing later. | B suggested `app.using::<Reading>("west")?.run(report)?` for one call. I tried `app.select("west")?.run(read)`. |
| [`writes::<Order>(restock)`](surface.md#writer-declarations), [`writes::<Artwork>(Campaign::render_and_save_original)`](surface.md#writer-declarations) | E expected callable registration. H, M and L recognized a write requirement with different degrees of confidence. | E suggested `require_writer_for::<Order>(restock)` or `require_writer::<Order>()`. H would register Artwork directly. L initially wrote `#[extension(writes = Artwork)]` and later liked the declaration shown in this review. |
| [`Scope::keep(socket)?`](../../../core/kor/README.md#L724-L736), [`app.run(Inbox::lease)?.await?`](../../../core/kor/README.md#share-a-resource) | A and I hesitated over operation versus app lifetime. B wondered what the last lease does. | I tried `inbox.lease().await?`. Once the enclosing operation was clear, I found scope ownership natural. |
| [`app.if_removed("storage")?`](../../../core/kor/README.md#L590-L612), [`facts.without("inbox")?`](../../../core/kor/README.md#explain-what-is-running) | C understood the hypothetical question but wondered what the string identified. I hesitated between the two paths. | I wanted one obvious spelling. No particular replacement supplied. |

## Records and indivisible changes

The creation and edit examples were independent. Readers saw the [two helpers available at the time](surface.md#grouped-writes).

```rust
ticket.assignee = Some(agent.id);
let (ticket, agent) = kor_data::create_together(ticket, agent).await?;
```

```rust
agent.capacity = 0;
ticket.assigned = false;
kor_data::save_together([&mut agent, &mut ticket]).await?;
```

D guessed atomicity, would have passed a tuple to `create_together((ticket, agent))` and expected both forms to scale to three records. J and O questioned whether the heterogeneous array would type-check. J then asked how to combine a new record with an edit. D wanted the contract to state that either order works and that the combined final state is checked.

J's first attempt **before seeing either call** used the same operation twice.

```rust
let (mut agent, mut ticket) = transaction(|| {
    let agent = Agent::new("Alice").save()?;
    let ticket = Ticket::new("Fix login").assign_to(&agent).save()?;
    Ok((agent, ticket))
})?;

transaction(|| {
    agent.rename("Alicia");
    ticket.close();
    agent.save()?;
    ticket.save()?;
    Ok(())
})?;
```

J's sketch gives us the word an author reached for. It does not answer how independent async saves would support child-first checks, return rejected values or reconcile an uncertain commit.

| Shown | First reading or hesitation | Reader suggestion |
| --- | --- | --- |
| [`new!(Todo { … })`, `todo.id`](../../../core/kor/README.md#L8-L29), `todo.save()` and [a loaded record's `save()`](../../../pillars/kor-data/README.md#read-and-edit-a-record) | D expected an ID to imply update. J understood the saves but was surprised an ID already existed. | D proposed `create()` on new values. J wanted to keep the single-record API and clarify identity timing. |
| [`#[must]` on a predicate](../../../core/kor/README.md#L61-L88), [`#[protected]` on a nested value](../../../core/kor/README.md#L98-L116) | D asked when a bad literal fails and whether protection means masking, denial or encryption. | No proposed spelling. Ask what the caller thinks happens before any write or delivery. |
| [`Order::records().under(&large).order_by(…).first()`](../../../pillars/kor-data/README.md#restrict-a-read), [`pending.test()`](../../../poc/0/domain/README.md#L8-L19) | D read `under` as authorization and initially wanted a filter. | D tried `Order::query(\|o\| o.units >= 10)` and would pass `pending` directly. Keep ordinary filtering and a mandatory restriction distinguishable. |
| [`ticket.compare(&reader, …)` and `ticket.compare(&supervisor, …)`](../../../pillars/kor-data/README.md#compare-an-edit) | D initially saw two reader perspectives. O wondered whether comparing refreshed the edit. | D proposed `compare_with_current(&reader, …)` with `proposed` and `current`. O wanted the sequence for reading a fresh copy, reapplying wanted edits and saving. |
| [`Agent::limit(Ticket::assigned(), …)`](../../../pillars/kor-data/README.md#limit-related-records) | F first thought of limiting results. D understood the count but wondered when enforcement starts. | D looked for `limit_per` on assigned tickets. F tried `Agent::limit_children` and would start a reference at `Address::belongs_to::<Country>`. |
| [`failures[0].1[0].code`](../../../poc/0/completion/README.md#L8-L20), [`tracked(42, …)`](../../../poc/0/questions/README.md#L8-L15) | D inferred an audit but had to decode a tuple and a positional value. | `failures[0].violations[0].code`. No replacement for `42`, which is an input to the example. |
| [`ticket.archive()` and `retained.restore()`](../../../pillars/kor-data/README.md#give-a-model-a-recycle-bin) alongside the [extension code](../../../poc/0/archive/src/lib.rs) | M understood the calls but had to learn the difference between importing the method and installing retention. | Show both in one example. Leave ordinary restore alone. |

## Watches and events

[This screen fragment](../../../poc/0/live/README.md#L6-L12) prompted two distinct requests.

```rust
let pending = Attachment::records()
    .under(&staff)
    .query(Attachment::awaiting_preview().test())
    .watch();
let names = pending.select(|a| a.filename.clone());
names.when(show).otherwise(remove);
```

C asked what happens on rename and wanted `.include_existing().when(show).otherwise(remove)`. L expected a populated screen that reflects edits, then asked whether `otherwise` means a departure, an empty list or a failed predicate. L proposed separating `page.bind(pending, draw_attachment)` from `pending.on_enter(show).on_leave(remove)`. Including existing rows alone would still leave edits and duplicate names unresolved.

| Shown | First reading or hesitation | Reader suggestion |
| --- | --- | --- |
| [`missing.when(report_outage).otherwise(clear_report)`](../../../core/kor/README.md#watch-a-changing-answer) versus [`missing.on(Change::Entered, …)?`](../../../core/kor/README.md#read-the-starting-answer) | C and I wondered why one return value could be ignored and the other must be kept. | C initially tried a retained `.on_enter(…).on_exit(…)` handle. After clarification C kept `when` for scope ownership and `subscribe` for manual ownership. I suggested `scope.keep(reaction)`. |
| [`WatchClock::new()` and `.for_at_least(Duration::from_secs(10))`](../../../core/kor/README.md#report-an-outage-only-when-every-route-fails) | C expected a page after ten real seconds. I questioned whether time moves on its own. | C and I expected ordinary elapsed time by default and `ManualClock` for explicit advancement. |
| [`app.of::<Relay>().all_unavailable().watch(…)`](../../../core/kor/README.md#report-an-outage-only-when-every-route-fails) | I expected a Boolean. One failed provider, all failed providers and unknown readiness were hard to distinguish. | I suggested `unavailable_inputs()`. C sketched `Relay::inputs().watch(…)`. Check that any replacement still asks about the right consumer input. |
| [`required.watch(…)`](../../../core/kor/README.md#watch-a-changing-answer), [`sensor.matching(…).watch(…)` and `sensor.publish(…)`](../../../core/kor/tests/events.rs#L24-L42) | I could predict both channel deliveries but could not tell what the count meant. | I wanted `filter` for narrowing, `watch` for starting and a named count. The [actual count](../../../core/kor/src/watch/events.rs#L107-L114) is matches at admission, so “delivered” would overpromise. |
| [`on_exit("completed", Todo::pending())`](../../../families/kor-data-relational/README.md#commit-work-with-the-record), [`files.outbox()?`](../../../poc/0/previews/README.md#L19-L30) | C and F noticed cancellation could also leave a predicate. Who starts a worker and acknowledges pending work? | F tried `.on_enter(Todo::pending(), "reminder")`. Both questioned the example's label. Neither proposed an acknowledgement contract. |

## Storage, media and search

G and H saw the same [gallery sequence](../../../pillars/kor-media/README.md#L77-L92).

```rust
exhibition.scope(async {
    cover.save_preferring(archive).await?;
    sketch.save_to(&archive).await?;
    sketch.save().await
}).await??;
```

G predicted exhibition, archive, exhibition. H predicted archive, archive, exhibition. G was right. L wondered whether preference authorized failover. H suggested `save_with_fallback(archive)` and `campaign.with_default_gallery(press)`. L suggested `save_with_default_gallery(self.gallery)`. The word “fallback” could itself suggest rerouting a failed write. Test it before adopting it.

| Shown | First reading or hesitation | Reader suggestion |
| --- | --- | --- |
| [`cover.save()`](../../../pillars/kor-media/README.md#L53-L65) and [`poster.artwork.save()` followed by `poster.save()`](../../../poc/0/poster/README.md#L6-L15) | G and H questioned whether repeated saves create separate works. H wondered whether a poster saves its artwork again. | G suggested `cover.publish()`. H suggested `picture.create_artwork()` and kept `poster.save()` for the composition. |
| [`library.publish(original, image)` and `library.copy(original, backup)`](../../../pillars/kor-storage/README.md#L4-L8) | G expected publication to return a version. The caller actually supplies it. | Once immutable caller-assigned versions were clear, G wanted both verbs kept. |
| [`source.copy_for::<Document>(…)`](../../../pillars/kor-data/README.md#choose-where-a-new-copy-belongs) and [`copy_blob!(self, recording, preferring lab)`](../../../pillars/kor-data/README.md#offer-a-default-for-an-owned-copy) | G first expected a durable copy. The second example suggested preparation for a later save. | First guess `source.copy_to(&records)`. After clarification `prepare_copy_for` and `prepare_blob_copy!` with `proposal.save()` as the publication point. |
| [`before.relocate_to(&after)`](../../../families/kor-data-relational/README.md#move-a-field), `copy_locally(…, other, …)`, `bind_from` and `origin` | G wondered whether originals disappear and whether the result counted rows or blobs. | G would keep backend details with the provider. No relocation spelling supplied. |
| [`Attachments::<Ticket>::read("report.pdf")`](../../../poc/0/library/README.md#L6-L20) | E and G noticed there was no ticket ID. Both inferred a shared namespace. | G would try `ticket.attachments()` **if** files belonged to individual tickets. The example itself does not promise that. |
| [`Brief::require(id).generate_poster(&artist).render().save_print(…).await?`](../../../poc/0/exhibit/README.md#L29-L33) | H could read the chain but initially expected Rust to reject a method on a future. | Keep [ordinary intermediate awaits](../../../poc/0/exhibit/README.md#L20-L23) available. |
| [`colors.nearest(point, &allowed, 3)` and `find_many(…hit.0…)`](../../../poc/0/colors/README.md#L6-L10) | H asked whether the score was distance or similarity and whether hydration preserved order. N asked what empty eligibility meant. | H suggested `hit.distance` and passing a permitted query. N proposed naming the input `eligible_ids`. |

## Family authors and failure recovery

| Shown | First reading or hesitation | Reader suggestion |
| --- | --- | --- |
| [`roster.into_tables()` then two `.store(…)` calls](../../../families/kor-data-relational/README.md#protect-the-last-slot) | F wondered whether splitting the pair preserved enforcement. | Try `.store(roster)`. |
| [`table.ensure_with(&completion)` and `.with(completion)`](../../../poc/0/relational/README.md#L8-L31), `verify`, `adopt`, `ensure_managed` | E asked why rules appeared twice. F wanted a way to tell what could change an existing schema. | E wanted one ordinary preparation path. F wanted a short decision guide. These suggestions address different audiences. |
| [`source.handoff_to(&destination)…transfer().await?`](../../../families/kor-data-relational/README.md#move-an-offline-store) | F could not tell whether the source was copied, deleted or redirected. | `retire_writer_to` or `transfer_and_retire_source`, an explicit recovery outcome and a routing example. The [current recovery instruction](../../../families/kor-data-relational/src/handoff/mod.rs#L172-L182) is to repeat the handoff with the same pair. |
| [`Adapter::new("sqlite", 10, …)` and `sqlite(path)`](../../../adapters/kor-data-sqlite/src/lib.rs#L15-L56), [`Database::new` and `with_access`](../../../families/kor-data-relational/src/lib.rs#L130-L155) | N identified `Session` but questioned priority, who chooses access, and why invalid paths fail at different times. | Share a fallible configuration parser and defer connection errors. Show one minimal provider for an existing dialect. |
| [`Proposal::into_parts()`](../../../pillars/kor-data/src/provider.rs#L251-L253) and [`commit(self, rest)`](surface.md#grouped-writes), [`write(…, coordinates, intent, values) -> Result<i64, Error>`](../../../families/kor-data-document/src/lib.rs#L99-L121) | F and N struggled to locate the owner of the transaction and interpret positional values. | F wanted a worked example of the layer boundaries. N suggested named write inputs or accessors and a `Revision` result. |
| [“Save these edits together through one transaction owner.”](surface.md#grouped-writes) | O had already called `save_together`. Which values could be recovered? | Explain that these records cannot commit together, what remains editable and where the originals are. Limit “nothing written” to a proven refusal before the write. |
| [“The commit result is unknown. Reconcile before retrying.”](../../../pillars/kor-data/src/record.rs#L378-L380) | O correctly stopped automatic retries but wanted the attempted identities back. | Make the returned proposals and IDs easy to find. The [reviewed creation helper](surface.md#grouped-writes) returned them on refusal. Today the [caller keeps the draft](../../../poc/0/partitions/tests/drafts.rs). |

## What to retest first

Ask a fresh reader to write a save **inside** a running environment, then show them a host entering that environment. For the relationship, ask them to predict both branch visibility and who can consume the last slot. The answers will tell us whether we exposed an unnecessary mechanism, omitted an important decision or simply showed the wrong example.
