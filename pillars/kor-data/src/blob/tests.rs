use super::*;
use std::cell::Cell;
use std::pin::pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll, Waker};

type Attachment = Blob;

#[test]
fn independent_publications_share_bytes_and_keep_their_own_version_and_name() {
    let input = Blob::from(vec![11, 22]);
    let bytes = input.pending().unwrap();
    let first = Blob::new(bytes.clone(), Some("print"));
    let second = Blob::new(bytes.clone(), Some("web"));
    assert_ne!(first.version(), second.version());
    assert_ne!(first.version(), input.version());
    assert_eq!(input.destination(), None);
    assert_eq!(first.destination(), Some("print"));
    assert_eq!(second.destination(), Some("web"));
    let retry = first.clone();
    assert_eq!(retry.version(), first.version());
    assert_eq!(retry.destination(), Some("print"));
    for copy in [first, second, retry] {
        assert!(Arc::ptr_eq(&bytes, &copy.pending().unwrap()));
    }
}

#[kor::entity]
struct Document {
    title: String,
    #[linqr(skip)]
    _scratch: String,
    content: Attachment,
    #[linqr(note("test", "usage", "preview"))]
    preview: Blob,
}

fn open(blob: &Blob) -> Result<Arc<[u8]>, Error> {
    let mut cx = Context::from_waker(Waker::noop());
    let Poll::Ready(result) = pin!(blob.open()).as_mut().poll(&mut cx) else {
        panic!("expected an immediate reader");
    };
    result
}

#[test]
fn slots_follow_leaf_positions_across_aliases_notes_and_skips() {
    assert_eq!(
        fields::<Document>(),
        [Document::F_CONTENT, Document::F_PREVIEW]
    );
    assert_eq!(Document::F_CONTENT, FieldId(2));
    assert_eq!(
        select::<Document>(|d| d.content).unwrap(),
        Document::F_CONTENT
    );
    assert_eq!(
        select::<Document>(|d| d.preview).unwrap(),
        Document::F_PREVIEW
    );
    let titles = Document::plan()
        .query(|d| d.title == "Notes")
        .select(|d| d.title);
    assert!(!titles.mentions(Document::F_CONTENT));
    assert!(!titles.mentions(Document::F_PREVIEW));
}

#[test]
fn an_ordinary_uuid_and_a_foreign_capture_cannot_bind_a_reader() {
    #[kor::entity]
    struct Entry {
        id: i64,
        #[linqr(note("kor.data", "blob", "version"))]
        label: Uuid,
    }
    let entry = Entry {
        id: 1,
        label: Uuid::NIL,
    };
    assert!(fields::<Entry>().is_empty());
    assert!(get(&entry, Entry::F_LABEL).is_err());
    assert!(get(&entry, FieldId(u16::MAX)).is_err());
    assert!(select::<Entry>(|e| BlobField(e.label)).is_err());
    let saved = Cell::new(None);
    let _ = Document::plan().select(|d| {
        saved.set(Some(d.content));
        d.id
    });
    let outside = saved.get().unwrap();
    assert!(select::<Document>(|_| outside).is_err());
}

#[test]
fn optional_nested_values_still_report_a_blob_to_unsupported_mappings() {
    #[kor::value]
    struct Image {
        width: i64,
        bytes: Blob,
    }
    #[kor::entity]
    struct Poster {
        original: Image,
        preview: Option<Image>,
    }
    assert_eq!(fields::<Poster>(), [FieldId(2), FieldId(4)]);
    assert_eq!(select::<Poster>(|p| p.original.bytes).unwrap(), FieldId(2));
    assert!(Poster::schema().col(FieldId(4)).nullable);
}

#[test]
fn a_note_inside_an_optional_value_cannot_hide_the_required_bytes() {
    use kor::Entity;

    #[kor::value]
    struct AttachmentDetails {
        #[linqr(note("test", "usage", "thumbnail"))]
        image: Attachment,
    }
    #[kor::entity]
    struct Message {
        attachment: Option<AttachmentDetails>,
    }
    let slot = Message::schema().col(Message::F_ATTACHMENT);
    assert_eq!(slot.note("test", "usage"), Some("thumbnail"));
    assert_eq!(slot.path, ["attachment", "image"]);
    let paths = Message::declared_paths();
    assert_eq!(paths[1], ["attachment", "image", "bytes"]);
    assert_ne!(paths[1], slot.path);
}

#[test]
fn a_provider_can_take_the_parameters_without_copying_the_pending_bytes() {
    use crate::{
        Tenant,
        provider::{Intent, Proposal},
    };

    #[kor::entity]
    struct File {
        id: i64,
        content: Blob,
    }
    let record = File {
        id: 7,
        content: Blob::from(b"exact bytes".as_slice()),
    };
    let proposal = Proposal {
        retained: false,
        record: &record,
        partition: crate::provider::Partition {
            tenant: Tenant(9),
            keys: Arc::default(),
        },
        values: record.try_leaf_scalars().unwrap(),
        intent: Intent::Edit(2),
        policy: &linqr::policy::Policy::new(),
    };
    let handle = get(proposal.record(), File::F_CONTENT).unwrap();
    let (tenant, values, intent, _) = proposal.into_parts();
    assert!(tenant.keys.is_empty());
    assert_eq!((tenant.tenant, intent), (Tenant(9), Intent::Edit(2)));
    assert_eq!(values, [Scalar::I64(7), handle.version().to_scalar()]);
    let bytes = handle.pending().unwrap();
    handle
        .bind(|_| panic!("pending bytes need no reader"))
        .unwrap();
    assert!(Arc::ptr_eq(&open(&record.content).unwrap(), &bytes));
    assert_eq!(&*bytes, b"exact bytes");
}

#[test]
fn decoding_and_duplicating_never_open_the_payload_or_redirect_a_clone() {
    let original = kor::new!(Document {
        title: "Notes".into(),
        _scratch: String::new(),
        content: Blob::from(vec![0, 255]),
        preview: Blob::from(Vec::new()),
    });
    let version = original.content.version();
    let values = original.try_leaf_scalars().unwrap();
    assert_eq!(values[2], version.to_scalar());
    let loaded = Document::try_from_row(&mut values.into_iter()).unwrap();
    let clone = Queryable::duplicate(&loaded);
    let handle = get(&loaded, Document::F_CONTENT).unwrap();
    assert!(handle.pending().is_none());
    assert!(matches!(open(&handle), Err(Error::Unavailable)));
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    handle
        .bind(move |v| {
            count.fetch_add(1, Ordering::Relaxed);
            assert_eq!(v, version);
            Box::pin(async { Ok(Arc::from([0, 255])) })
        })
        .unwrap();
    assert_eq!(calls.load(Ordering::Relaxed), 0);
    assert!(matches!(
        clone.content.bind(|_| panic!("second reader")),
        Err(Error::RouteChanged)
    ));
    assert_eq!(&*open(&clone.content).unwrap(), &[0, 255]);
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    assert!(matches!(open(&loaded.preview), Err(Error::Unavailable)));
}

#[test]
fn identical_versions_keep_their_own_immutable_origin() {
    struct Origin(usize);

    let pending = Blob::from(vec![42]);
    let version = pending.version();
    let decode = || Blob::try_field_from_row(&mut [version.to_scalar()].into_iter()).unwrap();
    let first = decode();
    let second = decode();
    let handle = first.clone();
    assert!(handle.origin::<Origin>().is_none());
    for (index, blob) in [&pending, &first, &second].into_iter().enumerate() {
        blob.bind_from(Origin(index), |_| {
            panic!("checking the origin opened the payload")
        })
        .unwrap();
    }
    assert!(pending.origin::<Origin>().is_none());
    assert!(handle.origin::<usize>().is_none());
    assert!(matches!(
        handle.bind_from(Origin(2), |_| panic!("second reader")),
        Err(Error::RouteChanged)
    ));
    assert_eq!(handle.origin::<Origin>().unwrap().0, 1);
    assert_eq!(second.origin::<Origin>().unwrap().0, 2);
}
