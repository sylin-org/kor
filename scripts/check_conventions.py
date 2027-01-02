"""Exercise discovery without feature unification from KoR's own workspace."""

import os
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory

from check_bootstrap import ROOT, write

APP = """#![forbid(unsafe_code)]
use kor::prelude::*;
use kor_data::Record;

#[entity]
#[cfg_attr(feature = "live", derive(Clone, PartialEq))]
struct Todo {
    title: String,
    done: bool,
}

#[entity]
impl Todo {
    #[must]
    fn titled(&self) -> bool {
        self.title != ""
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app = kor::app!()?.build()?;
    let modules = app.modules();
    let installed = |name| modules.iter().any(|m| m.dependency.as_deref() == Some(name));
    assert!(!installed("kor-data-relational"));
    assert_eq!(installed("vendor-kor-dispatch"), cfg!(feature = "dispatch"));
    futures_executor::block_on(app.scope(async {
        assert!(kor_data::uses_named_stores::<Todo>());
        assert!(!kor_data::uses_containers::<Todo>()?);
        assert!(!kor_data::retains::<Todo>()?);
        let invalid = new!(Todo { title: String::new(), done: false });
        assert!(matches!(invalid.save().await,
            Err(e) if matches!(e.reason,kor_data::Error::Rejected(_))));
        let todo = new!(Todo { title: "Print".into(), done: false });
        let id = todo.id;
        todo.save().await?;
        assert_eq!(Todo::get(id).require().await?.title, "Print");
        assert_eq!(Todo::get([id, id]).await?.len(), 1);
        let titles = |show_completed| {
            let tasks = if show_completed { Todo::all() } else { Todo::query(|t| !t.done) };
            tasks.order_by(|t| t.title).select(|t| t.title)
        };
        assert_eq!(titles(true).page(1).await?.items, ["Print"]);
        assert_eq!(titles(false).stream().next().await?.as_deref(), Some("Print"));
        #[cfg(feature = "live")]
        {
            use kor::watch::Change::Entered;
            let pending = Todo::watch(|t| !t.done).on(Entered, |_| {})?;
            assert!(pending.initial()?.iter().any(|t| t.id == id));
        }
        #[cfg(feature = "dispatch")]
        vendor_kor_dispatch::check(app.run(|db: &kor_data::Databases| db.clone())?).await?;
        Ok::<_, Box<dyn std::error::Error>>(())
    }))??;
    Ok(())
}
"""

CONTRIBUTOR = """#![forbid(unsafe_code)]
use kor::prelude::*;
use kor_data::{Record, manage, on_enter};

#[entity]
struct Dispatch { id: i64, ready: bool }

pub fn module() -> kor::Module {
    kor::Module::from(manage::<Dispatch>())
        .with(on_enter("print", Dispatch::rule(|d| d.ready)))
}

pub async fn check(db: kor_data::Databases) -> Result<(), kor_data::Error> {
    Dispatch { id: 4, ready: true }.save().await?;
    assert!(Dispatch::get(4).require().await?.ready);
    let work = db.at(kor_data::Store::named("sqlite")).pending::<Dispatch>().await?;
    assert!(matches!(work.as_slice(), [job] if job.key == 4 && job.name == "print"));
    Ok(())
}
"""


def check(work):
    shared = f'''kor = {{path="{ROOT.as_posix()}/core/kor", features=["entity"]}}
kor-data = {{path="{ROOT.as_posix()}/pillars/kor-data"}}
'''
    write(work, "dispatch/Cargo.toml", f'''[package]
name = "vendor-kor-dispatch"
version = "0.0.0"
edition = "2024"
[dependencies]
{shared}''')
    write(work, "dispatch/src/lib.rs", CONTRIBUTOR)
    write(work, "src/main.rs", APP)
    write(work, "Cargo.toml", f'''[workspace]

[package]
name = "checklist"
version = "0.0.0"
edition = "2024"
[features]
live = ["kor-data-sqlite/watch", "dep:kor-data-relational"]
dispatch = ["dep:vendor-kor-dispatch"]
[dependencies]
{shared.replace('"entity"', '"entity","discovery"')}
kor-data-sqlite = {{path="{ROOT.as_posix()}/adapters/kor-data-sqlite"}}
kor-data-relational = {{path="{ROOT.as_posix()}/families/kor-data-relational", optional=true}}
vendor-kor-dispatch = {{path="dispatch", optional=true}}
futures-executor = "0.3"
''')
    subprocess.run(["cargo", "fetch"], cwd=work, check=True)
    for features in ["", "live,dispatch", ""]:
        subprocess.run(["cargo", "run", "--offline", "--features", features],
                       cwd=work, check=True)
        if not (work / "checklist.sqlite").is_file():
            raise AssertionError("the binary did not choose its own file")


if __name__ == "__main__":
    root = Path(os.environ.get("KOR_CHECK_ROOT", ROOT / "target")).resolve()
    root.mkdir(exist_ok=True)
    with TemporaryDirectory(prefix="conventions-", dir=root) as temp:
        check(Path(temp))
