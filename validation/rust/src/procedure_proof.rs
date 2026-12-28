use instrument_api::{catalog::*, *};
use instrument_runtime::*;
use instrument_scpi::MessageCapabilities;
use instrument_testkit::*;
use std::{collections::BTreeSet, sync::Arc};
include!("../../../generated/procedure/cases.rs");
#[cfg(feature = "async")]
enum Handle {
    Sync(DeviceHandle),
    Native(NativeDeviceHandle),
    Worker(WorkerDeviceHandle, bool),
}
#[cfg(feature = "async")]
impl Handle {
    async fn invoke(&self, r: CatalogRequest) -> Result<CatalogReply> {
        match self {
            Self::Sync(h) => h.invoke(r),
            Self::Native(h) => h.invoke_async(r).await,
            Self::Worker(h, true) => h.invoke_async(r).await,
            Self::Worker(h, false) => h.invoke(r),
        }
    }
    async fn close(&self) -> Result<()> {
        match self {
            Self::Sync(h) => h.close(false),
            Self::Native(h) => h.close(false).await,
            Self::Worker(h, _) => h.close(false).await,
        }
    }
}
#[cfg(feature = "async")]
pub async fn run() -> Result<()> {
    let mut count = 0;
    for mode in 0..4 {
        for c in procedure_cases::cases() {
            let id = c.id.split('|').next().unwrap();
            let endpoint = Endpoint {
                scheme: if id.contains("hp5334") || id.contains("hp3585") {
                    "hpib"
                } else {
                    "scpi"
                }
                .into(),
                address: "procedure-fixture".into(),
            };
            let script = Script::new(c.script.clone()).with_capabilities(MessageCapabilities {
                max_body_bytes: 65536,
                raw_messages: true,
                end_of_message: true,
                status_byte: true,
                addressed_clear: true,
                bounded_queries: true,
                exclusive_session: true,
            });
            let registry = DriverRegistry::new(vec![factory(c.id, &endpoint, &script)?])?;
            let candidate = Candidate {
                endpoint,
                identity: Identity::default(),
            };
            let select = Selection {
                driver_id: Some(id.into()),
                ..Default::default()
            };
            let h = match mode {
                0 => Handle::Sync(registry.open(
                    &candidate,
                    &select,
                    &BTreeSet::new(),
                    ExecutionMode::Sync,
                    ConnectionOwnership::Owned,
                )?),
                1 => Handle::Native(
                    registry
                        .open_native(
                            &candidate,
                            &select,
                            &BTreeSet::new(),
                            ConnectionOwnership::Owned,
                        )
                        .await?,
                ),
                _ => Handle::Worker(
                    registry
                        .open_worker(
                            &candidate,
                            &select,
                            &BTreeSet::new(),
                            ConnectionOwnership::Owned,
                        )
                        .await?,
                    mode == 2,
                ),
            };
            for (i, r) in c.calls.iter().enumerate() {
                let actual = h.invoke(r.clone()).await;
                if i + 1 == c.calls.len()
                    && matches!(
                        c.expected_error,
                        Some(
                            ErrorKind::Parse
                                | ErrorKind::Device
                                | ErrorKind::Timeout
                                | ErrorKind::Transport
                        )
                    )
                    && !matches!(
                        r,
                        CatalogRequest::DeviceClear | CatalogRequest::AbortAndReset
                    )
                {
                    let after = script.events().len();
                    assert_eq!(
                        h.invoke(r.clone()).await.unwrap_err().kind,
                        ErrorKind::SessionNeedsRecovery,
                        "{} terminal failure follow-up mode{mode}",
                        c.id
                    );
                    assert_eq!(
                        script.events().len(),
                        after,
                        "{} replayed terminal failure",
                        c.id
                    );
                }

                if i + 1 == c.calls.len() {
                    if let Some(kind) = c.expected_error {
                        assert_eq!(actual.unwrap_err().kind, kind, "{} mode{mode}", c.id);
                    } else {
                        assert_eq!(
                            actual.unwrap_or_else(|e| panic!(
                                "{} mode{mode}: {e} {:?}",
                                c.id,
                                script.events()
                            )),
                            c.expected.clone().unwrap(),
                            "{} mode{mode}",
                            c.id
                        );
                    }
                } else {
                    actual.unwrap_or_else(|e| {
                        panic!("{} setup{i} mode{mode}: {e} {:?}", c.id, script.events())
                    });
                }
            }
            h.close()
                .await
                .unwrap_or_else(|e| panic!("{} mode{mode} close: {e} {:?}", c.id, script.events()));
            script
                .assert_complete()
                .unwrap_or_else(|e| panic!("{} mode{mode}: {e} {:?}", c.id, script.events()));
            if mode >= 2 {
                script.assert_thread_affinity()?;
            }
            count += 1;
        }
    }
    println!("PASS procedure registered scenarios: {count}");
    Ok(())
}
#[cfg(not(feature = "async"))]
pub fn run_sync() -> Result<()> {
    let mut count = 0;
    for mode in 0..1 {
        for c in procedure_cases::cases() {
            let id = c.id.split('|').next().unwrap();
            let endpoint = Endpoint {
                scheme: if id.contains("hp5334") || id.contains("hp3585") {
                    "hpib"
                } else {
                    "scpi"
                }
                .into(),
                address: "procedure-fixture".into(),
            };
            let script = Script::new(c.script.clone()).with_capabilities(MessageCapabilities {
                max_body_bytes: 65536,
                raw_messages: true,
                end_of_message: true,
                status_byte: true,
                addressed_clear: true,
                bounded_queries: true,
                exclusive_session: true,
            });
            let registry = DriverRegistry::new(vec![factory(c.id, &endpoint, &script)?])?;
            let candidate = Candidate {
                endpoint,
                identity: Identity::default(),
            };
            let select = Selection {
                driver_id: Some(id.into()),
                ..Default::default()
            };
            let h = registry.open(
                &candidate,
                &select,
                &BTreeSet::new(),
                ExecutionMode::Sync,
                ConnectionOwnership::Owned,
            )?;
            for (i, r) in c.calls.iter().enumerate() {
                let actual = h.invoke(r.clone());
                if i + 1 == c.calls.len()
                    && matches!(
                        c.expected_error,
                        Some(
                            ErrorKind::Parse
                                | ErrorKind::Device
                                | ErrorKind::Timeout
                                | ErrorKind::Transport
                        )
                    )
                    && !matches!(
                        r,
                        CatalogRequest::DeviceClear | CatalogRequest::AbortAndReset
                    )
                {
                    let after = script.events().len();
                    assert_eq!(
                        h.invoke(r.clone()).unwrap_err().kind,
                        ErrorKind::SessionNeedsRecovery,
                        "{} terminal failure follow-up mode{mode}",
                        c.id
                    );
                    assert_eq!(
                        script.events().len(),
                        after,
                        "{} replayed terminal failure",
                        c.id
                    );
                }

                if i + 1 == c.calls.len() {
                    if let Some(kind) = c.expected_error {
                        assert_eq!(actual.unwrap_err().kind, kind, "{} mode{mode}", c.id);
                    } else {
                        assert_eq!(
                            actual.unwrap_or_else(|e| panic!(
                                "{} mode{mode}: {e} {:?}",
                                c.id,
                                script.events()
                            )),
                            c.expected.clone().unwrap(),
                            "{} mode{mode}",
                            c.id
                        );
                    }
                } else {
                    actual.unwrap_or_else(|e| {
                        panic!("{} setup{i} mode{mode}: {e} {:?}", c.id, script.events())
                    });
                }
            }
            h.close(false)
                .unwrap_or_else(|e| panic!("{} close: {e} {:?}", c.id, script.events()));
            script
                .assert_complete()
                .unwrap_or_else(|e| panic!("{} mode{mode}: {e} {:?}", c.id, script.events()));
            if mode >= 2 {
                script.assert_thread_affinity()?;
            }
            count += 1;
        }
    }
    println!("PASS default-feature procedure registered scenarios: {count}");
    Ok(())
}
fn factory(case: &str, endpoint: &Endpoint, script: &Script) -> Result<Arc<dyn DriverFactory>> {
    use instrument_driver_tektronix::tds1002::*;
    let host = Arc::new(script.clone());
    Ok(Arc::new({
        let factory = Factory::new(
            vec![Binding {
                endpoint: endpoint.clone(),
                configuration: Configuration {
                    communication_module: CommunicationModule::Tds2Cma,
                    channel_1_probe: if case.contains("probe100-") {
                        Probe::X100
                    } else {
                        Probe::X10
                    },
                    channel_2_probe: Probe::X1,
                    commissioning: if case.contains("|L|") {
                        Commissioning::GpibPollAndPulseTriggerPreview
                    } else {
                        Commissioning::QualifiedGpibNormalModeConfirmed
                    },
                },
            }],
            host.clone(),
        )?;
        #[cfg(feature = "async")]
        let factory = factory.with_native_connector(host);
        factory
    }))
}
