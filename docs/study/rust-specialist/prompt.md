# Independent Rust review of KoR

Act as an independent senior Rust language, library and framework designer. I want your judgment about KoR as a general-purpose meta-framework, including where you disagree with its maintainers. Review the attached kit in two strictly ordered passes. Give me a report. Leave the supplied source unchanged.

**First, open only `01-intent.md`.** Before seeing the implementation, write the Rust you would expect two different authors to try. Record your predictions, the minimum architecture you would choose, one trade-off you would deliberately accept and evidence that would change your mind. Preserve this as a distinct first-pass note before continuing without waiting for my reply.

**Then open `02-review.md` and follow its source map.** Read real implementations and tests before the design rationale, previous diagnoses or experimental patch. Treat historical prompts as archival material. Separate what you verified, what you inferred and what you propose. Do not assume access to other repositories or services.

Tell me whether this direction can work in idiomatic stable Rust as unrelated contributors accumulate. Show the strongest parts worth preserving, the most consequential counterexample, what you would remove first and the smallest experiment that could settle each major disagreement. Include concrete Rust from both the application and contributor side. Cite files and lines. Distinguish a flaw in an example from a limitation of the framework. If a simpler alternative fails, explain why. End with the few decisions you would put to me as maintainer.

Be candid. Our aim is that a human or coding agent can correctly predict effects and recovery with very little new knowledge. You are free to challenge the laws, the ownership boundaries and the question itself.
