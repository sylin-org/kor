# PoC 0 / P1 staffing rule

An assigned ticket uses one slot from its assignee’s capacity. A resolved ticket can keep its assignee and free the slot. Reporting a ticket uses no capacity.

The [staffing contributor](src/lib.rs) reuses `Ticket::assigned()` from [the domain](../domain/src/lib.rs). The [SQLite and PostgreSQL tests](../relational/tests/capacity.rs) give Jo one occupied slot. She can report a second ticket. Assigning it to her fails until her first ticket closes, even when the caller cannot see it.
