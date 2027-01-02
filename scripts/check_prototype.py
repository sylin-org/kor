"""Remove later contributors, repeat P1 and P2, and optionally break one owner at a time."""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tomllib
from pathlib import Path
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parents[1]
POC = Path("poc/0")


def read(path):
    return tomllib.loads(path.read_text(encoding="utf-8"))


def copy_inputs(work):
    for base in (Path("."), POC):
        source, target = ROOT / base, work / base
        target.mkdir(parents=True, exist_ok=True)
        members = read(source / "Cargo.toml")["workspace"]["members"]
        if base == POC:
            members = [
                m for m in members
                if read(source / m / "Cargo.toml")["package"]["name"].startswith(("p1-", "p2-"))
            ]
        manifest = (source / "Cargo.toml").read_text(encoding="utf-8")
        manifest = re.sub(r"(?m)^members = \[[^\]]*\]", "members = " + json.dumps(members), manifest)
        (target / "Cargo.toml").write_text(manifest, encoding="utf-8")
        shutil.copyfile(source / "Cargo.lock", target / "Cargo.lock")
        for member in members:
            package, copy = source / member, target / member
            copy.mkdir(parents=True)
            if (package / "src").exists():
                shutil.copytree(package / "src", copy / "src")
            for name in ("Cargo.toml", "README.md"):
                if (package / name).exists():
                    shutil.copyfile(package / name, copy / name)
            if (base == POC or member == "pillars/kor-media") and (package / "tests").exists():
                shutil.copytree(package / "tests", copy / "tests")


def versions(lock):
    return {(p["name"], p["version"], p.get("source")) for p in read(lock)["package"]}


def prepare(work):
    copy_inputs(work)
    # A transitive dependency is fine. A domain author should need only KoR.
    dependencies = read(work / POC / "domain" / "Cargo.toml")["dependencies"]
    if set(dependencies) != {"kor"}:
        raise AssertionError(f"Unexpected domain dependencies: {sorted(dependencies)}")
    # Only the reduced workspace needs a new lock. Limit metadata to the host's cache.
    info = subprocess.check_output(["rustc", "-vV"], text=True)
    host = next(line[6:] for line in info.splitlines() if line.startswith("host: "))
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--offline", "--format-version", "1", "--filter-platform", host],
        cwd=work / POC,
    ))
    added = versions(work / POC / "Cargo.lock") - versions(ROOT / POC / "Cargo.lock")
    if added:
        raise AssertionError(f"Subtraction introduced dependencies {added}")
    for package in metadata["packages"]:
        if package["source"] is None and not Path(package["manifest_path"]).resolve().is_relative_to(work):
            raise AssertionError(f"Escaped the copy via {package['manifest_path']}")
    print("Retained", *sorted(p["name"] for p in metadata["packages"]
                               if p["id"] in metadata["workspace_members"]), flush=True)


def check_tree(work, package, *flags, required=(), forbidden=()):
    # Include dev dependencies. A helper can quietly bring back a default driver.
    result = subprocess.check_output(
        ["cargo", "tree", "--frozen", "--prefix", "none", "-p", package, *flags],
        cwd=work if package == "kor-media" else work / POC, text=True,
    )
    names = {line.split()[0] for line in result.splitlines() if line}
    missing = set(required) - names
    unexpected = set(forbidden) & names
    unexpected.update(name for name in names if re.match(r"p[3-9]-|linqr-(sqlite|postgres|mongodb)", name))
    if missing or unexpected:
        raise AssertionError(f"{package} {flags}: missing {sorted(missing)}, unexpected {sorted(unexpected)}")
    print("Isolated", package, *flags, "with", *required, flush=True)


def test(work, package, *flags, provider=None, failure=None, restart=False):
    command = ["cargo", "test", "--frozen", "-p", package, *flags]
    if provider:
        options = ["--restart"] if restart else []
        command = [sys.executable, "-B", str(ROOT / f"scripts/check_{provider}.py"), *options, *command]
    print("Running", *command, flush=True)
    result = subprocess.run(
        command, cwd=work if package == "kor-media" else work / POC,
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, encoding="utf-8", errors="replace",
    )
    if failure is None:
        if result.returncode:
            sys.exit(result.stdout)
    elif (result.returncode != 101 or f"test {flags[-1]} ... FAILED" not in result.stdout
          or failure not in result.stdout):
        sys.exit(f"Expected {failure!r} in the named failing test.\n{result.stdout}")
    else:
        print("Detected", failure, flush=True)


def check_optional_methods_absent(work):
    # Ask rustc which methods disappear without Archive and kor-data/guard.
    probe = work / POC / "records/tests/minimal_records.rs"
    probe.write_text("""#![forbid(unsafe_code)]
use kor_data::{Record, Records};

fn verbs<T: Record>(a: T, b: T, rows: Records<T>, all: Records<T>) {
    let _ = T::compare;
    let _ = T::archived();
    let _ = a.archive();
    let _ = b.restore();
    let _ = rows.archived_only();
    let _ = all.including_archived();
}
""", encoding="utf-8")
    try:
        result = subprocess.run(
            ["cargo", "check", "--frozen", "-p", "p1-records", "--test", "minimal_records",
             "--message-format=json"], cwd=work / POC, capture_output=True, encoding="utf-8",
        )
        errors = [event["message"] for event in map(json.loads, result.stdout.splitlines())
                  if event["reason"] == "compiler-message" and event["message"]["level"] == "error"]
        methods = {"archived", "archive", "restore", "archived_only", "including_archived", "compare"}
        missing = {method for method in methods for error in errors
                   if (error.get("code") or {}).get("code") == "E0599"
                   and f"`{method}`" in error["message"]}
        if result.returncode != 101 or missing != methods or len(errors) != len(methods):
            sys.exit(f"Expected these methods to be absent: {sorted(methods)}.\n{result.stderr}\n{result.stdout}")
        print("Absent without Archive and kor-data/guard:", *sorted(missing), flush=True)
    finally:
        probe.unlink()


def mutate(work, mongodb):
    # Each change must compile and trip the specific public observation.
    cases = [
        (
            "pillars/kor-data/src/container.rs",
            "if let Some(part) = self.part {", "if let Some(part) = self.part.filter(|_| false) {",
            "p1-databases", "transaction", "sqlite", "the scoped save changed the source",
        ),
        (
            "families/kor-data-relational/src/write.rs",
            "retire.execute(session, dialect)?;", "if retire.intent == Intent::Delete { return Err(Error::Conflict); }",
            "p1-databases", "transaction", "sqlite", "could not move an edited letter",
        ),
        (
            "families/kor-data-relational/src/transaction.rs",
            'session.execute("ROLLBACK TO SAVEPOINT kor_operation", &[])', "Ok(0)",
            "p1-databases", "transaction", "a_handled_removal_failure_undoes_the_destination_insert",
            "failed move left a copy",
        ),
        (
            "families/kor-data-relational/src/transaction.rs",
            "|| pending.state.lock().unwrap().closed",
            "&& false && pending.state.lock().unwrap().closed",
            "p1-relational", "transaction", "sqlite", "accepted a reply after rollback",
        ),
        (
            "families/kor-data-relational/src/transaction.rs",
            "Parent::check_all(std::mem::take(&mut self.parents), session)?;",
            "self.parents.clear();",
            "p1-relational", "transaction_limits", "sqlite", "committed an over-limit assignment",
        ),
        (
            "pillars/kor-data/src/transaction.rs",
            "if !matches!(failure, Error::RollbackRequested(_))",
            "if true",
            "p1-relational", "transaction", "sqlite", 'left: ["error", "rollback", "undone", "finally"]',
        ),
        ("pillars/kor-data/src/record.rs", "Save::new(self.duplicate(), Intent::Create)",
         "Save::new(self.duplicate(), Intent::Replace)",
         "p1-partitions", "drafts", "sqlite", "insert replaced an existing ticket"),
        ("families/kor-data-relational/src/transaction.rs", "let result = work(session.as_mut(), &mut self.parents);",
         "let result = work(session.as_mut(), &mut self.parents); self.parents.clear();",
         "p1-partitions", "staffing", "sqlite", "transaction exceeded West's capacity"),
        ("families/kor-data-relational/src/transaction.rs", "let result = work(session.as_mut(), &mut self.parents);",
         "let result = work(session.as_mut(), &mut self.parents); Parent::check_all(std::mem::take(&mut self.parents), session.as_mut())?;",
         "p1-partitions", "staffing", "sqlite", "checked capacity before releasing the assignment"),
        ("families/kor-data-relational/src/write.rs", "&& self.key == other.key", "",
         "p1-relational", "dependencies", "sqlite", "collapsed different assignees"),
        ("families/kor-data-relational/src/write.rs", "None if actual == self.description => None,",
         "None if true => None,", "p1-relational", "parent_adoption", "sqlite",
         "an open parent writer survived adoption"),
        ("families/kor-data-relational/src/limit.rs", "if rule.is_shared() {", "if false {",
         "p1-partitions", "shared_capacity", "sqlite", "unshared agent writer survived adoption"),
        ("families/kor-data-relational/src/limit.rs", "self.shared && !parent_keys.is_empty() ||", "",
         "p1-partitions", "shared_capacity", "sqlite", "sharing erased the agent's own scope"),
        ("families/kor-data-relational/src/limit.rs", "if !self.shared {", "if true {",
         "p1-partitions", "shared_capacity", "sqlite", "used a branch-local count for a shared parent"),
        ("families/kor-data-relational/src/limit.rs", "params.last().cloned().map(Some).ok_or(Error::InvalidValue)",
         "Ok(None)", "p1-partitions", "catalogue", "sqlite", "removed a shared country in use"),
        ("pillars/kor-data/src/record/comparison.rs",
         "from_ref(value).under(permit).ask(&question)",
         "from_ref(value).under(&Permit::unrestricted()).ask(&question)",
         "p1-relational", "comparison", "sqlite", "proposal ignored membership"),
        ("pillars/kor-data/src/record/comparison.rs", "let read = T::records().under(permit)",
         "let full = Permit::unrestricted(); let read = T::records().under(&full)",
         "p1-relational", "comparison", "sqlite", "current row ignored membership"),
        ("pillars/kor-data/src/record/comparison.rs", "|| question.under(permit).is_err()", "",
         "p1-relational", "comparison", "sqlite", "disclosed after revocation"),
        ("pillars/kor-data/src/record/comparison.rs",
         "!current::<T>().is_ok_and(|now| now.same_binding(&original))", "false",
         "p1-relational", "comparison", "sqlite", "delivered after a move"),
        ("pillars/kor-data/src/record.rs", "!selected.same_binding(&p)", "false",
         "p1-relational", "comparison", "sqlite", "comparison opened a different address"),
        ("families/kor-data-relational/src/write.rs",
         "self.params.push(Value::I64(seed));",
         "self.params.push(Value::I64(1));",
         "p1-relational", "lifetimes", "sqlite", "reused a revision after deletion"),
        ("families/kor-data-relational/src/contract.rs",
         "observed.checked_add(2)", "observed.checked_add(1)",
         "p1-relational", "ongoing", "sqlite", "recreation reused a deletion's work revision"),
        ("families/kor-data-relational/src/handoff/fence.rs",
         "let (retired, seeds) = inventory(session, bindings, OUT)?;",
         "let (retired, mut seeds) = inventory(session, bindings, OUT)?; seeds.fill(1);",
         "p1-relational", "lifetime_handoff", "sqlite", "handoff reused a retired revision"),
        ("families/kor-data-relational/src/reaction.rs", "(None, true) => vec![false; was.len()],",
         "(None, true) => was.clone(),", "p1-relational", "ongoing", "sqlite",
         "a deletion missed its exit or left current work behind"),
        ("families/kor-data-relational/src/write.rs",
         'format!("UPDATE {table} SET {archived} = TRUE WHERE {key} AND NOT {archived}")',
         'format!("DELETE FROM {table} WHERE {key}")',
         "p1-partitions", "archive", "sqlite", "delete bypassed retention"),
        ("pillars/kor-data/src/container.rs", "partition.add_path()?;", "",
         "p1-databases", "containers", "sqlite", "verified base instead of archive"),
        ("families/kor-data-relational/src/limit.rs", "coordinate(quote(&column.name), None);", "",
         "p1-partitions", "audit_scope", "sqlite", "merged distinct business scopes"),
        ("families/kor-data-relational/src/write.rs", "None if actual == self.description =>",
         "None if actual == self.description || !self.description.is_empty() =>",
         "p1-partitions", "archive_bindings", "sqlite", "transaction used a superseded writer contract"),
        ("families/kor-data-relational/src/handoff/fence.rs", "if entries.len() != bindings.len() {",
         "if false && entries.len() != bindings.len() {", "p1-partitions", "managed_handoff", "sqlite",
         "retired a catalog without its archive partition"),
        ("pillars/kor-data/src/route.rs", "setting.value.as_ref().clone()", 'setting.value.as_ref().as_ref().map(|_| Store::named("east"))',
         "p1-databases", "source", "explicit_store_overrides_session_and_session_overrides_deployment",
         "session did not replace deployment"),
        ("families/kor-data-relational/src/mapping.rs", "if partition.is_split(axis)",
         "if false && partition.is_split(axis)", "p1-databases", "containers", "sqlite",
         "split an account-wide unique key across branches"),
        ("pillars/kor-data/src/databases/catalog.rs", "model.source(&instance, &shape)?.prepare().await?;", "",
         "p1-databases", "choice", "prepare_one_location_without_writing_a_record",
         "preparation did not create the requested mapping"),
        ("adapters/kor-data-sqlite/src/lib.rs", "Access::ReadWrite => OpenFlags::SQLITE_OPEN_READ_WRITE,",
         "Access::ReadWrite => OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE,",
         "p1-databases", "choice", "prepare_one_location_without_writing_a_record",
         "an operation created a file without permission"),
        ("pillars/kor-data/src/databases.rs", "let _ = self.ready.set(lease);",
         "drop(lease);", "p1-databases", "choice", "concurrent_first_uses_provision_once_for_the_binding",
         "recreated missing storage after first use"),
        ("families/kor-data-relational/src/limit.rs", "retention.attach(&mut c);", "",
         "p1-partitions", "archive_capacity", "sqlite", "separate writer accepted an archived parent"),
        ("families/kor-data-relational/src/execute.rs",
         'Some(Rows::Live) => format!(" WHERE NOT {}", quote(crate::mapping::ARCHIVED)),',
         'Some(Rows::Live) => String::new(),', "p1-partitions", "archive", "sqlite",
         "archive leaked into a live lookup"),
        ("families/kor-data-relational/src/write.rs",  'insert.push_str(&format!(" WHERE NOT _old.{archived}"));',
         "", "p1-partitions", "archive", "sqlite", "saving an archived key should conflict"),
        ("families/kor-data-relational/src/limit.rs", "if retention.children {",
         "if false && retention.children {", "p1-partitions", "archive_capacity", "sqlite", "over_limit"),
        # Only projections go to the wrong store. Retain the original SQL
        # partition, so an ordinary key lookup and even the branch are correct.
        ("pillars/kor-data/src/record.rs", "let (origin, rows) = selection(request)?;",
         """let (origin, rows) = selection(request)?;
            let mut origin = origin;
            if !whole && matches!(question.plan().reduction(), linqr::question::Reduction::Rows)
                && origin.partition.get("branch") == Some("East") {
                origin.source = Scope::current().unwrap().with(crate::Store::named("west"))
                    .enter(|| current::<T>().unwrap().source);
            }""",
         "p1-partitions", "routes", "sqlite", "projection used another store"),
        ("families/kor-data-relational/src/transaction.rs", "!Arc::ptr_eq(&self.open, &owner.db.open)",
         "self.dialect() != owner.db.dialect()",
         "p1-partitions", "together", "sqlite", "accepted two transaction owners"),
        ("pillars/kor-data/src/route.rs", "Some((*name).clone())", 'Some(Store::named("west"))',
         "p1-databases","source","explicit_store_overrides_session_and_session_overrides_deployment","operation did not replace session"),
        ("families/kor-data-relational/src/mapping.rs", "&& key.len() == extra.len()", "",
         "p1-partitions", "unique", "sqlite", "lost unique key"),
        ("pillars/kor-data/src/provider.rs", "if !partition.keys.is_empty() ||", "if false && !partition.keys.is_empty() ||",
         "p2-placement", "placement", "restart", "verify exited with"),
        ("families/kor-data-relational/src/execute.rs", "TerminalDemand::Count => vec![ValueType::of(ValueKind::U64, false)]",
         "TerminalDemand::Count => Vec::new()", "p1-relational", "count", "sqlite", "Error: Decode"),
        ("families/kor-data-relational/src/execute.rs", ".zip(keys)",
         ".zip(keys).filter(|_| whole || matches!(plan.demand, TerminalDemand::Count))",
         "p1-partitions", "branches", "sqlite", "scoped projection"),
        ("families/kor-data-relational/src/limit.rs", "p.{key} = g.holder{join}", "p.{key} = g.holder",
         "p1-partitions", "staffing", "sqlite", "borrowed a parent from East"),
        ("poc/0/library/src/lib.rs", "let address = (binding.namespace)().map_err(Error::Scope)?;",
         "let address = { (binding.namespace)().map_err(Error::Scope)?; Vec::new() };",
         "p1-partitions", "files", "one_declaration_separates_names_and_rows", "Err(Error::NotFound)"),
        ("pillars/kor-data/src/container.rs", "if name.is_empty() || duplicate {", "if name.is_empty() && duplicate {",
         "p1-partitions", "assembly", "duplicate_keys_are_never_implicitly_chosen", "duplicate accepted"),
        ("core/kor/src/declared.rs", "<T as linqr::policy::DeclaredPolicy>::declared_policy()",
         "Ok(<T as linqr::policy::DeclaredPolicy>::declared_policy().unwrap_or_default())",
         "p1-domain", "invariants", "a_predicate_can_work_on_a_value_but_exceed_the_capture_limit",
         "RuleError::Capture"),
        ("pillars/kor-data/src/lib.rs", ".try_fold(T::model_policy()?", ".try_fold(Policy::new()",
         "p1-records", "model", "generic_hosts_combine_the_same_model_with_independent_contributions",
         "lost the model invariant"),
        ("families/kor-data-relational/src/mapping.rs", "self.ensure_with(&*self.effective_policy()?)",
         "self.ensure_with(&Policy::new())",
         "p1-relational", "tickets", "sqlite", "reason: Incompatible"),
        ("families/kor-data-relational/src/execute.rs", "linqr_store::enum_value(meta, &s).ok_or(Decode)?",
         "linqr_store::enum_value(meta, &s).unwrap_or(Scalar::Null)",
         "p1-relational", "symbols", "sqlite", "Err(Error::Decode)"),
        ("core/kor/src/declared.rs", "T::protection(path).map(|child| marked || child)",
         "T::protection(path).map(|_| marked)",
         "p1-domain", "embedded", "protection_follows_declared_names_through_optional_values",
         'Article::is_protected(&["draft", "text"])'),
        ("pillars/kor-data/src/record.rs", "policy.validate(value)",
         "linqr::policy::Policy::<T>::new().validate(value)",
         "p1-relational", "records", "sqlite", "accepted an untitled completed Todo"),
        ("pillars/kor-data/src/lib.rs", ".context_from::<Rules<T>>()", "",
         "p1-records", "rules", "an_unrelated_factory_cannot_make_the_assembled_rules_ambiguous",
         "an ambiguous Rules input escaped startup"),
        ("pillars/kor-data/src/provider/managed.rs",
         "if let Some(visible) = visible {", "if let Some(visible) = visible.filter(|_| false) {",
         "p1-relational", "permit", "sqlite", "Unsupported"),
        ("pillars/kor-data/src/record.rs",
         "return Err(Error::ReadOnly);",
         "return Err(Error::NoSource);",
         "p1-relational", "writer", "a_save_checks_the_running_hosts_binding",
         "lost the read-only reason"),
        ("families/kor-data-relational/src/mapping.rs",
         "else if actual != required {", "else if false && actual != required {",
         "p1-relational", "approval", "sqlite", "right: Err(Incompatible)"),
        ("families/kor-data-relational/src/mapping.rs",
         "if actual != self.unique {", "if actual.len() > self.unique.len() {",
         "p1-relational", "unique", "sqlite", "right: Err(Schema)"),
        ("pillars/kor-storage/src/lib.rs",
         "if !Arc::ptr_eq(&self.0, &other.0) {", "if self.identity() != other.identity() {",
         "p2-storage", "copy", "copy_preserves_bytes_and_respects_the_transfer_boundary",
         "unwrap_err()` on an `Ok` value"),
        ("pillars/kor-data/src/blob/destination.rs",
         "Self::scoped()\n            .or_else(|| preference.map(|choice| choice.name))",
         "preference.map(|choice| choice.name).or_else(Self::scoped)",
         "p2-placement", "placement", "restart", "the caller's choice must win over the contributor"),
        ("families/kor-data-relational/src/content.rs",
         "&& !self.placements.iter().any(Placement::accepts_names)",
         "&& self.placements.is_empty()",
         "p2-placement", "placement", "restart", "a named save silently used fixed placement"),
        ("families/kor-data-relational/src/write.rs",
         "if let Some(content) = &content {", "if let Some(content) = content.as_ref().filter(|_| false) {",
         "p2-placement", "placement", "restart", "rename exited with"),
    ]
    if mongodb:
        cases.append((
            "adapters/kor-data-mongodb/src/catalog.rs",
            "&& installed(db, layout)? != Some(contract(layout, required)?)",
            "&& false && installed(db, layout)? != Some(contract(layout, required)?)",
            "p1-document", "catalog", "the_installed_writer_checks_parameters_and_rejects_earlier_hosts",
            "right: Err(Incompatible)",
        ))
        cases.append((
            "core/kor/src/declared.rs", "T::protection(path).map(|child| marked || child)",
            "T::protection(path)", "p1-document", "embedded",
            "mongodb_projects_only_the_draft_field_an_editor_may_read", "GuardedError::Denied",
        ))
        cases.append((
            "adapters/kor-data-mongodb/src/write.rs", "if intent == Intent::Create {",
            "if false {", "p1-document", "records",
            "reopened_records_keep_their_scope_and_refuse_duplicate_inserts", "insert replaced an occupied key",
        ))
    for name, before, after, package, suite, case, failure in cases:
        file = work / name
        original = file.read_bytes()
        if original.count(before.encode()) != 1:
            raise AssertionError(f"Expected a single {before!r} in {name}")
        try:
            file.write_bytes(original.replace(before.encode(), after.encode()))
            test(work, package, "--test", suite, "--", "--exact", case, failure=failure,
                 provider="mongodb" if package == "p1-document" else None)
        finally:
            file.write_bytes(original)


def check(work, args):
    prepare(work)
    sqlite = ("kor-data-sqlite", "rusqlite", "libsqlite3-sys")
    postgres = ("kor-data-postgres", "postgres", "tokio-postgres")
    mongo = ("kor-data-mongodb", "mongodb", "kor-data-document")
    sql = ("kor-data-relational", *sqlite, *postgres)
    storage = ("kor-storage", "kor-storage-file")
    pg_only = ("--no-default-features", "--features", "postgres")
    pg_storage = ("--no-default-features", "--features", "postgres,storage")
    check_tree(work, "kor-media", forbidden=("kor", "kor-data", "linqr", *sql, *mongo))
    check_tree(work, "p1-checklist", required=sqlite,
               forbidden=("p1-allocation", "p3-registry", "p3-rehearsal", *postgres, *mongo, *storage))
    check_tree(work, "p1-databases", required=sqlite, forbidden=(*postgres, *mongo, *storage))
    check_tree(work, "p1-databases", "--features", "private-postgres", required=(*sqlite, *postgres))
    check_tree(work, "p1-domain", required=("kor", "linqr"),
               forbidden=("kor-data", "linqr-stream", *sql, *mongo, *storage))
    check_tree(work, "p1-records", "--no-default-features", forbidden=("p1-completion", *sql, *mongo))
    check_tree(work, "p1-branches", required=("kor", "kor-data"), forbidden=("p1-domain", "p1-archive", "p1-library", *sql, *mongo, *storage))
    check_tree(work, "p1-archive", required=("kor", "kor-data"),
               forbidden=("p1-domain", "p1-branches", "p1-staffing", *sql, *mongo, *storage))
    check_tree(work, "p1-library", required=("kor", "kor-storage"), forbidden=("kor-data", "p1-branches", *sql, *mongo))
    check_tree(work, "p1-partitions", "--no-default-features", "--features", "sqlite",
               required=(*sqlite, "p1-branches"), forbidden=(*storage, "p1-library", *postgres, *mongo))
    check_tree(work, "p1-partitions", *pg_only,
               required=(*postgres, "p1-branches"), forbidden=(*storage, "p1-library", *sqlite, *mongo))
    check_tree(work, "p2-storage", required=storage, forbidden=("kor-data", *sql, *mongo))
    check_tree(work, "p1-document", required=mongo, forbidden=sql)
    for package in ("p1-relational", "p2-placement"):
        check_tree(work, package, required=sqlite, forbidden=(*postgres, *mongo, *storage))
        check_tree(work, package, *pg_only, required=postgres, forbidden=(*sqlite, *mongo, *storage))
    check_tree(work, "p2-placement", *pg_storage, required=(*postgres, *storage), forbidden=(*sqlite, *mongo))
    test(work, "kor-media", "--test", "thumbnail")
    for package in ("p1-domain", "p1-checklist", "p1-completion", "p1-records", "p1-questions",
                    "p1-relational", "p2-storage", "p2-placement"):
        test(work, package)
    # Separate invocations keep native-copy and file placement from leaking across proofs.
    test(work, "p1-records", "--no-default-features")
    test(work, "p1-databases")
    test(work, "p1-databases", "--features", "private-postgres")
    test(work, "p1-branches")
    test(work, "p1-archive")
    check_optional_methods_absent(work)
    test(work, "p1-library")
    test(work, "p1-partitions")
    test(work, "p1-partitions", "--no-default-features", "--features", "sqlite")
    test(work, "p2-storage", "--no-default-features")
    test(work, "p2-placement", "--features", "storage")
    if args.postgres:
        test(work, "p1-databases", "--features", "postgres", provider="postgres")
        test(work, "p1-relational", *pg_only, provider="postgres")
        test(work, "p1-relational", *pg_only, "--test", "lifetimes", "--", "--exact", "postgres",
             provider="postgres", restart=True)
        test(work, "p1-partitions", *pg_only, provider="postgres")
        test(work, "p1-partitions", "--all-features", provider="postgres")
        test(work, "p2-placement", *pg_only, provider="postgres")
        test(work, "p2-placement", *pg_storage, provider="postgres")
        test(work, "p1-relational", "--all-features", provider="postgres")
        test(work, "p2-placement", "--all-features", provider="postgres")
    if args.mongodb:
        test(work, "p1-document", provider="mongodb")
    if args.mutate:
        mutate(work, args.mongodb)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--postgres", action="store_true", help="repeat against disposable PostgreSQL")
    parser.add_argument("--mongodb", action="store_true", help="repeat against disposable MongoDB")
    parser.add_argument("--mutate", action="store_true", help="require each deliberate break to fail")
    args = parser.parse_args()
    target = Path(os.environ.get("KOR_CHECK_ROOT", ROOT / "target")).resolve()
    target.mkdir(exist_ok=True)
    with TemporaryDirectory(prefix="prototype-", dir=target) as directory:
        os.environ["CARGO_NET_OFFLINE"] = "true"
        os.environ["CARGO_TARGET_DIR"] = str(Path(os.environ.get("CARGO_TARGET_DIR", directory + "/target")).resolve())
        check(Path(directory), args)
