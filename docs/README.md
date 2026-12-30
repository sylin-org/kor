# KoR documentation

KoR is in [Prelude](../VISION.md#prelude). We're working out the design in public. The examples describe how an application should feel to write. There is no runtime to install yet.

## Write an application

- [Save a Todo and build a support desk](guides/support.md). Follow a ticket from a local save to a live queue. See what happens when a supervisor and a worker both try to take the last slot.
- [Maintain a subscription service](guides/application-experience.md). Change an automatic renewal rule three years later and check that staff can still renew a membership by hand.

## Build a framework on KoR

A contributor can use other frameworks and make the result available to the next author. These are open design studies.

| Question | Start here |
| --- | --- |
| How much do two crates have to agree on? | [Composing independently written capabilities](study/composability.md) |
| Can a third party offer the same experience as a built-in contributor? | [From stored photos to semantic search](study/contributor-sovereignty.md) |
| Does saving an image make it a separate record? | [Identity, ownership and storage](study/value-placement.md) |
| How much should one line of REST publication do? | [Serving a business capability](study/serving.md) |

## Find a decision

The [six founding laws](../VISION.md#six-founding-laws) guide the design. The [architecture and decision ledger](architecture/decisions.md#6-revision-8-decision-ledger) records what we've adopted. The [developer sovereignty amendment](architecture/developer-sovereignty.md) explains how application choices interact with defaults and why ADR-003 is deprecated.

The [prototype epic](plans/prototype.md) asks which shared mechanisms contributors actually need. The [delivery plan](plans/delivery.md) describes the proposed workspace and milestones. The first [acceptance cases](plans/delivery.md#m0-acceptance-cases) cover support tickets on SQLite. Neither plan reports completed implementation.

## Check the evidence

The [preliminary study](study/2026-12-29-preliminary/README.md) preserves earlier designs, compiler experiments and independent reviews. Reviewers sometimes disagree with each other or with a later decision. Use the ledger for the current contract. Source links point to the commits under discussion. Access to those repositories may be required.

[Contribute a counterexample](../CONTRIBUTING.md) · [Report a security concern privately](../SECURITY.md) · [How we use AI](../AI-DECLARATION.md)
