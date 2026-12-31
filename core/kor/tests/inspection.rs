#![forbid(unsafe_code)]

use std::ptr;
use std::sync::mpsc::{Sender, TryRecvError, channel};

use kor::{App, LinqSource, Module};

#[test]
fn an_embedded_host_keeps_its_own_composition() {
    let other = App::new().with(17_u32);
    let app = App::new()
        .with(Module::new().with(Module::new()))
        .with(other);
    let paths: Vec<_> = app.structure().into_iter().map(|m| m.path).collect();
    assert_eq!(paths, [vec![0], vec![0, 0], vec![1]]);
    assert!(app.values::<u32>().next().is_none());
    let embedded = app.values::<kor::AppBuilder>().next().unwrap();
    let inner = embedded.installations().next().unwrap();
    assert!(ptr::eq(inner.scope(), embedded));
    assert_eq!(inner.value::<u32>(), Some(&17));
}

#[test]
fn a_snapshot_neither_uses_nor_keeps_a_contribution_alive() {
    let (tx, rx) = channel::<u8>();
    let app = App::new().with(Module::new().with(tx));
    let snapshot = app.structure();
    assert_eq!(snapshot.query(|m| m.depth > 1).count().unwrap(), 1);
    assert_eq!(rx.try_recv(), Err(TryRecvError::Empty));

    app.values::<Sender<u8>>().next().unwrap().send(7).unwrap();
    assert_eq!(rx.try_recv(), Ok(7));
    drop(app);
    assert_eq!(rx.try_recv(), Err(TryRecvError::Disconnected));
    assert_eq!(snapshot[1].path, [0, 0]);
}

#[test]
fn the_same_structure_works_with_only_standard_library_types() {
    let packet = || Module::new().with([4_u8, 8, 15]).with(false);
    let frames = || Module::new().with(packet()).with(16_usize);
    let single = App::new().with(packet());
    let stream = App::new().with(frames());

    assert_eq!(
        single.structure().query(|m| m.depth > 1).count().unwrap(),
        2
    );
    assert_eq!(
        stream.structure().query(|m| m.depth > 1).count().unwrap(),
        4
    );
    drop(single);

    let expected: &[&[usize]] = &[&[0], &[0, 0], &[0, 0, 0], &[0, 0, 1], &[0, 1]];
    let snapshot = stream.structure();
    assert_eq!(snapshot.len(), expected.len());
    for (row, path) in snapshot.iter().zip(expected) {
        assert_eq!(row.path, *path);
        assert_eq!(row.depth, path.len());
    }
    let data = stream
        .installations()
        .find(|i| i.path() == [0, 0, 0])
        .unwrap();
    assert!(ptr::eq(data.scope(), &stream));
    assert_eq!(data.value::<[u8; 3]>(), Some(&[4, 8, 15]));
    assert_eq!(data.value::<usize>(), None);
    assert_eq!(stream.values::<usize>().next(), Some(&16));
}
