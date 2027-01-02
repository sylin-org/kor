# What a restart changes

[ADR 025](../../architecture/configuration.md) places assignments in the contributor. The [SQLite restart test](../../../poc/0/databases/tests/isolation.rs) uses separate processes in a temporary directory. They share only the files.

The executable creates `TenancyApp.sqlite` on first use. It stores a note and a print resolution. With the contributor installed and no allocation, the same application opens the same file. Sessions use `shared.sqlite` with a prefix and `private.sqlite` with ordinary names. Retiring the private destination yields an unknown-store error.

Restarting without the contributor reads the original note and setting. A host configured explicitly for the private file can read its records. Restoring the shared assignment finds the original shared note. The test compares all three files byte for byte across removal and restoration.

A host’s credentials and the deployment determine which files it can open. A database address carries no independent access decision. The [registry](../../../poc/0/registry/README.md) can refuse an assignment before starting a session.
