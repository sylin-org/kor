# PoC 0 · What must contributors share?

[Current realignment sequence](realignment.md) · Start by removing obsolete paths from each proof. A registry and a customer app can consume the same Data capability in independent roots. Freeze the customer code before testing that claim.

[Current architecture review](../study/2027-01-01-architecture-review/README.md) · [Capability families](../architecture/capability-families.md) · [Application foundation](foundation.md) · [Delivery plan](delivery.md) · [Author cost](../study/p8-author-cost.md)

A designer wants to keep the artwork and try another headline. An application can ask to save the picture independently of the poster.

```rust
let work = poster.artwork.save().await?;
```

What can the next author use? [Poster](../../poc/0/poster/README.md) supplies a layout. [Marketing](../../poc/0/marketing/README.md) chooses when to save an original. [Press](../../poc/0/press/README.md) consumes the result. A developer changing the thumbnail operation should be able to explain which of those authors will notice.

**This is a record of experiments.** The results describe the tested configurations at the time. The active work follows the [realignment waves](realignment.md). The [current operation contracts](delivery.md#m0-contracts) and [unfinished changes](delivery.md#review-before-m04) take precedence over old fixtures and measurements. In particular, several experiments used a legacy numeric tenant layout. That layout says nothing about the needs of a fresh application.

## What would convince us?

Start with the first useful Rust expression a newcomer would try. Ask who chose each default, which effect the caller requested and what a downstream author can change without editing the producer. Follow that choice through a second consumer and substitute one provider. Remove the example and ask what useful operation remains. Apply the [same review](delivery.md#recurring-architectural-review) inside each contributor.

## Why start with a document?

One editor renames a document without opening its contents. Another author wants to read the bytes, make a preview and offer it to a catalog. That gives the same data several uses. A title query, an immutable object, an image and a catalog entry each answer a different question. The application may want just one of them.

## Working discipline

Use ordinary Rust as the baseline and real providers for provider claims. Observe the commands, reads, writes, process boundaries and effects that matter to the request. A deliberately broken check is useful only if the resulting failure violates an identifiable promise. Keep the provider, scope of the measurement and untested cases beside each result.

## P0 · Establish the cost of doing it directly

The [direct workspace](../../poc/0/direct/README.md) used a SQLite file and an image decoder in separate binaries without KoR. The [comparison record](../study/p0-direct-rust.md) documents the inputs and decisions.

### P0 verification

On Windows x86-64, Rust 1.89.0 and stable 1.100.1 each passed five process tests. A title edit preserved the document bytes. The image program produced a second PNG while leaving the source unchanged. The direct program rejected a conflicting edit according to its own rule. Other applications can choose differently.

## P1 · Separate the two small beginnings

A caller with pixels can ask for a smaller image. A caller with a Todo can save it and query the result. Compare the dependencies and effects of each request independently before joining them in an application.

### P1 Media verification

[Media](../../pillars/kor-media/README.md) supplies `thumbnail(&original, 320)?`. A caller can lend the result to another function that takes a `DynamicImage`. The [outside cases](../../pillars/kor-media/tests/thumbnail.rs) covered two sizes, alpha, portrait and landscape inputs, an empty input and an already small image. The author chose the size. Media supplied the fit rule.

At this checkpoint the PNG build had the same 17 distinct normal and build dependencies as the direct program. Disabling defaults left seven, including `image`. Neither exercise required an application host, Data or Storage. [P6a](#p6a-one-decode) repeated the measurement with reopened images.

### P1 Data dependencies

The [domain](../../poc/0/domain/src/lib.rs) supplies a Todo with a generated identity and a Country with a business key. The [identity cases](../../poc/0/domain/tests/identity.rs) used the same predicate on a value and a collection. The first domain run covered five outside tests, a positive example and six rejected programs on both compilers. It also compiled for WebAssembly, where the UUID generator needed a JavaScript host.

The original derive needed a direct LinqR dependency. [M0.3d](delivery.md#m03d-evidence) removed that cost with LinqR 0.4.2. The [domain manifest](../../poc/0/domain/Cargo.toml) now uses KoR alone. An [independent author](../../poc/0/completion/README.md) contributes a policy. [Generic hosts](../../poc/0/records/tests/model.rs) can install different rules for the same type.

### P1 read compiler evidence

The [outside compiler experiment](../../poc/0/questions/README.md) uses a separate physical binding per occurrence of a model. [The checks](../../poc/0/questions/tests/questions.rs) reject ambiguous identities. The [native tests](../../poc/0/relational/tests/inputs.rs) compare a catalog with two shelves on SQLite and PostgreSQL.

### P1 managed record evidence

The [relational host](../../poc/0/relational/README.md) used the same model with two adapters. The [record cases](../../poc/0/relational/tests/records.rs) exercised incomplete field mappings, changed rules and a writer that still expected the earlier rules. Changing a captured literal mattered even when the generated SQL had the same shape. The [expression cases](../../poc/0/relational/tests/expressions.rs) distinguished UTF-8 bytes from character counts.

A complete managed read returns an ordinary value. `save` upserts at the current destination. `insert` requests a new key. A host wanting an additional conflict rule owns that choice. The [review of the current checkout](delivery.md#review-before-m04) identifies unresolved assumptions in SQL and document storage.

### P1 scoped uniqueness evidence

In the [customer experiment](../../poc/0/relational/tests/unique.rs), two hosts tried to store different customer IDs with the same address. The owner had declared uniqueness inside a particular population. One record survived there. A different population could claim the same address. The declaration covered one required field with exact equality. The model author owns any address normalization.

### P1 restricted read evidence

A [restricted caller](../../poc/0/relational/tests/permit.rs) asked for the first issue by title. Two records sorted earlier but fell outside the permitted answer for different reasons. The third appeared in both the complete answer and the projection. Membership could depend on a field the caller had no permission to sort or return. Applying a limit before the restriction would answer a different question.

### P1 ordered lookup evidence

The [composite key experiment](../../poc/0/relational/tests/batch.rs) requested four positions with three distinct keys, including borrowed text. The caller wanted input order, duplicates and gaps preserved. Each strategy opened one reader session.

| Query strategy | SQLite 3.55.0 data statements | PostgreSQL 17.12 data statements |
| --- | ---: | ---: |
| One combined predicate | 1 | 1 |
| Up to two keys at a time | 2 | 2 |
| Individual lookups | 3 | 3 |

Counts excluded catalog checks, transaction commands and driver preparation. They give no network packet count or latency estimate.

### P1 related write evidence

[Staffing](../../poc/0/staffing/README.md) chose which tickets consume an agent's capacity. [Two processes](../../poc/0/relational/tests/capacity_process.rs) each saw a free slot and submitted different tickets. On SQLite and PostgreSQL, a fresh process found one assignment. [Independent hosts](../../poc/0/relational/tests/capacity.rs) also raced an assignment against a reduction to zero. A competing assignment hidden from the caller still counted.

[Adoption](../../poc/0/relational/tests/adopt.rs) found two missing owners and two groups over capacity. Repairing the missing references alone left two violations. After repair the host could install both requirements together. These experiments covered one upper bound, optional references and a single-column parent key. The [transaction review](delivery.md#m04c-evidence) revisits the final state of related changes.

### P1 durable transition evidence

[Two reactions](../../poc/0/relational/tests/reactions.rs) used the same pending condition. The [process experiment](../../poc/0/relational/tests/reaction_process.rs) forced an error after a real work insert. Both the ticket and request rolled back. In a separate race, a third reader found one assignment and its notification. No live subscription participated.

This experiment asked for durable work on a specific transition. The contributor chooses which changes count, how to identify its work and what to do after interruption. It established no general retry, freshness or delivery rule for jobs.

### P1a · An outside rule on a real save

The completion author chose to require a title on a completed Todo. A direct save and a generic helper exercised the same rule. A second application could omit the contribution on fresh storage. On existing storage the operator also has to account for the rules already installed there.

### P1b · Swap SQLite and PostgreSQL

The [relational family](../../families/kor-data-relational/README.md) supplies shared mapping and execution. The [SQLite](../../adapters/kor-data-sqlite/README.md) and [PostgreSQL](../../adapters/kor-data-postgres/README.md) adapters handle native operations. One useful measure of the split is how much a second adapter author can inherit without learning the application's vocabulary.

#### Shared cases and independent evidence

Compare complete records, projected answers, restricted lookups and declared constraints with known inputs on each provider. Check the native catalog and the result after reopening. An engine comparison alone misses errors in a shared mapping. A difference in supported operations deserves an explicit explanation at the operation that needs one.

#### Switching with existing records

Choosing the provider for a new operation leaves prior records where they are. A transfer additionally needs a source inventory, an intended destination, authority to retire writers and a way to recover an interruption. The following experiment chose offline transfer.

### P1 offline handoff evidence

A [round trip](../../poc/0/relational/tests/handoff.rs) moved SQLite data to PostgreSQL and back to a fresh SQLite file after further edits. Independent expectations covered ordered rows, Unicode text, absent and empty values, binary fields, uniqueness, relationships and pending notifications. [In-flight writes](../../poc/0/relational/tests/drain.rs) completed before the transfer took their final values. The old writers then lost access.

An [interruption after the first insert](../../poc/0/relational/tests/interrupt.rs) and a corrupted title with matching row counts both left the destination inactive and empty. The source remained readable. Retrying against the reserved destination succeeded. A missing work table stopped the attempt before retirement. These observations do not cover online migration, external writers, loss of the reserved store or transfer of separately owned blobs.

### P1c dependencies

A [shared application](../../poc/0/records/src/lib.rs) supplied expectations to several hosts. [Data](../../pillars/kor-data/src/provider/managed.rs) combined the applicable restrictions with the question. Each family chose how to represent the result. An independent document provider needed no SQL dependency to participate.

### P1c · A second family challenges Data

Compare the same application request on a real collection with the SQL case. Identify which differences belong to the document representation, which belong to the native provider and which assumptions leaked from the first family.

### P1c document evidence

An earlier MongoDB 9.0 run used one authenticated replica set member. A compound unique index enforced the host's address rule. The [native command and reply](../../poc/0/document/tests/native.rs) showed the applicable filters before sorting and limiting. Only the permitted title returned. A denied attachment projection sent no aggregation command.

The [embedded case](../../poc/0/document/tests/embedded.rs) distinguished an absent draft, a draft with an empty note and a draft with a null note. The validator rejected a present draft missing its summary. [Catalog checks](../../poc/0/document/tests/catalog.rs) exercised a missing index and disabled validation.

The [current document tests](delivery.md#review-before-m04) still include assumptions incompatible with current-scope saves and the MongoDB writer. The earlier run gives no present pass claim for those cases or for a transaction involving multiple records.

## P2 · Persist one field two ways

The [document](../../poc/0/placement/src/lib.rs) contains a title and a `Blob`. A host may keep the bytes inline or choose a file library. The document author can query the title in either case.

### P2 copy evidence

[Storage](../../pillars/kor-storage/README.md) offers a streaming copy. The [file adapter](../../adapters/kor-storage-file/README.md) can supply a native copy. The [same caller](../../poc/0/storage/README.md) ran with both feature selections on Rust 1.89 and stable. The native path opened zero streams through the provider. Removing it cost one open per attempt and preserved the bytes, length and collision behavior. The caller could separately require a local copy.

### P2 placement evidence

[Four successive processes](../../poc/0/placement/tests/placement.rs) created, renamed, changed and reopened a document on each SQL engine. The title projection, metadata read and title edit transferred no payload. Explicitly opening the contents transferred one payload. The inline build could omit the Storage library.

Storage gives immutable bytes an identity. The [collision experiment](../../poc/0/placement/tests/versions.rs) tried different bytes of equal length under the same storage ID. Preserving the original bytes protects existing references. This property of immutable objects imposes no conflict policy on the containing document.

## P3 · Interrupt a save across two stores

In the external placement experiment, publication of bytes and commitment of the owning reference involve two stores. The owner needs to know which references survived before reclaiming unused content. A provider's local transaction alone cannot establish that fact across both stores.

### P3 recovery evidence

The [interruption exercise](../../poc/0/placement/README.md) used real processes, file-backed SQLite and PostgreSQL 17.

| Intervention | Earlier observation on both engines |
| --- | --- |
| Exit after an inline payload insert | The original row and payload survived together. |
| Exit after external publication and before the owner update | The original opened. The first cleanup removed one orphan. The second found zero. |
| Lose the reply after commit | The caller saw an unknown outcome. A fresh host could reopen committed bytes. |
| Remove one of two references | The other reference still opened. Removing the last owner allowed cleanup. |
| Pause a writer or hold a reader in another process | Exclusive cleanup refused. Unrelated files survived. |
| Stop a move around the layout change | The authoritative layout reopened complete contents. Repeating cleanup removed nothing further. |

Pausing only after the database lock masked a missing guard on SQLite. Moving the pause to the gap between publication and the database transaction exposed the failure. In one Windows run on Rust 1.89, time between replies to `BEGIN` and `COMMIT` for the switch to files was 4.65 ms on SQLite and 8.73 ms on PostgreSQL. The reverse took 4.64 ms and 8.94 ms. These observations include driver overhead and give no exact measure of lock occupancy.

### P3 content integrity

[Two file faults](../../poc/0/placement/tests/integrity.rs) exposed equal-length replacement and reuse of an identifier after removal. The experiment stored a checksum with the reference and checked it during reads and relocation. Changed bytes then failed to open or move on both SQL engines. Restoring the original bytes allowed both operations. Recovering lost content still depends on an independent copy.

## P4 · Save an image as a field, an asset or a reference

Media gives a separately saved image a media ID. A new image gets a new media ID. Storage identifies its immutable bytes independently. An application that reuses the same image can keep its reference. Renaming an existing work and creating a different image express different intentions.

### P4 ownership evidence

The [three-process application](../../poc/0/assets/README.md) tried three choices. A handbill owned a picture as a field. A saved picture created a catalog work. An exhibition selected an existing work by ID. Two works with identical PNGs could have different titles and identities. [Media's current source](../../pillars/kor-media/src/library.rs) represents a field with `Picture` and creates a new `Artwork` on a picture save using `insert`.

A [restricted reader](../../poc/0/assets/tests/pictures.rs) could query dimensions and read titles while access to the complete work was withheld. Title edits and label reads selected zero payloads. Opening three pictures to inspect both encoded bytes and pixels selected six. These checks concerned the tested paths. The current source does not establish that every possible way to replace an image respects separate media identity.

## P5 · Give authors control over destination

A caller wants to keep one original in a named gallery and let the campaign choose where the rest go. Which choice remains when the campaign author, the host and the caller each have a preference?

### P5 destination evidence

In the [destination trial](../../poc/0/assets/tests/destinations.rs), an explicit `save_to` won over the nearest scoped choice. Changing the default after restart left earlier content readable. Cancelling the scope left a sibling and another host alone. A shared scope gave two saves a common setting. Only a transaction asks for atomicity.

An early build without Storage refused an unknown gallery and then silently persisted the returned proposal inline. The [inline caller](../../poc/0/assets/tests/pictures.rs) caught the lost choice. [P7.2](#p72-results) adds another contributor's preference.

## P6 · Let another author use the intermediate result

A caller can lend one decoded image to a thumbnail function and an analysis function. A preview author can then choose which result to store. A gallery author can use the same pixels to rank a search.

### P6a one decode

The [recipe](../../poc/0/assets/examples/recipe.rs) used supplied bytes, an image reopened from SQLite and an image reopened from a file library. The [measurements](../../poc/0/assets/recipe.md) found one decode per case. The two reopened cases each had one managed open. The supplied case had none. Debug process working sets peaked between 21.3 and 26.1 MiB. The measurements counted explicit buffer conversions and omitted internal codec and driver allocations.

### P6b current work and live answers

The [attachment author](../../poc/0/attachments/README.md) supplied a condition. The [preview contributor](../../poc/0/previews/src/lib.rs) chooses to request work while it matches and compare the source bytes' identifier before publication. That check belongs to this contributor's particular promise about which image the preview depicts. A general save, queued job or preview has no automatic age test.

In the earlier process trial, interrupting a render left work pending. A separate process inspected the published pixels. That observation leaves open what a different application would do about duplicate computation or an irreversible external effect.

A [live queue](../../poc/0/live/README.md) separately consumed the same condition. The trials included a commit during the initial read, a late listener, revocation during a read and final release. On PostgreSQL, a slow connection initially looked like a new read. Pausing inside the actual session identified the admitted read.

### P6b membership without extra derives

A caller interested in entry or departure could receive a borrowed attachment without adding `Clone` and `PartialEq` to the model. The [membership tests](../../core/kor/tests/membership.rs) changed the order, edited a matching value and revoked access during projection. The [watch review](foundation.md#watch-acceptance-cases) distinguishes that question from a request to compare complete answers.

### Two adapters for one server

The [gallery](../../poc/0/colors/README.md) used PostgreSQL 17 without the vector extension, then added a [pgvector adapter](../../adapters/kor-data-pgvector/README.md). Ordinary record work left the extension absent. The vector space requested its own preparation. Each adapter opened its own connection. Sharing a server did not supply a single transaction owner.

### P6c independent search evidence

The caller computed an eight-bin histogram. A record query supplied eligible IDs. Direct distance measurements returned the same three hits in the same order as the [vector experiment](../../poc/0/colors/tests/gallery/vector.rs). A closer private image stayed out. Results changed only after the application wrote the separate index entry. The experiment used exhaustive search, with possible ties at single precision.

[Vector naming remains unfinished](delivery.md#review-before-m04). The adapter currently builds a relation name itself. A logical name for a vector table or index belongs in the same contributor pipeline as any other table, collection or index. The adapter handles native limits, escaping and execution.

### P6d local inference evidence

The [caption application](../../poc/0/captions/README.md) used two local models and real images drawn from generated instructions. Both originals reopened byte for byte through permitted IDs. A truncated answer, an unavailable model and a wrong dimension failed separately. A well-formed but unintended color also caused a missed search. The application changed its drawing vocabulary without editing the [AI roles](../../pillars/kor-ai/README.md) or [connector](../../adapters/kor-ai-ollama/README.md).

## P7 · Give the public surface to outsiders

### P7 observations from the working tree

| Independent author | What the next author can use |
| --- | --- |
| [Poster](../../poc/0/poster/README.md) | A layout assembled from a title, picture and lettering. The caller can render it or keep the artwork separately. |
| [Marketing](../../poc/0/marketing/src/lib.rs) | A campaign can render first and save an original in a preferred gallery. The caller gets the page, poster and catalog work. |
| [Press](../../poc/0/press/README.md) | An editor's description and an escaped HTML figure can outlive the host. |
| [Sound](../../poc/0/sound/README.md) | Duration and WAV bytes exercise the same value and placement contracts outside Media. |

The [exhibit](../../poc/0/exhibit/src/main.rs) also used an [independent illustrator](../../poc/0/illustrator/src/lib.rs). A useful substitution kept the campaign unchanged when a supplied picture took the place of generated artwork.

### P7.1 Write the first attempt

Ask an author to preview a composition, keep the original or save a finished print. Record which calls they expect to use a model, encode pixels and write a catalog entry. Compare explicit local values, a named async function and a proposed chain. Check which intermediate results remain available after refusal or cancellation.

#### P7.1 results

The [print comparison](../../poc/0/exhibit/tests/printing.rs) observed one brief lookup, render, PNG decode, print encode and save on each path. The supplied input used no model. Generation added an artist call and an original encode. A fresh catalog contained only the prints.

An independent [recording case](../../poc/0/sound/tests/inspection/preview.rs) projected an ID and dropped an unpolled read without a payload selection. Removing the three [print forwarding traits](../../poc/0/exhibit/tests/printing/steps.rs) from a disposable copy left explicit calls and named functions working. The reduced run passed 14 invocations, including PostgreSQL, and caught five deliberate faults. The examples gave no reason to add a scheduler or shared forwarding macro to Core.

### P7.2 Let a preference stay a preference

What should happen when the campaign author prefers one gallery and the caller chooses another?

#### P7.2 results

[Marketing](../../poc/0/marketing/tests/publish.rs) preferred press for campaign originals. In this binding an explicit choice outranked the nearest scoped selection, which outranked the campaign preference. The host default and a sole eligible binding supplied fallbacks. A [recording inspector](../../poc/0/sound/tests/inspection/archive.rs) reused the choice without importing Marketing. A [lost reply](../../poc/0/marketing/tests/publish/acknowledgment.rs) returned an uncertain outcome. A fresh host found the original by ID without another save.

The first shared function repeated the field path three times. An invoice with two blobs exposed how those paths could disagree. [Data's copy operation](../../pillars/kor-data/src/blob.rs) can take the path once. Copying prepares content. The requesting operation decides whether to write a record.

The provider cases ran on Rust 1.89.0 and 1.100.1 with SQLite 3.55.0 and PostgreSQL 17.12. Removing both contributors still left a working document caller. The reduced run passed 14 invocations and caught seven deliberate faults, including giving a contributor priority over its caller.

### P7.3 Let the host satisfy the request

The same picture can serve a shop that prints a proof and a shop that also keeps originals. Which of them needs a writer?

#### P7.3 results

A [plain proof](../../poc/0/studio/tests/hosts.rs) needed only the picture. A [later choice](../../poc/0/studio/tests/hosts/choice.rs) to save the original required a writer. [Two concurrent hosts](../../poc/0/studio/tests/hosts/catalog.rs) ran the same campaign and each kept its own original. A [missing or read-only store](../../poc/0/relational/tests/writer.rs) mattered at the write. An [operator](../../poc/0/marketing/tests/approval.rs) could separately ask to check a catalog before admitting work.

The host could remove a separate declaration predicting that an ordinary method might save. A method asks for the capability when it uses it. A fixed dependency still belongs to the contributor that needs it.

#### What P7 hands to the four stars

Take one request through [scope and destination selection](delivery.md#composition-in-m03), the Data operation and any [published interface](delivery.md#the-entitycontroller-test). Ask what the caller requested, which independent author can replace a choice and what an audience is authorized to receive. Leave public entry points absent in a local application.

## P8 · Remove the examples and account for the machinery

A useful test of the public surface is whether independent callers can still save a Todo, place a document and resize an image after removing the campaigns and galleries.

### P8 architectural review

Removing four test-only forwarding traits left the print, preview and retry comparisons intact. One redundant Sound table construction and a private Data registration also proved unnecessary. [The reduced workspace](../../scripts/check_prototype.py) retains independent consumers. The [verification record](../study/p8-author-cost.md#verification-record) documents the earlier measurements.

Two failures changed the design. A [second rules factory](../../poc/0/records/tests/rules.rs) could pass startup and make a later constructor ambiguous when Data scanned private registrations. Requiring one assembled result restored the ordinary composition check. Separately, a [PostgreSQL-only placement build](../../poc/0/placement/Cargo.toml) pulled in SQLite through a test helper. Explicit driver selection let the consumer remove it.

The application still chooses which field belongs in an external library and where that library lives. A useful next review would count every import, repeated declaration and private assumption that a new consumer needs to make those choices.

## Recheck the prototype under the ninth law

[Open decisions and inherited composition](../architecture/open-decisions.md) apply recursively. Choose a useful default in a contributor. Let a nested framework inherit it and offer its own fallback to a third author. Make one explicit choice at the call. Trace it through a second implementation, then remove the contributor and inspect the resulting dependencies, effects and existing data.

### Repeat the first save

Start with one configured store and an ordinary value. Exercise a second destination through an explicit partition. A save under the same ID upserts there and leaves the first location alone. Choose insertion if the destination must be empty. For atomicity ask for a transaction. A temporary scope only selects the environment.

Separately add [Tenancy](../architecture/tenancy.md) through a solution's control plane. Compare concurrent sessions without editing the application, its dependencies or its domain. Remove the contributor and return to a fresh standalone installation. Check separately what access to previously allocated data still requires.

## What to bring to the closing review

Bring the caller's first attempt, observed effects, provider details, costs, independent counterexamples and unresolved questions. Show what a new author can now build, which behavior they can substitute and what disappears when they leave it out. Apply the [recurring review](delivery.md#recurring-architectural-review) before treating any surviving mechanism as necessary.
