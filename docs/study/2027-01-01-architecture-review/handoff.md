# Second-pass handoff

Read this after recording the [independent assessment](README.md). These are observations and hypotheses to challenge. The implementation goal is paused.

## Preserve the checkout

At the documentation pass the local branch was `main` at `2cbbd8b`, eight commits ahead of the local `origin/main` reference `54586ae`. Check `git status --short --branch --untracked-files=all` and inspect staged and unstaged differences. A fresh clone or a diff of tracked files alone would miss work, including the [Data transaction](../../../pillars/kor-data/src/transaction.rs) and [relational transaction](../../../families/kor-data-relational/src/transaction.rs) modules. Leave the files, history and remote untouched.

## What prompted the pause

A useful behavior in one example repeatedly acquired the status of a requirement for unrelated authors. Tests then defended the mechanism itself. Local repairs left other paths making the same choice independently. Test that explanation against the source. A second possibility is a missing public way for a contributor to supply a decision.

- Trace a plain [save and read](../../../pillars/kor-data/src/record.rs) and an explicit [transaction](../../architecture/work-and-outcomes.md). Compare an application asking for a conditional change with one that simply wants to save. Distinguish driver bookkeeping that serves a real storage operation from application policy.
- Compare [partition selection](../../../pillars/kor-data/src/container.rs), [relational writes](../../../families/kor-data-relational/src/write.rs), [document writes](../../../adapters/kor-data-mongodb/src/write.rs) and [vector storage](../../../adapters/kor-data-pgvector/src/lib.rs). Follow who supplies every table, collection and index name, including preparation and search. The vector adapter constructs a relation name and assumes an integer tenant. Check the [uniqueness expansion](../../../core/kor-macros/src/entity.rs) too. Would an application without a tenancy contributor incur tenant work?
- Trace one image from bytes through Media, a derived image and a catalog reference. Distinguish a new resource, an edit to the referencing record and migration of identical bytes.
- Inspect a non-Data path and the surface available to a third-party contributor. Would removing the ticket, poster or marketing example remove the only rationale for a shared mechanism?

## Verification gaps

This snapshot is unfinished. No green workspace result is claimed. Check these discrepancies against the checkout before using an earlier test as evidence.

| Observation at the pause | What to check |
| --- | --- |
| [MongoDB discovery](../../../poc/0/document/tests/discovery.rs) refers to a removed route API. | The document test target was failing to compile. Find the behavior the caller wanted to observe. |
| [Managed reads](../../../pillars/kor-data/src/provider/managed.rs) select model columns while two assertions still expect an extra column. | Compare actual query shape with what each consumer requested. |
| [Document partition tests](../../../poc/0/document/tests/partitions.rs) and [embedded tests](../../../poc/0/document/tests/embedded.rs) expect old revision metadata. | Compare with the [catalog](../../../adapters/kor-data-mongodb/src/catalog.rs) and writer. A stale assertion does not authorize reinstating a field. |
| The relational verification run was interrupted. [SQL writes](../../../families/kor-data-relational/src/write.rs) still carry internal counters. | Identify the users of each counter, including retirement and change delivery. Assess their purpose independently. |
| [Prototype checks](../../../scripts/check_prototype.py) include old names, source assumptions and negative fixtures. | Separate useful counterexamples from checks tied to removed mechanisms before relying on the script. |

LinqR 0.4.2 adoption is already in `ede1d11`. Check the [manifest](../../../Cargo.toml) and [lockfile](../../../Cargo.lock) before drawing conclusions from studies of earlier versions. No builds, provider runs, publication or release are part of this review.
