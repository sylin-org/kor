# A recycle bin for managed records

Install `.with(archive::<Ticket>())` on the host. A writer can call
`ticket.archive().await?`. Ordinary questions then leave the ticket out.

Grant `InspectArchive` in a trusted scope for `Ticket::archived()` or
`Ticket::including_archived()`. Grant `Restore` for `ticket.restore().await?`.
Neither grant changes the partition or a row permit. Granting one does not
grant the other.
