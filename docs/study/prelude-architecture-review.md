# Foundation review at F6

The [original review](https://github.com/sylin-org/kor/blob/54586ae2d500a560992a6a087a055b313c6fb91e/docs/study/prelude-architecture-review.md) examined a worktree based on `a8b201f`. Its [questions](prelude-architecture-review-prompt.md) exposed interactions that were easy to miss when testing individual milestones.

- Nesting Accounting inside ERP could change the provider selected for the same module. Compare the consumer’s installation with where an offer is visible.
- Shared acquisition could depend on which caller polled the future. Separate the owner of the resource from a caller waiting for it. An inventory of declarations alone could miss such a dependency.
- Two unrelated Boolean settings could be confused if only their Rust value type survived binding. Carry enough identity to distinguish what each consumer requested.

The lesson was to test one operation across several capabilities. The [foundation plan](../plans/foundation.md) records the subsequent work. Recheck current behavior before attributing any of these findings to today’s code.
