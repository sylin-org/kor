# What a contributor can express after F11

[Foundation epic](../plans/foundation.md#f111-verification) · [Capability graph](../architecture/capability-graph.md#how-contributors-fit-together) · [Earlier review](prelude-architecture-review.md)

## What held up

Install the same contributor twice. Can each copy keep its own defaults, accept an override, answer a request and shut down without affecting its sibling?

The independent review covered the library, Cargo discovery, both external workspaces and the removal checks through F11, checkpoint `f311e0178a7b8e4f2fa58f44899e3e6add8eaf11`. See [F11.1 verification](../plans/foundation.md#f111-verification) for the checks added since then.

- [Accounting in two regions](../../core/kor/tests/regions/tests/composition.rs) keeps helpers private and settings independent. The host can still inspect both branches. One input can have several candidates. Counting the candidates as consumers gives the wrong answer about removing a branch.
- [An external owner](../../core/kor/tests/regions/tests/lifecycle.rs) carries its own context through pending work and cleanup. A contributor can use the same public lifecycle as the built-in owners.
- [Cargo discovery](../../core/kor-macros/src/lib.rs) and explicit composition reach the same host. [Removing the launcher](../../scripts/check_subtraction.py) leaves the embedder in charge of how to poll the work.
- [Explanation](../../core/kor/src/compose/explain.rs) separates choices from activity. A watch can wait for a change without running the underlying operation during declaration. Preserve those distinctions when adding a new way to compose.

## The six decisions

| Review finding | Decision |
| --- | --- |
| The work through F11 needed a recoverable boundary. | Keep the checkpoint separate from the F11.1 public API changes. |
| A multi-role contributor could only construct its owner without arguments. | Write `from Journal::new;`. Use the same Rust parameters, typed settings, visibility and choices as an ordinary function. Preserve constructor expressions. |
| Four inputs forced unrelated settings into a bundle. | Support zero through twelve borrowed arguments in the common binder. A contributor can still choose a domain value when the inputs belong together. |
| Glob imports placed framework vocabulary beside application vocabulary. | Keep ordinary authoring verbs at the root. Group secondary names under `explain`, `watch` and `report`. [Import changes](../../core/kor/README.md#imports-in-f111) affect earlier Prelude consumers. |
| An index path alone gave little help finding a bad declaration. | Include the installation label and known declaration site in setting and observation failures. Keep the typed cause and numeric path. Do not print the setting value. |
| The original F12 sketch predated several working capabilities. | Start [F12.0](../plans/foundation.md#f120--find-the-first-missing-capability) with external consumers of the current public API. Record a concrete failure before adding a shared contract. |

## Who owns the inputs?

The east branch starts with 100 and the west with 250. The [host](../../core/kor/tests/regions/tests/roles.rs) posts a debit of 12 to the west. The two balances should now be 100 and 238, with one audit entry in the west. The [journal author](../../core/kor/tests/regions/regions/src/journal.rs) supplies one constructor for all three operations.

Build checks the owner's fixed inputs once per installation. The first caller prepares them in that installation's scope. Concurrent callers share the result. A caller using the same temporary provider in the same call still receives the caller's own value in either argument order. A cached role keeps its lineage while its constructor inputs have no current demand.

Explicit startup changes the lifetime. The host shares a retained prerequisite across its startup roots. If a later acquisition fails, a retry must see the new pool. Publishing the first role immediately left it attached to the discarded pool. [The retry case](../../core/kor/tests/role_startup.rs) exposed that failure. Closing in reverse declaration order also fails when the dependent is installed first. The existing dependency order supplies the missing information.

## Where the review changes direction

The reviewer proposed a production default, open scope dimensions and a common contribution and freeze protocol. Each poses a different question.

1. **What did the host agree to run?** Test the conservative production default in the host convention. Let contributors say which behavior they offer and let the application choose explicitly. An acknowledgement cannot supply a missing guarantee. A public reader must be able to inspect the decision with reporting removed. [A lifecycle callback](../../core/kor/tests/shutdown.rs) can already bind a socket during build. Check known conflicts before invoking it.
2. **Which facts affect this operation?** `Scope` already carries typed values. A runtime read in a Rust body reveals no static dependency. Try making a required fact visible to another contributor, then ask what declaration was missing. A value known only for a request belongs at that request boundary.
3. **Who can extend a subject?** Publishing three roles from one journal and combining three independent contributions into one journal rule run in opposite directions. First try an ordinary typed collection and a target-owned constructor. Require evidence for the empty case, immutable publication during build and attribution of conflicts. The target author owns what combining the inputs means.

What would change if the host removed one extension? `app.explain().without("tenancy")` can follow the captured choices. `app.if_removed("tenancy")` rechecks surviving requirements. Neither can infer the meaning of arbitrary Rust. An extensible target should expose enough provenance to answer the structural part and label any remaining unknowns.
