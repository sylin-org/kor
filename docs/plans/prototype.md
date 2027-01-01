# PoC 0 · What must contributors share?

[Capability families](../architecture/capability-families.md) · [Saving artwork and placing values](../study/value-placement.md) · [Contributor sovereignty](../study/contributor-sovereignty.md) · [Delivery plan](delivery.md)

```rust
let poster = Poster::new("Night Market", picture);
let work = poster.artwork.save().await?;
let proof = poster.render().await?;
```

The [current caller](../../poc/0/poster/README.md) can keep the original and still render a proof. What should survive a restart? The [eighth law](../../VISION.md#make-intent-executable-in-practice) asks whether a reader can tell from the call itself. [P7.1 through P7.3](#p71-write-the-first-attempt) revisit that question before subtraction.

If the application author wants the poster itself tomorrow, they can save the composition separately. Whoever builds Poster needs a way to transform and save an image from another crate. A Marketing author should be able to use Poster without learning how it produces an image.

Follow that question all the way down. What does the writer of a PostgreSQL adapter have to learn about Poster? Which decisions from the SQLite implementation should they get from the relational family? What would someone building the document family have to ask us to change in Data?

PoC 0 follows the four capability waves of the [foundation epic](foundation.md#capability-waves) (`F0` through `F12`) during Prelude. It tests the foundation through independently useful frameworks. P0 is the direct Rust comparison inside this experiment. M0 is the separate [delivery milestone](delivery.md#m0-acceptance-cases). [F12.3](foundation.md#f123-verification) closed the foundation checks. The experiments below have their own acceptance criteria. The [review under the ninth law](#recheck-the-prototype-under-the-ninth-law) separates the original results from the next tests.

## What would convince us?

| Claim | Required comparison | What would send us back to the design |
| --- | --- | --- |
| Data works on its own. | Save, reopen and edit a Todo on file-backed SQLite and PostgreSQL. Add a rule from a separate crate, then a second consumer of that rule. | A web host, global registration or a privileged save path is required. |
| A family does real work for its members. | Swap SQLite and PostgreSQL under one application and run the same tests on both. | A branch in the domain, a provider-specific expected result or a mandatory case skipped on one engine. |
| A different family can join Data. | Repeat the common contract on MongoDB. Keep SQL and table concepts out of its dependencies. | A new database family needs edits to core, a central enum or placeholder relational methods. |
| One provider can supply independent capabilities. | Run the same PostgreSQL application with and without a separate pgvector adapter. | Ordinary saves require the extension, or sharing a client implies atomicity. |
| The rule applies outside Data. | Use real Storage and Media to build an attachment preview, then let a separate Marketing crate consume Poster. | An intermediate result requires private access, a new global dispatcher or a change to its producer. |

Start each relational operation with an example that must pass on both SQLite and PostgreSQL. Add the operation to the family once and implement only the engine-specific pieces in each adapter. Check whether the same Data contract makes sense in MongoDB before growing the relational surface further.

## Why start with a document?

If the first example uses images, it's easy to put a storage decision in Media by accident. A document with a title and a binary field lets us test that decision before anyone writes a line of image processing code.

- Start with two independent examples. An entity can persist without Media. An image can change without Data. Compare each with a direct Rust implementation.
- Bring Data and Storage together early using a document. A change of physical layout should be invisible to its author. A change of ownership should be visible in the model.
- Exercise the foundation's execution scope when a second library creates a real choice. Introduce pipelines when a second consumer needs the same decoded image. Let those experiments tell us which conventions deserve reuse.
- Reserve Poster for an independent contributor who has to live with the public APIs. Keep one later consumer outside the initial design.

The deliverable is the working framework. For every capability, follow the public declaration through composition and execution. Then remove the example application. The implementation and its extension points must remain usable by an independent crate. Tests establish where that claim holds. A working driver, a proposed interface or a sample that supplies missing framework behavior leaves the capability open. The full ticket contention proof still belongs to M0.

## Working discipline

Apply the [nine founding laws](../../VISION.md#nine-founding-laws), the [Revision 8 ledger](../architecture/decisions.md#6-revision-8-decision-ledger) and the [repository rules](../../AGENTS.md). Give an external author the same public operations as a Sylin author. Keep each business decision with the author who can explain it.

Use real databases, files, decoders and worker processes. Bind ordinary database libraries directly in KoR. Keep LinqR's database adapters out of the builds, including the tests and direct Rust comparisons. Use actual LinqR questions and inspect the operations the provider executes. Inspect Cargo dependencies separately for each host so a combined workspace build cannot hide an accidental dependency.

No mocks, substitute providers, canned model outputs or in-memory stand-ins count as evidence. Seeded rows, deliberate faults and barriers that pause real operations are useful controls. If a dependency is unavailable, identify the unproved claim. Record the version, setup, exact command and observed result for each run.

For each experiment, save the smallest working example, the dependency graph, the test that exposes a missing capability and the simpler alternative tried first. Disable the relevant check or deliberately break the handoff and show that the test fails. Record an unresolved question when the evidence runs out. A working example that needs no new KoR abstraction is a successful result.

## P0 · Establish the cost of doing it directly

Write a short Rust program that saves a titled document to a SQLite file and one that decodes, resizes and encodes an image. Pass collaborators directly. Record what each caller and contributor has to know, which facts are repeated and which decisions can be changed independently. Give both programs the same observable requirements as their later KoR equivalents.

Keep these baselines through P8. Count the files, imports, concepts and business decisions a new human or coding agent must recover to make the same change. A shorter application call that forces every contributor to learn a second programming model is a poor trade.

### P0 verification

The [separate direct workspace](../../poc/0/direct/README.md) has two binaries and no KoR dependency. On Windows x86-64, Rust 1.89.0 and stable 1.100.1 each passed all five process tests. The [comparison record](../study/p0-direct-rust.md) identifies the inputs and decisions to carry forward. One writer changed a title without erasing the blob. Another writer holding the same revision lost. The image program produced a second PNG without changing the source.

The next two branches can proceed independently. Do not bring either program's dependency graph into Core.

```mermaid
flowchart TD
    F["F12.3 · Verified public composition"] --> P["P0 · Direct Rust comparisons"]
    P --> Data["P1 Data · Identity, tracking and one LinqR predicate"]
    P --> Media["P1 Media · Borrow pixels and make a smaller copy"]
    Data --> Mapping["P1 · Reusable relational mapping and operations"]
    Mapping --> SQLite["KoR SQLite binding"]
    Mapping --> PG["KoR PostgreSQL binding"]
    SQLite --> Common["P1a and P1b · Outside rule and swappable hosts"]
    PG --> Common
    Data --> Doc["P1c · Document mapping and MongoDB"]
    Doc --> Cases["Shared saves, scopes, permissions and projections"]
    Common --> Cases
    P --> Objects["Storage · Publish immutable versions"]
    Objects --> Files["Private files and optional native copy"]
    Common --> Inline["P2 · Keep binary fields in SQL"]
    Inline --> Placement["Place one field in a file library"]
    Files --> Placement
    Placement --> Interrupted["P3 · Interrupt across stores"]
    Files --> Private["Partition access and exclusive cleanup"]
    Private --> Interrupted
    Interrupted --> Relocate["Move one field without a domain write"]
    Relocate --> Asset["P4 · Stored assets and references"]
    Media --> Picture["Named picture with dimensions and bytes"]
    Inline --> Nested["Verify embedded field paths"]
    Nested --> Picture
    Picture --> Asset
    Asset --> Choice["P5 · Choose where to save new work"]
    F --> Scope["Execution scope"]
    Scope --> Choice
    Placement --> Choice
    Media --> Recipe["P6 · Share a decode"]
    Picture --> Recipe
    Recipe --> Preview["Publish a current preview"]
    Common --> Work["Latest matching request"]
    Work --> Preview
    Common --> Live["Observe a permitted list"]
    F --> Live
    Recipe --> Color["Search by color"]
    Data --> Vector["Typed vector space"]
    Vector --> PgVector["PostgreSQL vector adapter"]
    PgVector --> Color
    PG --> Color
    AI["Structured answers and embeddings"] --> Local["Ollama on loopback"]
    Media --> Draw["Draw an icon"]
    AI --> Draw
    Draw --> Captions["P6d · Search selected text"]
    Recipe --> Captions
    Local --> Captions
    PgVector --> Captions
    Asset --> Captions
    Asset --> Poster["P7 · Render a poster"]
    Poster --> Marketing["Marketing · prepare a release"]
    Choice --> Marketing
    Marketing --> Press["Press · consume the result"]
    Draw --> Exhibit["Exhibit · use generated artwork"]
    Local --> Exhibit
    Press --> Exhibit
    Placement --> Sound["Sound · query a recording"]
    Exhibit --> Calls["P7.1a · Predict each stop in a chain"]
    Sound --> Other["P7.1b · Try the pattern outside Marketing"]
    Objects --> Other
    Recipe --> Other
    Calls --> Intent["P7.1c · Compare scope, failure and author cost"]
    Other --> Intent
    Intent --> Fallback["P7.2 · Inherit a preference"]
    Choice --> Fallback
    Sound --> Fallback
    Intent --> Bind["P7.3 · Check the writer an operation needs"]
    F --> Bind
    Marketing --> Bind
    Common --> Verify["Verify the installed writer without creating a table"]
    Verify --> Bind
    Fallback --> Remove["P8 · Remove the examples"]
    Bind --> Remove
    Remove --> Domain["M0.1–2 · Identity, edits and reusable questions"]
    Domain --> Branch["M0.3a · Outside scope contributor"]
    Branch --> Route["M0.3b · Choose the actual source in one host"]
    Route --> Rules["M0.3c · Add Archive to the Data pipeline"]
    Rules --> Simpler["M0.3d · Remove accidental machinery"]
    Simpler --> Decisions["M0.3e · Compose partition and placement choices"]
    Decisions --> Effective["M0.3f · Share the effective mapping across operations"]
    Effective --> Lifetime["M0.4a · Delete and reuse a key"]
    Lifetime --> Comparison["M0.4b · Compare a permitted field or view"]
    Comparison --> Delivery["M0.4c–7 · Check related edits, commit, observe and explain"]
    Delivery --> Channels["M1 · EntityController for Web and MCP"]
```

## P1 · Separate the two small beginnings

Run both branches after P0. They should build independently.

| Data alone | Media alone |
| --- | --- |
| Create a Todo, query it with LinqR, edit the tracked result and save. Reject a stale edit. Keep the proposed value on a create conflict. | Resize caller-supplied pixels, inspect the dimensions and hand the result to a second ordinary Rust function. Keep the original available. |
| Use the conventional key with `kor::new!` and repeat with a business key. Require no Storage, Media, AI or web host. | Require no catalog, persistent identity, provider registration, database, AI or running KoR host. |

Inspect the actual Cargo dependencies. Preserve the pure domain build with defaults off on `wasm32-unknown-unknown` and `unsafe_code = "forbid"` in KoR crates. Keep driver dependencies behind their adapters and consumer vocabulary out of LinqR. Explain every shared dependency that remains.

### P1 Media verification

The [Media crate](../../pillars/kor-media/README.md) gives another author `thumbnail(&original, 320)?`. A caller can hand the result to any function that already reads a `DynamicImage`. The [outside tests](../../pillars/kor-media/tests/thumbnail.rs) feed the same source into two sizes and an alpha reader. They check portrait, landscape, empty and already-small inputs. A PNG round trip decodes once, then encodes only the preview. Editing a copy leaves the source alone.

With PNG enabled the package has the same 17 distinct normal and build dependencies as [P0](../study/p0-direct-rust.md). Disabling default features leaves seven including `image`. Both paths work without KoR Core, a store, a host or a pipeline coordinator. The caller still chooses the size, output format and destination. Media owns the fit rule. The tests caught stretching to a square, enlarging a small source, accepting a zero bound and encoding in grayscale. [P6](#p6a-one-decode) repeats the measurement on a reopened image.

### P1 Data dependencies

1. **Identity and a local predicate.** The [separate domain](../../poc/0/domain/README.md) declares `Todo` and `Country`. The [collection tests](../../poc/0/domain/tests/identity.rs) check the same pending rule on a row and a collection. The [scoped allocator](../../core/kor/tests/identity.rs) reuses reserved IDs by position on a retry. The sequence lasts only for this operation in this process.
2. **Bind one policy per model and application.** Use the domain unchanged from a separate policy author. Compose the rule once, exercise a generic caller and ask for a separate audit. Keep the rule outside Core and the drivers.
3. **Read and edit an observation.** A complete row needs its original identity, selected store, scope and revision. A projection needs none of that machinery. Prove both outcomes through the same public LinqR question. Check where an unqueryable persisted field would be lost before enabling writes.
4. **Execute on both engines.** The relational family owns shared mapping, typed parameters, schema comparison and the transaction protocol. The two adapters own real sessions, codecs and dialect differences. The checks below require both engines.

The first step passed on Rust 1.89.0 and stable 1.100.1 with five outside tests, a positive example and six rejected programs. The retry tests caught both forgetting the sequence and reusing its first slot. Returning one ID for every entity broke the composite-key test. Dropping `#[key]` broke the outside crate at compile time. The domain also compiled for `wasm32-unknown-unknown`. Its UUID generator requires a JavaScript host there. With just `kor` in the manifest, Rust reported `E0433`. LinqR 0.4.1's derive emits `::linqr`, so the [model manifest](../../poc/0/domain/Cargo.toml) also names LinqR. Neither the runtime tree nor the macro build needs a database, Media, a TOML reader or a launcher. The [outside rule author](../../poc/0/completion/README.md) supplies a literal LinqR policy. [Data](../../pillars/kor-data/README.md) combines the visible declarations at build time and gives scopes and constructor inputs the same allocation. The [outside host](../../poc/0/records/README.md) tests a generic caller, a separate audit and two concurrent roots. Removing the rule crate leaves an intentionally empty policy. An unmanaged model returns an error. The tests caught discarding the combined policy, ignoring scope closure, accepting duplicate registrations and returning an empty policy before build. The [managed record checks](#p1-managed-record-evidence) exercise this decision at the store.

### P1 read compiler evidence

An [outside package](../../poc/0/questions/README.md) compiles questions against a private row with a different field order. It requests the public fields by name. Both SQL dialects put the tenant restriction before the limit, accept a typed key and project the revision only on a complete answer. The [compiler checks](../../poc/0/questions/tests/questions.rs) inspect actual bind values. A deliberate change to filter on revision instead of tenant failed all three SQL checks. Accepting a whole-entity `distinct` broke the negative compilation test.

This is evidence about the public LinqR 0.4.1 compiler. The experiment still knows Todo's fields. A reusable family must work for an unrelated business key without another handwritten model. SQL generation alone cannot establish snapshot consistency. A real engine must return the observed revision alongside the actual complete value.

### P1 managed record evidence

The [outside application](../../poc/0/relational/README.md) can use either adapter through [Data](../../pillars/kor-data/README.md). [Relational](../../families/kor-data-relational/README.md) maps the same complete question onto a stored value and its metadata. It handles an unrelated business key without a second model definition. A field that has no column stops the mapping before DDL. [P2](#p2-placement-evidence) separates the queryable metadata from the bytes.

The [record cases](../../poc/0/relational/tests/records.rs) exercise a new store, a changed policy and an old writer. A changed literal matters even when the SQL shape stays the same. A separate audit finds a violation dating from before the change. A tenant restriction precedes a limit, projections carry no revision, and an unrelated edit preserves a binary field. The [expression cases](../../poc/0/relational/tests/expressions.rs) distinguish UTF-8 byte lengths from character counts. The [process test](../../poc/0/relational/tests/process.rs) forces both editors to read first. The loser keeps the proposal and fails again after the winner commits.

Both SQLite 3.55.0 and PostgreSQL 17.12 caught six deliberate regressions. The changes admitted the default tenant into another partition, relaxed the revision comparison, skipped the installed writer requirement, ignored a changed text literal, discarded the bound rules or accepted a changed identity. Restoring the checks restored both tests.

### P1 scoped uniqueness evidence

The [customer case](../../poc/0/relational/tests/unique.rs) races two hosts on different IDs with the same address. Exactly one record survives. The other caller recovers the full proposal and can submit it in another tenant. Edits and explicit replacements respect the same declaration. A second startup verifies the same catalog and preserves the winner. The case runs with conventional and supplied table names.

For this step, each declaration covers one required field within the tenant. Equality is exact. A model that normalizes email addresses must make that decision itself. Verification rejects a missing, global, filtered or expression-based index and a conflicting comparison rule. The older model still fails the installed writer requirement after the physical constraint disappears. The native engines arbitrate concurrent creates. On both engines the tests caught global uniqueness, a missing catalog check, a writer contract missing the declaration and omitted constraint creation.

### P1 restricted read evidence

A [single host](../../poc/0/relational/tests/permit.rs) asks for the first issue by title. A different tenant would sort first. An unassigned issue in the current tenant would sort second. The assigned-only read returns the third record for both full rows and titles. LinqR can use the assignment flag to decide membership while refusing a caller's attempt to sort, filter or project it. A reviewed question remains usable for another read after an ordinary developer edit.

The [compiler test](../../families/kor-data-relational/src/read.rs) checks two mandatory predicates and their bound values. Narrowing a source intersects its existing restrictions. Column decisions use LinqR's optional guard. Ordinary reads and writes have no implicit permission check. The caller chooses the boundary. Both engines caught a widened intersection, a missing row restriction on either answer shape and removal of the field classification.

### P1 ordered lookup evidence

[One caller](../../poc/0/relational/tests/batch.rs) asks for composite keys containing borrowed text. The result preserves caller order, duplicate keys and gaps. Saving one occurrence leaves its duplicate stale. LinqR checks both key fields and the complete projection. In the [concurrent read](../../poc/0/relational/tests/snapshot.rs), another connection updates one requested price and creates a missing price after the first data statement. All four positions still reflect the initial snapshot. A fresh read sees both commits.

| Request for four positions and three distinct keys | SQLite 3.55.0 | PostgreSQL 17.12 |
| --- | --- | --- |
| One combined predicate | 1 data statement | 1 data statement |
| At most two keys per query | 2 data statements | 2 data statements |
| Individual lookups | 3 data statements | 3 data statements |

Each case opened one reader session. Counts exclude catalog checks, transaction commands and driver preparation. Network packets were not measured. SQLite used WAL to let the other connection commit before the reader finished. Both SQL drivers could use the same LinqR translation. A separate provider-specific batch implementation would duplicate it. The family supplies both paths. Each engine caught a skipped permission on either path, a lost duplicate and a split read without its shared snapshot.

### P1 related write evidence

[Staffing](../../poc/0/staffing/README.md) chooses the assignee and reuses the domain's saved predicate. [The host](../../poc/0/relational/tests/capacity_process.rs) installs both tables together. On SQLite and PostgreSQL, two processes saw a free slot and submitted different tickets. A fresh process found just the winner. The loser retained its proposal. After the winner committed, retrying that proposal failed the rule.

[Independent hosts](../../poc/0/relational/tests/capacity.rs) also raced an assignment against reducing capacity to zero. Only one operation committed. Reassignment checks a hidden competing ticket. Reopening checks the same owner again. Separate tenants can reuse both identities. [Statement observations](../../poc/0/relational/tests/dependencies.rs) show that editing a reporter or renaming an agent skips the count. Changing the assignee, assignment state or capacity counts just the affected owner in the current tenant.

[Adoption](../../poc/0/relational/tests/adopt.rs) found two missing owners and two over capacity across two tenants. Repairing the missing references left two excess groups. Each refused adoption preserved both former writer contracts. After repair, one transaction installed both requirements and stale applications lost write access. Changing the relationship, table pairing or captured literal also failed the contract comparison.

Both engines caught six deliberate faults. Removing the bound or the tenant join accepted invalid writes. Skipping the audit or ignoring a captured argument admitted an invalid contract. Omitting predicate dependencies missed a change, and counting every edit charged unrelated work to the writer.

The proof covers one upper bound, a single-column parent key and optional references. Later, [Archive](../../poc/0/archive/README.md) added restore and [M0.4a](delivery.md#m04a-evidence) exercised permanent deletion against concurrent assignment. Shift checks, a multi-record command and a second database family enforcing this relationship remain open.

### P1 durable transition evidence

[Two reactions](../../poc/0/relational/tests/reactions.rs) use the same pending condition. Across six revisions of one Todo, a fresh host read requests for revisions 1, 3 and 5. A tenant reusing the key had its own request for revision 1. Stale saves, renames and same-answer replacements left no requests. Both adapters also preserved a composite key with non-ASCII text and an integer close to its upper bound.

[The process test](../../poc/0/relational/tests/reaction_process.rs) returned an error after a real work insert. Both the ticket and work rolled back. Two processes then raced for a single slot. A third found one assigned ticket and just its revision 2 notification. No worker or live subscription participated.

This establishes durable requests on a single managed write. A command with successive intermediate edits still needs final-state reconciliation. [P6](#p6b-current-work-and-live-answers) uses the current revision for publication. Exclusive claims for other kinds of work remain open.

### P1a · An outside rule on a real save

Use the [Todo surface](../guides/support.md#save-a-todo) unchanged. Show the host setup for a file-backed SQLite store and a PostgreSQL database. Verify that collection queries and database queries use the same predicate. Close the process between the first save and the read. Two independent writers load the same version. Only the first edit can commit.

An outside crate contributes a rule that a completed Todo must have a title. Install it once. A direct save and a generic helper must reject the same invalid edit. A separate audit must find a pre-existing violation with the same bound LinqR policy. Compare fresh stores with and without this contribution. On an existing store, prevent an older writer from bypassing the newly required contract. Removing the policy binding must break the test.

Run the [last-slot race](delivery.md#m0-acceptance-cases) through two independent connections, then two processes, against each database. Capture what commits, what rolls back and what the losing caller can recover. A process-local lock cannot be the reason the test passes.

### P1b · Swap SQLite and PostgreSQL

Build one host with both adapters. Run the same compiled scenario twice, changing only the configured store. Keep provider setup outside the shared cases. Also build and run each adapter alone. Record which dependencies disappear. Both implementations must be testable without a second live engine.

Use the [customer uniqueness example](../architecture/capability-families.md#one-declaration-through-the-rings) on each engine. Repeat with an explicit table name. Inspect the catalog before and after a second startup. A compatible schema must stay untouched. Race two creates with different IDs and the same scoped email. Assert one durable record and a useful conflict. Repeat with different tenants and the same address.

Give both adapter authors the same public contracts and inherited cases. Record every missing operation and repeated business decision. If an adapter needs an upstream change, make the smallest correction with its owner and run both engines again.

Run the same logical contract against both engines. For an ordered batch lookup, compare a family implementation using individual reads in a common snapshot with a provider's native batch. Include duplicate keys, missing keys, a concurrent edit and an out-of-scope record. Require the same permitted answer and ordering. Measure round trips. If a snapshot cannot be supplied, refuse that request. Deliberately drop a scope constraint on one path and confirm the inherited test catches it.

#### Shared cases and independent evidence

| Exercise | Required observation on each engine |
| --- | --- |
| Apply the mapping twice | The second run preserves records and performs no schema changes. Report incompatible columns, keys or constraints before accepting writes. Respect externally managed schemas. |
| Save, find, edit and replace | Preserve domain keys and optional values across restart. A detached collision returns the proposed value. A tracked edit cannot change key, store or scope. Only an explicit upsert may replace a live row. |
| Ask one LinqR question | Compare each answer with a known result, including a hidden row before a limit. Distinguish missing and empty values. Specify text equality, null placement and a unique tie-breaker for ordered answers. |
| Change the record during a read | The value and its revision come from one snapshot. A projection never gets a write stamp. An unrelated edit preserves binary content. |
| Race writes and interrupt a transaction | Use independent sessions. A loser cannot overwrite the winner or retain a provisional stamp. Reopen the store and inspect both records and durable work. |
| Remove an essential check | Bypass the revision comparison, tenant restriction or unique constraint in turn. The same case must catch the defect on either adapter. |

Run the shared cases with no engine-specific skips or expected answers. Keep provider checks separate. For SQLite inspect file reopening, writer contention and admission to the transaction. For PostgreSQL inspect concurrent sessions, serialization failures and rollback before pool reuse. Capture the adapter, engine version, outcome and any unrun case. Two engines agreeing on the wrong answer still fail.

#### Switching with existing records

Configuration selects a destination. Transferring an application with existing state is a separate experiment. Use an offline handoff for PoC 0. Reserve online migration and large streaming copies for M2.

1. Seed SQLite with scoped customers, tickets, relationships and binary attachments. Keep a tracked observation of a record that will stay unchanged. Stop admitting writes and drain in-flight work, including jobs. Verify an old process cannot keep writing.
2. Transfer the committed state into an isolated PostgreSQL destination. Compare full values, identifiers, scope, lifecycle, relationships and ordered query answers with an independent manifest. Carry outstanding work once or refuse the handoff before switching. Do not replay the import as new business events.
3. Interrupt a copy and corrupt a destination value in separate runs. Refuse the switch on either failure. Keep the original authoritative and demonstrate recovery.
4. After verification, activate only the new store. Confirm that old handles and pending attempts cannot write. Make edits on PostgreSQL, then repeat the handoff into a fresh SQLite file. The latest edits must survive. Reject the original tracked observation even when the logical route name, key and row values match again.

Record the evidence for running on either engine separately from the evidence for moving data. A fresh-store run cannot establish migration safety.

### P1 offline handoff evidence

[One round trip](../../poc/0/relational/tests/handoff.rs) moved a SQLite file to PostgreSQL and then to a fresh SQLite file after further edits. Both tenants reused keys. The independent expectations covered ordered rows, Unicode text, absent and empty values, binary attachments, unique addresses, relationships, revisions and pending notifications. Replaying the first transfer failed. A tracked observation of an unchanged row from the original host still failed on return.

[In-flight edits](../../poc/0/relational/tests/drain.rs) finished in either direction. A writer paused after receiving the new revision while another host still saw the old title. The handoff began retiring writers, then the new store received the last committed title and revision. Both old hosts lost write access.

[Interruption and corruption](../../poc/0/relational/tests/interrupt.rs) exercised two different failures after retirement. An error after the first real insert and a changed title with identical keys and row counts both left the destination empty and inactive. The original stayed readable. Retrying against the same reserved store succeeded. A partial inventory or missing work table failed before retirement.

This [offline protocol](../../families/kor-data-relational/README.md#move-an-offline-store) covers the currently managed record shapes. The caller still controls routing. External writers, job execution, tombstones, recovery from loss of the reserved store and online migration are outside this proof.

### P1c dependencies

[Shared application cases](../../poc/0/records/src/lib.rs) now take two apps. The provider chooses how to open the store and how the app runs. The cases own the assertions about tenant isolation, claiming an address, saving an observation and projecting results. They run independently of provider names.

[Data's managed lowering](../../pillars/kor-data/src/provider/managed.rs) supplies the scoped logical relation to both compilers. Each family still decides how to store the record. The [embedded value check](../../poc/0/domain/tests/embedded.rs) retains a skipped leaf through two optional values. The query has four leaves while the author declared five. A complete writer must account for the difference or refuse the mapping.

### P1c · A second family challenges Data

Use a real MongoDB collection and a separate document family. Repeat the scoped key, save, uniqueness, tracked conflict, query and projection cases with the same domain source. Test a nested value, including a missing field and explicit null. State which distinctions the model preserves. Show the native operation and explain any refused shape. A required operation that fails remains open.

Keep three sets of checks. Data tests observable outcomes. A family tests shared mappings and conventions. The adapter tests what only its provider can do or get wrong. The document adapter must be able to run the Data checks without depending on the relational family. Removing PostgreSQL and MongoDB from the build must leave the SQLite application intact.

### P1c document evidence

[Three stores](../../poc/0/records/src/lib.rs) now run one application contract. [MongoDB](../../poc/0/document/tests/records.rs) uses a native compound unique index on tenant and email. Independent hosts raced to claim the same address. Reopening found only one winner. The other tenant could still claim it. The same saved questions, detached and tracked conflicts, explicit upsert and restricted projections ran on all three engines.

[The actual command and reply](../../poc/0/document/tests/native.rs) show a tenant and audience filter before sorting and limiting to one row. MongoDB returned just the permitted title. A denied attachment projection sent no aggregation command. The [catalog checks](../../poc/0/document/tests/catalog.rs) removed an index, disabled validation and changed only a captured argument.

[The nested case](../../poc/0/document/tests/embedded.rs) read native objects after a title edit. A missing draft and a null draft both become `None`. A draft with an empty note stays distinct from a draft with a null note. The validator rejected a present draft missing its required summary. A skipped nested field stopped the mapping.

This evidence covers MongoDB 9.0 on one authenticated replica set member. The document binding supports a single record operation. The pair limit, transactional work and offline transfer remain relational. The next step needs one binary field, a choice of placement and a way to observe the bytes independently of the record.

## P2 · Persist one field two ways

Use the Data branch of P1. Keep the domain source identical for both hosts.

```rust
#[entity]
pub struct Document {
    pub title: String,
    pub content: Blob,
}

let document = document.save().await?;
```

First persist the bytes in SQLite. Then bind the content field to a separate local object store while keeping the record in SQLite. A file store gives the experiment a real second failure boundary without requiring a cloud provider. A later S3 adapter must prove its own behavior.

Restart each host. Find the document by title without opening the content, reopen the exact bytes, edit the title and show that the bytes survive. A projected title must never become an editable document. Replace the content and prove that a stale tracked save fails even when the title did not change.

Record the mapping and every dependency required by each host. Reject a design that exposes a bucket key on `Document`, makes inline users install Storage, or requires Media to understand a binary field. If a database backs Storage, trace the write down to a native operation and rule out recursion through the same managed save.

Test the [family default for object copy](../architecture/capability-families.md#what-a-default-may-promise) with a real filesystem store. Copy the same immutable version by streaming and by the filesystem's native copy operation. Verify bytes, promised metadata and destination behavior. Request a condition neither path can enforce and confirm the destination stays untouched. Removing the native optimization should leave the public copy call usable for the contracts the streamed path supports.

### P2 copy evidence

[Storage](../../pillars/kor-storage/README.md) takes a reader, a fresh version and a library. The [file provider](../../adapters/kor-storage-file/README.md) supplies the directory identity, the conditional publication and an optional native copy. The [two feature builds](../../poc/0/storage/README.md) use the same caller. On Rust 1.89 and stable the native operation opened zero streams through the provider. Removing the shortcut cost one open per attempt and preserved the bytes, length and collision behavior. An explicit same-binding requirement rejected a reopened directory and a different directory before either side did I/O. The provider tests also inject a read error after a prefix and race two first openers.

### P2 placement evidence

[One document](../../poc/0/placement/src/lib.rs) supplies a title and a `Blob`. The [same test](../../poc/0/placement/tests/placement.rs) starts four processes in succession on file-backed SQLite and PostgreSQL. They create, rename, replace and reopen the document. The title projection, complete metadata read and title edit transfer no payload. An explicit open transfers one payload. A stale content-only replacement fails. The old handle still reads its original version and the caller keeps the rejected proposal.

[The separate retry test](../../poc/0/placement/tests/versions.rs) reuses one logical version with different bytes of equal length. Neither engine replaces the winner. A second create with identical content still conflicts on the record key. A second record can share an observed version in the same binding and tenant. A foreign tenant cannot attach it.

[Run both builds](../../poc/0/placement/README.md#run-the-checks). The inline build has no Storage, Media or PostgreSQL dependency. The external build adds the file library. One writer contract records the chosen placement of each field. A different library fails that contract and cannot open the old bytes. A title projection remains a string. A document driver that cannot preserve a binary field [rejects the mapping](../../poc/0/document/tests/embedded.rs). The relational handoff refuses these tables before it can retire a writer.

The [relational implementation](../../families/kor-data-relational/README.md#keep-a-binary-field) reuses the original revision check for both types of edit. Saving a detached value with bytes may try to publish them again. Reopening the record lets metadata edits carry just its reference. P2 leaves unused external preparations and historical versions in place. P3 must establish who can reclaim them.

## P3 · Interrupt a save across two stores

Interrupt P2 at the boundaries where different owners can disagree. Test the [proposed publication sequence](../study/value-placement.md#what-happens-when-a-save-fails) against a real restart.

| Interruption or competing action | Observation required |
| --- | --- |
| Inline write rolls back | The previous metadata and bytes remain together. |
| External content is prepared, then the record fails validation or loses a race | Readers still see the old complete version. The unused preparation can be reclaimed safely. |
| The record commits and the caller loses the reply | Recovery protects the published bytes. An ordinary save cannot infer success from a duplicate key. |
| Two records share content and one is deleted | The surviving record can still open it. A retained or pending reference prevents premature cleanup. |
| A copy is interrupted before or after a layout switch | Restart finds a complete version. A newer edit defeats a stale switch. Cleanup can resume. |

Measure object reads, copies, time under the database write lock and remaining orphans. Distinguish a logical content replacement from relocation of identical bytes. Relocation alone must not manufacture a domain transition or repeat an AI side effect. Record how active readers and tracked observations survive or conflict safely.

Reject an indivisible cross-store promise the selected adapters cannot keep. Keep the native inline path free of external staging and cleanup.

### P3 recovery evidence

[Run the interruption checks](../../poc/0/placement/README.md#interrupt-the-save-or-move) on file-backed SQLite and PostgreSQL 17. Each run uses real processes and private file partitions. The tests distinguish the result of the business write from the work of removing an unused file.

| Interruption or race | Observed on both engines |
| --- | --- |
| Exit after the inline payload insert | One original row and one original payload survived. |
| Exit after external publication before the owner update | The original opened. The first collection removed one orphan. The second found zero. |
| Exit after commit or return an error for its reply | Restart protected both committed versions. The live caller received `UnknownCommit` and retrying the create conflicted. |
| Remove a shared owner or one tenant | The other reference opened. Removing the last owner allowed one removal. Replaying the retired key could not revive an old handle. |
| Pause a writer or hold a reader in another process | Exclusive cleanup refused. A public file and another table's private version with the same ID survived. |
| Kill a move before, halfway through or after the switch | Both versions reopened together under the authoritative layout. Repeating the cleanup removed no more files. |
| Edit a title after the copy | The switch conflicted. Moving two versions in each direction on a fresh attempt preserved revisions and a single pending publication request. |

The [database drain](../../families/kor-data-relational/src/contract.rs) matters even under an exclusive storage guard. A client can exit while PostgreSQL is still processing its commit. Maintenance waits for previous writers on the model's registration before taking a fresh inventory. SQLite takes the write lock before reading. A [third PostgreSQL session](../../poc/0/placement/tests/drain.rs) observed the actual wait.

Removing the guard originally went unnoticed on SQLite because the writer had already taken the database lock. Moving the test pause to the gap between publication and the transaction exposed the missing protection. Other deliberate changes lost an in-use version, mixed tenants, revived retired keys or accepted a stale switch. Each failed a real storage test.

The interruption run made six explicit external reads and one inline read per engine. Each move to files prepared two versions and verified their bytes before the write transaction. A separate session observed both prepared objects while the prior layout was active. Five relocation cleanup passes each removed two files and each immediate repeat removed zero. The shared-reference test uses native owner deletion. A tracked observation can become unavailable after reclamation. Only durable owners promise retention.

In one Rust 1.89 run on Windows, elapsed times from the reply to `BEGIN` through the reply to `COMMIT` were 4.65 ms on SQLite and 8.73 ms on PostgreSQL for the switch to files. The reverse took 4.64 ms and 8.94 ms. These are single observations that include driver overhead. Exact lock occupancy was not measured. [The current move](../../families/kor-data-relational/README.md#move-a-field) holds the inventory in memory. A table paired by a shared limit still requires a separate design.

### P3 content integrity

[Two file faults](../../poc/0/placement/tests/integrity.rs) defeated the first design. A file replaced with an equal-length payload opened and moved successfully. Removing a file and reusing its version for another record let the retry redirect the first reader. Both failures reproduced on SQLite.

The relational `blob` feature now adds `sha2`. The family computes a checksum from pending bytes on a worker before taking the database write lock. The companion row commits that checksum with the reference. A competing publication has to match it. Both old and new readers check the saved bytes, as does relocation. On SQLite and PostgreSQL the replay conflicted, the changed bytes failed to open or move and restoring the original bytes let reads and relocation succeed. The checksum detects drift. Recovery of a lost original still requires an independent copy.

## P4 · Save an image as a field, an asset or a reference

Combine the Media branch with P2 and P3. Run each case with inline and external content.

1. A small test entity owns an `Image`. Saving the entity preserves the image's dimensions and bytes. The image needs no independent catalog entry.
2. An author saves the image itself. The library returns enough identity to find it by name or dimensions and reopen it after restart.
3. An exhibition selects an existing `Id<Artwork>`. Replacing the selection leaves the original work intact.

Give two works identical bytes and different titles. Change one title. Check the other, then query their dimensions without fetching either payload. Inspect what LinqR can query and what a particular answer may include. Repeat with two binary fields on one entity and move only one to external storage.

Decide whether the second case can reuse a managed asset or needs a smaller public reference. Compare both against actual reads and edits. Reject an additional universal identity if the existing ones suffice.

### P4 ownership evidence

The [three-process application](../../poc/0/assets/README.md) uses [`Picture` and `Artwork`](../../pillars/kor-media/README.md#save-the-picture-or-the-work-that-owns-it). Saving a handbill leaves the catalog empty. Saving a picture borrows it and creates a work with the same bytes. An exhibition keeps only the work's ordinary ID. Changing its selection leaves the two titles and identities independent even when their PNGs match. No extra asset identifier was necessary.

A permit withheld the image bytes. The caller could filter on width and height and read titles, but could not retrieve the full work. Title edits and label reads made zero payload selections. Reopening three pictures and checking both the exact PNG and the decoded pixels made six explicit selections. Moving a cover left the proof in the database. The [application tests](../../poc/0/assets/tests/pictures.rs) repeat these checks across SQLite and PostgreSQL, with and without a file library.

The reusable change is smaller than the example. [Data checks declared paths](../../pillars/kor-data/src/provider/managed.rs) before either family chooses a layout. A [book](../../poc/0/relational/tests/records.rs) uses the same nested mapping without a picture, a codec or Storage. Existing relational adapters needed no changes. Removing `library` still leaves thumbnail generation. Removing `png` still leaves borrowed pixel operations. An optional nested object remains a separate representation question.

## P5 · Give authors control over destination

```rust
let first = cover.save().await?;
let second = sketch.save_to(&archive).await?;

proofs.scope(async {
    cover.save().await?;
    sketch.save_to(&archive).await?;
    revision.save().await
}).await??;
```

### P5 destination evidence

A single exception reads `save_to(&archive)`. A group can share a default without repeating it on each call. A plain `async fn` works directly in `app.scope(picture.save())`. In a separate caller on Rust 1.89, a pending operation implementing only `IntoFuture` failed that same `Future` bound with E0277. A builder could also implement `Future` or require an async wrapper. Neither would express another author decision.

The [three-process test](../../poc/0/assets/tests/destinations.rs) changes the application default after restart and checks the physical identity on every work. An explicit exception wins over the nearest surrounding choice. [P7.2](#p72-results) adds an optional contributor preference before the app default and the sole binding. A cancelled scope leaves its sibling, another host, tenant and unrelated invoice alone. Two saves share no transaction. A real create conflict leaves the same proposed ID and chosen gallery available for a retry.

The [family](../../families/kor-data-relational/README.md#offer-several-destinations) accepts the same names in a different order. It rejects duplicate names or libraries and detects a changed mapping at startup. Neither editing a title nor replacing the PNG can move a tracked work by changing scope. The old library remains readable and cleanup retires only the replaced version. Moving an entire named catalog remains open.

An early build without Storage refused an unknown gallery, then silently wrote the returned proposal inline. The [inline caller](../../poc/0/assets/tests/pictures.rs) caught it. Both builds now check the requested destination again on write. A [missing gallery](../../pillars/kor-media/README.md#choose-a-gallery) costs zero payload reads. The proof counts SQL payload selections, not calls to the filesystem.

## P6 · Let another author use the intermediate result

Run one Media recipe on a supplied image and a reopened image. Run the first with Storage absent. Branch a single decode into a thumbnail and a smaller analysis image. Count opens, decodes, copies and peak memory. Let the caller keep the thumbnail, replace the analysis step or stop before saving.

Start with functions and typed results. Share the decode in Media. Introduce a broader pipeline abstraction only if an independent consumer encounters a problem the existing operations cannot solve.

### P6a one decode

The [caller](../../poc/0/assets/examples/recipe.rs) lends the same decoded image to two functions. The first returns a thumbnail. The caller can replace the second with a crop and can stop before any save. An independent process reopens the saved thumbnail and compares every pixel. No new framework interface was needed.

The [measurements](../../poc/0/assets/recipe.md) cover supplied bytes with Storage absent, an image reopened from SQLite and the same image reopened from a file library. Each case used one decode. Reopened cases used one managed open. The supplied case used none. Peak process working sets ranged from 21.3 to 26.1 MiB on the measured debug builds. The runner estimates copies at explicit buffer conversions. It cannot measure internal codec or driver allocations separately.

### A real reaction and a live answer

Add an attachment with a filename and owned content to the support application. A separate contributor creates previews for committed screenshots. Save the original and durable work together. Decode outside the transaction, then recheck the source revision and authority before publishing the derivative. Kill the worker between those steps and restart it. Replace the screenshot during another run. A stale preview must never replace the current one.

Repeat the [watch acceptance cases](foundation.md#watch-acceptance-cases) on a permitted list of attachments awaiting a preview. Declare and refine the watch, then attach the first handler. Race a commit against subscription startup. Compare the observed list to a fresh query after recovery. A rollback produces no job or notification. A private change that leaves the answer identical stays silent. Detach the last listener and verify observation stops while required preview jobs still commit. Removing the preview contributor leaves ordinary attachments usable.

### P6b current work and live answers

The [attachment author](../../poc/0/attachments/README.md) supplies the condition. The [preview contributor](../../poc/0/previews/README.md) asks for `while_matching` and publishes by saving a tracked observation. Both databases keep one request for the latest matching revision. A change of source or recorded permission invalidates a prepared result. Two workers can render. Only one can publish. Killing a process after rendering leaves work pending. Exits inside create, replacement and publication roll back the request and the record together. Another process checked the winning pixels. Duplicate computation is acceptable here. This gives no claim on an external payment or other irreversible effect.

The [queue](../../poc/0/live/README.md) is a separate, optional consumer of the same rule. It reuses the [first-listener contract](foundation.md#watch-acceptance-cases). The SQLite and PostgreSQL cases cover a commit during the initial read, a late listener, branches, a private edit, revocation during a read, rollback, interrupted observation, a fresh baseline and a final release during a read. A PostgreSQL check originally confused a slow connection with a new read. Pausing inside the session now establishes exactly which read was admitted.

Two smaller failures belonged in Core. A manual observation lost its producer when the query was a temporary. A timer invalidating every slow read could keep the first listener waiting. [The tests](../../core/kor/tests/refresh.rs) retain the source on the handle and distinguish a sample from evidence of a change. The family supplies one sampling thread per active query, with a synchronous first read. This experiment proves convergence of complete answers. Consecutive changes and occurrence delivery still require a suitable source. The store does not provide an ordered feed.

### P6b membership without extra derives

An author could project a filename, then watch it. Receiving a complete attachment required `Clone` and `PartialEq` just to hear about entry and departure. Removing both requirements from `when` lets [the application](../../poc/0/live/tests/queue.rs) receive the borrowed attachment directly. The [membership checks](../../core/kor/tests/membership.rs) change the order, edit a matching value silently, tick a timed branch and revoke access during projection. A departure must still carry the last matching value. A manual observation keeps its comparison contract.

### Two adapters for one server

Start PostgreSQL without pgvector. Save and reopen images. On a suitably configured database, add a separate vector adapter and index a small color histogram computed from actual decoded pixels. Query by color similarity and reopen a permitted result through Data. Verify exact nearest neighbors against direct distances on the same inputs, including a closer image outside the caller's scope. Keep the original record adapter unchanged. This result says nothing about semantic relevance.

Remove the vector binding and rerun record operations without provisioning an extension. Inspect dependencies and connection ownership. Try an operation requiring a single commit across the adapters. Accept it only with demonstrated rollback under one transaction owner. Otherwise verify refusal before either write. An explicitly chosen asynchronous index may lag the record.

### P6c independent search evidence

The [gallery](../../poc/0/colors/README.md) runs first on PostgreSQL 17 without the extension. Its second build adds the [pgvector adapter](../../adapters/kor-data-pgvector/README.md). Record operations still leave the extension absent. Only the [space](../../families/kor-data-vector/README.md) asks to create it. Each adapter opens its own connection. An operation that asks for a single owner of both writes finds none and leaves both stores untouched.

The caller chooses eight bins and computes a histogram from decoded pixels. The record query supplies eligible IDs. The search ranks only those IDs in the active tenant. Direct distances over the same colors gave the same three hits in the same order. A closer private image and another tenant's perfect match stayed out. Equal distances broke by UUID. Revoking a grant before reopening a hit left an empty slot. An HNSW index could coexist with this exhaustive query. Close distances can tie in pgvector's single precision even when double precision distinguishes them.

The application demonstrates lag after both a create and a replacement by inspecting the results before and after an explicit index write. It supplies no competing-refresh ordering, cross-adapter snapshot or automatic repair. A color histogram cannot establish semantic relevance.

### Follow-up with real inference

The [SnapVault exercise](../study/contributor-sovereignty.md#an-image-can-travel-through-the-same-contributor-twice) extends the proof when inference is in scope. Run the same recipe on an actual generated image without Storage. Obtain a typed description from a real model, embed selected text and retrieve the original by ID. Record the model and route, failed calls and indexing lag. Direct image embeddings and retrieval quality require separate evidence.

### P6d local inference evidence

The [caption application](../../poc/0/captions/README.md) ran two local models against real images drawn from generated instructions. Both originals reopened byte for byte through permitted IDs on a fresh host. Each save preceded its index entry. A truncated answer, an unavailable model and a wrong dimension failed separately. A valid but unintended color also produced a missed search. The application improved its drawing vocabulary without changing the [AI roles](../../pillars/kor-ai/README.md) or [connector](../../adapters/kor-ai-ollama/README.md).

## P7 · Give the public surface to outsiders

Freeze the upstream packages. Use separate downstream crates with ordinary published interfaces and no private registration route.

- Poster builds a layout from supplied artwork and text using real rendering, transformation and persistence. Save just `poster.artwork`, then render the whole poster again. Check for a partial move, an unnecessary clone or an unintended write to the poster. A generated image can enter through the same public input when a real provider is available.
- Marketing consumes Poster and supplies a campaign default. Swap the image producer or the library without editing Marketing. Let the application replace the campaign choice for one operation.
- Apply the [third contributor test](../study/composability.md#the-third-contributor-test). A later author might extract text from a saved document or image. Give them only the public contracts. Have them package the result for another author, then remove their crate.

Then reverse the test. Have an outsider supply a new field type, such as a sound recording with duration and encoded bytes. It should be possible to query duration and use either placement from P2 without teaching Data, Storage or `#[entity]` about audio. See whether a value composed of a duration and a `Blob` already suffices before adding a field extension point.

Record every upstream edit, duplicated fact and pair-specific conversion. A legitimate new requirement may deserve a small public operation from its owner. Repeat the exercise after that change. Reject a privileged hook, a core switch naming the new contributor or a macro that must know every consumer.

### P7 observations from the working tree

The [first-use review](../study/2026-12-31-intent/README.md#follow-one-application-all-the-way-down) separates what already runs from the following experiments. These are independent downstream crates in the [PoC workspace](../../poc/0/Cargo.toml). They demonstrate public composition. The review of how someone discovers those calls is still open.

| Author | What they wrote | What the next author gets |
| --- | --- | --- |
| [Poster](../../poc/0/poster/README.md) | A title, a picture, lettering and page layout. | Render without a writer, keep the picture independently or store the composition. |
| [Marketing](../../poc/0/marketing/README.md) | A headline, a preferred gallery and a decision to render before saving. | A page, a poster and a tracked original. No poster row or external publication. |
| [Press](../../poc/0/press/README.md) | An editor's description and an escaped HTML figure. | A self-contained page preview and the source ID after the application scope ends. |
| [Sound](../../poc/0/sound/README.md) | Duration and encoded WAV bytes in a value. | A queryable field with either placement, using the same contracts as a document. |

The [exhibit](../../poc/0/exhibit/src/main.rs) uses the independent [illustrator](../../poc/0/illustrator/src/lib.rs). Its local model supplies drawing instructions. Rust renders them. Marketing can receive the resulting picture or an existing PNG unchanged. The application still has to know that Media needs an `Artwork` store. [P7.1](#p71-results) clarified what gets saved. [P7.2](#p72-results) removed the scope check from Marketing. [P7.3](#p73-results) lets Marketing declare the need for a writer and leaves the catalog choice with the host.

### P7.1 Write the first attempt

**Start with the author.** Give an application developer and a coding agent separate requests to preview a composition, keep just the original, save a poster for editing tomorrow and prepare a release. Include both supplied and generated artwork. Have another reader predict the result of each working call. Use the [same exercise](../study/2026-12-31-intent/README.md#try-it-without-the-answer) for the person supplying the capability.

**Baseline.** Compare actual inputs, model calls, stored identities, retained values and external effects. Open a fresh host to check the predictions. A preview does no publication or catalog write. A saved composition remains editable. An independent work survives without a poster. No supplied picture needs a generator. If `publish` suggests the wrong effect, challenge the name before adding a new method. Record the manifest, imports and setup alongside the calls. Keep [direct Rust](../study/p0-direct-rust.md) as the comparison.

#### P7.1a Read the proposed chain

> Load the campaign, generate a poster, render it and keep the finished print.

```rust
let print = Campaign::require(id)
    .generate_poster()
    .render()
    .save()
    .await?;
```

This is a [design question](../study/2026-12-31-intent/async-pipelines.md#stop-at-any-verb). The current Campaign has no managed ID and no generation method. Poster returns pixels. An author currently names and encodes a picture before saving it. Test the sentence with a newcomer before showing the implementation. Ask what can be awaited after each verb and which of the campaign, original, composition and print would exist after restart.

Compare three versions of the **same** request. Use explicit locals and `.await?` as the control. Then return the whole computation from an ordinary async function. Finally try methods supplied by the downstream author on compatible futures. Give the same caller an existing picture. Neither the supplied input nor a read-only preview should acquire a model on its own. Record who names the print and who pays for encoding it. Time and count real reads, model calls, encodes, decodes and writes.

#### P7.1b Try existing operations in parallel

[Two outside experiments](../study/2026-12-31-intent/pipeline-probe.md) already compose `Poster::require(id).render().thumbnail(320)`, an independent borrowed PNG decoder using the same thumbnail extension, and `kor_storage_file::open(&root).read(key)`. Local handwritten traits in a disposable crate supplied those methods. Both tests passed on Rust 1.89.0 and 1.100.1. Neither a new framework dependency nor a common error type was necessary. This establishes feasibility for those result types only.

Use the [parallel review](../study/2026-12-31-intent/async-pipelines.md#where-else-does-the-pattern-fit) to select an independent consumer. A document's content or a recording's samples can challenge ownership and allocation. Authorized vector retrieval can challenge permissions and ordering. Compare two sizes from one decode against two independent chains. A direct function or named local is a successful result when it says more with less work.

#### P7.1c Check the boundaries before sharing syntax

Bring both comparisons together. Try one outside producer, one consumer returning an opaque future and a third author extending that result. Run the same operation directly on the materialized value. Compare the entire author cost, including the trait import, bounds, conversion of errors and recovery code. Keep the current methods as the source of behavior.

| Challenge | Acceptance |
| --- | --- |
| Cold construction and scope | Drop before polling and count zero stage effects. Separate eager argument evaluation from the future body. Build outside the app, poll in the intended scope and repeat with two hosts. Test cancellation after admission separately. |
| Early failure and ownership | Fail each stage. Later stages stay idle. The failing author can recover the same proposal, identity and observation as with direct calls. Keep IDs for earlier commits. A failed print save must never become an automatic second model request. |
| Public Rust vocabulary | Check missing imports, overlapping extension names, incompatible inputs, borrowed arguments and a caller that is local to one thread. Reject silent conversions from optional or tracked records. A returned future must still compose without leaking its concrete type. |
| Caller control | Stop at each useful result. Reuse it twice without rerunning a producer. Check both supplied and generated artwork. Preserve the explicit paths for choosing a destination and requiring durable work. |

Chaining futures is optional. Data must apply the same rules to every save. Try the [completion rule](../../poc/0/completion/src/lib.rs) with a completed, untitled Todo. Save it directly and through a helper. Recover the refused proposal, give it a title and retry. The [existing test](../../poc/0/relational/tests/records.rs#L225-L282) also checks the stored value after a refused edit. Record which checks would disappear if they lived only in the helper.

**Exit.** Keep only spellings that improve prediction or remove repeated work for a second author. Bring contrary evidence back to the smallest owner. Consider generated forwarding only if the same mechanical handoff survives both trials. The original methods must work with the extensions removed. P7.2 and P7.3 take these findings independently. Both can proceed with ordinary async functions.

#### P7.1 results

**Decision.** Keep `campaign.poster(picture)` as a synchronous way to use a supplied picture. [Marketing](../../poc/0/marketing/src/lib.rs#L38-L65) now says `render_and_save_original` where the old `publish` suggested public delivery. [Press](../../poc/0/press/tests/publication.rs) can still consume the release after shutdown. The [first-use exercise](../study/2026-12-31-intent/README.md#could-one-await-be-enough) involved coding agents. Independent human first-use evidence is still open.

The [print comparison](../../poc/0/exhibit/README.md) ran a brief lookup, an optional call to a real local artist, a render and a named PNG save with explicit locals, a named async function and local extension traits. The gallery stores the headline and subject in a brief. Marketing owns its campaign preference. Storing a second copy of that preference to make `Campaign::require` compile would add a decision the author never asked for.

| Trial | Evidence | What to keep |
| --- | --- | --- |
| [Three paths to a print](../../poc/0/exhibit/tests/printing.rs#L130) | Each performed one brief lookup, one render including one PNG decode, one print encode and one save. The supplied case used no model and produced identical pixels. The generated case added one artist call and an original encode. Only prints appeared in the reopened catalog. | Keep `Image` for a preview. A named print explicitly pays for encoding. |
| [A second consumer](../../poc/0/sound/tests/inspection/preview.rs) | Projecting the matching ID and dropping an unpolled read issued zero payload selects. Direct and chained reads each issued one. Two analyses on the same 2,001 samples needed no further reads. Restarting the chain for each analysis added two. | Keep the result for reuse. The local extension also works with a borrowed inbox and a future that cannot cross threads. A tracked inspection stays useful for later edits when bound to a local. |
| [Scope and failure](../../poc/0/exhibit/tests/printing.rs#L171) | A future constructed in one host ran under the other. Missing brief, absent model, invalid headline and unsupported PNG samples each stopped subsequent stages. A refused print retained its ID and encoded bytes. Retrying just the proposal needed no new inference. | Borrow the layout across a fallible render when the caller needs it again. The consuming chain cannot hand back the only copy of that layout. |
| [Direct and helper saves](../../poc/0/relational/tests/records.rs#L225-L333) | The same outside rule refused an untitled completed Todo in two tenants on SQLite and PostgreSQL. Corrected proposals kept their IDs. Wrong-scope tracked edits failed. Unpolled saves opened zero sessions. Dropping a caller while the worker waited before COMMIT still allowed the row to commit in the original tenant. | Keep validation and transaction ownership in Data. A caller can remove every async helper and retain the checks. |

**Subtraction.** On a disposable copy, removing the three [forwarding traits](../../poc/0/exhibit/tests/printing/steps.rs#L44) left both explicit and named paths working with supplied and generated inputs. The reduced [prototype workspace](../../scripts/check_prototype.py) passed 14 invocations including PostgreSQL. Five deliberate faults broke the expected checks. This covers the existing subtraction controls. Repeat P8 after the remaining experiments.

No forwarding macro, common error type, scheduler or change to Core earned a place. The result leaves [P7.2](#p72-let-a-preference-stay-a-preference) and [P7.3](#p73-let-the-host-satisfy-the-request) free to proceed independently. Both must work from direct Rust calls.

### P7.2 Let a preference stay a preference

**Depends on P7.1.** Start with [one catalog and two libraries](../../poc/0/assets/tests/destinations.rs). Choose the campaign gallery once. Construct a save under one preference and poll it under another. Repeat with an explicit `save_to`. Before reopening each picture, predict the library that holds the bytes and the store that holds the `Artwork` row. Check both. Changing the gallery should leave the record in the same catalog.

Compare [Marketing](../../poc/0/marketing/src/lib.rs#L58-L62) with [an inspector](../../poc/0/sound/tests/inspection/archive.rs) saving a recording. Can both authors offer a fallback without inspecting ambient state or repeating the precedence rules? Keep direct and composed calls consistent. Reuse [P5](#p5-destination-evidence) before adding to Data or Scope.

**Exit.** Compare an explicit save, a temporary override, a contributor fallback, an application default and an unambiguous binding, in that order. Verify inline storage, two named libraries, nested scopes, failure and restoration on SQLite and PostgreSQL. A missing requested library fails without redirection. A later edit preserves its original location. Fail rendering before any save. On refusal recover the exact proposed artwork and ID. Preserve uncertainty after a lost acknowledgment. Compare how much code two contributors need for the same recovery.

#### P7.2 results

“Keep campaign originals in press unless I choose another gallery.” [Marketing](../../poc/0/marketing/src/lib.rs) now says `poster.artwork.save_preferring(self.gallery).await`. Removing `.in_gallery(press)` restores ordinary placement. The campaign no longer checks the scope or chooses a stronger save operation to express a weaker request.

[Data](../../pillars/kor-data/README.md#offer-a-default-for-an-owned-copy) resolves the name when the copy runs. An explicit choice wins, followed by the nearest temporary override, the contributor's preference, the application default and finally the field's only placement. A missing name ends the operation. The contributor yields to the caller even when the caller requests an unavailable destination.

| Test on SQLite and PostgreSQL | Observation |
| --- | --- |
| [One catalog](../../poc/0/assets/tests/destinations.rs) | Two saves built under local ran under proof. The ordinary copy went to proof and the explicit local copy went to local. The same catalog held both IDs. Nested failure restored the outer choice. A missing preference on an observed picture caused zero payload reads. Restart and a title or byte edit preserved the original location. |
| [Campaign](../../poc/0/marketing/tests/publish.rs) | Press beat the host's proofs default. A caller polling the release under proofs beat press. A campaign with no preference followed the host. A failed render kept the poster and wrote nothing. A refused save returned the artwork and ID. |
| [Lost reply](../../poc/0/marketing/tests/publish/acknowledgment.rs) | The database committed the insert before the session lost its reply. Marketing returned `UnknownCommit`. A new host with only the press library found one row in the original tenant by ID, with the proposed version and PNG. No second save ran. |
| [Recording](../../poc/0/sound/tests/inspection/archive.rs) | A missing archive preserved the inspection ID and source samples. After a key conflict the inspector corrected the ID and saved just the prepared proposal under a different host default. The original selected library and WAV version survived. |
| [Fixed placement](../../poc/0/placement/tests/placement.rs) | The first test caught a raw record save silently accepting an unbound name. The family now rejects it with and without Storage. A named invoice scan and a fixed inline receipt can still coexist. |

The first shared function left authors naming a field three times to read it, check its placement and replace it. With two blobs all three expressions could compile while referring to different fields. [`copy_blob!`](../../pillars/kor-data/src/blob.rs) takes one field path and passes two typed accessors to an ordinary async function. The invoice test starts both fields at the same version and checks which one changes on success and refusal. Copying alone creates no row. The existing `Record::save` still owns the write.

[Media](../../pillars/kor-media/src/library.rs) and the inspector each use one copy expression and one save. Neither rebuilds a refused proposal. Only Marketing distinguishes the proposed layout from the proposed artwork. Its two errors still belong to that operation.

**Verification.** The provider cases passed on Rust 1.89.0 and 1.100.1 with file-backed SQLite 3.55.0 and PostgreSQL 17.12. The [subtraction check](../../scripts/check_prototype.py) kept a plain document after removing both contributors. All 14 test invocations passed. Seven deliberate faults broke the expected checks, including putting a contributor ahead of the caller and silently accepting an unavailable name.

```sh
python -B scripts/check_postgres.py cargo test --frozen --manifest-path poc/0/Cargo.toml --all-features -p p2-placement -p p4-assets -p p7-marketing -p p7-sound
python -B scripts/check_prototype.py --mutate --postgres
```

The [four stars](../architecture/capability-graph.md#four-stars-one-entity-operation) keep their boundaries. A gallery changes where new bytes go inside the selected store. The same entity, tenant and catalog still own the row. The scope supplies the caller's choice, Data prepares the proposal, and the host decides separately what an entry point may expose. [M0.3b](delivery.md#m03b-routing-evidence) now tests dynamic source selection under a required branch and verifies that a store name cannot select a blob destination.

### P7.3 Let the host satisfy the request

**Also depends on P7.1.** Give two hosts the same picture. One renders a page. The other also saves the original. Ask Marketing to declare which operation needs an artwork writer using the [foundation's public operations](foundation.md#revisit-the-foundation-from-the-call-site). Compare that declaration with an ordinary function taking a picture. The host can check declared inputs. It cannot infer them from the body of a future. The [first unaided guess](../study/2026-12-31-intent/README.md#could-one-await-be-enough) put a store handle at every call and assumed a single prelude import. Record which dependencies, trait imports, table and field choices the application still has to repeat. Keep the explicit path for a host that wants to make those choices.

**Exit.** Run the same contributor explicitly and through an opted-in participating module. An existing host can supply its own runtime. A render-only program works with no writer or AI. Two concurrent hosts may choose different stores. A missing or ambiguous fixed input names the consumer and the choice needed before any effect. A deferred choice is checked when known. Discovery grants no authority to provision, migrate, infer or publish. Test explicit schema approval separately from opening a verified store. Remove the contributor and check that its requirements disappear.

#### P7.3 results

“Show me the page. If we offer to keep originals, tell me at startup whether we have somewhere to save them.”

Rendering a [proof](../../poc/0/studio/tests/hosts.rs) needs only a supplied picture. For a fixed promise [Marketing](../../poc/0/marketing/src/lib.rs) declares `kor_data::writes::<Artwork>(Campaign::render_and_save_original)`. [Data](../../pillars/kor-data/README.md#declare-a-write) uses an ordinary local provider and a required input. The method's type identifies the consumer. Only the host's actual writable binding supplies the input. The method stays directly callable. KoR cannot infer other effects from its body.

| Decision | Evidence |
| --- | --- |
| Check a fixed operation | [Todo](../../poc/0/relational/tests/writer.rs) caught the first design reporting duplicate rules instead of the operation. Missing and ambiguous writers now name `add_task` and `Todo`, even with registration reversed. A read source, table offered as a value, different model or the operation itself cannot satisfy the declaration. SQLite creates no file. Duplicate stores still fail without a consumer. |
| Choose an operation later | [An edition](../../poc/0/studio/tests/hosts/choice.rs) offers a proof and `requires_writer::<Artwork>(Edition::SaveOriginal)`. Without a writer the host starts and prints a proof. Selecting the original fails at binding, before opening a picture. |
| Run two independent hosts | [The studio](../../poc/0/studio/tests/hosts/catalog.rs) installs Marketing explicitly and by discovery. Building and inspecting each host opened zero sessions. Both ran on the caller's executor and matched the plain proof pixel for pixel. After shutdown each catalog held one original, with different IDs and identical bytes. This worked with two files, two PostgreSQL tables and one of each. |
| Verify an existing catalog | [Relational](../../families/kor-data-relational/README.md#choose-a-table) checks the layout and installed writer in one snapshot. A [legacy table or changed literal](../../poc/0/relational/tests/approval.rs) and a [rebound gallery](../../poc/0/marketing/tests/approval.rs) passed the relevant shape check but failed writer verification. The host explicitly approved creation with `ensure_with`. After a rule change an already verified host failed to save a valid draft and left no row. |
| Remove the promise | Excluding the module leaves no module or requirement edge. Direct Marketing calls still render. Removing the dependency altogether leaves Poster, no AI and neither database driver. Discovery grants no authority to change a schema, run inference or expose a route. |

**Author cost.** The [host guide](../../poc/0/studio/README.md) compares `App::builder().with(kor_marketing::module())` with `kor::app!()?`. Discovery uses `kor/discovery` and a participating Cargo name, here `kor-marketing` for `p7-marketing`. The host imports `kor_data::Manage`, picks the adapter and binds `Artwork`. It can take the default table name and inline bytes. Custom names and external placements still require the table or field and library choices. A caller needs `Record` for direct entity operations and `LinqSource` for queries. Calling the campaign needs neither trait nor a store handle.

`.store(table)` remains enough for an ordinary host. If the host verifies rules assembled by other contributors, `.store_shared` lets it keep the exact binding for `verify_with`. The host still obtains the assembled policy separately. A startup check of the declaration says nothing about connectivity. No Core or adapter change was needed.

**Verification.** The [studio commands](../../poc/0/studio/README.md#run-from-the-repository-root) passed on Rust 1.89.0 and 1.100.1 with SQLite and PostgreSQL. Both driver-free builds passed. The [subtraction check](../../scripts/check_prototype.py) ran 14 test commands without the studio or Marketing and caught all nine deliberate faults. Deleting the fixed requirement allowed a missing writer. Skipping inspection accepted an incompatible catalog. Both changes failed the expected test.

#### What P7 hands to the four stars

Use these probes to identify what the [four stars](../architecture/capability-graph.md#four-stars-one-entity-operation) still need. Keep a failing example or a missing decision for the milestone that owns it.

| Question | What to try in P7 | Where to take the result |
| --- | --- | --- |
| What does a scope contributor need? | Put the same key in [two tenants](../../poc/0/records/src/lib.rs#L63-L88). Compare the [legacy numeric tenant](../../pillars/kor-data/src/record.rs) with a [fresh application](../../poc/0/databases/tests/containers.rs) that has no tenant. Would that work for a required branch? Separately, [hide the first row before taking one](../../poc/0/relational/tests/permit.rs#L64-L90). | [M0.3a](delivery.md#m03a-scope-evidence) checks branch isolation, native counts and a shared catalog on both SQL adapters. |
| Which source serves this Entity? | Put different titles under the same Todo ID in two SQLite files. Run the same lookup in two hosts. Check that saving one host's tracked edit in the other fails with [`RouteChanged`](../../poc/0/records/src/lib.rs#L62-L70). The adapter is the same in both hosts. What would it take to select either file in the first host? | [M0.3b](delivery.md#m03b-routing-evidence) retains the actual source, catches the wrong-file overwrite and switches one branch to PostgreSQL during concurrent use. |
| What belongs in the Data pipeline? | Follow the refused save from P7.1c. Trace the two [Staffing bindings](../../poc/0/relational/tests/capacity.rs#L28-L35) back to [one rule](../../poc/0/staffing/src/lib.rs). Mark each place the host has to restate it. | [M0.3c](delivery.md#m03c-pipeline-evidence) checks both installation orders, hidden assignments, guarded restores and two live answers. |
| What may EntityController publish? | Run [Press](../../poc/0/press/tests/publication.rs) after the host closes. List what the caller can already use and what an outside reader would need permission to see. Supplying a writer and preparing HTML expose no HTTP endpoint or MCP tool. | [M1](delivery.md#the-entitycontroller-test) asks the application to publish operations to Web and MCP independently. |

Carry the repeated setup choices into [composition in M0.3](delivery.md#composition-in-m03). Include installing the related pair once and keeping a nonempty writer policy through setup, saves, interrupted relocation and reclamation on a separate model with a binary field. An older writer must still fail. P7 can finish with those requirements recorded.

## P8 · Remove the examples and account for the machinery

First remove any P7.1 forwarding traits, imports and optional generation. Run the explicit calls on the same inputs and check their effects again. The direct Todo save must still refuse the same proposal. Remove the campaign preference and check the application's default on a new save. Reopen the earlier work at its recorded location.

After P7.2 and P7.3, remove Studio, Exhibit, Press, Marketing, Poster and Sound from a disposable assembly. Leave the actual checkout intact. Repeat P1 and P2. Check the retained Cargo graph and run each provider independently so feature unification cannot supply missing dependencies. Confirm that Media can still resize borrowed pixels, a document can change placement and the same outside rule guards direct saves. Run the [foundation removal checks](foundation.md#f123-verification) if an experiment touched Core. Compare the surviving author's manifest and first call with P7.1. Remove each proposed shared mechanism in turn and name the independently reproducible failure that returns.

| Candidate responsibility | First place to try it | Question before sharing it |
| --- | --- | --- |
| Name an operation and expose a reusable result | Receiver's contributor, ordinary Rust functions and types | What useful composition fails without an extra trait? |
| Choose compatible implementations | Application composition and typed bindings | What actual choice requires runtime lookup? |
| Propagate an applicable default | Existing execution scope | Which unrelated owners need identical behavior? |
| Describe fields and answer queries | Domain declaration, contributor facts and LinqR | Which fact would otherwise have to be declared twice? |
| Commit an aggregate and its owned state | Data, the family mapping and the selected adapter | Which decision requires the authoritative observation? |
| Compare physical schemas and resolve names | The family that understands the representation | Did the second adapter inherit this behavior? Which parts depended on one dialect? |
| Store, reopen and retire content | Storage plus the owner of committed references | Who can prove a particular version is no longer needed? |

A universal `Saveable`, an artifact envelope, a global type registry and a general pipeline scheduler each start outside the design. Retain a mechanism only when a smaller composition fails. Place it with the narrowest owner that can solve the problem for all demonstrated consumers.

### P8 architectural review

**What can another author express?** An editor can load a document, change its title and save the same observation without opening its bytes. An outside contributor can supply the completion rule once. Calling `Todo::save` directly or through a helper rejects the same untitled proposal and preserves its ID for correction. [The author comparison](../study/p8-author-cost.md) counts the first call, dependencies and imports for both sides of that exchange.

**What could we remove?** Four test-only forwarding traits, one redundant Sound table construction and a private Data registration all proved unnecessary. Removing the traits from a disposable build left the same print, preview and retry behavior. The originals remain available to repeat the comparison. The [print trial](../../poc/0/exhibit/tests/printing.rs) and [recording trial](../../poc/0/sound/tests/inspection/preview.rs) need no framework scheduler.

P8 exposed two failures that required changes.

- [P7.3](#p73-results) had replaced the single `Rules<T>` requirement with a scan of Data’s private registrations to improve error messages. A [second factory](../../poc/0/records/tests/rules.rs) passed startup and made a later constructor ambiguous. Data once again requires one assembled result. [Core](../../core/kor/tests/plan.rs#L25-L46) retains a bare failure while checking fixed requirements for a path that names the affected consumer. Both orders of [duplicate store registration](../../poc/0/relational/tests/writer.rs) still identify `add_task`. The scan and extra registration are gone.
- Asking for PostgreSQL alone in [P2](../../poc/0/placement/Cargo.toml) compiled SQLite through the test helper. The host now selects the driver explicitly and defaults to SQLite. The PostgreSQL helper no longer requires the SQLite feature. [Subtraction](../../scripts/check_prototype.py) checks each Cargo tree including test dependencies before running the contracts.

**What still leaks?** An author choosing an external library supplies its name, location and field. Those are real choices. A caller still needs trait imports for record methods and questions. At P8, generated code still required a direct LinqR dependency. [M0.3d](delivery.md#m03d-evidence) removed it. A host verifying a catalog still has to retrieve its assembled rules separately. [M0.1 and M0.2](delivery.md#m0-acceptance-cases) should count the imports and declarations again. [M0.3](delivery.md#composition-in-m03) should establish the responsible binding before attempting to hide the remaining setup.

| Keep this decision with | Evidence from removing or changing it |
| --- | --- |
| The contributor that owns the operation | Marketing can name its intended write. A plain proof needs no writer. The host cannot infer a future’s effects. |
| Core composition and scope | Dropping the fixed input admits an incomplete host. Reversing scope precedence lets a contributor override the caller. Scope carries the choice. Data interprets it. |
| LinqR and Data | One field path ties a copy to its placement. The rule author supplies one predicate for saves and audits. Removing validation, visibility or key checks breaks outside record tests. |
| The relational family | Matching columns alone accepted a stale writer. The family checks the installed contract, mapping and indexes for both adapters. Verifying a catalog grants no future write. |
| Storage and the owner of each reference | A new default changed the location of the next copy. A fresh reader still found every old version. Skipping content publication or confusing equal library identities broke the copy and restart checks. |

[Verification record](../study/p8-author-cost.md#verification-record) · [Removal and fault checks](../../scripts/check_prototype.py)

**Next dependency.** [M0.1](delivery.md#m01-domain-evidence) reused the [generated Todo identity and explicit Country key](../../poc/0/domain/src/lib.rs) to test protected hints and the cost of a pure domain build. The [M0.2 checks](delivery.md#m02-expression-evidence) bind one model’s rules in separate hosts and project fields at the store. Keep the [four stars](#what-p7-hands-to-the-four-stars) in their existing order. Two separately bound hosts do not establish routing in one running application. First establish identity and reusable questions. Then let another contributor require a branch, check the actual source of reads and edits, and compose an independent Archive rule before authorizing publication.

## Recheck the prototype under the ninth law

Under [open decisions, inherited composition](../architecture/open-decisions.md), start with the ordinary call. Name the owner of each choice, the convention it supplies and how an outside author can change it. Repeat the call from a contributor two levels up. The following comparisons are **new acceptance targets**. The evidence column records what already ran.

| Stage | Reusable evidence | What the next comparison must establish |
| --- | --- | --- |
| [P0](#p0-verification) | Direct Rust edits and image resizing run without KoR. | Count every setup decision a KoR caller still has to repeat. Leave pure transformations usable without a host. |
| [P1](#p1-managed-record-evidence) | Outside rules, two SQL adapters and a [document family](#p1c-document-evidence) work with explicit bindings. | Start a Todo app with one configured adapter. Add a second. Explain the automatic default, honor an explicit choice and report unresolved ties. |
| [P2](#p2-copy-evidence) | Storage supplies streaming copy. A file adapter can override it. | Change the destination through a contribution. Both paths must respect the scope and refuse an unavailable destination before opening the source. |
| [P3](#p3-recovery-evidence) | Interrupted saves and explicit moves exercise recovery. | Change the default during recovery. Reopen the recorded version and protect every live reference before cleanup. |
| [P4](#p4-ownership-evidence) | A picture can be a field, an independent work or a reference. | Change the partition and library. Keep those three ownership meanings and the cost of a metadata read intact. |
| [P5](#p5-destination-evidence) | The caller can override a gallery preference. | Route the record and place its bytes independently. A new default must leave existing records and versions where they are. |
| [P6](#p6a-one-decode) | Preview, search and [local inference](#p6d-local-inference-evidence) use public results. | Change Media processing and AI model selection independently. Recheck the eligible records and reopen the correct bytes across scopes. |
| [P7](#p7-observations-from-the-working-tree) | Marketing consumes Poster. A host can replace its picture source. | Supply generated artwork. Change Data, Storage, Media and AI choices one at a time. Keep Poster and Marketing unchanged. |
| [P8](#p8-architectural-review) | Removing examples preserved earlier callers. Faults exposed missing checks. | Remove each contribution in turn. Recover the ordinary convention on a fresh store. Refuse an old store whose required mapping the host can no longer honor. |

### Repeat the first save

The [current MongoDB host](../../poc/0/document/tests/records.rs#L21-L32) constructs a collection and supplies it to the app. The target is a direct Cargo dependency on `kor-data-mongodb`, applicable configuration and the usual host. The author writes `todo.save().await?`. Presence makes the adapter available. Configuration supplies the named resources the owner offers. Scope supplies runtime facts. Demand opens the selected resource. Allocate another database through an available provider while the app runs. Keep the module graph intact. Selecting a new destination never migrates earlier records.

Use the built-in partition contributor to open an archive and return to the base collection. Add tenancy separately. Repeat with a tenant field in a shared collection, a distinct collection and an exclusive database. Clearing the partition must preserve tenancy. With tenancy absent, expect no tenant column, predicate or registry lookup. The [current routing test](../../poc/0/partitions/tests/routes.rs) deliberately puts both branches in every store. Choosing a store alone cannot justify dropping a branch restriction.

[M0.3d](delivery.md#m03d-evidence) removed the rule builder with published LinqR 0.4.2. The domain, Media, Poster, Sound and Exhibit no longer need direct LinqR dependencies. A caller without Archive loses its five methods. Follow the [remaining review before M0.4](delivery.md#review-before-m04). [M0.3e](delivery.md#container-and-placement-evidence) exercised built-in partitioning and independent placement decisions on SQLite, PostgreSQL and MongoDB. Only the SQL engines currently support a verified exclusive assignment. [M0.3f](delivery.md#m03f-evidence) shared placement between preparation, verification and ordinary use. SQL also exercised rule changes, scoped audits and handoff. [M0.4a](delivery.md#m04a-evidence) carried those decisions through deletion, recreation, exit jobs and transfer between engines. [M0.4b](delivery.md#m04b-evidence) compared a proposed edit with a permitted view from the original address on SQLite, PostgreSQL and MongoDB. Next test how the family validates related edits together. Carry the later P2–P8 comparisons into the milestones that own those capabilities.

## What to bring to the closing review

For each comparison in [the opening table](#what-would-convince-us), record the command, provider versions, measured result and the deliberate break that the tests detected. A first adapter proves an end-to-end path. A second tests reuse. A different family tests the boundary above both. Report each separately, including failed or unrun comparisons.

For each new contributor, list what the author had to read, which decisions they supplied, which defaults they inherited or replaced, and every upstream edit or copied rule. Compare with P0 on the same behavior. A tiny adapter that makes its author learn internal registration, patch a macro and write a second schema still fails the first law.

Bring the initial guesses, observed effects, dependency diagram, runnable counterexamples and the public operations that survived P8. Name the owner of each. Recommend a change to the architecture only where the evidence calls for one.
