# Working on KoR

Read the [application story](README.md) and the [six founding laws](VISION.md#six-founding-laws). Use the [documentation index](docs/README.md) to find the work that bears on your change. The [Revision 8 ledger](docs/architecture/decisions.md#6-revision-8-decision-ledger) and [developer sovereignty amendment](docs/architecture/developer-sovereignty.md) record adopted decisions. The [findings](docs/study/2026-12-29-preliminary/kor-revision-8-findings.md) explain the evidence and open questions.

KoR has no Cargo workspace yet. Run `python -B scripts/check_docs.py` for documentation changes. See [Contributing](CONTRIBUTING.md) for future Rust checks and [Security](SECURITY.md) for private reporting.

## Start with the author

Write the call you want the application developer to make and the outcome they expect. Give a contributor the same consideration. Can another crate consume the result, supply a different input and offer the combination through its own API? Try an ordinary function or type first. Check whether Rust, LinqR or an existing contributor can already do the work.

When proposing shared machinery, name a failure that comes back if you remove it. Put the responsibility with the smallest component that has the facts to address it. Show the default and an explicit application choice side by side. A convention fills a gap. It can't displace a choice the author already made.

## Where work belongs

The [workspace plan](docs/plans/delivery.md#2-cargo-workspace-topology) describes future directories. Keep their responsibilities separate as code arrives.

| Area | Responsibility |
| --- | --- |
| `core/` | Domain declarations, identity and provenance contracts, LinqR bindings, execution scope, module composition and the optional facade. |
| `pillars/` | Data owns managed persistence and invariants. Jobs, streams, Web, MCP, AI, cutover and analytics own their respective operations. |
| `adapters/` | Implement the contract for a store, model or transport. Report what the provider can honor. General query mechanics useful outside KoR belong in [LinqR](https://github.com/sylin-org/LinqR). |
| `contributors/` | Compose capabilities through public APIs. Examples include tenancy, classification, storage, authentication, identity, caching and optional Koi integration. |
| `testing/`, `cli/`, `samples/` | Check conformance, simulate failures, explain decisions and exercise complete applications. |

KoR consumes LinqR. Optional integrations use the public interfaces of [Koi](https://github.com/sylin-org/koi) and [S²](https://github.com/sylin-org/s2). Keep consumer names out of the lower layers, following `STACK-0001`. Every KoR application must be able to run without Koi or S². Discovering a provider leaves activation and authorization with the application.

## Rust boundaries

1. Forbid unsafe code in every KoR crate with `unsafe_code = "forbid"` and `#![forbid(unsafe_code)]`. Avoid global mutable macro state and linker-section registration through `inventory` or `linkme`. Assemble domains explicitly with `app.with(domain)`. Resolve cross-crate relationships through generated traits on `ProxyOf<Parent>`.
2. Keep domain code about business roles and decisions. KoR must never require a list of mechanical derives, explicit `&Cx` plumbing, connection handles, isolation flags or physical names for an ordinary domain operation. Authors may supply their own constructors and collaborators.
3. Keep the pure domain build portable to `wasm32-unknown-unknown`. With defaults disabled, `kor` depends only on `kor-core`, `kor-macros` and `linqr`. Keep runtimes, web frameworks, database drivers and C libraries out of `kor-core`. Use the `linqr-store` boundary with `PhysicalTemplate`, `&[Scalar]` and `&[String]` so driver types stay out of domain code.
4. Check fixed requirements at `app.build()` and dynamic requirements before effects. Refuse an unsupported operation with a typed error and remedy. Never silently filter results on the client or weaken a transaction. Verify index advice against the scoped query and actual provider plan. Advice never authorizes schema changes.

## Data and application contracts

Use the [acceptance cases](docs/plans/delivery.md#m0-acceptance-cases) to check these requirements. Keep the business rule in one place across direct saves, commands, APIs, jobs and reactions.

- Generate a transparent nominal UUIDv7 key such as `AgentId` by default. Use `kor::new!` only for a fresh conventional ID. Reject `id` and `..base` in the helper. Ordinary literals accept supplied identities and business keys. Honor an explicit `#[key]` type verbatim. With `Id<T> = <T as HasKey>::Key`, retain the target from `Id<Agent>` without a second declaration.
- Register modules independently of HTTP and MCP exposure. Keep rule methods inherent on the row and proxy. Bind the concrete `Policy<T>` and every registered contribution. Generic `T::policy()` could silently select an empty policy on LinqR 0.4.0. Recheck the upstream behavior against the revision in use.
- Maintain one domain model. Distinguish what persists, what LinqR can query and what a caller may see. Generate private mappings only when needed. A defaulted `#[linqr(skip)]` field must never erase persisted data, including optional values.
- A complete authorized read returns `Tracked<T>` with identity, value and stamp from one snapshot. Projections return plain values. Reject managed `.distinct()` over whole entities at compile time. Start with LinqR's native `Answer` implementations for `()` and `Reporting<M>` plus `Dispatch`. The Rust 1.89 probe used synthetic rows. Verify storage integration before assuming it works. The probe needed no blanket `AsyncFamily` extension.
- A detached save creates. Preserve the proposal on conflict. Explicit detached `.upsert()` permits intentional replacement of a live row. Tombstones require authorized restore. A tracked save checks identity, route, scope and the full observed revision. Keep provisional stamps inside the transaction. Never reuse a revision for the same identity, even after deletion and recreation.
- Check enforced references against live parents in the declared scope. Restrict deletion by default while live children refer to a parent. Apply the declared lifecycle and concurrency protocol to every writer, including restore and parent deletion. Check current versioned store contracts in each transaction or under a migration barrier. Refuse writes when required contracts are missing or incompatible.
- Evaluate invariants over the business scope, including relevant rows the caller can't read. Serialize parent contention with `BEGIN IMMEDIATE` on managed SQLite, or parent locking, a guarded revision update or `SERIALIZABLE` SSI on PostgreSQL. Compare each active owner before and after the change. Resolved and deleted tickets have no active owner. Apply `Entered` under target-parent serialization on assignment, reassignment, reopen and restore, even when the owner field is unchanged.
- Keep `fn approve` directly callable and use its sibling module for managed execution without tuple dispatch. Offer `approve::preview` and `approve::submit` only when selected and supported.
- Reconcile the original persisted state with the final proposal. Write durable `#[on_enter]` and `#[on_exit]` Outbox entries before commit. Changes that cancel out generate no jobs or live events. Preserve each explicit `events().raise(...)` occurrence. LinqR's `Delta::matching` sees only queryable fields. Other changes still advance the revision. Reactions check the full observation by default. Any narrower check needs evidence against LinqR and the fifth law.
- After commit, apply `selection.change` to the permitted projection. Keep unchanged answers silent. Recheck authority before every refresh read and delivery. Stop on total revocation without synthetic exits. Keep revisions out of limited views. For an inaccessible row return `Conflict::Unavailable` without a revision or diff.
- `#[protected]` on a `String` is a hint for delivery. Conventional REST output masks the field without read access. When the application supplies the output, use that value for the field and audience, even if it equals the original. Keep other defaults. Require no exemption attribute, second mask or policy engine. Preserve ordinary Rust values. [ADR-003 is deprecated](docs/architecture/developer-sovereignty.md#adr-003-is-deprecated).

## Working rules

- Keep design notes, review briefs and evidence under `docs/study/` in this repository. Follow the [documentation layout](CONTRIBUTING.md#propose-a-change) for guides, plans and adopted decisions. Link new work from its index.
- Keep probes, scratch crates, logs and data in a fresh subdirectory of `target/` or `.tmp/`. Clean up your own run, including failed attempts. Run Python with `python -B`.
- Distinguish specifications from compiled experiments, verified behavior and releases. Each new operator, scope rule or adapter requires a conformance case that fails when you deliberately break the guarantee.
- Treat diagnostics as public API. For inspectable rules and commands, `kor explain` must report sources, scopes, predicates, reverse triggers, registered consumers and active guarantees. Identify opaque work and unknowns explicitly.
- Use direct prose. Keep plans in the roadmap. Avoid filler, marketing adjectives, decorative bolding and em dashes.
- Do not publish crates, alter licensing or tag releases without maintainer instruction.
