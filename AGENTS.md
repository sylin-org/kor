# Working on KoR

**The deliverable is the meta-framework.** What can another author build after the example disappears?

**Low cognitive load is the golden rule.** Apply [law eleven](VISION.md#low-cognitive-load-in-practice) to humans and coding agents, from the public call through the internals. Can someone who knows one KoR capability predict the effect, failure and recovery of another?

## Where work belongs

- Start with the author’s intent and the Rust they would try. Apply this recursively to contributors, families and adapters.
- Challenge extra guarantees. Identify the author who wants each effect, the interest it protects and what would surprise them if it disappeared. Preserve authority, correctness and honest failure. Avoid making every caller pay for a stronger promise nobody chose.
- Count the concepts, decisions and exceptions each author must learn. Try removing a step or reusing an existing operation before adding a setting, trait or wrapper. A short call can still conceal surprising work.
- Ask who chose each behavior. Find the request, declaration or native constraint that requires it. Existing code and tests describe earlier choices. Challenge them against the [founding laws](VISION.md#founding-laws).
- Give each decision to the smallest owner with the facts to make it. Try ordinary Rust, LinqR and existing capabilities before adding machinery.
- Let contributors supply defaults and honor explicit choices. First-party and independent authors use the same public contracts. Follow a decision through a second consumer.
- Remove superseded paths before adding a new one. Follow the [realignment sequence](docs/plans/realignment.md). Exercise a contributor as a consumer of ordinary capabilities. Keep its vocabulary and precedence out of Core.

A [control plane](docs/architecture/configuration.md) can represent a capability’s existing configuration surface. Supply effective choices through the same settings an ordinary host uses. Removing the contributor restores the enclosing choices. A failed operation never selects a different default.

## Data and application contracts

Applications choose their rules. KoR reliably executes the requested operation and reports failure honestly. Keep optional behavior with its owner. When removing a contribution, check what work, fields and dependencies disappear and what existing data still needs.

Ask what fails if you remove the mechanism. Identify whose requirement that failure violates. Keep a test only when you can name a plausible mistake it catches and who would notice. If a stronger test already catches it, remove the duplicate and any fixtures or dependencies it alone needed.

## Rust boundaries

Forbid unsafe code. Keep Core portable. Preserve unrelated work. Follow the [engineering guidance](CONTRIBUTING.md#engineering-boundaries) and [checks for the change](CONTRIBUTING.md#rust-checks). Verify provider behavior on real providers. Label proposals, observations and unverified claims separately.

Use the [documentation index](docs/README.md) for current guidance and the [milestone review](docs/plans/delivery.md#recurring-architectural-review) for evidence. ADRs and earlier reviews record history. Keep handoffs in the repository. Publish, release or change licensing only on explicit maintainer direction.
