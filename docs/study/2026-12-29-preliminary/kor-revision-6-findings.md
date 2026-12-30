# Revision 6 findings · Where the fifth law changed the design

**The biggest correction was ours.** We suggested removing nominal identity types. The [specialist's swapped-ID example](kor-fifth-law-review.md#21-identity-relationships-and-construction) showed exactly what the type system could prevent. Revision 6 keeps the original generated key design and removes the obligation to spell out a conventional ID on every entity.

[Revision 6 ledger](kor-revision-6-record.md#6-revision-6-decision-ledger) · [Prior record](kor-revision-5-record.md) · [Specialist response](kor-fifth-law-review.md) · [Review brief](kor-revision-6-review-prompt.md)

## Replies to the three product questions

| Question | Decision | What remains open |
| --- | --- | --- |
| Must authors write `pub id: Id<Self>`? | No. Generate a public nominal UUIDv7 identity by default. Honor an explicit key exactly. | Compare a small construction helper against ordinary literals and domain constructors. Keep required business fields compiler-checked. |
| Can a plain value overwrite a row through `.save()`? | No. A plain save creates. A tracked save checks the observed version. Only an explicit detached `.upsert()` requests creation or replacement. | The adapter chooses how to prevent reuse of a revision for a scoped identity. |
| Can `Pii<T>` replace the proposed flow analyzer? | Adopt the type to prevent accidental disclosure and enforce restricted framework boundaries. Drop the analyzer. | Prove how the trusted storage path, authorized inference and release work without adding a public plaintext escape. |

We count the knowledge an application author must recover to make a change. A six-line helper might eliminate a recurring obligation across thousands of applications. A six-line generic validator can silently lose the very guarantee it exists to enforce. That comparison is part of applying the [fifth law](../../../VISION.md#architectural-sufficiency-in-practice).

## Evidence and limits

The LinqR probes below used the sibling checkout at `50987378` (0.4.0), Rust 1.89.0, edition 2024, with the `policy` feature enabled. The callback example was also checked on Rust 1.100.1. The examples reproduce individual mechanisms. KoR remains a specification. The first 21 cases in the [Milestone 0 plan](../../plans/delivery.md#m0-acceptance-cases) cover the integrated behavior this revision proposed.

### 1. One spelling can cover generated and explicit keys

The following is the shape after expansion. The author writes `#[entity]`, the business fields and any explicit `#[key]`. The primary field uses a concrete type to avoid defining a key in terms of its own unresolved associated type.

```rust
use linqr::prelude::*;

#[derive(Queryable, Clone, Copy, Debug, PartialEq, Eq)]
#[linqr(transparent)]
pub struct AgentId(Uuid);

#[derive(Queryable, Clone, Copy, Debug, PartialEq, Eq)]
#[linqr(transparent)]
pub struct TicketId(Uuid);

pub type Id<T> = <T as HasKey>::Key;

#[derive(Queryable)]
pub struct Agent { pub id: AgentId }

#[derive(Queryable)]
pub struct Country { #[linqr(key)] pub code: String }

#[derive(Queryable)]
pub struct Ticket {
    pub id: TicketId,
    pub assignee: Option<Id<Agent>>,
    pub country: Id<Country>,
}

fn main() {
    let agents = vec![Agent { id: AgentId(Uuid::from_u128(3)) }];
    let countries = vec![Country { code: "BR".into() }];
    let tickets = vec![Ticket {
        id: TicketId(Uuid::from_u128(8)),
        assignee: Some(agents[0].id),
        country: "BR".into(),
    }];
    assert!(agents.find(tickets[0].assignee.unwrap()).unwrap().is_some());
    assert!(countries.find(&tickets[0].country).unwrap().is_some());
    let rel = Rel::<Ticket, Country>::new(|t, c| t.country == c.code);
    let joined: Vec<_> = tickets.join(rel.on(&countries))
        .select(|t, c| (t.id, c.code)).all().unwrap();
    assert_eq!(joined, vec![(tickets[0].id, "BR".to_owned())]);
}
```

Both lookups and the in-memory country join succeeded. Substituting `agents.find(tickets[0].id)` failed with `E0277` because [`KeyArg<AgentId>`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/exec/terminals.rs#L14) rejects `TicketId`. The fixed UUIDs isolate representation. This test does not exercise UUIDv7 generation, wire metadata or command replay.

A typed reference provides the target name in the declaration, even when the [underlying key](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/entity/row.rs#L243) is a string. A proc macro must capture that spelling before normalization. Two explicit strings carry no compile-time distinction. A type alias obscuring the target, multiple roles and composite keys deserve separate diagnostics. Blanket conversions would weaken the guarantee.

A second compile check found that `t.assignee == a.id` fails on the optional proxy (`E0277`). The expression `t.assignee.is_some_and(|k| k == a.id)` type-checked. This leaves execution and provider support for the required optional relationship plans to prove. In particular, check [nullable equality keys](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/join/tree.rs#L396) before promising every join strategy.

### 2. Reuse the policy and bind it concretely

A regression can hide in the difference between two calls with the same spelling. This reduced program demonstrates the dispatch behavior.

```rust
use linqr::prelude::*;

#[derive(Queryable)]
struct Item { id: u64, price: i64 }

#[rules]
impl Item {
    #[must("PRICE_POS")]
    pub fn positive_price(&self) -> bool { self.price > 0 }
}

fn unchecked_binding<T: Queryable>(row: &T) -> bool {
    T::policy().validate(row).is_ok()
}

fn bound<T: Queryable>(row: &T, policy: fn() -> Policy<T>) -> bool {
    policy().validate(row).is_ok()
}

fn main() {
    let item = Item { id: 1, price: -1 };
    assert!(Item::policy().validate(&item).is_err());
    assert!(unchecked_binding(&item)); // Reproduces the failure in 0.4.0.
    assert!(!bound(&item, Item::policy));
}
```

The original run returned `concrete=false generic=true bound=false` for acceptance. The [macro](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr-macros/src/rules.rs#L239) creates an inherent function. The [blanket extension](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/policy.rs#L192) supplies an empty starting policy. The generic function resolves to the latter. Passing the concrete factory restored enforcement.

KoR can bind the policy once, then reuse it for single-row validation and diagnostics. An upstream LinqR improvement is welcome if it makes omission impossible without creating a second registry. A [LinqR audit](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/exec/terminals.rs#L94) selects violations including warnings by default and [explains matching rows](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/policy.rs#L423). Use mandatory rules alone for a blocking decision. A pushed-down predicate does not establish bounded retrieval. Relational and transition checks still need the transaction's facts.

### 3. A protected return type cannot constrain a callback

The specialist's type-mismatch test is valid. Returning a `Pii<String>` where a `String` is required fails with `E0308`. With the proposed public mapping surface, this program also type-checks on both compilers.

```rust
mod model {
    pub struct Pii<T>(T);

    impl<T> Pii<T> {
        pub fn as_ref(&self) -> Pii<&T> { Pii(&self.0) }
        pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Pii<U> {
            Pii(f(self.0))
        }
    }
}

fn excerpt(secret: &model::Pii<String>) -> String {
    let mut output = String::new();
    let _ = secret.as_ref().map(|text| output.push_str(text));
    output
}
```

The borrow lets the closure copy the text before returning a protected unit value. Logging inside the closure also compiled. This is a counterexample to the proposed API. Reject unrestricted callbacks that receive plaintext.

The storage boundary is a second test. Inspect [`ColumnType::to_scalar`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/entity/column.rs#L26), [`Queryable::field_scalar`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/entity/row.rs#L160), diagnostics, serializers and projections. A publicly readable plaintext scalar would defeat the restriction. This is an integration risk to test, not an observed KoR leak. Keep restricted inference results protected through any model echo. An authorized public release is a distinct operation.

### 4. Compare the right membership

Running [`Delta::between`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/ir/plan.rs#L167) on `Some("Sam")` and `Some("Jo")` produced `Modified`. The specialist's `Entered` works when membership is keyed separately by scoped agent and ticket. The existing committed and proposed values suffice for the simpler comparison.

| Event | Before | After | Check shift eligibility |
| --- | --- | --- | --- |
| Assign | None | Jo | Jo |
| Reassign | Sam | Jo | Jo |
| Reopen or restore with Jo retained | None | Jo | Jo |
| Edit a subject or let Jo clock out | Jo | Jo | No |
| Resolve or delete | Jo | None | No |

Compare effective owners under parent serialization. Recheck final capacity independently, including tickets hidden from the writer. A canceled intermediate assignment must produce no entry job. An operation whose *reason* determines authority still needs that reason supplied by its authorized caller.

### 5. Know which facts a save can prove

- **Key reuse.** Load `Country("BR")` at revision 1, hard-delete it, then insert the same key at revision 1. The stale observation now matches another lifetime. A non-repeating stamp for that scoped key prevents this. A global sequence is sufficient if it has that property. KoR does not require global ordering.
- **Uncertain commit.** A retry that encounters an existing key cannot establish which writer succeeded. Recover the proposal after a known rejection. Use an operation receipt when promising outcome recovery.
- **Permitted differences.** A proposed title of “B” and a current title of “C” are consistent with an original title of “B”, “C” or “A”. Only a baseline can distinguish those histories. A current [read permit](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/guard/permit.rs#L201) determines what the caller may see. Omit private fields and hidden rows.

### 6. Keep commands ordinary

The [specialist's cross-crate probes](kor-fifth-law-review.md#25-call-syntax-three-participant-command-and-cross-crate-diagnostics) exercised eight mixtures of borrowed plain and tracked values. We adopt the same-name function and module. `approve(...)` runs in memory. `approve::call(...)` owns managed execution. `approve::preview(...)` and `approve::submit(...)` communicate additional intent. Plain reference coercion cannot protect decision reads through commit. The managed path supplies that guarantee.

## What to challenge next

The [follow-up brief](kor-revision-6-review-prompt.md) asks for the smallest safe construction, policy-binding and protected-storage designs, plus counterexamples to these decisions. Preserve the guarantees when comparing implementations. Charge any work moved to application authors, generated code or upstream crates to the proposed design.
