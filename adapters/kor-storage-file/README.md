# A library in a directory

`kor_storage_file::open(directory).await?` opens or creates a [library](../../pillars/kor-storage/README.md). Give it a private, application-owned directory. Keep the 16-byte `.kor-library` marker with its files across restarts. Copying the marker into an unrelated store would make it appear to be the same namespace.

The provider fills and syncs a temporary file in that directory, then publishes it under the requested version without replacing an existing file. The `native-copy` default uses `std::fs::copy` for the fill. Turning that feature off exercises the streamed path. The [tests](src/lib.rs) cover competing openers and writers, a failed read after a prefix, and a damaged marker. These checks assume a trusted directory and a local filesystem. They do not establish durability across a power loss or cleanup after abrupt process death.
