# PoC 0 / P1 staffing rule

An assigned ticket uses one slot from its assignee’s capacity. A resolved ticket can keep its assignee and free the slot. Reporting a ticket uses no capacity.

The [staffing contributor](src/lib.rs) reuses `Ticket::assigned()` from [the domain](../domain/src/lib.rs). The [collection test](tests/staffing.rs) checks which fields the rule names and which tickets it counts.
