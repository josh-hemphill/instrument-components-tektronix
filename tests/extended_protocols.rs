#![cfg(feature = "async")]
#[path = "../validation/rust/src/extended_proof.rs"]
mod proof;
#[tokio::test]
async fn manual_protocol_cases_and_fault_boundaries() -> instrument_api::Result<()> {
    proof::run().await
}
