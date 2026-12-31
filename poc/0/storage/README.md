# Copy the same version two ways

Run from the repository root with a writable `target` directory.

```sh
cargo test --locked --manifest-path poc/0/Cargo.toml -p p2-storage
cargo test --locked --manifest-path poc/0/Cargo.toml -p p2-storage --no-default-features
```

An [independent caller](tests/copy.rs) counts reads through the public provider interface. A native copy and a collision open no streams through that interface. Without the optimization, Storage opens one stream per attempt. Both paths preserve the winner's bytes and length. Two independently opened libraries race to claim the same name. A request that forbids transfer between bindings fails before either side does any work.
