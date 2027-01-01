# Working on KoR

**The deliverable is the meta-framework.** What can another author build after the example disappears?

## Where work belongs

- Start with the author’s intent and the Rust they would try. Apply this recursively to contributors, families and adapters.
- Ask who chose each behavior. Find the request, declaration or native constraint that requires it. Existing code and tests describe earlier choices. Challenge them against the [ten founding laws](VISION.md#ten-founding-laws).
- Give each decision to the smallest owner with the facts to make it. Try ordinary Rust, LinqR and existing capabilities before adding machinery.
- Let contributors supply defaults and honor explicit choices. First-party and independent authors use the same public contracts. Follow a decision through a second consumer.

## Data and application contracts

Applications choose their rules. KoR reliably executes the requested operation and reports failure honestly. Keep optional behavior with its owner. When removing a contribution, check what work, fields and dependencies disappear and what existing data still needs.

Ask what fails if you remove the mechanism. Identify whose requirement that failure violates. A test that merely notices the mechanism is gone proves little.

## Rust boundaries

Forbid unsafe code. Keep Core portable. Preserve unrelated work. Follow the [engineering guidance](CONTRIBUTING.md#engineering-boundaries) and [checks for the change](CONTRIBUTING.md#rust-checks). Verify provider behavior on real providers. Label proposals, observations and unverified claims separately.

Use the [documentation index](docs/README.md) for current guidance and the [milestone review](docs/plans/delivery.md#recurring-architectural-review) for evidence. ADRs and earlier reviews record history. Keep handoffs in the repository. Publish, release or change licensing only on explicit maintainer direction.
