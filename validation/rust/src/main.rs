#[cfg(feature = "async")]
mod extended_proof;
mod procedure_proof;
use instrument_api::{catalog::*, *};
use instrument_driver_tektronix as driver;
use instrument_runtime::*;
use instrument_scpi::{InventoryBinding, Output};
use instrument_testkit::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
include!("../../../generated/cases.rs");
mod afg_proof;
mod tds_examples;
mod tds_fixture;
#[cfg(feature = "async")]
mod tds_pending_proof;
mod tds_proof;
fn bindings() -> Result<BTreeMap<String, InventoryBinding>> {
    Ok(driver::profiles()?
        .into_iter()
        .map(|p| {
            let psu = p.operations().contains(&Operation::Catalog(
                CatalogOperation::DcPowerSupplySetVoltage,
            ));
            let fgen = p.operations().contains(&Operation::Catalog(
                CatalogOperation::FunctionGeneratorOutputEnable,
            ));
            let sparse = p.operations().contains(&Operation::Catalog(
                CatalogOperation::OscilloscopeSetTriggerSource,
            )) || p
                .operations()
                .contains(&Operation::Catalog(CatalogOperation::SwitchCloseRoute));
            let mut outputs = Vec::new();
            if psu {
                outputs.extend([Output::DcPowerSupply(1), Output::DcPowerSupply(3)]);
            }
            if fgen {
                outputs.push(Output::FunctionGenerator);
            }
            (
                p.id().to_owned(),
                InventoryBinding {
                    channels: if psu || sparse {
                        Some(vec![1, 3])
                    } else {
                        p.channel_ids().map(|v| v.to_vec())
                    },
                    outputs: Some(outputs),
                },
            )
        })
        .collect())
}
fn candidate() -> Candidate {
    Candidate {
        endpoint: Endpoint {
            scheme: "scpi".into(),
            address: "fixture".into(),
        },
        identity: Identity::default(),
    }
}
fn selection(id: &str) -> Selection {
    Selection {
        driver_id: Some(id.split('|').next().unwrap().into()),
        ..Selection::default()
    }
}
fn binding_for(case: &CatalogCase) -> Result<BTreeMap<String, InventoryBinding>> {
    if case.id.split('|').nth(1) == Some("U") {
        Ok(BTreeMap::new())
    } else {
        bindings()
    }
}
fn connections_for(case: &CatalogCase) -> Result<Vec<driver::ConnectionBinding>> {
    Ok(binding_for(case)?
        .into_iter()
        .map(|(driver_id, inventory)| driver::ConnectionBinding {
            driver_id,
            endpoint: candidate().endpoint,
            inventory,
        })
        .collect())
}
fn check(actual: Result<CatalogReply>, case: &CatalogCase, last: bool) {
    if last {
        if let Some(error) = case.expected_error {
            assert_eq!(actual.unwrap_err().kind, error, "{}", case.id);
        } else {
            assert_eq!(
                actual.unwrap(),
                case.expected.clone().unwrap(),
                "{}",
                case.id
            );
        }
    } else {
        actual.unwrap();
    }
}

fn afg_factory(id: &str, script: &Script, native: bool) -> Result<Option<Arc<dyn DriverFactory>>> {
    use driver::afg::{Binding, Channel, Commissioning, Factory, Model};
    let mut fields = id.split('|');
    let model = match fields.next() {
        Some("tektronix.afg3022b") => Model::Afg3022B,
        Some("tektronix.afg31022") => Model::Afg31022,
        _ => return Ok(None),
    };
    let channel = match fields.next() {
        Some("C1") => Channel::Ch1,
        Some("C2") => Channel::Ch2,
        _ => panic!("Missing qualified AFG channel in {id}"),
    };
    let factory = Factory::new(
        model,
        vec![Binding {
            endpoint: candidate().endpoint,
            channel,
            commissioning: Commissioning::BasicContinuousOutputProgrammingAuthorized,
        }],
        Arc::new(script.clone()),
    )?;
    #[cfg(feature = "async")]
    let factory = if native {
        factory.with_native_connector(Arc::new(script.clone()))
    } else {
        factory
    };
    #[cfg(not(feature = "async"))]
    assert!(!native);
    Ok(Some(Arc::new(factory)))
}
fn identities() -> Result<()> {
    let script = crate::trusted_script([]);
    let mut composed = driver::sync_factories(Arc::new(script.clone()), &BTreeMap::new())?;
    for id in ["tektronix.afg3022b|C1", "tektronix.afg31022|C2"] {
        composed.push(afg_factory(id, &script, false)?.unwrap());
    }
    let registry = DriverRegistry::new(composed.clone())?;
    for factory in composed {
        let descriptor = factory.descriptor();
        for rule in &descriptor.rules {
            let identity = match rule {
                MatchRule::ExactIdentity {
                    manufacturer,
                    model,
                    ..
                } => Identity {
                    manufacturer: Some(manufacturer.clone()),
                    model: Some(model.clone()),
                    ..Identity::default()
                },
                MatchRule::ExactProduct {
                    vendor_id,
                    product_id,
                    ..
                } => Identity {
                    vendor_id: Some(*vendor_id),
                    product_id: Some(*product_id),
                    ..Identity::default()
                },
                _ => panic!("Expected exact migrated hint"),
            };
            let mut c = candidate();
            c.identity = identity;
            assert_eq!(
                registry.select(&c, &Selection::default())?.driver_id,
                descriptor.id
            );
        }
    }
    let mut unverified = candidate();
    unverified.identity.manufacturer = Some("TEKTRONIX".into());
    unverified.identity.model = Some("AFG31022B".into());
    assert_eq!(
        registry
            .select(&unverified, &Selection::default())
            .unwrap_err()
            .kind,
        ErrorKind::DriverNotFound
    );
    assert_eq!(script.opens(), 0);
    Ok(())
}
fn synchronous() -> Result<()> {
    afg_proof::run()?;
    tds_examples::run()?;
    tds_proof::run()?;
    identities()?;
    for case in generated_cases::cases() {
        let script = catalog_script(&case);
        let factories = if let Some(factory) = afg_factory(case.id, &script, false)? {
            vec![factory]
        } else if case.id.starts_with("tektronix.tds1002|") {
            vec![tds_fixture::factory(&script, false)?]
        } else {
            driver::sync_factories_for_connections(
                Arc::new(script.clone()),
                &BTreeMap::new(),
                &connections_for(&case)?,
            )?
        };
        let registry = DriverRegistry::new(factories)?;
        let h = registry.open(
            &candidate(),
            &selection(case.id),
            &BTreeSet::new(),
            ExecutionMode::Sync,
            ConnectionOwnership::Owned,
        )?;
        for (i, request) in case.calls.iter().enumerate() {
            check(h.invoke(request.clone()), &case, i + 1 == case.calls.len());
        }
        h.close(false)?;
        assert_eq!(
            h.invoke(CatalogRequest::QueryIdentity).unwrap_err().kind,
            ErrorKind::SessionClosed,
            "{} closed",
            case.id
        );
        script.assert_complete()?;
        script.assert_thread_affinity()?;
        assert_eq!(script.opens(), 1);
        assert_eq!(script.closes(), 1);
    }
    Ok(())
}
#[cfg(feature = "async")]
async fn asynchronous() -> Result<()> {
    afg_proof::admission_async().await?;
    tds_proof::admission_async().await?;
    tds_pending_proof::run().await?;
    for mode in 0..3 {
        for case in generated_cases::cases() {
            let script = catalog_script(&case);
            let factories = if let Some(factory) = afg_factory(case.id, &script, mode == 0)? {
                vec![factory]
            } else if case.id.starts_with("tektronix.tds1002|") {
                vec![tds_fixture::factory(&script, mode == 0)?]
            } else if mode == 0 {
                driver::native_factories_for_connections(
                    Arc::new(script.clone()),
                    &BTreeMap::new(),
                    &connections_for(&case)?,
                )?
            } else {
                driver::sync_factories_for_connections(
                    Arc::new(script.clone()),
                    &BTreeMap::new(),
                    &connections_for(&case)?,
                )?
            };
            let registry = DriverRegistry::new(factories)?;
            let native = if mode == 0 {
                Some(
                    registry
                        .open_native(
                            &candidate(),
                            &selection(case.id),
                            &BTreeSet::new(),
                            ConnectionOwnership::Owned,
                        )
                        .await?,
                )
            } else {
                None
            };
            let worker = if mode > 0 {
                Some(
                    registry
                        .open_worker(
                            &candidate(),
                            &selection(case.id),
                            &BTreeSet::new(),
                            ConnectionOwnership::Owned,
                        )
                        .await?,
                )
            } else {
                None
            };
            for (i, request) in case.calls.iter().enumerate() {
                let actual = if let Some(h) = &native {
                    h.invoke_async(request.clone()).await
                } else if mode == 1 {
                    worker.as_ref().unwrap().invoke_async(request.clone()).await
                } else {
                    worker.as_ref().unwrap().invoke(request.clone())
                };
                check(actual, &case, i + 1 == case.calls.len());
            }
            if let Some(h) = native {
                h.close(false).await?;
                assert_eq!(
                    h.invoke_async(CatalogRequest::QueryIdentity)
                        .await
                        .unwrap_err()
                        .kind,
                    ErrorKind::SessionClosed
                );
            } else {
                let h = worker.unwrap();
                h.close(false).await?;
                assert_eq!(
                    h.invoke(CatalogRequest::QueryIdentity).unwrap_err().kind,
                    ErrorKind::SessionClosed
                );
                script.assert_thread_affinity()?;
            }
            script.assert_complete()?;
            assert_eq!(script.opens(), 1);
            assert_eq!(script.closes(), 1);
        }
    }
    Ok(())
}
fn main() -> Result<()> {
    std::thread::Builder::new()
        .name("package-proof".into())
        .stack_size(32 * 1024 * 1024)
        .spawn(proof)
        .expect("proof thread")
        .join()
        .expect("proof panicked")
}
fn proof() -> Result<()> {
    synchronous()?;
    #[cfg(not(feature = "async"))]
    procedure_proof::run_sync()?;
    #[cfg(feature = "async")]
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap()
        .block_on(async {
            asynchronous().await?;
            procedure_proof::run().await?;
            extended_proof::run().await
        })?;
    println!("PASS Tektronix package: {} independent cases; exact traffic, values, units, errors and resource lifetime",generated_cases::cases().len());
    Ok(())
}

fn catalog_script(case: &CatalogCase) -> Script {
    let bounded_queries =
        case.id.starts_with("tektronix.afg3022b|") || case.id.starts_with("tektronix.afg31022|");
    Script::new(case.script.clone()).with_capabilities(instrument_scpi::MessageCapabilities {
        bounded_queries,
        exclusive_session: true,
        ..Default::default()
    })
}

fn trusted_script(steps: impl IntoIterator<Item = ScriptStep>) -> Script {
    Script::new(steps).with_capabilities(instrument_scpi::MessageCapabilities {
        exclusive_session: true,
        ..Default::default()
    })
}
