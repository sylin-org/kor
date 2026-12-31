use super::*;

#[test]
fn local_client_rejects_empty_input_and_disables_routes_off_loopback() {
    let local = ollama("local");
    assert_eq!(local.port, 11434);
    let local = local.at_port(11435);
    assert_eq!(local.port, 11435);
    assert_eq!(local.model(), "local");
    assert!(local.agent.config().proxy().is_none());
    assert_eq!(local.agent.config().max_redirects(), 0);
    assert_eq!(local.validate("   "), Err(Error::InvalidInput));
    assert_eq!(ollama("").validate("Title"), Err(Error::InvalidInput));
}

#[test]
fn only_complete_answers_from_the_requested_model_can_supply_the_value() {
    let reply = || {
        serde_json::from_value::<Chat>(json!({
            "model": "local", "done": true, "done_reason": "stop",
            "message": {"role": "assistant", "content": "true"}
        }))
        .unwrap()
    };
    assert_eq!(reply().decode::<bool>("local"), Ok(true));
    assert_eq!(reply().decode::<bool>("other"), Err(Error::WrongModel));
    assert_eq!(reply().decode::<String>("local"), Err(Error::InvalidOutput));
    let mut truncated = reply();
    truncated.done_reason = Some("length".into());
    assert_eq!(truncated.decode::<bool>("local"), Err(Error::InvalidOutput));
    let mut partial = reply();
    partial.done = false;
    assert_eq!(partial.decode::<bool>("local"), Err(Error::InvalidOutput));
}

#[test]
fn one_text_requires_exactly_one_usable_vector() {
    let reply = |point| Embedding {
        model: "local".into(),
        embeddings: [point],
    };
    let expected = Vector::new([0., 1.]);
    assert_eq!(reply(vec![0., 1.]).decode("local"), Ok(expected));
    assert_eq!(
        reply(vec![0., 1.]).decode::<2>("other"),
        Err(Error::WrongModel)
    );
    for point in [vec![1.], vec![0., -0.], vec![f32::INFINITY, 1.]] {
        assert_eq!(reply(point).decode::<2>("local"), Err(Error::InvalidOutput));
    }
    for points in [json!([]), json!([[1., 0.], [0., 1.]])] {
        assert!(
            serde_json::from_value::<Embedding>(json!({
                "model": "local", "embeddings": points
            }))
            .is_err()
        );
    }
}
