# Security at KoR

## Report a concern privately

Email **security@sylin.org** or use [GitHub private vulnerability reporting](https://github.com/sylin-org/kor/security/advisories/new). Please keep suspected vulnerabilities out of public issues, pull requests and discussions. If you're unsure whether a problem could expose data or allow an unauthorized action, start privately.

KoR is in [Prelude](VISION.md#prelude). There is no released runtime yet. A design example that could let one tenant read another's records is worth reporting now. A small counterexample is enough.

- Point to the document, commit or affected version. Include the relevant provider or transport if known.
- Tell us what the application author allowed, who was acting and what they could see or change.
- Share the smallest example you can, using invented records and redacted logs. Leave out credentials, private keys and customer data.
- Let us know whether the issue is already public.

We aim to acknowledge private reports within five business days. We'll coordinate disclosure and fixes with the reporter, using GitHub Security Advisories and the RustSec advisory database where applicable. Use the [issue tracker](https://github.com/sylin-org/kor/issues) for ordinary bugs without a security impact.

## Who decides what is allowed?

The application author decides what a caller may do. The [design](docs/architecture/decisions.md) asks each contributor to honor that choice, including contributors added later.

A partner directory includes a phone field. The application marks it `#[protected]`. A conventional REST response masks the number for readers without phone access. The application can supply the branch number, its own mask or the original value for this audience. That answer should arrive unchanged. The stored number, other audiences and permissions to filter or edit remain independent.

Sending `show_original=true` gives a partner no extra rights. Report a missing default mask, a caller bypassing a restriction or an answer reaching the wrong audience. See [developer sovereignty](docs/architecture/developer-sovereignty.md) for the distinction between a hint and an explicit commitment.

## Where a failure matters

| The application promises… | A failure worth reporting |
| --- | --- |
| Each branch sees only its own records. | A join, count, search, export, cache hit, diagnostic or tool result reveals another branch's data. Filtering after pagination can expose even the presence of a hidden row. |
| Supervisors can read a limited view. | A conflict reveals whether a hidden ticket exists, a revision discloses a private edit, or a limited response can be submitted as a complete replacement. |
| Access ends when membership ends. | A watch delivers a buffered item after revocation, or a worker commits using expired authority. |
| Assignments respect the last available slot. | A tool, direct save, restore or competing worker can bypass the limit. The check must include relevant assignments the caller cannot see. |
| A saved edit applies to the version that was read. | A stale edit wins after deletion and recreation, a restore happens implicitly, or an old writer bypasses a newer store contract. |
| Customer text may go only to an approved destination. | A model fallback, trace, log, cache or stored derivative sends it elsewhere. A discovered provider has gained access without an application choice. |

A contributor can participate in several of these promises. For example, a search index can retain content, expose matches and send a query to a model. Each use needs its own justification. Receiving a value for one operation grants no additional authority to publish it.

## Responsibilities in the proposed design

- **Application authors** choose trusted in-process code, including third-party contributors. They decide which operations to publish, what each audience may receive and which providers may process the inputs. KoR does not sandbox Rust code linked into the application.
- **Contributors and adapters** carry the chosen scope through queries, writes and background work. They check access before a refresh and again before delivery. They must explain and refuse a commitment they cannot honor. An HTTP route, an MCP tool and a job using the same operation inherit its business constraints.
- **Hosts and operators** configure authentication, TLS, timeouts, request limits, service credentials and key custody. Keep development personas and diagnostics out of production. Discovery through an optional integration such as Koi still requires explicit activation and authorization.
- **Store owners** control access outside KoR. Cooperating writers must check current store contracts. A direct database client can bypass application code. Protect independent stores, backups and worker credentials accordingly.

The [delivery plan](docs/plans/delivery.md) includes bounded query inputs, parameterized storage operations, opt-in encryption at rest and local processing by default for protected model inputs. Remote processing requires an application choice. A classification hint alone promises neither encryption nor isolation. KoR's own crates are required to forbid unsafe Rust. Dependencies and native drivers have their own review surface.

For the precise checks, see [managed reads](docs/architecture/decisions.md#reading-an-entity), [writes and concurrency](docs/architecture/decisions.md#saving-a-value), [sensitive inputs and outputs](docs/architecture/decisions.md#sensitive-inputs-and-outputs) and the [first acceptance cases](docs/plans/delivery.md#m0-acceptance-cases).

## Supported versions

There are currently no published versions to patch. Once pre-1.0 releases begin, security fixes will ship in new crate releases. During Prelude only the latest revision will receive fixes.
