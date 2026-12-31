#![forbid(unsafe_code)]

kor::main!(quiet, with = dispatch::module(), async |app| {
    println!("running {}", app.modules().len());
    Ok(())
});
