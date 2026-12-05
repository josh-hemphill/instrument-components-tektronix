#![cfg(feature = "async")]
#[path = "../validation/rust/src/procedure_proof.rs"]
mod proof;
#[tokio::test]
async fn independent_procedure_scenarios() -> instrument_api::Result<()> {
    proof::run().await
}
