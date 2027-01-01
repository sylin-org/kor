# The complete application experience at 1 km

[Vision](../../VISION.md) · [First ticket](../../README.md) · [Who decides?](../architecture/ownership.md)

This is a product hypothesis for KoR, a general-purpose Rust meta-framework. The capabilities below span the [roadmap](../plans/delivery.md). The examples illustrate the experience we want to test.

## The test of a meta-framework

A developer should be able to make a useful application today without knowing which capabilities it will need next year. A contributor should be able to add a useful capability next year without knowing which applications people wrote today.

Picture a subscription business that grew from a local list into a service used by several independent associations. A new reporting contributor arrives after the original team has left. Can it answer “how many automatic renewals are due in each chapter?” using the same definition the billing worker uses? Can a maintainer discover that the report will change when the business changes its policy? Can the chapter manager see just their chapter?

Those three questions test reuse, understanding and authority together. The first is cheap to demonstrate in a sample. The other two tell us whether the application can grow safely.

## Follow one application through a change of ownership

### The first useful afternoon

An association keeps track of subscriptions. A volunteer needs to enter one, correct a renewal date and see which subscriptions are due. The first author needs a short route from an empty project to a working local application, including choosing a store, starting it, finding its data and reopening it tomorrow.

The [first foundation exercise](../plans/f0-root-scope.md) installs one definition directly in one app and inside a larger composition in another. Each `App` establishes its own root scope. The [first save](support.md#save-a-todo) assumes a configured store. The goal is a useful first run with zero configuration wherever the application's intent is clear. Count every explicit step while that path is still being built.

### The first business decision

People ask two different questions. “Whose subscription is due?” drives a staff list. “Which subscriptions may we renew automatically?” also depends on consent. Keep those decisions connected and separately named.

```rust
impl Subscription {
    pub fn due(&self, day: i32) -> bool {
        self.active && self.renewal_day <= day
    }

    pub fn can_auto_renew(&self, day: i32) -> bool {
        self.due(day) && self.auto_renew
    }
}
```

This sketch uses a business day number to keep the example small. The association chooses when a new business day starts. A scheduler can run the question for that day. A live list also needs a refresh when the day changes, even if nobody writes a subscription. The clock is a real input. Whether the exact parameterized method syntax works on a generated proxy is an implementation question.

A staff member can review due subscriptions. An automatic run selects candidates, then checks eligibility again when acting. The predicate describes eligibility. Charging a customer, recording a renewal and handling an uncertain payment outcome each have their own obligations.

### Growing the service

Read down the table as one application changing over time. At each step a developer makes a real choice and keeps earlier work.

| New request | What the author decides | What a good experience preserves |
| --- | --- | --- |
| “Give me tomorrow's list on my laptop.” | Choose a business day and use the local store. | The same due rule works in a unit test and a stored query. |
| “Let staff work from a shared dashboard.” | Choose the visible fields, scope and who can watch. | The staff list and live updates use the same membership rule. Revoked access stops delivery. |
| “Run eligible renewals overnight.” | Define the operation, schedule, recovery expectations and payment provider. | Interactive and scheduled execution honor the same automatic eligibility check. A restart cannot silently turn an uncertain charge into another charge. |
| “Send payment confirmation and keep a copy.” | Decide which committed event authorizes a notification, what to retain and who may download it. | The stored payment confirmation, delivery and retries refer to the same renewal. A cached copy respects the same access boundary. |
| “Help staff answer renewal questions.” | Approve inputs, model routes and human review of drafts. | A draft is separate from sending it. An unavailable model leaves staff able to work. |
| “Give partners and their agents access.” | Publish a view and selected actions with explicit grants through HTTP or MCP. | An agent can preview an authorized action. The application checks permission again when applying it. |
| “A second association wants to join.” | The solution owner chooses [Tenancy](../architecture/tenancy.md), allocates resources and arranges any transfer of existing data. | Sign-in establishes the session's settings. Jobs, views, caches and tools inherit applicable choices. The application code stays unchanged. |
| “Move from a laptop to shared infrastructure.” | Choose providers, migration checks, operational limits and a rollback plan. | The application can explain an incompatible provider before relying on it. Existing business tests still apply. |
| “Use local services where available.” | Opt into discovery and select trusted services for specific purposes. | Discovery can offer another route. Removing the optional integration leaves independent work usable. |
| “Our support team needs a new report.” | Choose audience, grouping, time basis and acceptable freshness. | A later contributor can consume an existing question. If the report needs historical facts, it must establish that they were retained. |

Some work can grow by composition alone. Some requires new code, data migration, operational commitments or consent. Making those costs predictable is part of the experience.

### A different maintainer takes over

Six months later, give a new developer and a fresh coding agent the same ticket in separate trials.

> Customers with an outstanding payment must stop renewing automatically. Keep them on the staff list. Staff with the existing permission may still renew them manually.

Assume the outstanding balance in this example is authoritative on the subscription. If it lives in a separate billing service, the design must account for that change in ownership and freshness.

```diff
 pub fn can_auto_renew(&self, day: i32) -> bool {
-    self.due(day) && self.auto_renew
+    self.due(day) && self.auto_renew && self.outstanding_cents == 0
 }
```

The change is small because the decisions were named well. The proof that the change is correct is larger.

| Situation | Expected outcome |
| --- | --- |
| Due, opted in, no outstanding balance | Remains eligible. |
| Due, opted in, outstanding balance | Remains on the staff list. Leaves automatic selection. Authorized manual renewal still works. |
| Already queued when a balance appears | Recheck at execution before committing to the charge. Keep the original requested action. |
| A provider has already accepted a charge | Reconcile that outcome. A rule deployment cannot undo it. |
| A partner can see the due list only | Preserve the limited view. No payment detail or new eligibility explanation is implied. |
| The next business day starts without any writes | The list reflects the new day at its promised refresh time. No accidental historical run occurs. |

The maintainer should be able to find the decision, list the known consumers, identify the uncertain ones and demonstrate these outcomes. An explanation tool could point to the configured job and report. It must say where custom code or an external side effect limits what it can infer.

## What can be reused?

The table describes possible uses by installed capabilities. Each use needs a suitable binding. Installing a component never grants access by itself.

| Declaration | Data and live views | Jobs and workflows | HTTP, MCP and AI | Review and verification |
| --- | --- | --- | --- | --- |
| Entity | Save a subscription and follow permitted changes | Identify the subject of work | Supply a chosen representation | Inspect fields and identity |
| Rule | Query or watch who qualifies | Select and recheck candidates | Constrain a published query or approved context | Compare supported predicates and show a counterexample |
| Invariant | Enforce a declared rule on the writes it covers | Refuse a result that violates that rule | Apply it at each entry point that requests the operation | Audit supported rules and test failures |
| Command | Request a transaction when the change must be indivisible | Submit, retry or coordinate explicit steps | Offer an authorized action and preview | Exercise the same operation on disposable state |
| View | Limit the answer and its visible changes | Bound a payload | Choose exactly what leaves the application | Test disclosure when permissions change |
| Event | Record an occurrence with the change | Initiate a consequence | Feed an explicitly chosen integration | Trace delivery, replay and duplicate handling |

The fifth law matters in every cell. Reuse a named question where it is enough. Preserve an ordinary Rust function where no inspection is required. Add a connection only for a real use. A simple Todo application owes nothing to billing, AI, discovery or distributed coordination.

The [sixth law](../../VISION.md#developer-sovereignty-in-practice) asks who makes the decision. If the chapter's directory supplies an office address for the contact field, use the office address. The nightly renewal notice can still use the member's own address. Installing another reporting contributor must leave both choices intact.

## What a contributor should be able to do

Take the reporting example. A contributor should need to understand a supported question, its authorized source, grouping and freshness. They should be able to test it against an unrelated support queue. They should never need to teach KoR core what a chapter, renewal or ticket means.

The contributor owns how reports are prepared, how much work they may consume, what happens when a source cannot answer and how a user can investigate an incomplete report. The application owns which report is wanted. The framework resolves the applicable names and settings for each use. The provider supplies native operations and validates its constraints. The host decides what is installed and configured. Exposing the report requires permission.

A useful deletion test is to remove reporting. The nightly renewal job and the staff list must continue to work. If the business explicitly requires an audit report before a run, the missing guarantee must block that run with an explanation. The application chooses whether that dependency exists.

## How we will judge the experience

The five [product promises](../../VISION.md#five-promises-to-application-authors) give us practical questions.

| Promise | Evidence to seek |
| --- | --- |
| Start remarkably small | All files, steps and decisions needed for a useful first run, including configuration, the first failure and reopening the application. |
| Grow without starting over | A sequence of small changes. Identify existing code that had to change, migrations, downtime and previously optional services that became mandatory. |
| Express business knowledge once | An edit to automatic eligibility has one authoritative location. Enumerate the consumers and prove that manual behavior survives. |
| Inherit rigorous engineering | Revoke a grant, interrupt a job and remove a provider. Test one deliberately broken implementation. A smaller diff never compensates for a broken guarantee. |
| Understand what you built | Ask a newcomer to predict affected behaviors before editing. Compare the prediction with the actual outcome and record how much context they needed. |

Measure human time, help and misunderstandings separately from a coding agent's input, output, tool results and repair turns. Count generated code when a maintainer needs to inspect it. Measure a running assistant's tool descriptions and responses separately again. Compare equivalent outcomes with an idiomatic Rust application, including comparable tests and recovery behavior. Until those trials exist, these are hypotheses.

[Independent review brief](../study/2026-12-29-preliminary/kor-application-experience-1km-review-prompt.md) · [Scope of the product](../study/2026-12-29-preliminary/kor-capability-study.md) · [Delivery and validation](../plans/delivery.md)
