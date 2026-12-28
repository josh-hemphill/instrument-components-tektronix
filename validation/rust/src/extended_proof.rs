use instrument_api::{catalog::*, *};
use instrument_runtime::*;
use instrument_scpi::MessageCapabilities;
use instrument_testkit::*;
use std::{collections::BTreeSet, sync::Arc};
include!("../../../generated/extended/cases.rs");
fn caps() -> MessageCapabilities {
    MessageCapabilities {
        max_body_bytes: 65536,
        end_of_message: true,
        raw_messages: true,
        status_byte: true,
        addressed_clear: true,
        bounded_queries: true,
        exclusive_session: true,
    }
}
fn compare(actual: Result<CatalogReply>, case: &CatalogCase, last: bool) {
    if !last {
        actual.unwrap();
        return;
    }
    if let Some(kind) = case.expected_error {
        assert_eq!(actual.unwrap_err().kind, kind, "{}", case.id);
    } else {
        assert_eq!(
            actual.unwrap(),
            case.expected.clone().unwrap(),
            "{}",
            case.id
        );
    }
}
pub async fn run() -> Result<()> {
    let mut verified = 0usize;
    let mut faults = 0usize;
    let (mut cm_runs, mut cm_faults) = (0usize, 0usize);
    for mode in 0..4 {
        for (case, injected) in proof_cases() {
            let id = case.id.split('|').next().unwrap();
            let endpoint = Endpoint {
                scheme: if id.contains("hp3585") {
                    "hpib"
                } else {
                    "scpi"
                }
                .into(),
                address: "manual-fixture".into(),
            };
            let precision_refusal = case.id.contains("|X|holdoff-wire-precision-no-io-")
                || case.id.contains("|X|precision-no-io-");
            let mut steps = case.script.clone();
            if precision_refusal {
                steps.pop();
                let healthy = extended_cases::cases()
                    .into_iter()
                    .find(|c| c.id == "tektronix.tds1002|X|holdoff-read-0.001")
                    .unwrap();
                steps.extend(healthy.script);
            }
            let script = Script::new(steps).with_capabilities(caps());
            let factory = factory(case.id, &endpoint, &script)?;
            let registry = DriverRegistry::new(vec![factory])?;
            let candidate = Candidate {
                endpoint,
                identity: Identity::default(),
            };
            let selection = Selection {
                driver_id: Some(id.into()),
                ..Default::default()
            };
            let mut observed_failure = false;
            if mode == 0 {
                let handle = registry.open(
                    &candidate,
                    &selection,
                    &BTreeSet::new(),
                    ExecutionMode::Sync,
                    ConnectionOwnership::Owned,
                )?;
                for (i, r) in case.calls.iter().enumerate() {
                    let value = handle.invoke(r.clone());
                    if let (true, Err(error)) = (injected, &value) {
                        assert_eq!(error.kind, ErrorKind::Timeout, "{}", case.id);
                        observed_failure = true;
                        break;
                    }
                    compare(value, &case, i + 1 == case.calls.len());
                }
                if precision_refusal {
                    assert_eq!(
                        handle
                            .invoke(CatalogRequest::OscilloscopeReadTriggerHoldoff)?
                            .into_quantity()?
                            .value,
                        0.001
                    );
                }
                handle.close(false)?;
            } else if mode == 1 {
                let handle = registry
                    .open_native(
                        &candidate,
                        &selection,
                        &BTreeSet::new(),
                        ConnectionOwnership::Owned,
                    )
                    .await?;
                for (i, r) in case.calls.iter().enumerate() {
                    let value = handle.invoke_async(r.clone()).await;
                    if let (true, Err(error)) = (injected, &value) {
                        assert_eq!(error.kind, ErrorKind::Timeout, "{}", case.id);
                        observed_failure = true;
                        break;
                    }
                    compare(value, &case, i + 1 == case.calls.len());
                }
                if precision_refusal {
                    assert_eq!(
                        handle
                            .invoke_async(CatalogRequest::OscilloscopeReadTriggerHoldoff)
                            .await?
                            .into_quantity()?
                            .value,
                        0.001
                    );
                }
                handle.close(false).await?;
            } else {
                let handle = registry
                    .open_worker(
                        &candidate,
                        &selection,
                        &BTreeSet::new(),
                        ConnectionOwnership::Owned,
                    )
                    .await?;
                for (i, r) in case.calls.iter().enumerate() {
                    let value = if mode == 2 {
                        handle.invoke_async(r.clone()).await
                    } else {
                        handle.invoke(r.clone())
                    };
                    if let (true, Err(error)) = (injected, &value) {
                        assert_eq!(error.kind, ErrorKind::Timeout, "{}", case.id);
                        observed_failure = true;
                        break;
                    }
                    compare(value, &case, i + 1 == case.calls.len());
                }
                if precision_refusal {
                    assert_eq!(
                        handle
                            .invoke_async(CatalogRequest::OscilloscopeReadTriggerHoldoff)
                            .await?
                            .into_quantity()?
                            .value,
                        0.001
                    );
                }
                handle.close(false).await?;
                script.assert_thread_affinity()?;
            }
            assert!(
                !injected || observed_failure,
                "{} failed to observe injected timeout",
                case.id
            );
            script
                .assert_complete()
                .unwrap_or_else(|e| panic!("{} mode{mode}: {e} {:?}", case.id, script.events()));
            verified += 1;
            if case.id.contains("|CM|") {
                cm_runs += 1;
                if injected {
                    cm_faults += 1;
                }
            }
            if injected {
                faults += 1;
            }
        }
    }
    println!("PASS extended registered scenarios: {verified}, injected timeouts: {faults}");
    assert_eq!((cm_runs, cm_faults), (404, 392));
    println!("PASS original CM subset: {cm_runs} registered runs, {cm_faults} injected timeouts");
    Ok(())
}
fn factory(id: &str, endpoint: &Endpoint, script: &Script) -> Result<Arc<dyn DriverFactory>> {
    use instrument_driver_tektronix::tds1002::*;
    let host = Arc::new(script.clone());
    Ok(Arc::new(
        Factory::new(
            vec![Binding {
                endpoint: endpoint.clone(),
                configuration: Configuration {
                    communication_module: if id.contains("|CM|") {
                        CommunicationModule::Tds2Cm
                    } else {
                        CommunicationModule::Tds2Cma
                    },
                    channel_1_probe: Probe::X1,
                    channel_2_probe: Probe::X1,
                    commissioning: if id.contains("|L|") {
                        Commissioning::GpibPollAndPulseTriggerPreview
                    } else {
                        Commissioning::QualifiedGpibNormalModeConfirmed
                    },
                },
            }],
            host.clone(),
        )?
        .with_native_connector(host),
    ))
}

fn proof_cases() -> impl Iterator<Item = (CatalogCase, bool)> {
    extended_cases::cases().into_iter().flat_map(|case| {
        let count = if case.expected_error.is_none() {
            case.script.len().saturating_sub(1)
        } else {
            0
        };
        std::iter::once((case.clone(), false)).chain((0..count).filter_map(move |index| {
            let failure = DriverError::new(ErrorKind::Timeout, "Injected exchange deadline");
            let step = match &case.script[index] {
                ScriptStep::Write(m) => ScriptStep::WriteFailure(m.clone(), failure),
                ScriptStep::Query(m, _) => ScriptStep::Query(m.clone(), Err(failure)),
                ScriptStep::QueryBytes(m, n, _) => {
                    ScriptStep::QueryBytes(m.clone(), *n, Err(failure))
                }
                ScriptStep::Status(_) => ScriptStep::Status(Err(failure)),
                ScriptStep::DeviceClear(_) => ScriptStep::DeviceClear(Err(failure)),
                _ => return None,
            };
            let mut changed = case.clone();
            changed.script.truncate(index);
            changed.script.push(step);
            changed.script.push(ScriptStep::Close(Ok(())));
            Some((changed, true))
        }))
    })
}
