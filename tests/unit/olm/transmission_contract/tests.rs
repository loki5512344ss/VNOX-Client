//! The private async driver has no standalone fixture in the transport harness.
//! Pair this source contract with the real final-check machine regression.
#[test]
fn terminal_final_transmission_error_emits_message_failures_before_unavailable() {
    let source = include_str!("../../../../src/net/session/handlers/core/olm.rs");
    let branch = source
        .split("if let Err(error) = machine.check_transmission(&request)")
        .nth(1)
        .expect("final transmission check error branch")
        .split("#[cfg(debug_assertions)]")
        .next()
        .unwrap();
    let retained = branch
        .find("machine.failed_jobs(")
        .expect("final transmission failure must report retained logical messages");
    let failure_event = branch
        .find("NetEvent::OlmSendFailed")
        .expect("retained failures must become UI terminal failure events");
    let unavailable = branch
        .find("NetEvent::OlmUnavailable")
        .expect("final transmission failure must disable encrypted messaging");
    assert!(retained < failure_event && failure_event < unavailable);
    assert!(branch.contains("OlmSendFailure::StorageUnavailable"));
    assert!(
        branch.contains("break;"),
        "failed check cannot reach wire write"
    );
}
