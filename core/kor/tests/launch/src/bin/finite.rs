#![forbid(unsafe_code)]

kor::main!(with = dispatch::module(), async {
    assert!(kor::Scope::current()?.path().is_empty());
    println!("imported");
    Ok(())
});
