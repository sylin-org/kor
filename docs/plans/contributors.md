# Contributor epic

[KOR-ADR-019](../architecture/contribution.md) · [Delivery plan](delivery.md) · [Recurring review](delivery.md#recurring-architectural-review)

**Implemented and exercised from checkpoint `fb88c8d`.** The reusable contract is small. Offer an ordinary typed declaration, assemble the visible declarations once, then read changing facts when the operation runs. The recipient owns the rules. An application author can still write `todo.save().await?` or call `thumbnail` directly.

| Author | What to supply | Where the decision is made |
|---|---|---|
| Solution integration | `DATABASE.from(…)` and `prefix(Allocation::prefix)` | The solution checks the assignment at sign-in and supplies ordinary configuration for that session. |
| Outside family | A base name, separator and native constraints | The family uses the ordered parts and reports the physical identifier. |
| Codec author | `Encoder { format, encode }` | Media selects one eligible encoder. |
| Display integration | `limit(Display::preview_size)` | Media reads the current display and intersects the applicable ceilings. |
| Messaging | A preview request requiring PNG and at most 512 pixels | Only the attachment operation makes that request. |

**Next work** · [KOR-ADR-020](../architecture/operations.md) and the [scoped operation mandates](operations.md) take these results into layered materialization and independent read and write scopes. The evidence below covers the first epic only.

## 1. Carry the selected assembly into an operation

**One Core addition for authors.** [`AppBuilder::context_from::<T>()`](../../core/kor/src/compose/plan.rs) explicitly asks for the selected assembly as a root fact. A private slot could remember a collector's own result. The [counterexample](../study/2027-01-01-architecture-review/bridge.md) showed that it could disagree with the bound consumer when the host selected another assembly. The graph already knows that selection.

- [Selection](../../core/kor/tests/assembly.rs) chooses west in either declaration order. The installation callback, bound input and executing scope share one allocation. Duplicate requests are harmless. Local, ambiguous, missing, deferred and runtime-only offers cannot satisfy the request. A competing explicit root fact fails. LinqR can query `Capability.context`.
- [Scopes](../../core/kor/tests/scope.rs) keep their snapshots. Nested facts shadow a scoped value without changing the binding. Cancellation restores the caller. [Embedding and discovery](../../core/kor/tests/launch/tests/discovery.rs) exercise the same handoff.
- Data replaced the handoffs for [rules](../../pillars/kor-data/src/lib.rs), [mapping](../../pillars/kor-data/src/container.rs), [retention](../../pillars/kor-data/src/retention.rs), [named stores](../../pillars/kor-data/src/route.rs) and the [configured inventory](../../pillars/kor-data/src/databases.rs). The private registration identity distinguishes an unbuilt model from an unmanaged one and rejects another host's empty rules. [Failure tests](../../poc/0/records/tests/rules.rs) include a rejected build. The remaining Data locks for successful provisioning and stored blob readers serve resource lifetimes.
- Every assembly now holds an `Arc`. Without `watch`, that replaces a box, adds reference counts and can allocate even for a zero-sized result. With `watch`, storage was already shared. Each selected fact adds a shared handle at the root. Runtime providers retain their existing storage. No extra Core dependency, generic contributor type, priority system or scope cache was introduced.

## 2. Resolve names through independent contributions

The [outside crate](../../poc/0/allocation/README.md) depends on Core and Data. It resolves each setting through tenant, tier and solution, verifies the resulting assignment and offers two readers. A shared assignment contributes a stable owner-issued handle. A dedicated assignment contributes only a destination. Without a session the host keeps its ordinary settings. Invalid sign-in ends before product work. Branch remains an application query filter.

With the model name `data.schedule.todo` and partition `cold_storage`, the real [SQLite](../../poc/0/databases/tests/resources.rs) and [MongoDB](../../poc/0/document/tests/resources.rs) hosts observed these identifiers.

| Assignment | SQLite | MongoDB |
|---|---|---|
| Company A, shared | `a1_todo_cold_storage` | `a1#data.schedule.todo#cold_storage` |
| Company C, dedicated | `todo_cold_storage` | `data.schedule.todo#cold_storage` |
| Integration removed, shared location | `todo_cold_storage` | `data.schedule.todo#cold_storage` |

Both hosts prepared, verified, saved and read the same key in different allocations. Native inspection checked stored values and indexes. A retired destination failed even with a live default containing that key. [Named and configured routing](../../poc/0/databases/tests/source.rs) checks explicit requests and owner operations. A fixed binding still owns its routing.

An independent SQLite index inspector uses only `kor_data::resource::<Todo>()?` and an owner's store inventory. It looks up the actual table in `sqlite_schema` without rebuilding its name. The resource carries no connection string. Its name, path and contributed values can identify customers. Withhold them from logs unless the owner explicitly permits disclosure.

[Name tests](../../poc/0/databases/tests/particles.rs) reverse registration order, reject two contributions to the same position, hide a local offer, exercise another family separator and check ambiguous names, nested paths, case folding and short-name collisions. The [Data guide](../../pillars/kor-data/README.md#contribute-a-destination-or-a-name) describes tagged fallback, fixed overrides and the relational family's length check.

## 3. Compose previews outside Data

[Media](../../pillars/kor-media/src/previews.rs) assembles visible encoders and limits, then uses `provide` to supply `&Previews`. It needs no root fact. A [separate author](../../poc/0/previews/tests/composition.rs) supplies real WebP, queries the catalog with LinqR and requests PNG for a message. The menu reads no display. The attachment reports its encoder ID, the display's 640-pixel ceiling and the requested 512. A smaller 256 request stays 256. A WebP export in the same scope uses 640. Tests decode the bytes.

[Failure and removal cases](../../pillars/kor-media/tests/previews.rs) cover missing facts, duplicate encoders, conflicting requirements and ambiguous defaults. Removing Messaging leaves ordinary previews alone. Without the display integration there are no display reads. Without `previews`, direct pixel processing requires no host. The feature adds Core and LinqR and requires neither Data nor any one codec.

## 4. Explain, measure and subtract

A graph lists installed offers. A decision identifies the contributors used in this operation. Join their IDs to this host's inventory. Two different contributors can yield the same physical name. The [explanation test](../../poc/0/databases/tests/particles.rs) checks that each operation credits the contributor that supplied the prefix. Without that contributor the same call reaches the ordinary collection. The [layout probe](../../scripts/layout.rs) measures reads and renders separately. Media reads each ceiling afresh, including after leaving a nested display scope.

| Local release observation, 100,000 decisions | Time | Counted reads |
|---|---:|---:|
| Warm Data resource, no prefix | 50.1 ms | 0 prefix reads |
| Warm Data resource, one prefix | 73.3 ms | 100,000 prefix reads |
| Media, two encoders and one display | 11.1 ms | 100,000 display reads |

These are single runs without a latency threshold. Data checked handle identity and created no file. Media excluded binding, resizing and encoding. The timings do not establish a case for additional memoization.

After removing the examples, Data retains four public naming and inspection types (`ResourcePart`, `Position`, `NamePart`, `Resource`). Media's optional module retains two declaration types, a renderer, a request, three result or description types and an error. Core still accepts any author's own types. [Subtraction](../../scripts/check_subtraction.py) also exercises a standalone renderer and reduced Core builds. An explicit Core build keeps LinqR as its only normal dependency outside the standard library.

### Limits and next decisions

- The sample starts with a verified owner assignment and configured stores. The full [unchanged application and control plane](../architecture/tenancy.md#the-acceptance-test-is-an-unchanged-application) remain a separate milestone.
- A configured instance retains bindings and collision claims for encountered names, including inspection. There is no eviction while that inventory entry lives. Check cardinality before using unbounded coordinates. Independent aliases, processes and prior deployments need their own ownership check. Removing a contribution never migrates rows.
- A schema note gives the portable model name. The [vector family](../../families/kor-data-vector/src/lib.rs) names the physical index from a resolved resource. Fixed spaces reject dynamic placement. The [search contributor](../../poc/0/search/README.md) uses Data’s effective resource.
- The reusable opportunity is preflight. The same visible descriptions can populate an encoder menu, explain a choice or inspect a real resource. Keep demand, authorization and current eligibility separate. Hidden reads inside a Rust function do not become graph edges.

### Reproduce the focused checks

Run from the repository root with the [verification environment](../../CONTRIBUTING.md#rust-checks). The MongoDB helper needs Docker. Timings are opt-in.

| Rust 1.100.1, LinqR 0.4.2 | Passed | Ignored in the regular run |
|---|---:|---|
| Root workspace, no default features | 253 | 17 documentation examples |
| Root workspace, all features | 364 | 17 documentation examples |
| Six consumer packages below, including real SQLite | 102 | 2 timing probes run separately |
| Document host, disposable MongoDB 9.0 | 21 | 0 |

The checkpoint included tests for earlier write and layout conventions. The affected checks now exercise replacement on save, duplicate refusal on explicit insert and the actual native schema. These changes do not settle the other [write and mapping questions](delivery.md#review-before-m04).

```sh
cargo test --locked --workspace --no-default-features
cargo test --locked --workspace --all-features
cargo test --locked --manifest-path poc/0/Cargo.toml -p p1-allocation -p p1-records -p p1-databases -p p1-partitions -p p1-relational -p p6-previews
python -B scripts/check_mongodb.py cargo test --locked --manifest-path poc/0/Cargo.toml -p p1-document
cargo test --locked --release --manifest-path poc/0/Cargo.toml -p p1-databases --test particles -- --ignored --nocapture
cargo test --locked --release --manifest-path poc/0/Cargo.toml -p p6-previews --test composition -- --ignored --nocapture
python -B scripts/check_subtraction.py
python -B scripts/check_docs.py
```

On Rust 1.89.0, 29 focused tests passed across Core assembly and scope, SQLite resources, particles and sources, Media without its default features, and the outside preview consumer. Core also built for `wasm32-unknown-unknown` without defaults and with `watch` on Rust 1.100.1. Deliberately selecting the wrong assembly and taking the largest preview ceiling in disposable copies each broke the corresponding test. This evidence covers the paths above. Earlier milestones retain their own verification gaps.
