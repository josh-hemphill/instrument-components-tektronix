#[path = "../validation/rust/src/procedure_proof.rs"]
mod proof;
#[cfg(feature = "async")]
#[tokio::test]
async fn independent_procedure_scenarios() -> instrument_api::Result<()> {
    proof::run().await
}

#[cfg(not(feature = "async"))]
#[test]
fn default_feature_procedure_scenarios() -> instrument_api::Result<()> {
    proof::run_sync()
}
