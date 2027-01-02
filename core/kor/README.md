# Composing modules with KoR

## Give a model an identity

Enable `entity` on `kor`. That is the only dependency the [domain crate](../../poc/0/domain/Cargo.toml) needs. Its models, rules and views all use KoR’s re-export of LinqR.

```rust
# #[cfg(feature = "entity")]
# fn example() -> Result<(), kor::linqr::EvalError> {
use kor::prelude::*;

#[entity]
pub struct Todo {
    pub title: String,
    pub done: bool,
}

let todo = new!(Todo { title: "Pack the orders".into(), done: false });
let id: Id<Todo> = todo.id;
let text = id.to_string();
assert_eq!(text.parse::<Id<Todo>>().unwrap(), id);
let items = vec![todo];
assert_eq!(items.find(id)?.unwrap().title, "Pack the orders");
# Ok(())
# }
# fn main() {
# #[cfg(feature = "entity")]
# example().unwrap();
# }
```

`new!` supplies a fresh UUIDv7. Reserve one directly with `TodoId::fresh()` to link values before construction. Use a literal when you already have the key. Declare an `id` field or put `#[key]` on a business key such as `code: String` and KoR keeps that type. Several marked fields form one composite key in declaration order.

The [model crate](../../poc/0/domain/README.md) runs the same rule against a value and a collection without a host. Native generation uses the system clock and randomness. For `wasm32-unknown-unknown` the generator uses JavaScript time and Web Crypto. The portable build without `entity` needs neither.

An operation that retries the same sequence of allocations can keep one `RetryIds::default()` and use `app.scope(work).with(ids.attempt())` for each attempt. The [retry cases](tests/identity.rs) cover nested work and two hosts. Retries in another process need durable state beyond this in-memory sequence.

### Describe a value inside a record

```rust,ignore
#[value]
pub struct Draft {
    pub summary: String,
    pub note: Option<String>,
}

#[entity]
pub struct Article {
    pub title: String,
    pub draft: Option<Draft>,
}
```

`#[value]` makes a named struct queryable without assigning it an identity. Both attributes retain the author's field paths, including [nested fields excluded from queries](../../poc/0/domain/tests/embedded.rs). A family can check that it accounts for every field before offering an editable record. The relational family handles required embedded values. It still needs a way to distinguish an absent parent from present values with empty children.

Use `#[value]` on a unit enum like [Stage](../../poc/0/domain/src/support.rs) to compare it on a value and in a LinqR collection query. KoR supplies `Clone`, `Copy`, `Debug`, `PartialEq`, `Eq` and `Queryable` for that enum. Put `#[value]` above your own `#[derive(...)]` so it can skip traits you already supply. The [relational family](../../poc/0/relational/tests/symbols.rs) stores the LinqR symbol name.

### Write one predicate

```rust
# #[cfg(feature = "entity")]
# {
use kor::prelude::*;

#[entity]
struct Parcel {
    id: i64,
    weight: i64,
}

#[entity]
impl Parcel {
    pub fn heavy(&self) -> bool { self.weight > 20 }

    /// A parcel needs a positive weight.
    #[must]
    fn weighed(&self) -> bool { self.weight > 0 }
}

#[view(Parcel)]
struct Label { id: i64 }

let parcel = Parcel { id: 12, weight: 23 };
assert!(parcel.heavy());
let parcels = vec![parcel];
let labels = parcels.query(|p| p.heavy()).select(Label::project).all().unwrap();
assert_eq!(labels[0].id, 12);
# }
```

Use `#[entity] impl` for plain `&self` predicates that LinqR can also run as a query. Keep mutations such as [assign](../../poc/0/domain/src/support.rs) in an ordinary `impl`. The predicate works without a host. Put invariants for one model in one annotated block. `#[must]` rejects a failing proposal. `#[should]` reports advice. A bare marker uses the method name as its code and the doc comment as its description. Give an external code explicitly if it must survive renaming, as in `#[must("positive", "Weigh the parcel first.")]`.

`Parcel::model_policy()?` asks LinqR for the declared checks. The [generated binding](src/declared.rs) chooses this at the concrete model. An entity without declarations supplies an empty policy. A generic host can therefore accept either model with the same `T: Entity` bound. [Data](../../pillars/kor-data/README.md#what-participates) combines them with the host's contributions. `#[view(Parcel)]` selects fields by name. For an optional embedded value, use [a dotted source path](../../poc/0/domain/README.md#choose-the-fields-in-a-view) and keep the optional output type.

### Mark a field for a delivery contributor

```rust
# #[cfg(feature = "entity")]
# {
use kor::prelude::*;

#[value]
struct Draft {
    #[protected]
    summary: String,
    approved: bool,
}

#[entity]
struct Article {
    draft: Option<Draft>,
}

assert!(Article::is_protected(&["draft", "summary"]));
assert!(!Article::is_protected(&["draft", "approved"]));
# }
```

A contributor can pass `&column.path` directly. Use Rust field names, even when a database column has a different name. Mark the parent to include its declared children. Unknown paths return `false`, which says nothing about permission.

The field stays a regular `String`. The hint changes no query, write or schema. A delivery contributor can choose a default presentation. The application can still [supply its own text](../../poc/0/relational/tests/protected.rs).

## Start an application

Enable the `launcher` feature on your `kor` dependency. If your contributors already declare the work to run, this is the whole entry point.

```rust
# #[cfg(feature = "launcher")]
kor::main!();
# #[cfg(not(feature = "launcher"))]
# fn main() {}
```

Add a compatible contributor such as `kor-scan` or `acme-kor-counter` to the application's dependencies. Each exports a public `module()` that returns a `kor::Module` or a value convertible into one. KoR lists the modules that loaded on standard error, runs explicit startup work and awaits cleanup. An idle provider stays idle. A command that has finished its work exits.

Give your own application a module or a body when it has more to do. A service can await its stop signal inside the body.

```rust
# #[cfg(feature = "launcher")]
fn module() -> kor::Module {
    kor::Module::new().with(String::from("ready"))
}

# #[cfg(feature = "launcher")]
kor::main!(with = module(), async |app| {
    let message = app.run(|text: &String| text.clone())?;
    println!("{message}");
    Ok(())
});
# #[cfg(not(feature = "launcher"))]
# fn main() {}
```

Use `kor::main!(quiet)` for a silent launch. `kor::main!(async { ... })` accepts a body returning `Result<(), Box<dyn std::error::Error>>`. A startup or body error still runs cleanup. The launcher drives one future on the calling thread. For an existing runtime or an I/O reactor, embed the application.

## Use your own runtime

Already have an executor? Give KoR the work that defines the lifetime of your application. A command returns when its work is done. A service can wait for the host's stop signal.

```rust
use kor::{App, Module};

async fn serve(inbox: Module, stop: impl Future<Output = ()>) -> Result<(), Box<dyn std::error::Error>> {
    let mut app = App::builder().with(inbox).build()?;
    app.launch(async |app| {
        println!("Loaded {} modules", app.modules().len());
        stop.await;
        Ok(())
    }).await
}
```

`launch` works with every optional feature turned off. It starts the requested work, runs the body in the application's scope and awaits shutdown before returning success or an error. A failed start skips the body. The caller drives the future and decides what to print. The native launcher uses this same operation.

Return the launch result directly or give the body your result type with `async |app| -> MyResult { ... }`. The error type must accept `RunError` and `ScopeError`. Release leases before the body returns. If you drop the future or catch a panic, the app remains yours. Await `app.shutdown()` to finish cleanup. For separate startup, retry and shutdown decisions, use `app.start()`, `app.scope(work)` and `app.shutdown()` directly.

## Choose what participates

With `discovery` enabled, `kor::app!()?` gives an embedding program a composition it can extend, configure or narrow. The launcher includes this feature. An explicit builder needs no features.

```rust
# #[cfg(feature = "discovery")]
async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut app = kor::app!()?.build()?;
    app.launch(async |_| Ok(())).await
}
```

- Only active direct normal dependencies whose **local Cargo key** contains the lowercase segment `kor` followed by another name participate. `kor-queue` and `team-kor-queue` qualify. `kor`, `mykor-queue` and `team_kor_queue` stay out. Build, development and transitive dependencies stay out unless a contributor explicitly composes a prerequisite.
- A plain dependency alias opts out. Use `kor::app!(without = ["team-kor-queue"])?` to omit a key from just one host. For a custom Rust library name, supply a Cargo alias that resolves to the library. A matching crate without `module()` fails at compile time.
- Direct keys are installed in sorted order. They retain their full names for `select::<T>("team-kor-queue")`. The usual ambiguity rules apply. A matching name never elects a provider or publishes an endpoint.
- Optional features and target `cfg(...)` predicates gate the generated calls. Matching entries under exact target triples or crate-local predicates such as `cfg(test)` require a plain alias or exclusion and explicit composition.

For each participating key, KoR calls `module()` once. A contributor returns a value convertible into `Module`. A library that supplies shared types or algorithms can export `pub use kor::library as module;`. It contributes no installation or entry in the host inventory.

Pass host choices to `kor::app!(using = [queue, dispatch])?`. You can combine `using` and `without`. Setup expressions run once in the caller’s scope and can use local values, `?` and `.await`. After discovery KoR calls `setup.install(app)` in list order. The [console example](tests/launch/tests/discovery.rs) adds two sections independently of the optional banner provider.

A contributor that needs private types during assembly can export a `kor::Setup` inside its module. The builder applies visible setups before resolving the graph. A setup declares inputs for the host. It has no access to running services.

For explicit composition of a typed contributor, use `app.with(kor::Module::from(vendor::module()))`. Passing the typed value straight to `with` would register the value itself.

## Run a Rust function

Start with a function that does the work. Give the application the values it needs and ask it to run the function.

```rust
use kor::App;

struct Batch(Vec<u64>);

fn total(batch: &Batch) -> u64 {
    batch.0.iter().sum()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app = App::builder().with(Batch(vec![3, 5, 8])).build()?;
    assert_eq!(app.run(total)?, 16);
    Ok(())
}
```

To reuse a group of inputs across applications, put them in a `Module`. Each application owns its own root scope. Explicit composition works with default features and needs no launcher.

## Borrow a contribution

A contributor can ask for an ordinary Rust reference. The parameter tells KoR which type to look for. The same function works in a program that has never heard of KoR.

```rust
use kor::{App, CompositionError, Module};
use std::net::{Ipv4Addr, SocketAddrV4};

struct Port(u16);

fn loopback(port: &Port) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::LOCALHOST, port.0)
}

fn main() -> Result<(), CompositionError> {
    let app = App::builder().with(Port(8080));
    let address = loopback(app.get()?);

    // A second contributor can offer the result to the rest of the app.
    let network = Module::new().with(address);
    let app = app.with(network);
    assert_eq!(app.get::<SocketAddrV4>()?.port(), 8080);
    Ok(())
}
```

`get` searches the chosen subtree for exactly one match. If none or several exist, the call returns a `CompositionError`. Use `app.values::<T>()` when you want every match in declaration order.

## Publish a contributor

For one function, return `Module::new().with(provide(my_function))` from `pub fn module()`. Attach `.package(kor::package!())` inside your crate to supply Cargo display fields. A plain `ModuleDescriptor` can override any of them. A field left out of both stays empty.

For several interfaces on one owner, write each implementation once. The generated factory includes the package information. The first request constructs the instance. A second installation gets its own instance.

```rust
use kor::{App, ModuleDescriptor};

trait Health: Send + Sync { fn healthy(&self) -> bool; }
trait Count: Send + Sync { fn count(&self) -> usize; }
struct Documents(Vec<u32>);
struct Index(Vec<u32>);

impl Index {
    fn build(docs: &Documents) -> Self {
        let mut ids = docs.0.clone();
        ids.sort_unstable();
        ids.dedup();
        Self(ids)
    }
}

kor::module! {
    descriptor = ModuleDescriptor {
        name: Some("Search"),
        ..ModuleDescriptor::EMPTY
    };
    from Index::build;

    impl Count for Index {
        fn count(&self) -> usize { self.0.len() }
    }
    impl Health for Index {
        fn healthy(&self) -> bool { !self.0.is_empty() }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app = App::builder()
        .with(module())
        .with(Documents(vec![8, 3, 5, 3]))
        .build()?;
    assert_eq!(app.modules().len(), 1);
    assert!(app.role::<dyn Health>()?.healthy());
    assert_eq!(app.role::<dyn Count>()?.count(), 3);
    Ok(())
}
```

Remove `Documents` and `build()?` tells you what's missing. With the documents in place, asking for health builds the index. Counting then reads the same three distinct IDs. The application never needs to name `Index`.

`from Index::build;` takes the same `&T`, `Option<&T>` and `Vec<&T>` parameters as `provide`. A local setting can supply an ordinary `&T`. If you install Search twice, choose the inputs for each copy at build time. You can still choose which copy to use on each call.

A caller and a constructor can use the same temporary provider. Each gets a value from its own scope, so the first caller's settings cannot become shared defaults. If you request the role at startup, the host retains one result per provider and shares it across startup requests.

Write `managed from Index::build;` if the owner implements `Lifecycle`. With no dependencies you can use an expression such as `Index(Vec::new());` or `managed Index::new();`. Omit the descriptor if the package already says enough.

The constructor returns the owner directly. If an input can fail, supply it with `acquire` and request the role with `app.run` or `app.role`. You can retry after a failed acquisition.

Use dyn-compatible `Send + Sync` interfaces inside the block. An async method can return a boxed future. Other implementations remain ordinary Rust. A role handle is an `Arc` and can outlive the host. The contributor decides what its methods do after shutdown.

### Imports in F11.1

Keep writing `use kor::{App, Module, provide};` for ordinary composition. If you used secondary types at the crate root in F11, change their imports as follows.

| When you need | Import |
| --- | --- |
| Inventory and explanation rows or choices | `kor::explain::{ModuleInfo, InstallationInfo, Selection, RequirementInfo, Explained}` |
| Explicit change kinds and listener handles with `watch` | `kor::watch::{Change, Listener}` and use `Change::Entered`, `Change::Modified` or `Change::Exited` |
| Startup rendering with `report` | `kor::report::{Banner, BootReport, BootSection}` |

For `CompositionError::Setting` and `RunError::Observation`, match `{ path, source, .. }` if you only need the original fields. The display message includes the installation and, where known, the declaration site. A failure reported later by a source can lack that site.

## See what loaded

`app.modules()` returns one owned row per installation. Its LinqR queries work after the host is gone. Use the installation number and path to relate a module to its capabilities. Its dependency key, package name, display overrides and placement are independent.

Enable `report` to read or render a startup report on your own. The `launcher` feature includes it. A contributor that supplies only a section or a renderer can depend on `report` alone, with no executor or Cargo discovery.

`app.report()` adds the application's heading and visible `BootSection` values, including sections already built by `assemble`. `app.banner()?` renders it. Supply a plain `Banner` value to replace the default. Reading these facts skips status hooks, constructors and provider calls. A loaded module can still be idle or fail to start. The [session example](../../poc/0/databases/tests/interests.rs) uses the same installation IDs to report configured interests at boot and actual listeners at sign-in.

```rust
# #[cfg(feature = "report")]
fn module() -> kor::Module {
    kor::Module::new().with(kor::report::Banner(|report| {
        format!("Loaded {} modules\n", report.modules.len())
    }))
}
```

## Reuse a definition

Make a fresh group per installation. Give the groups names only when the distinction matters.

```rust
use kor::{App, CompositionError, Module};

struct Port(u16);

fn listener(port: u16) -> Module {
    Module::new().with(Port(port))
}

fn main() -> Result<(), CompositionError> {
    let standalone = App::builder().with(listener(8080));
    let suite = App::builder()
        .with_named("public", listener(8080))?
        .with_named("admin", listener(9090))?;

    assert_eq!(standalone.get::<Port>()?.0, 8080);
    drop(standalone);

    let admin = suite.named::<Module>("admin")?;
    assert_eq!(admin.get::<Port>()?.0, 9090);
    assert_eq!(suite.values::<Port>().count(), 2);
    Ok(())
}
```

Names are exact and local to the parent. Each is a nonempty path segment without `/`. A duplicate sibling name fails at declaration with both call sites. A named lookup checks that one child and its type. It never searches another branch. As with `with`, `with_named` takes ownership of the composition. A failed declaration drops the unfinished composition.

## Keep inputs local

Two regions publish balances. Each uses its own ledger. Both can use the same clock.

```rust
use kor::{App, Module, provide};

struct Clock(u32);
struct Ledger(u32);
struct Balance(u32, u32);

fn region(amount: u32) -> Module {
    Module::new()
        .local(Ledger(amount))
        .with(provide(|ledger: &Ledger, clock: &Clock| Balance(ledger.0, clock.0)))
}

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let app = App::builder()
    .with(Clock(9))
    .with_all([region(10), region(20)])
    .require_all::<Balance>()
    .build()?;

let balances = app.run(|rows: Vec<&Balance>| {
    rows.iter().map(|b| (b.0, b.1)).collect::<Vec<_>>()
})?;
assert_eq!(balances, [(10, 9), (20, 9)]);
assert!(app.run(|ledger: Option<&Ledger>| ledger.is_none())?);
# Ok(())
# }
```

`.local(x)` keeps `x` visible inside the declaring module and its descendants. Use `.local_named("accounting", accounting)` to choose a private module by name within the group. Its exported children stay inside the same boundary. Each provider gets its inputs from where it was installed, even when a different module requests the result.

Use `.locals([media, storage, ai])` for a group of local modules or `.with_all([a, b])` for exported ones. Each item becomes a direct child in iteration order. Like any Rust array, the elements need a common type. For mixed types, chain individual calls.

`get`, `values` and binding respect locality. A local contribution cannot silently replace another visible offer of the same type. Use an explicit choice to break a tie. `installations()` and `structure()` still show the whole tree. Locality governs discovery, and the application controls access.

## Bind a consumer

One module supplies a host address. Another supplies a port. A third author can combine them with a Rust function and offer the result to anyone who needs a socket address.

```rust
use kor::{App, CompositionError, Module, provide};
use std::net::{Ipv4Addr, SocketAddrV4};

struct Port(u16);
struct Scheme(&'static str);

fn address(host: &Ipv4Addr, port: &Port) -> SocketAddrV4 {
    SocketAddrV4::new(*host, port.0)
}

fn url(endpoint: &SocketAddrV4, scheme: Option<&Scheme>) -> String {
    format!("{}://{endpoint}", scheme.map_or("http", |s| s.0))
}

fn main() -> Result<(), CompositionError> {
    let network = Module::new().with(Ipv4Addr::LOCALHOST);
    let server = Module::new().with(Port(8080));
    let app = App::builder().with(provide(address)).with(server).with(network);

    let call = app.bind(url)?;
    assert_eq!(call.run(), "http://127.0.0.1:8080");
    Ok(())
}
```

The parameters are the dependency list. You can still call `address(&host, &port)` directly. Use `provide(address)` when another function should be able to ask for its result. You can offer `provide(url)` the same way.

Here `app.bind(url)` checks just the inputs that lead to `url`. Remove `server` and the error traces the request from `url` through `SocketAddrV4` to `Port`. A missing `Scheme` gives `url` a `None`. If a provider for `Scheme` is present, its own inputs must resolve. With two sources of the same type, a single input needs an explicit choice.

Inspect `call.dependencies()` to see which installation supplied each input and where it was declared. Binding and inspection leave all functions idle. `call.run()` computes each needed result once, even when two functions share it. Run again for fresh results. `app.get()` only borrows installed values.

## Check the application before startup

`build()?` checks the choices the application has committed to and returns an `App`. The same root and installed values survive validation. A helper that accepts an unfinished composition can take an `AppBuilder`.

A weather station reports one local reading alongside the regional average. The author of the report needs one reading for the first number and every reading for the second. The host knows which station is local.

```rust
use kor::explain::Selection;
use kor::{App, LinqSource, Module, Readiness, provide};

struct Reading(i32);
struct Report { local: i32, average: i32 }

fn report(local: &Reading, region: Vec<&Reading>) -> Report {
    let total: i32 = region.iter().map(|r| r.0).sum();
    Report { local: local.0, average: total / region.len() as i32 }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let weather = Module::new().with(provide(report)).require::<Report>();
    let app = App::builder()
        .with(weather)
        .with_named("west", Reading(12))?
        .with_named("east", Reading(24))?
        .select::<Reading>("east")
        .build()?;

    let facts = app.capabilities();
    let chosen = facts.query(|c| c.selection == Selection::Explicit);
    assert_eq!(chosen.query(|c| c.readiness == Readiness::Unknown).count()?, 1);

    let display = app.bind(|r: &Report| (r.local, r.average))?;
    assert_eq!(display.run(), (24, 18));
    Ok(())
}
```

`require::<Report>()` commits the application to being able to produce a report. The signature already describes the readings it needs. If any reading has an unsatisfied dependency, `build()` returns an error and leaves you with no partially built host. Runtime providers stay idle until a call or startup requests them. When a bare requirement and an operation both fail, KoR can name the [consumer and its missing or ambiguous input](tests/plan.rs#L25-L46). A host without that operation still gets the original error.

| In a function | At build time | What the app checks |
| --- | --- | --- |
| `&T` | `require::<T>()` | One source, inferred when unique. |
| `Option<&T>` | Inferred from the signature | No source is fine. A present source must bind. |
| `Vec<&T>` | `require_all::<T>()` | Every source in declaration order, with at least one match. |

`select::<T>("east")` requires one visible `T` under `east`. A module can choose a default relative to itself. Its parent can override that choice with a path such as `"stations/east"`. The outermost choice applies to single inputs in its subtree. Two conflicting choices on one module fail. A path cannot reach into another module's local contributions. A missing or broken choice fails even if `west` works. A vector still receives both. Each provider runs once per invocation.

The snapshot records each offer's type, installation path and origin. For an explicit selection, `branch` names the root child and `selected_at` points to the decision. `all` records participation in a collection even if the same source also fills a single input. `capabilities()` reads managed owners’ status. Offers without an observation report unknown readiness. Use `capabilities_with` to supply your own readiness by installation. Each snapshot stands on its own. Caller access stays with the operation.

### Choose at call time

When the caller decides the destination, declare that choice up front. Building checks that at least one visible, named choice has satisfiable inputs. Other alternatives can remain incomplete. Even a single viable candidate needs an explicit choice at call time. A fixed requirement that depends on a deferred single input fails at build time.

```rust
use kor::{App, CompositionError};

fn main() -> Result<(), CompositionError> {
    let app = App::builder()
        .with_named("west", 12_i32)?
        .with_named("east", 24_i32)?
        .defer::<i32>()
        .build()?;

    let read = |value: &i32| *value;
    assert!(app.bind(read).is_err());
    assert_eq!(app.select::<i32>("west")?.bind(read)?.run(), 12);
    assert_eq!(app.select::<i32>("east")?.bind(read)?.run(), 24);
    Ok(())
}
```

Each choice belongs to one binding. Its dependencies must resolve before the caller can run it. A call cannot replace a fixed choice.

## Combine declarations before startup

Two libraries add file formats to an import tool. A third library owns the menu. It can accept an empty menu and reject duplicate extensions while the application builds.

```rust
use kor::{App, Contribution, assemble};
use std::collections::BTreeSet;

struct Format(&'static str);
struct Menu(BTreeSet<&'static str>);

fn menu(formats: &[Contribution<'_, Format>]) -> Result<Menu, std::io::Error> {
    let mut names = BTreeSet::new();
    for format in formats {
        if !names.insert(format.value.0) {
            return Err(std::io::Error::other(
                format!("Duplicate format at {}", format.origin),
            ));
        }
    }
    Ok(Menu(names))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app = App::builder()
        .with(assemble(menu))
        .with(Format("csv"))
        .with(Format("json"))
        .build()?;
    assert!(app.run(|menu: &Menu| menu.0.contains("csv"))?);
    Ok(())
}
```

`assemble(menu)` sees the plain `Format` values visible where you installed the menu, including declarations added later. Each entry carries its installation ID, path, optional name and declaration site. The menu author decides how to interpret them. A function returning `Format` stays idle, as do runtime acquisitions. Settings and managed resources have their own lifetimes and stay out of the slice.

Build calls the function once per installation, even if nobody requests the menu. Keep it free of side effects. A failure stops the build before any `Lifecycle::installed` callback runs. Retrieve the contributor's error through `std::error::Error::source`. On success, a caller borrows the result as `&Menu`. Adding another format requires a new composition.

If an operation has no menu parameter, add `.context_from::<Menu>()` to the builder. Inside the operation, `Scope::get::<Menu>()?` returns a shared handle to the same menu a bound consumer borrows. With several offers, use `.select::<Menu>("imports")` to choose a named assembly. Build rejects a hidden, ambiguous, deferred or runtime source and a competing root `.context(menu)`. Assembly alone gives no scope access.

Installation callbacks and new operations inherit the result. A scope captured before build keeps its old facts. A nested `.with(other_menu)` shadows the scoped menu while the bound consumer keeps the selected one. Keep mandatory rules behind a private type and prevent callers from replacing them.

Use `provide` for ordinary work on demand. A parameter of type `Vec<&Format>` receives all visible sources, including runtime providers, and requires at least one. Use `assemble` when the declarations themselves must form a valid set before the application starts.

## Review choices before installation

An embedded host can check the actual choice before a contributor opens a resource. The same `Explanation` you get from `app.explain()` describes the resolved application here, without runtime observations.

```rust
use kor::{App, acquire, explain::Explanation};
use std::net::TcpListener;

fn embedded(facts: &Explanation) -> Result<(), Box<dyn std::error::Error>> {
    if facts.why("inbox")?.provider.startup {
        return Err("The embedding host owns the listener".into());
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let _app = App::builder()
        .with_named("inbox", acquire(|| TcpListener::bind(("127.0.0.1", 0))))?
        .build_if(embedded)?;
    Ok(())
}
```

Adding `.on_start::<TcpListener>()` before `.build_if(embedded)` makes this host decline the request. The check runs once after validating inputs and combining declarations. If it succeeds, KoR installs the reviewed choices without resolving them a second time. Ordinary `build()` skips this review and its snapshot. A choice deferred to a call still belongs to that call.

## Ask about a change

Who uses a ledger? What would we lose without storage?

```rust
use kor::{App, LinqSource, provide};

struct Ledger;
struct Report;

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let app = App::builder()
    .with_named("storage", Ledger)?
    .with_named("report", provide(|_: &Ledger| Report))?
    .require::<Report>()
    .build()?;

let ledger = app.of::<Ledger>();
assert_eq!(ledger.providers().len(), 1);
assert_eq!(ledger.consumers().query(|i| i.resolved).count()?, 1);
assert_eq!(app.of::<Report>().requirements().len(), 1);

let change = app.if_removed("storage")?;
assert!(!change.viable());
assert_eq!(change.affected()[0].name.as_deref(), Some("report"));
assert_eq!(change.missing().len(), 1);
# Ok(())
# }
```

`providers()` lists all installations offering the type, including local ones. `consumers()` shows who asks for it. `requirements()` shows what its providers ask for. `app.edges()` returns the complete set of declared inputs and explicit requirements. A collection is one input. Two parameters of the same type are two inputs.

Each row has `candidates` visible to that consumer and `providers` chosen at build time. Both use `Capability.id` values local to this application. An absent optional input has `resolved == true` with no providers. A dormant input has `resolved == false`. Call-specific answers stay with `binding.dependencies()`. Inspecting these choices starts no work.

`if_removed` checks a visible named path and its descendants. `affected()` lists surviving providers whose fixed inputs depend on that branch, directly or indirectly. Losing an optional input can affect a report while leaving the app viable. `missing()` gives the failures of surviving commitments. This is a static check. It leaves the app intact and makes no prediction about runtime health, arbitrary Rust code or individual deferred calls.

## Own work for a call or at startup

An editor wants the latest contents of a document each time it asks for a word count. A batch job wants every step to use the same document. Both hosts can use the same loader and counter.

```rust
use std::{fs, io, path::PathBuf};
use kor::{App, LinqSource, acquire};

struct Document(String);

fn load(path: &PathBuf) -> io::Result<Document> {
    fs::read_to_string(path).map(Document)
}

fn words(doc: &Document) -> usize {
    doc.0.split_whitespace().count()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("README.md");
    let editor = || App::builder().with(path.clone()).with(acquire(load));

    let app = editor().build()?;
    let count = app.run(words)?;
    assert!(count > 0);

    let mut batch = editor().on_start::<Document>().build()?;
    assert_eq!(batch.capabilities().query(|c| c.retained).count()?, 0);
    batch.start()?;
    assert_eq!(batch.run(words)?, count);
    assert_eq!(batch.capabilities().query(|c| c.retained).count()?, 1);
    Ok(())
}
```

`acquire(load)` offers a `Document`. The counter borrows it directly. `app.run(words)` checks every input before opening the file. It releases the document before returning the count. The next call reads the file again.

`on_start::<Document>()` asks the host to retain the document and the provider results it depends on. A reusable module can make this request too. The document stays unopened until requested. An installed owner can do its own work in `Lifecycle::installed` during build. A call made before `start()` owns its temporary results as usual. After a successful start, calls borrow the retained values. Starting again does nothing. Dropping the host releases dependents before their prerequisites.

`require` and `select` check the composition. Neither creates startup work. In a capability snapshot, `startup` marks explicit requests and `retained` marks provider results the host currently owns. Readiness still needs an observation from the owner.

### Where failures go

| The author's intent | Expression | What a failure means |
| --- | --- | --- |
| The consumer handles a result as data | `provide(load)` | The consumer receives `&io::Result<Document>`, including an error. |
| The consumer needs a document | `acquire(load)` | `run` or `start` returns `RunError::Acquisition`. The consumer never runs. |
| The operation itself can fail | `app.run(operation)` | The operation's return value stays intact. If it returns a `Result`, `app.run(operation)??` propagates both layers. |

`RunError::Composition` reports an invalid request before work starts. An acquisition error identifies the owner, type, branch, installation path and declaration site. Use `std::error::Error::source` for the contributor's original error. Earlier acquisitions from that attempt drop in reverse order. A failed startup retains nothing and permits an explicit retry. A failed call leaves earlier startup work alone. Releasing values cannot undo external effects a function already performed.

Use `app.run(f)` or `app.select::<T>("east")?.run(f)` for work that can fail during acquisition. A reusable `bind(f)` promises that its `run()` returns the consumer's own value. It rejects a chain that still needs a fallible acquisition. It can borrow a resource already held by startup.

## Run work in context

A job needs a destination for this export. Another job running on the same executor has its own destination. Put the choice around the work that needs it.

```rust
use kor::{App, Scope, ScopeError};

struct Destination(&'static str);
fn destination() -> Result<&'static str, ScopeError> {
    Ok(Scope::get::<Destination>()?.0)
}

# async fn example() -> Result<(), Box<dyn std::error::Error>> {
let app = App::builder().context(Destination("inbox")).build()?;
let target = app.scope(async {
    destination()
}).with(Destination("library")).await??;

assert_eq!(target, "library");
assert_eq!(app.run(destination)??, "inbox");
assert!(matches!(destination(), Err(ScopeError::Outside)));
# Ok(())
# }
```

Use an ordinary parameter for a dependency. Use `context` for a fact that should follow an operation, such as the application's clock or ID source. A module's `context` supplies its managed resources and their descendants. An operation's `with` changes one fact for that operation. `Scope::get::<T>()` returns a shared handle to the innermost value of that type. A different app starts from its own root. A scope change alone provides no transaction. Request [one commit](../../pillars/kor-data/README.md#save-edits-together) when several database operations must succeed together.

`app.run(f)` and `binding.run()` enter the host for a synchronous call. If the function returns a future, wrap the work that awaits it in `app.scope(...)`. The outer result tells you whether the scope completed. The inner result, if any, belongs to your function.

```rust
use kor::{App, ScopeError};

struct Caller;

async fn export(app: &App, write: impl Future<Output = ()>, deadline: impl Future + Send + 'static)
    -> Result<(), ScopeError>
{
    app.scope(write).requiring::<Caller>().until(deadline).await
}
```

Use `requiring::<T>()` when a missing fact should stop the whole body before its first effect. A timer or cancellation signal supplied by your executor can end the wait with `ScopeError::Deadline`. Dropping the operation cancels it. Each poll and cancellation restores the previous scope, including during unwinding.

To hand a future to another task, pass `Scope::current()?.carry(future)` to your executor. The new task receives the captured facts and its own lifetime. Give it its own cancellation signal if needed. An arbitrary task spawned by an executor inherits nothing from the thread it runs on.

### Let the scope keep a guard

A helper can finish before its work should end. A contributor holding a synchronous Rust guard can give it to the active scope. Watches already do this for you.

```rust
use kor::{App, Scope};
use std::net::TcpListener;

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let app = App::builder().build()?;
app.run(|| -> Result<(), Box<dyn std::error::Error>> {
    let socket = TcpListener::bind(("127.0.0.1", 0))?;
    Scope::keep(socket)?;
    // The port stays reserved for the rest of this operation.
    Ok(())
})??;
# Ok(())
# }
```

Guards release in reverse order. A saved scope carries facts without extending a guard's lifetime. Keep a guard in a local variable if you want to release it sooner. Use `managed` for an owner that needs asynchronous shutdown.

### Share a subject’s scope

If a signed-in user has a branch, carry the user into the operation. Code that needs the branch can read it directly.

```rust
use kor::{App, Scope};

struct User { branch: &'static str }

let app = App::builder().context(User { branch: "East" }).build()?;
let branch = app.run(|| Scope::get::<User>().map(|user| user.branch))??;
assert_eq!(branch, "East");
# Ok::<_, Box<dyn std::error::Error>>(())
```

In a [ticket query](../../poc/0/relational/tests/branches.rs), `Ticket::query(|t| t.branch == user.branch)` selects the user's branch. The application can also ask about every branch or edit a ticket's branch. A field name grants no permissions.

If the deployment must isolate [records and attachments](../../poc/0/partitions/README.md), a contributor can use the same request facts to choose both a Data mapping and a directory of attachment names. A solution owner can separately choose [tenancy](../../docs/architecture/tenancy.md). Core [carries the context](../../docs/architecture/scope-and-destinations.md) for the duration of the operation.

## Share a resource

Two tasks can use the same listener while their work overlaps. Give them the same `Shared` owner. Each task asks for a lease and can drop it independently.

```rust
use kor::{App, Shared};
use std::{io, net::{Ipv4Addr, TcpListener}};

type Inbox = Shared<TcpListener, io::Error>;

# async fn example() -> Result<(), Box<dyn std::error::Error>> {
let inbox = Inbox::new(|| async { TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) });
let app = App::builder().with(inbox).build()?;

let first = app.run(Inbox::lease)?.await?;
let second = app.run(Inbox::lease)?.await?;
assert!(std::ptr::eq(&*first, &*second));
drop(first);
let address = second.local_addr()?;
drop(second);
# Ok(())
# }
```

If you already have the owner, call `inbox.lease().await?`. The first poll starts the opener on the caller's executor. The standard library bind above runs synchronously in that poll. Supply your own asynchronous opener when the operation might block.

Use one owner for each set of callers that may share the result. Different installations can use different credentials or destinations even when they offer the same type. Install the owner directly or retain a factory's result at startup. A factory that constructs a fresh owner on every call gives each call its own listener.

Cancel a pending request by dropping it. Another waiter can finish opening the listener. Cancel the only request and KoR drops the pending opener, so it must be safe to cancel. If opening fails, each waiter receives `LeaseError::Open` with the same `Arc<E>`. A new request can try again. With the plain owner above, requests and leases can outlive the host.

The last user normally releases the value through Rust's `Drop`. For asynchronous cleanup, use `Shared::with_shutdown(open, close)` and await `lease.release().await` on the last lease. The close function handles its own errors. If the lease just drops or the release wait is canceled, call `inbox.drain().await` to finish pending cleanup. A new request also finishes it before reopening. Draining leaves live leases alone. KoR runs no background executor, so dropping every handle can abandon unfinished cleanup.

### Retry a temporary failure

Suppose another process still has the port you need. You know which signal means the port is free. Put that choice on the resource once, so every caller can keep using `lease().await?`.

```rust
use kor::Shared;
use std::io::ErrorKind;
use std::net::{SocketAddr, TcpListener};

fn inbox<F: Future<Output = ()> + Send + 'static>(
    address: SocketAddr,
    port_released: impl Fn() -> F + Send + Sync + 'static,
) -> Shared<TcpListener, std::io::Error> {
    Shared::new(move || async move { TcpListener::bind(address) })
        .retry_when(move |error, attempt| {
            (error.kind() == ErrorKind::AddrInUse && attempt == 1)
                .then(&port_released)
        })
}
```

The contributor supplies a future for the next attempt. It can wait on a timer or an external notification. Returning `None` gives the current error to all waiters. That is also the default. While the signal is pending the resource reports `Opening` and `Unavailable`. Another waiter can take over when its peer times out. Last release or host shutdown ends the retry.

## Let the host finish cleanup

Use `managed(inbox)` when the host owns shutdown. Consumers still ask for `&Inbox`. An application can inspect and close a private contributor's listener without knowing its Rust type.

```rust
use kor::{App, Phase, Readiness, Shared, managed};
use std::{io, net::{Ipv4Addr, TcpListener}};

type Inbox = Shared<TcpListener, io::Error>;

# async fn example() -> Result<(), Box<dyn std::error::Error>> {
let inbox = Inbox::with_shutdown(
    || async { TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) },
    |listener| async move { drop(listener) },
);
let mut app = App::builder().with(managed(inbox)).build()?;
let lease = app.run(Inbox::lease)?.await?;
let snapshot = app.of::<Inbox>().providers();
assert_eq!(snapshot[0].phase, Some(Phase::Open));
assert_eq!(snapshot[0].leases, 1);
assert_eq!(snapshot[0].readiness, Readiness::Unknown);

drop(lease);
app.shutdown().await;
assert_eq!(app.capabilities()[0].phase, Some(Phase::Closed));
# Ok(())
# }
```

The first waiter still opens the listener. Its opener and closer see the host and module facts of the installation, including when a different caller takes over polling. An open listener may have paused intake. Use `.readiness(|| ...)` to report an existing observation. Reading a snapshot must leave the service alone.

If an owner needs other inputs, `managed_by` takes a function with the same parameters as `provide`. It constructs the owner once at `app.start()`. The function signature also tells the host which prerequisites to keep until cleanup completes.

```rust
use kor::{App, Lifecycle, managed_by};
use std::sync::mpsc::{Sender, channel};

struct Checkpoint(Sender<&'static str>);
impl Lifecycle for Checkpoint {
    async fn shutdown(&self) {
        let _ = self.0.send("finished");
    }
}

# async fn example() -> Result<(), Box<dyn std::error::Error>> {
let (events, inbox) = channel::<&'static str>();
let mut app = App::builder()
    .with(managed_by(|events: &Sender<&'static str>| Checkpoint(events.clone())))
    .with(events)
    .build()?;
app.start()?;
app.shutdown().await;
assert_eq!(inbox.try_recv()?, "finished");
# Ok(())
# }
```

The host calls `Lifecycle::installed` before supplying each owner to a dependent. An independent contributor can read the installation's facts with `scope.enter(|| ...)`, return existing observations from `status` and perform asynchronous cleanup in `shutdown`. Hooks have defaults. Keep constructors and installation hooks free of asynchronous obligations. A failed synchronous startup releases that attempt through Rust destructors.

Await `app.shutdown()` from the host, outside the operations it owns. It refuses new work, wakes active scoped tasks and waits for them to finish or be dropped. Keep driving the executor and release outstanding leases. It closes dependents before their prerequisites. You can await shutdown again after canceling the wait. A custom owner must preserve unfinished cleanup across calls. Dropping the host closes admission but cannot await cleanup.

### Give shutdown a deadline

Use `app.shutdown_until(deadline).await?` when the host supplies a timer or cancellation signal. KoR closes admissions first. A `ShutdownTimeout` reports `in_flight` operations and callbacks, plus `pending_cleanup` steps. Release outstanding leases, let admitted work return, then resume with `app.shutdown().await`. Completed steps stay complete. The deadline is cooperative. A blocking call must return before the executor can check it.

## Inspect without starting work

`installations()` borrows every group and value, including local inputs. Each item carries its path, parent-supplied name, declaration site and effective scope. `structure()` takes a detached snapshot of the same tree. Both work before and after validation. Use `app.modules()` after validation to count just the loaded modules.

```rust
use kor::{App, LinqSource, Module};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app = App::builder().with(Module::new().with(80_u16).with(443_u16));
    let nested = app.structure().query(|m| m.depth > 1).count()?;
    assert_eq!(nested, 2);

    for item in app.installations() {
        assert!(std::ptr::eq(item.scope(), &app));
        println!("{:?} declared at {}", item.path(), item.origin());
    }
    let app = app.build()?;
    assert_eq!(app.modules().len(), 1);
    assert_eq!(app.structure().len(), 3);
    Ok(())
}
```

Paths use zero-based positions. A direct child has depth one. Paths identify a place within one composition and can change when you reorder it. Rust type names in a snapshot are diagnostic labels.

## Explain what is running

An inbox has been open all morning. What is keeping it open? If the branch disappears, who loses their last route? Ask both questions of the same capture.

```rust
use kor::{App, LinqSource, Shared, managed};
# use std::net::{Ipv4Addr, TcpListener};
# type Inbox = Shared<TcpListener, std::io::Error>;
# fn main() -> Result<(), Box<dyn std::error::Error>> {
# let inbox = Shared::new(|| async { TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) });
# let app = App::builder().with_named("inbox", managed(inbox))?.require::<Inbox>().build()?;
let facts = app.explain();
println!("{}", facts.why("inbox")?);

let affected = facts.without("inbox")?;
let blocked = affected.query(|input| input.blocked).count()?;
# assert_eq!(blocked, 1);
# Ok(())
# }
```

`why` looks up an exact address, including a named local installation. The result describes the selection, current demand and latest reported change. Its `provider` holds the source location, settings provenance and selection. A role points to its shared `owner`. Follow `module` to its parent and `dependency` to the Cargo key. Use `facts.providers()` for unnamed installations and `facts.dependents(id)` to inspect their impact.

`without` follows the selections in this capture. A lost optional input affects its consumer. A required input is blocked when no selected provider survives, including through prerequisites. This tells you what the current bindings require. Whether a surviving route is healthy is a separate question. Use `app.if_removed("inbox")?` to check the surviving requirements. Only a new build evaluates the contributor's rules for the changed set of declarations.

### Compare two rules on one capture

```rust
use kor::explain::Explained;
use kor::LinqSource;
use kor::linqr::Queryable;
# fn main() -> Result<(), Box<dyn std::error::Error>> {
# let app = kor::App::builder().with_named("inbox", 42u32)?.require::<u32>().build()?;
let facts = app.explain();
let current = Explained::rule(|p| p.provider.required);
let proposed = current.or(|p| p.provider.startup);
let additions = facts.providers().query(proposed.except(&current).test()).count()?;
# assert_eq!(additions, 0);
# Ok(())
# }
```

You can keep the capture after shutdown. It contains no leases, callbacks or setting values. KoR reads existing ownership facts and reuses a compatible published observation when available. No health check runs. Each owner is sampled once, so independent owners may change between samples.

A custom `Lifecycle` can return `ResourceEvidence` from `evidence()` using only state it already holds. KoR calls it without an active scope, even when another app asks the question. Without that evidence, activity is unknown. A provider function exposes its inputs while its Rust body stays opaque. `active_inputs` counts positions in calls currently executing. A lease can outlive the call that requested it. The owner reports how many leases remain. The identity of the holder stays with the application.

## Watch a changing answer

Enable `watch` to keep a question open. Suppose you want to report an outage when a required resource becomes unavailable and clear the report when it leaves that list. An ordinary Rust function can say exactly that.

```rust
# #[cfg(feature = "watch")]
# fn main() -> Result<(), Box<dyn std::error::Error>> {
use kor::{App, Capability};
# fn report_outage(c: &Capability) { println!("Unavailable {:?}", c.address); }
# fn clear_report(c: &Capability) { println!("Clear {:?}", c.address); }
# fn serve() {}

fn monitor() {
    let required = Capability::watch(|c| c.required);
    let missing = required.watch(|c| c.unavailable());

    missing.when(report_outage).otherwise(clear_report);
}

let app = App::builder().build()?;
app.run(|| {
    monitor();
    serve();
})?;
# Ok(())
# }
# #[cfg(not(feature = "watch"))]
# fn main() {}
```

`watch` describes what matters. `when` says what to do when an item starts matching. `otherwise` is optional. It receives the last matching value when that particular item leaves. If three resources are missing and one leaves, you clear one report. Changes that leave the item in the set are silent.

The initial answer stays quiet. An outage already in progress can later leave the list. Losing access, losing continuity or stopping the watch never fabricates a departure. To announce recovery, separately watch `required.watch(|c| c.available())`. Unknown readiness satisfies neither rule.

An entry or a departure depends on membership. Neither needs `Clone` or `PartialEq` on the row. When a matching row changes, `otherwise` still receives its last matching value. A manual observation with `.on` also compares values and lets you copy the current list. Project to the value you care about when the whole record cannot or should not be compared.

### Who owns the reaction?

The running scope does. Returning from `monitor()` leaves the reaction in place. Returning from the enclosing `app.run` releases it. The async body of `kor::main!` already has a scope. In an embedded program, call the same function inside `app.scope(async { … })`. Returning, cancellation and deadlines release that operation's work, leaving other operations alone.

A single `when` works on its own. Finish an optional `otherwise` in the same expression. KoR establishes the baseline at `when` and buffers changes during assembly. The next publication can deliver immediately. A quiet change buffered during registration settles when the pair completes or at the call or poll boundary. Holding the returned branch temporarily delays delivery. No destructor reads a source or invokes a handler.

A failed registration surfaces at the enclosing call or poll boundary through `RunError::Observation` or `ScopeError::Observation`. Code after the statement can run before that boundary. A bound function keeps its original return type and reports to its enclosing owner. Use `app.listener_errors()` to inspect errors. Choose an explicit handle when the very next step depends on successful registration.

Outside a running scope, install `Module::new().react(monitor)` or `App::builder().react(monitor)` for startup. A plain caller can also use `app.react(monitor)?` to register a group immediately. A bare `when` with no scope or declaration block panics with guidance. For a listener you control yourself, use `.on(...)` or `.subscribe(...)`.

### Report an outage only when every route fails

A mailer can deliver through either of two relays. If one stops accepting mail, the other can still serve. The team wants a page when a required input has lost every selected relay for ten seconds.

```rust
# #[cfg(feature = "watch")]
# fn main() -> Result<(), Box<dyn std::error::Error>> {
use kor::explain::RequirementInfo;
use kor::{App, WatchClock};
use std::time::Duration;
# struct Relay;
# fn page(input: &RequirementInfo) { println!("Delivery blocked for {}", input.consumer); }
# fn clear(input: &RequirementInfo) { println!("Withdraw page for {}", input.consumer); }
# fn serve() {}
let clock = WatchClock::new();
let app = App::builder()
#   .with(Relay).with(Relay).require_all::<Relay>()
    .context(clock.clone())
    .build()?;

app.run(|| {
    let blocked = app.of::<Relay>().all_unavailable().watch(|input| !input.optional);
    blocked.for_at_least(Duration::from_secs(10)).when(page).otherwise(clear);
    serve();
})?;
# Ok(())
# }
# #[cfg(not(feature = "watch"))]
# fn main() {}
```

The handler receives the affected input from `app.edges()`. Two consumers can have different selections. A single replacement in one complete observation leaves a working service quiet. An absent optional provider, an unresolved choice or unknown readiness cannot establish that every route failed. Use `app.of::<Relay>().any_available()` for positive evidence that a selected route can serve.

Supply time once for the scope. Have your timer call `clock.advance_to(start.elapsed())?` or advance it explicitly during replay. Time starts at zero and stays at the last supplied reading. The baseline starts the measured interval for existing matches. An exit resets that key immediately. A tick can trigger a page without polling the service, and a later edit keeps the original start while updating what the handler sees. Dropping the operation ends its observations.

`for_at_least` works on any keyed watch. A positive duration needs a `WatchClock` in the declaring scope. Without one, registration reports `WatchError::MissingClock` before opening the source. A zero duration keeps ordinary watch behavior.

### Read the starting answer

If you need the existing list or control over the lifetime, keep an observation yourself.

```rust
# #[cfg(feature = "watch")]
# fn main() -> Result<(), Box<dyn std::error::Error>> {
use kor::{App, watch::Change};
# let app = App::builder().build()?;

let missing = app.watch(|c| c.required && c.unavailable());
let outages = missing.on(Change::Entered, |c| println!("New outage at {:?}", c.address))?;

for c in outages.initial()? {
    println!("Already unavailable at {:?}", c.address);
}
# Ok(())
# }
# #[cfg(not(feature = "watch"))]
# fn main() {}
```

Read `outages.current()?` for the latest answer. Dropping `outages` stops the listener. Call `stop()` and await `finished()` to wait for admitted callbacks. Use `.on(Change::Modified, ...)` when edits to an item that still matches deserve attention.

`Capability::watch` can be reused across hosts. `app.watch` binds a question to one application. Both follow installed capabilities. Use `app.capabilities()` to inspect unresolved requirements too. `Shared` reports lifecycle and lease changes automatically. Call `health_changed()` when the evidence behind its readiness function changes. A custom lifecycle can signal its installation through `Scope::observed`. Use `app.refresh_capabilities()` to resample the host. None of these signals opens an idle resource.

### Follow your own data

For a row outside the entity model, derive `Queryable` through `kor::linqr`. Give each row a stable key. Here a job's queue position matters to the scheduler, while the display cares only about its title.

```rust
# #[cfg(feature = "watch")]
# fn main() -> Result<(), Box<dyn std::error::Error>> {
use kor::{Source, watch::Change};
use std::sync::mpsc::channel;

#[derive(kor::linqr::Queryable)]
#[linqr(crate = kor::linqr)]
struct Job { id: u64, title: String, position: i32 }

let job = |position, title: &str| Job { id: 1, title: title.into(), position };
let queue = Source::ordered(|j: &Job| j.id, 0, vec![job(3, "Compile")]);
let titles = queue.watch(|j| j.position > 0).select(|j| j.title.clone());
let (send, changes) = channel();
let display = titles.on(Change::Modified, move |title| send.send(title.clone()).unwrap())?;

queue.commit(1, vec![job(2, "Compile")])?;
assert!(changes.try_recv().is_err());
queue.commit(2, vec![job(2, "Link")])?;
assert_eq!(changes.try_recv()?, "Link");
assert_eq!(display.current()?, ["Link"]);
# Ok(())
# }
# #[cfg(not(feature = "watch"))]
# fn main() {}
```

Choose the source according to what the consumer needs.

- **Optional diagnostics.** Keep a `kor::watch::Diagnostics<T>` private to the publisher and give each contributor an authorized `EventWatch<T>` from `.watch(...)`. Scope owns a diagnostic `.when` without adopting its failures. Use `.subscribe(...)` when you need the registration result or a handle to inspect. [Diagnostic delivery](../../docs/study/observation/README.md) counts busy or interrupted publications in `missed()`. It reserves no waiting slots. Required effects need their own participation contract.
- **Every occurrence.** In a running scope, `events.watch(predicate).when(handler);` receives every match, including repeated equal events. There is no `otherwise` for a single occurrence. Use `.subscribe(handler)?` to keep the handle yourself. `Events::publish` reports matches at admission. A full queue refuses the event with `WatchError::Full` so the caller can retry. `Events::bounded(n)` sets the waiting capacity, which defaults to 64.
- **Every committed answer.** `Source::ordered` accepts complete final rows at consecutive revisions. A gap interrupts existing listeners. A new listener can start at the latest complete answer. `.limit(n)` bounds the matching rows. Each listener can queue 64 pending answers. Overflow stops that listener with `Full`.
- **The latest answer.** `Source::new(key, read)` reads on demand and on `refresh()`. For a live upstream feed, `Source::connect(key, open)` gives `open` a `Signal` before the first read. Return a reader that owns the connection. Call `signal.refresh()` whenever the answer may have changed. Several signals during a read share a follow-up read. Intermediate states may go unseen. Return `WatchError::Incomplete` for a partial read so missing rows never imply exits.

A timer can call `signal.sample()`. A tick during a read skips that sample. A known change calls `signal.refresh()` so a follow-up read sees it. The [relational binding](../../families/kor-data-relational/README.md#observe-a-committed-answer) uses sampling.

The observation keeps even a temporary query alive. Clones share an acquisition until the last listener leaves. Create a separate source when the binding, read authority or consistency needs differ. A captured reader runs in its creator's scope. A handler runs in its listener's scope. Delivery is synchronous on the driving thread, so keep handlers short.

Use `.allowed_by(&grant)` with an `Access` to end a group's subscriptions even on a quiet source. `grant.revoke()` stops new deliveries and makes the old answer inaccessible. To narrow access, revoke first and start a fresh, narrower watch with a new grant. An access change produces no synthetic exits.

## Resolve a setting

Give different decisions different Rust types, even if both use a boolean. A consumer can then ask for exactly the setting it means.

```rust
use kor::explain::SettingOrigin;
use kor::{App, Deployment, Module, Setting};

struct RetryEnabled(bool);
const RETRY: Setting<RetryEnabled> =
    Setting::parse("retry.enabled", RetryEnabled(true), |s| s.parse().ok().map(RetryEnabled));

fn retries(enabled: &RetryEnabled) -> bool { enabled.0 }

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let inputs = Deployment::new();
let jobs = Module::new()
    .deployment(inputs.section("jobs"))
    .with(RETRY.offer());
let app = App::builder().with(jobs).pin(RETRY, RetryEnabled(false)).build()?;
assert!(!app.run(retries)?);
let source = app.of::<RetryEnabled>().providers()[0].setting_source;
assert_eq!(source, Some(SettingOrigin::Application));
# Ok(())
# }
```

`offer()` gives the consumer a plain value. Its Rust type identifies the contract. Offering a raw `bool` deliberately makes it available as `&bool`. The key, source, deployment line or pin site remain inspectable without publishing the value. Enclosing pins win. Otherwise the nearest deployment snapshot replaces inherited inputs. A section explicitly selects the deployment prefix, so moving a module leaves its keys unchanged.

### Let a contributor supply a scoped value

The print module offers its resolution. A proofing module can use the job's choice. Removing proofing leaves the same printer and deployment file in place.

```rust
use kor::{App, Module, Setting};
struct Job { dpi: Option<u16> }
const DPI: Setting<u16> = Setting::new("print.dpi", 72);

let printer = Module::new().with(DPI.offer());
let proofing = Module::new().with(DPI.from(|job: &Job| job.dpi));
let app = App::builder().with(printer).with(proofing).build()?;
assert_eq!(app.run(|dpi: &u16| *dpi)?, 72);
# Ok::<(), Box<dyn std::error::Error>>(())
```

Within `app.scope(work).with(Job { dpi: Some(300) })` the same call yields 300. A missing job or `None` leaves the deployment value or convention in effect. An application pin wins. Two visible suppliers of the same unpinned key and type conflict at build. A module can combine its own inputs before publishing one choice. The caller never supplies arbitrary keys. Startup resources keep their startup configuration.

`DPI.current()?` gives a shared value and its source in the active host. This receiver-only form needs one public offer for the exact key and type. Its debug output omits the value. Use `app.capabilities()` to identify the declared supplier by ID and `app.edges()` to see its scoped input. [Scope tests](tests/scope.rs) exercise changing jobs, cancellation and independent applications.

For other decisions, an assembly can [bind a scoped reader](../../pillars/kor-data/src/resource.rs) with `part.bind_optional(&part.value.input)`. `ScopeInput::new` projects a single fact on first demand. The projection receives only that fact. Descendants inherit the result until they replace its input. Choose `.live()` on a reader or setting contribution for a reading that can change in place. Pass multiple related values as one decision when they must be observed together.

### Resolve a setting before building

The contributor names the setting and supplies its convention. The application can pin a value for a single installation. Two modules can share the same deployment inputs and make different choices.

```rust
use kor::{App, Deployment, Resolved, Setting, SettingSource};

const ENABLED: Setting<bool> = Setting::new("listener.enabled", true);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let deployment = Deployment::new();
    let public = ENABLED.resolve(&deployment)?;
    let admin = ENABLED.pin(false).resolve(&deployment)?;

    let app = App::builder()
        .with_named("public", public)?
        .with_named("admin", admin)?;
    let selected = app.named::<Resolved<bool>>("admin")?;
    assert!(!selected.value);
    assert_eq!(selected.source, SettingSource::Application);
    Ok(())
}
```

Use `.value` directly when only the typed value matters. Keep the `Resolved<T>` when another contributor needs to explain the choice. Its debug output includes the public key and source and omits the value. Setting keys must be safe to display.

### Deployment input

Pass a `BTreeMap<String, String>` to `Deployment::from` to use an existing source. Enable the optional `toml` feature for `Deployment::from_toml_file(path)` or an in-memory document.

```rust
fn main() -> Result<(), kor::SettingError> {
    use kor::{Deployment, Setting, SettingSource};
    const ENABLED: Setting<bool> = Setting::new("listener.enabled", true);
    let deployment = Deployment::from(std::collections::BTreeMap::from([
        ("listener.enabled".into(), "false".into()),
    ]));

    let choice = ENABLED.resolve(&deployment)?;
    assert!(!choice.value);
    assert!(matches!(choice.source, SettingSource::Deployment { .. }));
    assert!(ENABLED.pin(true).resolve(&deployment)?.value);
    Ok(())
}
```

An application pin wins even when it equals the convention. Without a pin, the owner's `FromStr` implementation parses the supplied text. Only an absent key permits the convention. For example, a `NonZeroU16` rejects port zero. Use types that also constrain what your Rust callers can construct.

With `toml` enabled, replace the map with `Deployment::from_toml_file("settings.toml")?`. This file supplies the same setting.

```toml
[listener]
enabled = false
```

Loading checks the document syntax and rejects duplicate dotted keys. A pin skips parsing the individual setting, so removing it can reveal an invalid deployment value. TOML tables supply dotted names. Use scalar values for individual settings. KoR reads a file only when you explicitly load it. Later file changes have no effect on that snapshot.

## Current boundaries

Installed values must be `Send + Sync + 'static`. An embedding program can move a host between threads or share it by reference. Only a `Module` contributes children. An `App` stored as a value keeps its separate root and contents.

Binding accepts synchronous `Fn` functions and closures with zero to twelve `&T`, `Option<&T>` or `Vec<&T>` parameters. A reusable binding requires `Send + Sync`. A one-shot consumer passed to `app.run` can borrow local state. Installed functions and the values they offer must satisfy the bounds for installed values. Results cannot borrow temporary inputs.

KoR starts no threads, opens no sockets and selects no global current application. Your functions control what happens when you call them.
