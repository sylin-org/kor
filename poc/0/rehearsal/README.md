# Training exercises

Add `rehearsals()` to the host. Run ordinary work with `app.scope(work).with(exercise(42))`. Every exercise gets its own table suffix. Returning to exercise 42 continues the exercise. The host chooses persistence and cleanup. No copy of production data is implied.

The [standalone exercise](tests/standalone.rs) installs the contributor around an unchanged [checklist](../checklist/README.md). Under ordinary use there is no suffix. The [joint exercise](../registry/tests/registry.rs) adds a suffix to a name that already carries an independent prefix. Leaving either scope removes only its contribution.
