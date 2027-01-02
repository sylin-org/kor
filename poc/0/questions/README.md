# PoC 0 / P1 input bindings

Two shelves can carry the same catalog number. A lookup within one shelf identifies one copy. An unconstrained join on number alone could pair unrelated copies.

The [compiler experiment](src/lib.rs) lowers a LinqR join over two occurrences of the same model. It receives each occurrence’s storage choice back from the compiler. The catalog has no local filter. A shelf requires its own bound key in its input CTE. This comparison can identify copies on the same shelf. A cross-shelf comparison needs an author to define what equality means.

The [compiler checks](tests/questions.rs) exercise missing and conflicting bindings without a driver. The [relational consumer](../relational/tests/inputs.rs) runs the compiled statement on SQLite and PostgreSQL, including local key collisions, an empty shelf and a self join. This is evidence for physical binding. Managed record operations still accept one input.
