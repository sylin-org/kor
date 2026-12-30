# Independent review of Koan and KoR through the Lego lens

A Lego designer can make a wheel, an axle or a motor without knowing which vehicle someone will build. A few common properties, including material strength, connector size and spacing, make that possible. An assembled vehicle can become a piece of a larger construction.

Please revisit .NET Koan from the perspective of someone who wants to **build a framework**. What does Koan give that author that makes unforeseen combinations possible? What could KoR make substantially easier for the next independent author?

This is a two-pass architectural study during `KoR:Prelude`. Stay at the level of the contributor experience. Leave product code, law, ADR, roadmap and sibling files unchanged. Write your findings in English in `kor-lego-composability-review.md` beside this brief and link the finished review from the [study index](README.md). Use relative links. The codebases are ours to rethink.

## Pass 1. Derive the commonalities from Koan

Read Koan's [agent guidance](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/AGENTS.md), [contributor guidance](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/CLAUDE.md) and [application introduction](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/README.md). Inspect the implementation, samples and tests before reading our Lego study or earlier KoR review findings. Use Koan `c7dd101a8e28` as the comparison point. Identify any differences if using a later revision.

Start with [the source tree](https://github.com/sylin-org/koan-framework/tree/c7dd101a8e2854310fce9dab443704ae81515d3c/src), [samples](https://github.com/sylin-org/koan-framework/tree/c7dd101a8e2854310fce9dab443704ae81515d3c/samples) and [test suites](https://github.com/sylin-org/koan-framework/tree/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites). Pick your own traces. Follow an ordinary application expression back to the package that made each part possible. Choose at least one example away from Data and HTTP, and look for one place where two packages still have to recognize each other.

1. What are Koan's equivalents of material, connector geometry and spacing? Where does the analogy break? Distinguish a convention useful to many packages from a feature that happens to ship in Core.
2. What can an independent author consume, extend and give back using only public surfaces? Which parts come from ordinary .NET, which from Koan, and which depend on privileged knowledge? Show who owns the vocabulary and how two contributions combine.
3. Find a surprising application experience that emerges from separate packages. Walk through the experience with each package alone and together. Which authors had to coordinate? What would survive removing or replacing one piece?
4. Can the resulting assembly become a reusable piece in its own right? Could a contributor introduce an entirely new concept that later contributors adopt without modifying Koan?
5. If designing for Rust from scratch, what would you keep, discard or simplify? Identify the smallest shared conventions you would want before choosing any implementation mechanism.

**Save your independent conclusions on disk now.** Record the source revisions, cite exact paths and lines, distinguish observed code from test expectations and your own inferences, and preserve this section intact. Append the second pass below it.

## Pass 2. Challenge our findings and expand the design space

Now read [our Lego study](../composability.md), the [product vision and six laws](../../../VISION.md), [application examples](../../../README.md) and [contributor guidance](../../../AGENTS.md). Consult the [amended ledger](../../architecture/decisions.md#6-revision-8-decision-ledger) and [previous review](kor-meta-framework-review.md#7-the-next-frontier) for context. Inspect [LinqR's rule composition](https://github.com/sylin-org/LinqR/blob/8b8c472ad254edb0a89b52cf4a7d5800fcc94c95/core/linqr/src/query/plan_ext.rs#L539) and [rule comparison example](https://github.com/sylin-org/LinqR/blob/8b8c472ad254edb0a89b52cf4a7d5800fcc94c95/core/linqr/tests/frontend_parity.rs#L1175) at `8b8c472ad254` or identify your comparison revision.

- Where did our evidence change your mind? Where have we confused a fluent API, coordinated integration or a useful application feature with independent composition? Challenge our strongest example.
- Review our candidate vocabulary. Which concepts collapse into existing Rust or LinqR constructs? Which belong to a receiving framework? What, if anything, must KoR core own? Which useful commonalities did we miss?
- Try the third contributor test on a domain of your choosing. Show what the application author writes, what two independent framework authors supply and how a later author extends their composition. Identify every dependency between them. Include one customization and one case where the pieces cannot sensibly fit.
- Identify at least three additional opportunities for composability. Include one in which a third party invents a vocabulary that KoR has never heard of and two unrelated frameworks subsequently adopt it. For each, give the smallest shared fact, the experience it enables, who owns it and a concrete observation that would disprove its value.
- Rank the discoveries by how much new work they enable per convention introduced. Which single design question should we tackle next? What can we deliberately leave out?

Keep a high bar for adding machinery. Show where a small choice buys an independent contributor creative freedom. If the recommendation is a feature such as scheduling, first ask what would let someone else build and extend an excellent scheduling framework without editing KoR.

Finish with a short verdict a maintainer can read without tracing every link. No crate plan or implementation is requested.
