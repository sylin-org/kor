# Public surface at the pause

[Findings](README.md) · [How to read the evidence](readings.md) · [Workspace](../../../Cargo.toml)

**Interview evidence only.** This is an inventory of a past build. Names and member lists in the tables describe the build readers saw. Some have since changed or disappeared. Links to source locate related declarations in this checkout. Use [the active Data guide](../../../pillars/kor-data/README.md) and [responsibility boundaries](../../architecture/ownership.md) for current semantics.

The audit used `cargo +nightly doc -Zunstable-options --output-format json --all-features --workspace --no-deps --lib --frozen` on the working tree based on `2cbbd8b`. All 15 libraries produced JSON. The snapshot includes work in progress. Its counts describe discoverability in this build, without implying that every feature is needed or that every combination was tested.

Following public modules and re-exports yielded **270 distinct qualified names** within crates, **529 associated items** and **367 named fields or variants**. The table counts a name once per path within each crate. A trait and a derive re-exported together under `Queryable` share one row. An alias points back to the first declaration encountered. Associated items include public inherent methods, trait members and generated constants. Fields count named struct fields, and cases count enum variants once regardless of payload.

This index records the API on 31 December 2026. The counts and names remain as reviewed. Links to surviving APIs lead to the current checkout. Entries for [retired APIs](#what-changed-after-the-review) explain the original behavior and how to inspect its source. The letters identify related [reading sessions](readings.md), including callers of a crate. Readers saw examples and selected signature lists. They did not rate every symbol. A struct row can collect methods from several files.

| Library | Names | Associated | Fields or cases | Reads |
| --- | ---: | ---: | ---: | --- |
| [kor](../../../core/kor/Cargo.toml) | 102 | 264 | 194 | A B C I M |
| [kor-macros](../../../core/kor-macros/Cargo.toml) | 4 | 0 | 0 | A D M |
| [kor-data](../../../pillars/kor-data/Cargo.toml) | 88 | 130 | 90 | A C D E F G K O |
| [kor-data-relational](../../../families/kor-data-relational/Cargo.toml) | 15 | 49 | 28 | E F G N |
| [kor-data-sqlite](../../../adapters/kor-data-sqlite/Cargo.toml) | 2 | 0 | 0 | A E K N |
| [kor-data-postgres](../../../adapters/kor-data-postgres/Cargo.toml) | 2 | 0 | 0 | E F N |
| [kor-data-document](../../../families/kor-data-document/Cargo.toml) | 9 | 16 | 27 | E F N |
| [kor-data-mongodb](../../../adapters/kor-data-mongodb/Cargo.toml) | 4 | 0 | 0 | E F N |
| [kor-storage](../../../pillars/kor-storage/Cargo.toml) | 6 | 19 | 1 | G N |
| [kor-storage-file](../../../adapters/kor-storage-file/Cargo.toml) | 2 | 1 | 0 | G |
| [kor-media](../../../pillars/kor-media/Cargo.toml) | 22 | 37 | 18 | G H L |
| [kor-ai](../../../pillars/kor-ai/Cargo.toml) | 4 | 4 | 5 | H N |
| [kor-ai-ollama](../../../adapters/kor-ai-ollama/Cargo.toml) | 2 | 2 | 0 | H |
| [kor-data-vector](../../../families/kor-data-vector/Cargo.toml) | 6 | 7 | 4 | H N |
| [kor-data-pgvector](../../../adapters/kor-data-pgvector/Cargo.toml) | 2 | 0 | 0 | H |
| Total | 270 | 529 | 367 | |

## What changed after the review

### Per-model scope keys

The example asked a host to enroll models in an infrastructure mechanism before inspecting branch information. That mechanism has been retired. Reader reactions are recorded in the [interview notes](mismatches.md#modules-and-contributors).

Core now [carries the environment](../../../core/kor/README.md#run-work-in-context). [Business filters and storage isolation](../../architecture/scope-and-destinations.md#retire-the-per-model-key-mechanism) have separate owners. See [the current Data mapping](../../../pillars/kor-data/README.md#use-the-subjects-scope).

### Writer declarations

In the reviewed Data API, `writes::<T>(operation)` required a writable binding when the module participated. `requires_writer::<T>(choice)` applied the check to a selected alternative. Neither invoked the operation or checked connectivity. Inspect the declarations with `git show 2cbbd8b:pillars/kor-data/src/lib.rs` and the host example with `git show 2cbbd8b:poc/0/studio/README.md`.

The [current Studio](../../../poc/0/studio/README.md) calls Marketing directly. [Data checks the save](../../../pillars/kor-data/README.md#resolve-a-save-when-it-runs). The host chooses whether to check the catalog before taking work.

### Grouped writes

The [two calls shown to readers](mismatches.md#records-and-indivisible-changes) took different shapes for creates and edits. They could check transaction ownership up front. That distinction made it hard for readers to guess how to combine an edit and a new record in one commit.

Inspect the earlier edit path with `git show 2cbbd8b:pillars/kor-data/src/record/together.rs` and the provider contract with `git show 2cbbd8b:pillars/kor-data/src/provider.rs`. The two-value creation helper was work in progress at review time and is absent from that commit.

The [transaction](../../../pillars/kor-data/README.md#save-edits-together) accepts ordinary saves. The [caller retains the draft](../../../poc/0/partitions/tests/drafts.rs). The database rolls back its work on a confirmed rollback. The edited Rust values remain in the caller’s hands. An unknown commit outcome still requires [reconciliation](../../architecture/work-and-outcomes.md#one-way-to-ask-for-one-commit).

## What the counts miss

A Rust type can occur in a signature without being a path a developer can import. For example, the reviewed [`Edit`](#grouped-writes) exposed a bound on `Stage` inside a private module. An application passed an edit without implementing staging. Conversely, the trait defined as `DatabaseProvider` appears under its [exported name `provider::Database`](../../../pillars/kor-data/src/provider.rs#L14). The index follows the public route in both cases.

- Bringing a trait into scope changes what a developer can write. [`Manage`](../../../pillars/kor-data/src/lib.rs) extends the builder. [`Record`](../../../pillars/kor-data/src/record.rs) supplies methods to suitable keyed models. `Tracked` also borrows as the model, so its own `save` can look like the same call. [`FindMany`](../../../pillars/kor-data/src/record/lookup.rs) awaits through `IntoFuture`. [`WatchQuery`](../../../pillars/kor-data/src/watch.rs) extends selected LinqR queries.
- A [table](../../../families/kor-data-relational/src/lib.rs) and a [collection](../../../families/kor-data-document/src/lib.rs) supply Data roles. [Mongo](../../../adapters/kor-data-mongodb/src/lib.rs) supplies the document provider. [Files](../../../adapters/kor-storage-file/src/lib.rs) supplies objects and partitions. [Ollama](../../../adapters/kor-ai-ollama/src/lib.rs) answers and embeds. [PgVector](../../../adapters/kor-data-pgvector/src/lib.rs) supplies a vector index. The index lists the role methods where defined.
- Rustdoc hides compatibility paths such as [`Plan` and `App::new`](../../../core/kor/src/lib.rs#L126-L165), macro plumbing and private implementations. This inventory omits blanket and foreign trait implementations, transitive APIs of re-exported dependencies, tuple positions, and target-specific paths outside this build. Generated model members vary with the consumer. [Domain](../../../poc/0/domain/README.md) and [Media](../../../pillars/kor-media/src/library.rs) are concrete checks on the macro surface.
- The [28 PoC packages](../../../poc/0/Cargo.toml) supply consumer evidence. Their project-specific verbs are kept separate from the framework counts. [Direct Rust comparisons](../../../poc/0/direct/README.md) and future serving APIs are outside the inventory.

## kor

| Public name | Kind | Associated names, fields and variants |
| --- | --- | --- |
| [`Access`](../../../core/kor/src/watch.rs#L71) | struct | `new`, `revoke` |
| [`App`](../../../core/kor/src/compose/plan.rs#L142) | struct | `explain`, `launch`, `shutdown`, `shutdown_until`, `of`, `edges`, `if_removed`, `start`, `run`, `bind`, `select`, `capabilities`, `capabilities_with`, `modules`, `report`, `banner`, `role`, `scope`, `react`, `listener_errors`, `watch`, `refresh_capabilities`, `builder`, `installations`, `structure` |
| [`AppBuilder`](../../../core/kor/src/lib.rs#L144) | struct | `require`, `require_all`, `on_start`, `select`, `defer`, `build`, `build_if`, `bind`, `describe`, `context`, `scope`, `use_scope_keys`, `deployment`, `pin`, `react`, `new`, `with`, `with_all`, `with_named`, `get`, `named`, `values`, `installations`, `structure` |
| [`Binding`](../../../core/kor/src/compose.rs#L150) | struct | `dependencies`, `run` |
| [`Call`](../../../core/kor/src/compose/plan.rs#L244) | struct | `run`, `select`, `bind` |
| [`Capability`](../../../core/kor/src/compose/plan.rs#L319) | struct | `F_ID`, `F_RUST_TYPE`, `F_PATH`, `F_NAME`, `F_BRANCH`, `F_ADDRESS`, `F_VISIBILITY`, `F_VISIBLE_WITHIN`, `F_SETTING_KEY`, `F_SETTING_SOURCE`, `F_SETTING_LINE`, `F_PINNED_AT`, `F_ORIGIN`, `F_SUPPORT`, `F_SELECTION`, `F_SELECTED_AT`, `F_REQUIRED`, `F_STARTUP`, `F_RETAINED`, `F_ALL`, `F_PHASE`, `F_LEASES`, `F_READINESS`, `available`, `unavailable`, `watch` · Fields `id`, `rust_type`, `path`, `name`, `branch`, `address`, `visibility`, `visible_within`, `setting_key`, `setting_source`, `setting_line`, `pinned_at`, `origin`, `support`, `selection`, `selected_at`, `required`, `startup`, `retained`, `all`, `phase`, `leases`, `readiness` |
| [`CompositionError`](../../../core/kor/src/error.rs#L29) | enum | Cases `Assembly`, `Closed`, `NeedsHost`, `NeedsStartup`, `Setting`, `NoViableChoice`, `RequiresAcquisition`, `Requirement`, `InvalidSelection`, `ConflictingSelection`, `Unresolved`, `NotDeferred`, `AlreadySelected`, `MissingDependency`, `AmbiguousDependency`, `DependencyCycle`, `DuplicateName`, `InvalidName`, `MissingType`, `AmbiguousType`, `MissingName`, `WrongType` |
| [`Contribution`](../../../core/kor/src/compose/assembly.rs#L13) | struct | Fields `value`, `id`, `path`, `name`, `origin` |
| [`Demand`](../../../core/kor/src/compose/demand.rs#L82) | enum | Cases `Call`, `Startup` |
| [`Deployment`](../../../core/kor/src/settings.rs#L71) | struct | `from_toml_file`, `from_toml`, `new`, `section` |
| [`Entity`](../../../core/kor/src/lib.rs#L21) | trait | `DECLARED_FIELDS`, `model_policy`, `is_protected`, `declared_paths` |
| [`Events`](../../../core/kor/src/watch/events.rs#L34) | struct | `new`, `bounded`, `watch`, `matching`, `publish` |
| [`Function`](../../../core/kor/src/compose/signature.rs#L98) | trait | `Output` |
| [`Id`](../../../core/kor/src/identity.rs#L7) | type | See declaration |
| [`Installation`](../../../core/kor/src/lib.rs#L279) | struct | `scope`, `path`, `name`, `visibility`, `origin`, `value` |
| [`InvalidScopeKey`](#per-model-scope-keys) | struct | See declaration |
| [`Lease`](../../../core/kor/src/shared.rs#L263) | struct | `release` |
| [`LeaseError`](../../../core/kor/src/shared.rs#L26) | enum | Cases `Open`, `Closed` |
| [`Lifecycle`](../../../core/kor/src/lifecycle.rs#L87) | trait | `installed`, `status`, `evidence`, `shutdown` |
| [`LinqSource`](../../../core/kor/src/lib.rs#L10) | re-export | `linqr::prelude::LinqSource` |
| [`Managed`](../../../core/kor/src/lifecycle.rs#L172) | struct | See declaration |
| [`Module`](../../../core/kor/src/module.rs#L20) | struct | `select`, `require`, `require_all`, `on_start`, `describe`, `package`, `descriptor`, `new`, `with`, `with_all`, `local`, `locals`, `with_named`, `local_named`, `get`, `named`, `context`, `deployment`, `pin`, `react` |
| [`ModuleDescriptor`](../../../core/kor/src/inventory.rs#L6) | struct | `EMPTY` · Fields `name`, `version`, `description`, `authors`, `homepage`, `documentation`, `license` |
| [`Phase`](../../../core/kor/src/lifecycle.rs#L31) | enum | Cases `Idle`, `Opening`, `Open`, `Closing`, `Closed` |
| [`Projection`](../../../core/kor/src/lib.rs#L15) | trait | See declaration |
| [`Provider`](../../../core/kor/src/compose.rs#L30) | struct | See declaration |
| [`Readiness`](../../../core/kor/src/compose/plan.rs#L310) | enum | Cases `Unknown`, `Ready`, `Unavailable` |
| [`Resolved`](../../../core/kor/src/settings.rs#L181) | struct | Fields `key`, `source`, `value` |
| [`ResourceChange`](../../../core/kor/src/lifecycle.rs#L42) | enum | Cases `Initialized`, `Requested`, `Opened`, `Leased`, `Released`, `Retrying`, `Failed`, `Canceled`, `Closing`, `Closed`, `Stopped`, `HealthChanged` |
| [`ResourceEvidence`](../../../core/kor/src/lifecycle.rs#L59) | struct | `F_PHASE`, `F_LEASES`, `F_WAITING`, `F_RETRYING`, `F_LAST_CHANGE` · Fields `phase`, `leases`, `waiting`, `retrying`, `last_change` |
| [`RetryIds`](../../../core/kor/src/identity.rs#L24) | struct | `attempt` |
| [`RunError`](../../../core/kor/src/compose/demand.rs#L91) | enum | Cases `Observation`, `Composition`, `Acquisition` |
| [`Scope`](../../../core/kor/src/scope.rs#L234) | struct | `observed`, `current`, `get`, `path`, `is_closed`, `carry`, `keep`, `enter` |
| [`ScopeError`](../../../core/kor/src/scope.rs#L18) | enum | Cases `Outside`, `Observation`, `Missing`, `Deadline`, `Closed` |
| [`ScopeKey`](#per-model-scope-keys) | struct | `new` |
| [`ScopeKeys`](#per-model-scope-keys) | struct | `collect`, `names`, `current` |
| [`Scoped`](../../../core/kor/src/scope.rs#L437) | struct | `with`, `requiring`, `until` |
| [`Setting`](../../../core/kor/src/settings.rs#L18) | struct | `offer`, `new`, `parse`, `pin`, `resolve` |
| [`SettingError`](../../../core/kor/src/settings.rs#L200) | enum | Cases `Invalid`, `Read`, `Document` |
| [`SettingOffer`](../../../core/kor/src/settings/offer.rs#L15) | struct | See declaration |
| [`SettingSource`](../../../core/kor/src/settings.rs#L171) | enum | Cases `Convention`, `Deployment`, `Application` |
| [`Shared`](../../../core/kor/src/shared.rs#L55) | struct | `new`, `with_shutdown`, `retry_when`, `readiness`, `health_changed`, `lease`, `drain` |
| [`ShutdownTimeout`](../../../core/kor/src/lifecycle.rs#L10) | struct | Fields `in_flight`, `pending_cleanup` |
| [`Source`](../../../core/kor/src/watch/source.rs#L38) | struct | `new`, `connect`, `ordered`, `commit`, `refresh`, `watch`, `matching` |
| [`Status`](../../../core/kor/src/lifecycle.rs#L69) | struct | Fields `phase`, `leases`, `readiness` |
| [`Visibility`](../../../core/kor/src/module.rs#L8) | enum | Cases `Exported`, `Local` |
| [`WatchClock`](../../../core/kor/src/watch/time.rs#L14) | struct | `new`, `elapsed`, `advance_to` |
| [`WatchError`](../../../core/kor/src/watch.rs#L35) | enum | Cases `Closed`, `WrongHost`, `MissingClock`, `ClockRegression`, `Revoked`, `Full`, `Incomplete`, `Capacity`, `Gap`, `Eval`, `Source` |
| [`acquire`](../../../core/kor/src/compose/demand.rs#L63) | function | See declaration |
| [`app`](../../../core/kor/src/lib.rs#L118) | macro | See declaration |
| [`assemble`](../../../core/kor/src/compose/assembly.rs#L55) | function | See declaration |
| [`entity`](../../../core/kor/src/lib.rs#L54) | re-export | `macros::entity` |
| [`explain::Dependency`](../../../core/kor/src/compose.rs#L99) | struct | Fields `consumer`, `input`, `optional`, `selection`, `installation` |
| [`explain::Explained`](../../../core/kor/src/compose/explain.rs#L11) | struct | `F_PROVIDER`, `F_MODULE`, `F_DEPENDENCY`, `F_OWNER`, `F_ACTIVE_INPUTS`, `F_RESOURCE`, `F_OPAQUE` · Fields `provider`, `module`, `dependency`, `owner`, `active_inputs`, `resource`, `opaque` |
| [`explain::Explanation`](../../../core/kor/src/compose/explain.rs#L99) | struct | `providers`, `modules`, `edges`, `why`, `without`, `dependents` · Fields `deferred`, `closed` |
| [`explain::Impact`](../../../core/kor/src/compose/explain.rs#L87) | struct | `F_INPUT`, `F_AFFECTED`, `F_REMAINING`, `F_BLOCKED` · Fields `input`, `affected`, `remaining`, `blocked` |
| [`explain::InstallationInfo`](../../../core/kor/src/inventory.rs#L104) | struct | `F_NAME`, `F_VISIBILITY`, `F_RUST_TYPE`, `F_PATH`, `F_DEPTH` · Fields `name`, `visibility`, `rust_type`, `path`, `depth` |
| [`explain::ModuleInfo`](../../../core/kor/src/inventory.rs#L120) | struct | `F_ID`, `F_PATH`, `F_VISIBILITY`, `F_PARTICIPATION`, `F_BRANCH`, `F_DEPENDENCY`, `F_PACKAGE`, `F_PACKAGE_VERSION`, `F_OVERRIDES`, `F_NAME`, `F_VERSION`, `F_DESCRIPTION`, `F_AUTHORS`, `F_HOMEPAGE`, `F_DOCUMENTATION`, `F_LICENSE` · Fields `id`, `path`, `visibility`, `participation`, `branch`, `dependency`, `package`, `package_version`, `overrides`, `name`, `version`, `description`, `authors`, `homepage`, `documentation`, `license` |
| [`explain::Participation`](../../../core/kor/src/inventory.rs#L96) | enum | Cases `Explicit`, `Dependency`, `Nested` |
| [`explain::Removal`](../../../core/kor/src/compose/questions.rs#L333) | struct | `affected`, `missing`, `viable` |
| [`explain::RequirementInfo`](../../../core/kor/src/compose/questions.rs#L20) | struct | `F_OUTPUT`, `F_CONSUMER`, `F_CONSUMER_PATH`, `F_POSITION`, `F_ORIGIN`, `F_INPUT`, `F_OPTIONAL`, `F_ALL`, `F_CANDIDATES`, `F_RESOLVED`, `F_SELECTION`, `F_PROVIDERS` · Fields `output`, `consumer`, `consumer_path`, `position`, `origin`, `input`, `optional`, `all`, `candidates`, `resolved`, `selection`, `providers` |
| [`explain::Selection`](../../../core/kor/src/compose/plan.rs#L300) | enum | Cases `Unselected`, `Unique`, `Explicit`, `All`, `Deferred` |
| [`explain::SettingOrigin`](../../../core/kor/src/compose/questions.rs#L11) | enum | Cases `Convention`, `Deployment`, `Application` |
| [`explain::Subject`](../../../core/kor/src/compose/questions.rs#L167) | struct | `providers`, `consumers`, `requirements`, `all_unavailable`, `any_available` |
| [`explain::Support`](../../../core/kor/src/compose/plan.rs#L289) | enum | Cases `Missing`, `Offered`, `Validated` |
| [`linqr`](../../../core/kor/src/lib.rs#L7) | re-export | `linqr` |
| [`main`](../../../core/kor/src/launcher.rs#L18) | macro | See declaration |
| [`managed`](../../../core/kor/src/lifecycle.rs#L181) | function | See declaration |
| [`managed_by`](../../../core/kor/src/compose.rs#L88) | function | See declaration |
| [`module`](../../../core/kor/src/roles.rs#L61) | macro | See declaration |
| [`new`](../../../core/kor/src/identity.rs#L59) | macro | See declaration |
| [`package`](../../../core/kor/src/inventory.rs#L31) | macro | See declaration |
| [`prelude::Entity`](../../../core/kor/src/lib.rs#L21) | alias | `Entity` |
| [`prelude::HasKey`](../../../core/kor/src/lib.rs#L63) | re-export | `linqr::HasKey` |
| [`prelude::Id`](../../../core/kor/src/identity.rs#L7) | alias | `Id` |
| [`prelude::LinqSource`](../../../core/kor/src/lib.rs#L62) | re-export | `crate::LinqSource` |
| [`prelude::Queryable`](../../../core/kor/src/lib.rs#L63) | re-export | `linqr::Queryable` |
| [`prelude::entity`](../../../core/kor/src/lib.rs#L62) | re-export | `crate::entity` |
| [`prelude::new`](../../../core/kor/src/identity.rs#L59) | alias | `new` |
| [`prelude::value`](../../../core/kor/src/lib.rs#L62) | re-export | `crate::value` |
| [`prelude::view`](../../../core/kor/src/lib.rs#L62) | re-export | `crate::view` |
| [`provide`](../../../core/kor/src/compose.rs#L51) | function | See declaration |
| [`report::Banner`](../../../core/kor/src/report.rs#L16) | struct | See declaration |
| [`report::BootReport`](../../../core/kor/src/report.rs#L20) | struct | Fields `application`, `modules`, `sections` |
| [`report::BootSection`](../../../core/kor/src/report.rs#L9) | struct | Fields `title`, `text` |
| [`scope_keys`](#per-model-scope-keys) | function | See declaration |
| [`value`](../../../core/kor/src/lib.rs#L54) | re-export | `macros::value` |
| [`view`](../../../core/kor/src/lib.rs#L54) | re-export | `macros::view` |
| [`watch::CapabilityWatch`](../../../core/kor/src/watch/host.rs#L153) | struct | `rule`, `for_at_least`, `watch`, `allowed_by`, `select`, `when`, `on` |
| [`watch::Change`](../../../core/kor/src/watch.rs#L26) | enum | Cases `Entered`, `Modified`, `Exited` |
| [`watch::ConsumerWatch`](../../../core/kor/src/watch/host.rs#L231) | type | See declaration |
| [`watch::EventWatch`](../../../core/kor/src/watch/events.rs#L178) | struct | `rule`, `watch`, `allowed_by`, `when`, `subscribe` |
| [`watch::Events`](../../../core/kor/src/watch/events.rs#L34) | alias | `Events` |
| [`watch::Listener`](../../../core/kor/src/watch/host.rs#L74) | struct | `new` |
| [`watch::Observation`](../../../core/kor/src/watch/source.rs#L254) | struct | `initial`, `current`, `revision` |
| [`watch::Reaction`](../../../core/kor/src/watch/reaction.rs#L85) | struct | `otherwise` |
| [`watch::Signal`](../../../core/kor/src/watch/source.rs#L15) | struct | `refresh`, `sample` |
| [`watch::Source`](../../../core/kor/src/watch/source.rs#L38) | alias | `Source` |
| [`watch::Subscription`](../../../core/kor/src/watch.rs#L237) | struct | `stop`, `is_active`, `error`, `finished` |
| [`watch::Watch`](../../../core/kor/src/watch/source.rs#L163) | struct | `rule`, `watch`, `allowed_by`, `for_at_least`, `limit`, `select`, `when`, `on` |
| [`watch::WatchClock`](../../../core/kor/src/watch/time.rs#L14) | alias | `WatchClock` |
| [`watch::WatchRule`](../../../core/kor/src/watch/host.rs#L100) | struct | `rule`, `watch`, `for_at_least`, `when` |

## kor-macros

| Public name | Kind | Associated names, fields and variants |
| --- | --- | --- |
| [`app`](../../../core/kor-macros/src/lib.rs#L23) | macro | See declaration |
| [`entity`](../../../core/kor-macros/src/lib.rs#L30) | macro | See declaration |
| [`value`](../../../core/kor-macros/src/lib.rs#L53) | macro | See declaration |
| [`view`](../../../core/kor-macros/src/lib.rs#L67) | macro | See declaration |

## kor-data

The table preserves the API names in the interview packet. Refer to the [current Data guide](../../../pillars/kor-data/README.md) to write a save or a transaction.

| Public name | Kind | Associated names, fields and variants |
| --- | --- | --- |
| [`AccessError`](../../../pillars/kor-data/src/lib.rs#L160) | enum | Cases `Scope`, `Unmanaged`, `Unbuilt` |
| [`Blob`](../../../pillars/kor-data/src/blob.rs#L28) | struct | `open`, `version`, `pending`, `destination`, `copy_for`, `bind`, `bind_from`, `origin` |
| [`Conflict`](../../../pillars/kor-data/src/record/comparison.rs#L10) | enum | Cases `Compared`, `Unavailable` |
| [`Container`](../../../pillars/kor-data/src/container.rs#L78) | struct | `by_key`, `suffix` |
| [`CountLimit`](../../../pillars/kor-data/src/limit.rs#L80) | struct | `new`, `shared_parent`, `rows`, `owner`, `capacity` |
| [`Database`](../../../pillars/kor-data/src/databases.rs#L107) | struct | `new`, `named`, `database`, `create_if_missing`, `dedicated_to` |
| [`DatabaseLocation`](../../../pillars/kor-data/src/databases/catalog.rs#L50) | struct | `key`, `verify`, `make_available`, `change_rules` |
| [`Databases`](../../../pillars/kor-data/src/databases.rs#L275) | struct | `verify`, `at`, `providers`, `stores`, `add`, `set_default`, `retire` |
| [`Destination`](../../../pillars/kor-data/src/blob/destination.rs#L5) | struct | `named`, `name`, `scope`, `scoped`, `preferred` |
| [`Edit`](#grouped-writes) | trait | See declaration |
| [`Entity`](../../../pillars/kor-data/src/lib.rs#L24) | re-export | `kor::Entity` |
| [`Error`](../../../pillars/kor-data/src/record.rs#L256) | enum | Cases `Access`, `Scope`, `NoSource`, `UnknownStore`, `UnknownProvider`, `AmbiguousStore`, `IncompleteCoverage`, `AtStore`, `AmbiguousContainer`, `StoreDenied`, `SplitTransaction`, `ReadOnly`, `KeyChanged`, `RouteChanged`, `MissingDestination`, `AmbiguousDestination`, `Unavailable`, `Conflict`, `Incompatible`, `DuplicateRetention`, `RetentionRequired`, `UnsavedChanges`, `UnknownCommit`, `Rejected`, `InvalidValue`, `Decode`, `Provider` |
| [`FindMany`](../../../pillars/kor-data/src/record/lookup.rs#L9) | struct | `under` |
| [`LimitError`](../../../pillars/kor-data/src/limit.rs#L157) | enum | Cases `Key`, `Owner`, `Capacity`, `Capture` |
| [`Manage`](../../../pillars/kor-data/src/lib.rs#L47) | trait | `default_store`, `stores`, `manage`, `read_from`, `store`, `store_shared` |
| [`Model`](../../../pillars/kor-data/src/databases.rs#L455-L463) | struct | `prefer`, `place`, `accept`, `install` |
| [`PartitionScope`](../../../pillars/kor-data/src/container.rs#L13) | struct | `replace`, `scope` |
| [`Pending`](../../../pillars/kor-data/src/reaction.rs#L52) | struct | Fields `tenant`, `name`, `key`, `revision` |
| [`Placement`](../../../pillars/kor-data/src/route.rs#L37) | enum | Cases `Default`, `Prefer`, `Require`, `Deny` |
| [`Reaction`](../../../pillars/kor-data/src/reaction.rs#L8) | struct | Fields `name`, `when`, `transition` |
| [`Record`](../../../pillars/kor-data/src/record.rs#L84) | trait | `route`, `records`, `query`, `watch`, `find`, `find_many`, `require`, `reference`, `limit`, `save`, `upsert` |
| [`Records`](../../../pillars/kor-data/src/query.rs#L22) | struct | See declaration |
| [`Reference`](../../../pillars/kor-data/src/limit.rs#L10) | struct | `shared_parent`, `is_shared`, `owner`, `count_limit` |
| [`Refused`](../../../pillars/kor-data/src/record.rs#L408-L411) | struct | Fields `proposal`, `reason` |
| [`Retention`](../../../pillars/kor-data/src/retention.rs#L22) | struct | `is_retained`, `retain`, `release`, `new`, `select` |
| [`RetentionAction`](../../../pillars/kor-data/src/retention.rs#L12) | enum | Cases `Inspect`, `Retain`, `Release` |
| `Route` (retired) | enum | `store` · Cases `Fixed`, `Only`, `Elected`, `Host`, `Model`, `Preferred`, `Required`, `Explicit` |
| [`Rules`](../../../pillars/kor-data/src/lib.rs#L77) | struct | See declaration |
| [`Store`](../../../pillars/kor-data/src/route.rs#L15) | struct | `named`, `new`, `name`, `scope` |
| [`Stores`](../../../pillars/kor-data/src/route.rs#L49) | struct | `new`, `at`, `read_only`, `prefer`, `place` |
| [`Tenant`](../../../pillars/kor-data/src/record.rs#L24) | struct | `current` |
| `Tracked` (retired) | struct | `compare`, `route`, `delete`, `save` |
| [`Transition`](../../../pillars/kor-data/src/reaction.rs#L15) | enum | Cases `Enter`, `Exit`, `WhileMatching` |
| [`WatchQuery`](../../../pillars/kor-data/src/watch.rs#L19) | trait | `watch` |
| [`blob::BlobField`](../../../pillars/kor-data/src/blob.rs#L285) | struct | See declaration |
| [`blob::Destination`](../../../pillars/kor-data/src/blob/destination.rs#L5) | alias | `Destination` |
| [`blob::fields`](../../../pillars/kor-data/src/blob.rs#L363) | function | See declaration |
| [`blob::get`](../../../pillars/kor-data/src/blob.rs#L393) | function | See declaration |
| [`blob::select`](../../../pillars/kor-data/src/blob.rs#L401) | function | See declaration |
| [`copy_blob`](../../../pillars/kor-data/src/blob.rs#L209) | macro | See declaration |
| [`create_together`](#grouped-writes) | function | See declaration |
| [`manage`](../../../pillars/kor-data/src/databases.rs#L463-L470) | function | See declaration |
| [`module`](../../../pillars/kor-data/src/databases.rs#L173) | function | See declaration |
| [`on_enter`](../../../pillars/kor-data/src/reaction.rs#L22) | function | See declaration |
| [`on_exit`](../../../pillars/kor-data/src/reaction.rs#L31) | function | See declaration |
| [`partition`](../../../pillars/kor-data/src/container.rs#L19) | function | See declaration |
| [`provider::Adapter`](../../../pillars/kor-data/src/databases.rs#L45) | struct | `new` |
| [`provider::Catalog`](../../../pillars/kor-data/src/provider.rs#L28) | trait | `verify`, `change_rules` |
| [`provider::Database`](../../../pillars/kor-data/src/databases.rs#L16) | trait | `Binding`, `bind`, `catalog`, `provision` |
| [`provider::Intent`](../../../pillars/kor-data/src/provider.rs#L212) | enum | Cases `Create`, `Replace`, `Edit`, `Archive`, `Restore`, `Delete` |
| [`provider::Meta`](../../../pillars/kor-data/src/provider.rs#L67) | struct | `F_TENANT`, `F_REVISION`, `F_ARCHIVED` · Fields `tenant`, `revision`, `archived` |
| [`provider::MetaFields`](../../../pillars/kor-data/src/provider.rs#L66) | struct | `tenant`, `revision`, `archived` |
| [`provider::MetaOptFields`](../../../pillars/kor-data/src/provider.rs#L66) | struct | `tenant`, `revision`, `archived` |
| [`provider::MetaOptLeaf`](../../../pillars/kor-data/src/provider.rs#L66) | struct | `is_none`, `is_some` |
| [`provider::MetaOptProxy`](../../../pillars/kor-data/src/provider.rs#L66) | struct | `is_none`, `is_some`, `is_some_and`, `is_none_or` · Fields `tenant`, `revision`, `archived` |
| [`provider::MetaProxy`](../../../pillars/kor-data/src/provider.rs#L66) | struct | Fields `tenant`, `revision` |
| [`provider::Observation`](../../../pillars/kor-data/src/provider.rs#L120) | struct | Fields `values`, `revision`, `archived` |
| [`provider::Offer`](../../../pillars/kor-data/src/databases.rs#L361) | trait | `offer` |
| [`provider::Partition`](../../../pillars/kor-data/src/container.rs#L183) | struct | `declared`, `get`, `has_tenant`, `has_name`, `owner`, `is_split`, `relation` · Fields `tenant`, `keys` |
| [`provider::Proposal`](../../../pillars/kor-data/src/provider.rs#L224) | struct | `retained`, `record`, `into_parts` |
| [`provider::Read`](../../../pillars/kor-data/src/provider.rs#L157) | trait | `observe`, `bind`, `read`, `read_many` |
| [`provider::ReadScope`](../../../pillars/kor-data/src/provider.rs#L149) | struct | Fields `partition`, `visible`, `rows` |
| [`provider::Rows`](../../../pillars/kor-data/src/provider.rs#L140) | enum | Cases `Live`, `Archived`, `All` |
| [`provider::Selection`](../../../pillars/kor-data/src/provider.rs#L78) | trait | `plan`, `over` |
| [`provider::Settings`](../../../pillars/kor-data/src/databases.rs#L30) | struct | `address`, `database` |
| [`provider::StagedWrite`](#grouped-writes) | trait | `commit` |
| [`provider::Stored`](../../../pillars/kor-data/src/provider.rs#L74) | type | See declaration |
| [`provider::Visible`](../../../pillars/kor-data/src/provider.rs#L95) | struct | See declaration |
| [`provider::Write`](../../../pillars/kor-data/src/provider.rs#L258) | trait | [`stage`](#grouped-writes), `destination`, `write` |
| [`provider::any_key`](../../../pillars/kor-data/src/provider.rs#L125) | function | See declaration |
| `provider::content_fields` | alias | `blob::fields` |
| [`provider::installed_rules`](../../../pillars/kor-data/src/provider.rs#L47) | function | See declaration |
| [`provider::managed::Error`](../../../pillars/kor-data/src/provider/managed.rs#L14) | enum | Cases `Schema`, `Unsupported` |
| [`provider::managed::fields`](../../../pillars/kor-data/src/provider/managed.rs#L63) | function | See declaration |
| [`provider::managed::lower`](../../../pillars/kor-data/src/provider/managed.rs#L124) | function | See declaration |
| [`provider::managed::owned_content`](../../../pillars/kor-data/src/provider/managed.rs#L35) | function | See declaration |
| [`provider::ownership`](../../../pillars/kor-data/src/container.rs#L361) | function | See declaration |
| [`provider::unique_fields`](../../../pillars/kor-data/src/provider.rs#L57) | function | See declaration |
| [`requires_writer`](#writer-declarations) | function | See declaration |
| [`retains`](../../../pillars/kor-data/src/retention.rs#L69) | function | See declaration |
| [`rules`](../../../pillars/kor-data/src/lib.rs#L147) | function | See declaration |
| [`save_together`](#grouped-writes) | function | See declaration |
| [`scope_keys`](#per-model-scope-keys) | re-export | `kor::scope_keys` |
| [`unpartitioned`](../../../pillars/kor-data/src/container.rs#L27) | function | See declaration |
| [`uses_containers`](../../../pillars/kor-data/src/container.rs#L423) | function | See declaration |
| [`uses_named_stores`](../../../pillars/kor-data/src/route.rs#L232) | function | See declaration |
| [`while_matching`](../../../pillars/kor-data/src/reaction.rs#L41) | function | See declaration |
| [`writes`](#writer-declarations) | function | See declaration |

## kor-data-relational

| Public name | Kind | Associated names, fields and variants |
| --- | --- | --- |
| [`Access`](../../../families/kor-data-relational/src/lib.rs#L82) | enum | Cases `ReadOnly`, `ReadWrite`, `Provision` |
| [`Adapter`](../../../families/kor-data-relational/src/lib.rs#L22) | re-export | `kor_data::provider::Adapter` |
| [`Audit`](../../../families/kor-data-relational/src/limit.rs#L42) | struct | Fields `missing_parents`, `over_limit` |
| [`Column`](../../../families/kor-data-relational/src/lib.rs#L32) | struct | Fields `name`, `declared`, `nullable`, `primary` |
| [`Database`](../../../families/kor-data-relational/src/lib.rs#L91) | struct | `handoff_to`, `tables`, `table`, `named_table`, `dedicate`, `observe_every`, `new`, `with_access`, `with_legacy_tenants`, `keys_per_query`, `wrap_sessions`, `dialect`, `run`, `transaction` |
| [`Dialect`](../../../families/kor-data-relational/src/lib.rs#L27) | re-export | `linqr_store::sql::RelationalDialect` |
| [`Error`](../../../families/kor-data-relational/src/lib.rs#L42) | enum | Cases `Rules`, `Unique`, `Busy`, `Unavailable`, `InvalidValue`, `Unsupported`, `Incomplete`, `IncompleteCoverage`, `Schema`, `UnknownCommit`, `Conflict`, `UnsavedChanges`, `Incompatible`, `MissingParent`, `OverLimit`, `Mismatch`, `Driver` |
| [`Handoff`](../../../families/kor-data-relational/src/handoff/mod.rs#L21) | struct | `include`, `include_with`, `include_related`, `include_related_with`, `transfer` |
| [`Outbox`](../../../families/kor-data-relational/src/outbox.rs#L42) | struct | `pending` |
| [`Related`](../../../families/kor-data-relational/src/limit.rs#L15) | struct | `into_tables`, `audit`, `ensure`, `ensure_with`, `adopt`, `adopt_with` |
| [`SchemaChange`](../../../families/kor-data-relational/src/mapping.rs#L32) | enum | Cases `Created`, `Unchanged` |
| [`Session`](../../../families/kor-data-relational/src/lib.rs#L64) | trait | `execute`, `query`, `columns`, `unique_keys` |
| [`Settings`](../../../families/kor-data-relational/src/lib.rs#L22) | re-export | `kor_data::provider::Settings` |
| [`Table`](../../../families/kor-data-relational/src/mapping.rs#L13) | struct | `libraries`, `reclaim`, `reclaim_with`, `reclaim_from`, `reclaim_from_with`, `relocate_to`, `relocate_with`, `external`, `ensure_related`, `related`, `name`, `verify`, `verify_with`, `ensure`, `ensure_with`, `ensure_managed`, `change_rules`, `outbox`, `with` |
| [`Value`](../../../families/kor-data-relational/src/lib.rs#L27) | re-export | `linqr_store::sql::RelationalValue` |

## kor-data-sqlite

| Public name | Kind | Associated names, fields and variants |
| --- | --- | --- |
| [`module`](../../../adapters/kor-data-sqlite/src/lib.rs#L15) | function | See declaration |
| [`sqlite`](../../../adapters/kor-data-sqlite/src/lib.rs#L31) | function | See declaration |

## kor-data-postgres

| Public name | Kind | Associated names, fields and variants |
| --- | --- | --- |
| [`module`](../../../adapters/kor-data-postgres/src/lib.rs#L11) | function | See declaration |
| [`postgres`](../../../adapters/kor-data-postgres/src/lib.rs#L28) | function | See declaration |

## kor-data-document

| Public name | Kind | Associated names, fields and variants |
| --- | --- | --- |
| [`Collection`](../../../families/kor-data-document/src/lib.rs#L197) | struct | `name`, `verify`, `verify_with`, `ensure`, `ensure_with` |
| [`Database`](../../../families/kor-data-document/src/lib.rs#L124) | struct | `new`, `with_legacy_tenants`, `collection`, `named_collection` |
| [`Error`](../../../families/kor-data-document/src/lib.rs#L29) | enum | Cases `Rules`, `InvalidValue`, `Unsupported`, `Incomplete`, `IncompleteCoverage`, `Schema`, `Decode`, `Conflict`, `Incompatible`, `Unavailable`, `UnknownCommit` |
| [`Field`](../../../families/kor-data-document/src/shape.rs#L28) | struct | `absent` · Fields `name`, `optional`, `shape` |
| [`Layout`](../../../families/kor-data-document/src/shape.rs#L14) | struct | `key_path` · Fields `name`, `schema`, `fields`, `keys`, `scope`, `unique`, `fingerprint` |
| [`Provider`](../../../families/kor-data-document/src/lib.rs#L100) | trait | `DIALECT`, `verify`, `ensure`, `query`, `write` |
| [`Requirement`](../../../families/kor-data-document/src/lib.rs#L93) | struct | Fields `stages`, `params` |
| [`SchemaChange`](../../../families/kor-data-document/src/lib.rs#L23) | enum | Cases `Created`, `Unchanged` |
| [`Shape`](../../../families/kor-data-document/src/shape.rs#L35) | enum | Cases `Leaf`, `Object` |

## kor-data-mongodb

| Public name | Kind | Associated names, fields and variants |
| --- | --- | --- |
| [`Mongo`](../../../adapters/kor-data-mongodb/src/lib.rs#L50) | struct | See declaration |
| [`from_client`](../../../adapters/kor-data-mongodb/src/lib.rs#L44) | function | See declaration |
| [`module`](../../../adapters/kor-data-mongodb/src/lib.rs#L20) | function | See declaration |
| [`mongodb`](../../../adapters/kor-data-mongodb/src/lib.rs#L36) | function | See declaration |

## kor-storage

| Public name | Kind | Associated names, fields and variants |
| --- | --- | --- |
| [`Library`](../../../pillars/kor-storage/src/lib.rs#L77) | struct | `new`, `identity`, `partitioned`, `access`, `maintain`, `open`, `read`, `publish`, `copy`, `copy_to`, `copy_locally` |
| [`Maintenance`](../../../pillars/kor-storage/src/lib.rs#L59) | trait | `retain` |
| [`Metadata`](../../../pillars/kor-storage/src/lib.rs#L15) | struct | Fields `length` |
| [`Objects`](../../../pillars/kor-storage/src/lib.rs#L20) | trait | `identity`, `open`, `publish`, `native_copy`, `partitions` |
| [`Partitions`](../../../pillars/kor-storage/src/lib.rs#L47) | trait | `access`, `maintain` |
| [`Version`](../../../pillars/kor-storage/src/lib.rs#L11) | struct | See declaration |

## kor-storage-file

| Public name | Kind | Associated names, fields and variants |
| --- | --- | --- |
| [`Files`](../../../adapters/kor-storage-file/src/lib.rs#L27) | struct | `open` |
| [`open`](../../../adapters/kor-storage-file/src/lib.rs#L22) | function | See declaration |

## kor-media

| Public name | Kind | Associated names, fields and variants |
| --- | --- | --- |
| [`GenericImageView`](../../../pillars/kor-media/src/lib.rs#L9) | re-export | `image::GenericImageView` |
| [`Image`](../../../pillars/kor-media/src/lib.rs#L9) | re-export | `image::DynamicImage` |
| [`ImageError`](../../../pillars/kor-media/src/lib.rs#L9) | re-export | `image::ImageError` |
| [`RgbaImage`](../../../pillars/kor-media/src/lib.rs#L9) | re-export | `image::RgbaImage` |
| [`library::Artwork`](../../../pillars/kor-media/src/library.rs#L20) | struct | `F_ID`, `F_IMAGE` · Fields `id`, `image` |
| [`library::ArtworkFields`](../../../pillars/kor-media/src/library.rs#L19) | struct | `id`, `image` |
| [`library::ArtworkId`](../../../pillars/kor-media/src/library.rs#L19) | struct | `fresh` |
| [`library::ArtworkOptFields`](../../../pillars/kor-media/src/library.rs#L19) | struct | `id`, `image` |
| [`library::ArtworkOptLeaf`](../../../pillars/kor-media/src/library.rs#L19) | struct | `is_none`, `is_some` |
| [`library::ArtworkOptProxy`](../../../pillars/kor-media/src/library.rs#L19) | struct | `is_none`, `is_some`, `is_some_and`, `is_none_or` · Fields `id`, `image` |
| [`library::ArtworkProxy`](../../../pillars/kor-media/src/library.rs#L19) | struct | See declaration |
| [`library::Gallery`](../../../pillars/kor-media/src/library.rs#L25) | type | See declaration |
| [`library::OpenError`](../../../pillars/kor-media/src/library.rs#L103) | enum | Cases `Data`, `Decode`, `Dimensions` |
| [`library::Picture`](../../../pillars/kor-media/src/library.rs#L11) | struct | `F_TITLE`, `F_WIDTH`, `F_HEIGHT`, `F_BYTES`, `from_png`, `encode`, `open`, `save`, `save_preferring`, `save_to` · Fields `title`, `width`, `height`, `bytes` |
| [`library::PictureFields`](../../../pillars/kor-media/src/library.rs#L11) | struct | `title`, `width`, `height`, `bytes` |
| [`library::PictureOptFields`](../../../pillars/kor-media/src/library.rs#L11) | struct | `title`, `width`, `height`, `bytes` |
| [`library::PictureOptLeaf`](../../../pillars/kor-media/src/library.rs#L11) | struct | `is_none`, `is_some` |
| [`library::PictureOptProxy`](../../../pillars/kor-media/src/library.rs#L11) | struct | `is_none`, `is_some`, `is_some_and`, `is_none_or` · Fields `title`, `width`, `height`, `bytes` |
| [`library::PictureProxy`](../../../pillars/kor-media/src/library.rs#L11) | struct | Fields `title`, `width`, `height` |
| [`png::decode`](../../../pillars/kor-media/src/lib.rs#L48) | function | See declaration |
| [`png::encode`](../../../pillars/kor-media/src/lib.rs#L53) | function | See declaration |
| [`thumbnail`](../../../pillars/kor-media/src/lib.rs#L15) | function | See declaration |

## kor-ai

| Public name | Kind | Associated names, fields and variants |
| --- | --- | --- |
| [`Answer`](../../../pillars/kor-ai/src/lib.rs#L11) | trait | `answer`, `ask`, `describe` |
| [`Embed`](../../../pillars/kor-ai/src/lib.rs#L35) | trait | `embed` |
| [`Error`](../../../pillars/kor-ai/src/lib.rs#L45) | enum | Cases `InvalidInput`, `Refused`, `Unavailable`, `WrongModel`, `InvalidOutput` |
| [`Vector`](../../../pillars/kor-ai/src/lib.rs#L4) | re-export | `linqr::Vector` |

## kor-ai-ollama

| Public name | Kind | Associated names, fields and variants |
| --- | --- | --- |
| [`Ollama`](../../../adapters/kor-ai-ollama/src/lib.rs#L30) | struct | `model`, `at_port` |
| [`ollama`](../../../adapters/kor-ai-ollama/src/lib.rs#L12) | function | See declaration |

## kor-data-vector

| Public name | Kind | Associated names, fields and variants |
| --- | --- | --- |
| [`Error`](../../../families/kor-data-vector/src/lib.rs#L131) | enum | Cases `InvalidValue`, `Incompatible`, `Unsupported`, `Provider` |
| [`Index`](../../../families/kor-data-vector/src/lib.rs#L11) | trait | `ensure`, `put`, `nearest` |
| [`Space`](../../../families/kor-data-vector/src/lib.rs#L32) | struct | `new`, `ensure`, `put`, `nearest` |
| [`Tenant`](../../../families/kor-data-vector/src/lib.rs#L4) | re-export | `kor_data::Tenant` |
| [`Uuid`](../../../families/kor-data-vector/src/lib.rs#L6) | re-export | `linqr::Uuid` |
| [`Vector`](../../../families/kor-data-vector/src/lib.rs#L6) | re-export | `linqr::Vector` |

## kor-data-pgvector

| Public name | Kind | Associated names, fields and variants |
| --- | --- | --- |
| [`PgVector`](../../../adapters/kor-data-pgvector/src/lib.rs#L17) | struct | See declaration |
| [`pgvector`](../../../adapters/kor-data-pgvector/src/lib.rs#L11) | function | See declaration |
