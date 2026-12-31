# A library in a directory

`kor_storage_file::open(directory).await?` opens or creates a [library](../../pillars/kor-storage/README.md). Give it a private, application-owned directory. Keep the 16-byte `.kor-library` marker with its files across restarts. Copying the marker into an unrelated store would make it appear to be the same namespace.

The provider fills and syncs a temporary file in that directory, then publishes it under the requested version without replacing an existing file. The `native-copy` default uses `std::fs::copy` for the fill. Turning that feature off exercises the streamed path. The [tests](src/lib.rs) cover competing openers and writers, a failed read after a prefix, and a damaged marker. These checks assume a trusted directory and a local filesystem. They do not establish durability across power loss.

## Private partitions

`library.access(owner).await?` gives one owner a private library with its own identity. Every clone, active worker and open reader holds a shared lock. The last one to finish releases it. Partitions cannot create further partitions.

For cleanup, drop those handles and call `library.maintain(owner).await?`. The exclusive lock covers other processes too. Conflicting requests return `WouldBlock`. While holding the guard, inventory every version the owner still needs, including pending work. Run the blocking `guard.retain(&live)?` on a worker. Its count includes one per unreferenced version removed and one per abandoned staging file removed. Dropping the guard reopens access.

The adapter reserves `.kor-` followed by the owner's 32 lowercase hexadecimal digits. Keep the partition's `.kor-library` and `.kor-lock` files in place. Cleanup visits only regular files in that partition with version names or the staging prefix `.kor-stage-` and 16 alphanumeric characters. It skips links, subdirectories, other owners and the public root. A [process test](src/partition/tests.rs) interrupts a writer and checks that the next cleanup removes its unfinished file.
