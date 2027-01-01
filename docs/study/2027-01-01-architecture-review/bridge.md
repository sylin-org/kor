# How does a save reach an assembled capability?

**Historical investigation, 2027-01-01.** [KOR-ADR-019](../../architecture/contribution.md) is accepted. The experiment below left production Rust unchanged. Its source references describe that checkpoint. The [contributor epic](../../plans/contributors.md) records the subsequent implementation, verification and limits.

## Finding

**Media can use the current binder. Data can consolidate its plumbing today.** A further guarantee needs attention when a receiver-only operation must inherit the host's explicit selection without cooperation from every caller. An assembly knows what it built. Only the composition graph knows which result the caller selected.

| Consumer | Smallest approach that worked |
|---|---|
| Plain image operation | Call [thumbnail](../../../pillars/kor-media/src/lib.rs#L15) directly. |
| Composed renderer accepting `&Previews` | Bind the input. Read the display when rendering. |
| One host entry point the author controls | Get an owned handle with `run` and pass it to that operation with `.with(handle)`. |
| Receiver-only Data call with a single private assembly | Factor the slot into a private helper. This centralizes the side effect and retains a second storage path. |
| Receiver-only call inheriting a selected assembly across entry points | The isolated `context_from::<T>()` prototype reused the host's checked selection and shared the object. |

## Why the distinction exists

[Assembly](../../../core/kor/src/compose/assembly.rs#L94) evaluates every assembly outside the current scope after graph validation and before [installation](../../../core/kor/src/compose/plan.rs#L124). Each sees [visible literal declarations](../../../core/kor/src/compose/catalog.rs#L418) and stores its own result. The [binder](../../../core/kor/src/compose.rs#L496) can then borrow the chosen result. [Selection and assembly are separate](../../../core/kor/tests/assembly.rs).

[Scope construction](../../../core/kor/src/scope.rs#L394) takes facts from the host and installation ancestors. [An operation](../../../core/kor/src/scope.rs#L413) inherits the current scope of the same host. [Scope::get](../../../core/kor/src/scope.rs#L262) returns the innermost fact of its type. It performs no composition lookup. Requiring a capability validates a binding. It leaves the fact list unchanged.

Data currently makes this connection itself for [model rules](../../../pillars/kor-data/src/lib.rs#L128), [container mappings](../../../pillars/kor-data/src/container.rs#L141), [retention](../../../pillars/kor-data/src/retention.rs#L41) and [named stores](../../../pillars/kor-data/src/route.rs#L156). Each installs a fact holding a slot, fills it inside a collector, then unwraps it at use. The [database catalog](../../../pillars/kor-data/src/databases.rs#L174) also connects models to a shared inventory. Resource readiness and lazy opening have different responsibilities. Counting every `OnceLock` as handoff code would overstate the saving.

## First try the public surface

The Media experiment used a small renderer with an assembled limit and the real thumbnail function. The types represent a prospective Media integration.

```rust
let app = App::builder()
    .with(Cap(80))
    .with(assemble(limits))
    .with(provide(previews))
    .build()?;

let bound = app.bind(render)?;
app.scope(async {
    assert_eq!(bound.run(), (60, 30));
}).with(Display(60)).await?;
```

The synchronous function `render(p: &Previews)` read `Display` from scope and used the smaller of the two ceilings. With a 120 × 60 image, both `app.run(render)` and the reusable binding produced 60 × 30. A nested display of 110 produced 80 × 40. The outer call returned to 60 × 30. The binding reuses the checked call, while the derived renderer can be made again on invocation. No preview service needs to be a fact.

For a receiver-only call the host can make the transfer explicitly.

```rust
let names = app.run(|names: &Names| names.clone())?;
app.scope(work).with(names).await?;
```

That works for this entry point. A separate `app.scope(...)` cannot see the copied value. Requiring every test, request handler and embedding host to know Data's private inputs would move framework work into the application. A local module's `.context(...)` also cannot supply its parent. Starting a provider to populate a slot introduces an activation requirement for a value already available at build.

## Counterexample for a private helper

We factored the existing pattern into an external generic function taking a builder and collector. It installed a private `Bound<U>(Arc<OnceLock<U>>)` fact, cloned the result into that slot inside `assemble`, and required `U`. The Data test used shallow clones. It passed for rules, container mapping and retention, including two isolated hosts and pre-build diagnostics.

Then we offered two different assemblies of the same type. The first used the helper. The second had a name. The host selected the second.

```rust
let app = scoped(App::builder().with(Prefix("original")), names)
    .with_named("other", assemble(other_names))?
    .select::<Names>("other")
    .build()?;
```

| Reader | Observed value |
|---|---|
| Bound `&Names` | `selected` |
| Private slot in the executing scope | `original` |

Both assemblies legitimately ran. The first collector populated its own slot before any consumer used the chosen assembly. Changing the collection order cannot establish selection. This is a demonstrated failure of the general helper for selectable outputs. It does not establish that all current private Data types admit a competing offer.

## Smallest Core candidate tested

Let the **consumer** request that one fixed assembly supply a root fact. In the disposable prototype, the request replaced a normal requirement.

```rust
// Data installation
let builder = builder
    .with(assemble(combine_rules::<T>))
    .context_from::<Rules<T>>();

// A consumer with no App or constructor parameter
let rules = Scope::get::<Rules<T>>()?;
```

The sketch omits model registration diagnostics and closed-host checks. The prototype added one public builder method. It used the existing single-input resolution, recorded the request on the checked commitment and shared the selected assembly's allocation as a root fact after assembly and before installation. It changed assembly storage to a shared allocation, including in builds without observation. No second per-pillar lock, runtime provider invocation or new lookup path was needed.

- A root request had to resolve to one visible assembly. Missing, ambiguous, deferred, hidden and ordinary provider choices were refused. A duplicate root fact failed. An unrequested assembly stayed out of scope.
- A named choice gave the exact same object to the bound and scoped readers. A nested fact shadowed it for the scoped reader and the outer value returned afterward. Ordinary binding still follows the graph. **Do not use a shadowable fact to authorize bypassing mandatory policy.** Prefer private types for invariant state. Prove override behavior before extending the surface.
- The first prototype misreported a registered model queried before build as unmanaged. An explicit private registration marker restored [the existing distinction](../../../poc/0/records/tests/rules.rs#L16). That is residual plumbing. A retained pre-build scope also needs a decision about snapshot semantics.

This is a root-only proposal. A declaring module publishing its local result to the whole host would cross a visibility boundary. Publishing every assembly would also erase the distinction between a candidate and a choice. Making `Scope::get` run providers would introduce demand and lifetime questions into a fact read. Keep all three behaviors out of this change.

## Evidence and next decision

Ran on the working tree based on `2cbbd8b` with Rust 1.100.1 and LinqR 0.4.2. The original Core assembly and scope suites passed 11 tests with default features. A disposable reduced workspace exercised the following variants.

| Variant | Result |
|---|---|
| Current public APIs | Two probes passed for Media and explicit operation transfer. |
| Private helper, original Core | Five probes passed, including one asserting the two different selected answers above. |
| Candidate Core with three Data handoffs replaced | Four of five probes passed initially. All five passed after restoring the pre-build diagnostic. The 11 assembly and scope tests also passed with all Core features enabled. |

The probes exercised actual Data policies, mapping presence, retention presence, pointer identity and host isolation. They used a synthetic naming pair and preview service. No database, physical save, named-store migration, real codec selection, discovery, performance or portability claim follows. The disposable sources were removed.

**Recommendation.** Use ordinary binding for Media. Retain the private-helper option for single-owner decisions. Carry the named-selection test into the next implementation review. If selectable assemblies must reach receiver-only operations across entry points, promote the explicit one-result request after checking the [remaining cases](../../plans/contributors.md). Keep the operation independent of naming, tenancy and media semantics.
