//! Independent factory admission and failure-lifecycle cases for the commissioned AFG.
use instrument_api::{catalog::*, *};
use instrument_driver_tektronix::afg::{Binding, Channel, Commissioning, Factory, Model};
use instrument_runtime::{DeviceHandle, DriverRegistry, Selection};
use instrument_scpi::{
    coordination::{BusBinding, BusCoordinator, BusKey, CoordinatedConnector, DeviceAddress},
    MessageCapabilities, ScpiFactoryInspection,
};
use instrument_testkit::{Script, ScriptStep};
use std::{collections::BTreeSet, sync::Arc};

const LEGACY_ID: &str = "TEKTRONIX,AFG3022B,C010203,SCPI:99.0 FV:3.2.4";
const OTHER_ID: &str = "TEKTRONIX,AFG3022B,C040506,SCPI:99.0 FV:3.2.4";
const PHYSICAL: DeviceAddress = DeviceAddress {
    primary: 7,
    secondary: None,
};
const NEIGHBOR: DeviceAddress = DeviceAddress {
    primary: 8,
    secondary: None,
};
const ENABLE: Operation = Operation::Catalog(CatalogOperation::FunctionGeneratorOutputEnable);
const CLOSE: ScriptStep = ScriptStep::Close(Ok(()));

fn candidate(address: &str, model: &str) -> Candidate {
    Candidate {
        endpoint: Endpoint {
            scheme: "scpi".into(),
            address: address.into(),
        },
        identity: Identity {
            manufacturer: Some("tektronix".into()),
            model: Some(model.into()),
            serial: Some("C010203".into()),
            ..Identity::default()
        },
    }
}

fn binding(address: &str, channel: Channel) -> Binding {
    Binding {
        endpoint: candidate(address, "AFG3022B").endpoint,
        channel,
        commissioning: Commissioning::BasicContinuousOutputProgrammingAuthorized,
    }
}

fn capabilities() -> MessageCapabilities {
    MessageCapabilities {
        bounded_queries: true,
        exclusive_session: true,
        ..MessageCapabilities::default()
    }
}

fn factory(model: Model, script: &Script) -> Result<Factory> {
    Factory::new(
        model,
        vec![
            binding("fixture", Channel::Ch2),
            binding("other", Channel::Ch1),
        ],
        Arc::new(script.clone()),
    )
}

fn selection(id: &str) -> Selection {
    Selection {
        driver_id: Some(id.into()),
        ..Selection::default()
    }
}

fn query(message: &str, response: &str) -> ScriptStep {
    ScriptStep::Query(message.into(), Ok(response.into()))
}

fn script(steps: impl IntoIterator<Item = ScriptStep>) -> Script {
    Script::new(steps).with_capabilities(capabilities())
}

fn expect_error<T>(result: Result<T>, expected: ErrorKind) {
    assert_eq!(
        result.err().expect("operation unexpectedly succeeded").kind,
        expected
    );
}

fn open(script: &Script, ownership: ConnectionOwnership) -> Result<DeviceHandle> {
    DriverRegistry::new(vec![
        Arc::new(factory(Model::Afg3022B, script)?) as Arc<dyn DriverFactory>
    ])?
    .open(
        &candidate("fixture", "AFG3022B"),
        &selection("tektronix.afg3022b"),
        &BTreeSet::from([ENABLE]),
        ExecutionMode::Sync,
        ownership,
    )
}

fn factory_admission() -> Result<()> {
    let silent = script([]);
    let make = |bindings| Factory::new(Model::Afg3022B, bindings, Arc::new(silent.clone()));
    expect_error(make(vec![]), ErrorKind::InvalidArgument);
    let mut uncommissioned = binding("fixture", Channel::Ch2);
    uncommissioned.commissioning = Commissioning::Unknown;
    expect_error(make(vec![uncommissioned]), ErrorKind::InvalidArgument);
    for scheme in ["usb", " SCPI", "scpi\u{a0}"] {
        let mut entry = binding("fixture", Channel::Ch2);
        entry.endpoint.scheme = scheme.into();
        expect_error(make(vec![entry]), ErrorKind::InvalidArgument);
    }
    for address in ["", " fixture", "fixture\n", "fixtüré"] {
        expect_error(
            make(vec![binding(address, Channel::Ch1)]),
            ErrorKind::InvalidArgument,
        );
    }
    let mut duplicate = binding("fixture", Channel::Ch1);
    duplicate.endpoint.scheme = "SCPI".into();
    expect_error(
        make(vec![binding("fixture", Channel::Ch2), duplicate]),
        ErrorKind::InvalidArgument,
    );
    let mut boundary: Vec<_> = (0..4096)
        .map(|i| binding(&format!("address-{i}"), Channel::Ch1))
        .collect();
    make(boundary.clone())?;
    boundary.push(binding("last", Channel::Ch2));
    expect_error(make(boundary), ErrorKind::InvalidArgument);

    for (model, label, id) in [
        (Model::Afg3022B, "AFG3022B", "tektronix.afg3022b"),
        (Model::Afg31022, "AFG31022", "tektronix.afg31022"),
    ] {
        let factory = Arc::new(factory(model, &silent)?);
        let registry = DriverRegistry::new(vec![factory.clone() as Arc<dyn DriverFactory>])?;
        let mut wrong_manufacturer = candidate("fixture", label);
        wrong_manufacturer.identity.manufacturer = Some("other".into());
        let required = BTreeSet::from([ENABLE]);
        for wrong in [
            candidate("fixture", "AFG31022B"),
            candidate("fixture", "AFG31000"),
            wrong_manufacturer,
        ] {
            expect_error(
                registry.select(&wrong, &Selection::default()),
                ErrorKind::DriverNotFound,
            );
            let context = OpenContext {
                candidate: &wrong,
                ownership: ConnectionOwnership::Owned,
                required: &required,
            };
            expect_error(factory.open(&context), ErrorKind::InvalidArgument);
            expect_error(
                factory.inspect_operations(&context, capabilities()),
                ErrorKind::InvalidArgument,
            );
            expect_error(
                registry.open(
                    &wrong,
                    &selection(id),
                    &required,
                    ExecutionMode::Sync,
                    ConnectionOwnership::Owned,
                ),
                ErrorKind::InvalidArgument,
            );
        }
        let known = candidate("fixture", label);
        assert_eq!(
            registry.select(&known, &Selection::default())?.driver_id,
            id
        );
        expect_error(
            registry.open(
                &candidate("unbound", label),
                &selection(id),
                &required,
                ExecutionMode::Sync,
                ConnectionOwnership::Owned,
            ),
            ErrorKind::InvalidArgument,
        );
        expect_error(
            registry.open(
                &known,
                &selection(id),
                &BTreeSet::from([Operation::Reset]),
                ExecutionMode::Sync,
                ConnectionOwnership::Owned,
            ),
            ErrorKind::UnsupportedOperation,
        );
        let context = OpenContext {
            candidate: &known,
            ownership: ConnectionOwnership::Owned,
            required: &required,
        };
        for missing in [
            MessageCapabilities {
                bounded_queries: false,
                ..capabilities()
            },
            MessageCapabilities {
                exclusive_session: false,
                ..capabilities()
            },
            MessageCapabilities {
                max_body_bytes: 255,
                ..capabilities()
            },
        ] {
            expect_error(
                factory.inspect_operations(&context, missing),
                ErrorKind::UnsupportedOperation,
            );
            expect_error(
                factory.inspect_numeric_channels(&context, missing),
                ErrorKind::UnsupportedOperation,
            );
        }
        for (address, channel) in [("fixture", 2), ("other", 1)] {
            let selected = candidate(address, label);
            let context = OpenContext {
                candidate: &selected,
                ..context
            };
            let available = factory.inspect_operations(&context, capabilities())?;
            assert_eq!(available, factory.descriptor().operations);
            assert_eq!(
                factory
                    .inspect_numeric_channels(&context, capabilities())?
                    .unwrap()
                    .channels(),
                &BTreeSet::from([channel]),
            );
        }
    }
    assert_eq!(silent.opens(), 0);
    silent.assert_complete()?;

    let limited = Script::new([CLOSE]).with_capabilities(MessageCapabilities {
        exclusive_session: false,
        ..capabilities()
    });
    expect_error(
        open(&limited, ConnectionOwnership::Owned),
        ErrorKind::UnsupportedOperation,
    );
    limited.assert_complete()?;
    assert_eq!((limited.opens(), limited.closes()), (1, 1));
    assert_eq!(
        limited.events().len(),
        1,
        "missing transport capability emitted a SCPI message"
    );
    Ok(())
}

fn safe_refusals() -> Result<()> {
    let fixture = script([
        query("*IDN?", "TEKTRONIX,AFG3022C,C010203,SCPI:99.0 FV:3.2.4"),
        query("*IDN?", "TEKTRONIX,AFG3022B,C000000,SCPI:99.0 FV:3.2.4"),
        query("*IDN?", LEGACY_ID),
        ScriptStep::Write(":OUTP2:STAT OFF".into()),
        query("*OPC?", "1"),
        query(":OUTP2:STAT?", "0"),
        CLOSE,
    ]);
    let handle = open(&fixture, ConnectionOwnership::Owned)?;
    assert!(fixture.events().is_empty(), "open is passive");
    for value in [f64::NAN, f64::INFINITY, -1.0] {
        expect_error(
            FunctionGenerator(&handle).set_frequency(value),
            ErrorKind::InvalidArgument,
        );
    }
    assert!(
        fixture.events().is_empty(),
        "invalid local requests emitted SCPI"
    );
    for _ in 0..2 {
        expect_error(
            FunctionGenerator(&handle).output_enable(false),
            ErrorKind::UnsupportedOperation,
        );
    }
    FunctionGenerator(&handle).output_enable(false)?;
    handle.close(false)?;
    expect_error(
        FunctionGenerator(&handle).query_identity(),
        ErrorKind::SessionClosed,
    );
    handle.close(false)?;
    fixture.assert_complete()?;
    assert_eq!(fixture.closes(), 1);
    Ok(())
}

fn ambiguous_mutation() -> Result<()> {
    for ownership in [ConnectionOwnership::Owned, ConnectionOwnership::Borrowed] {
        let closes = usize::from(ownership == ConnectionOwnership::Owned);
        for (mut steps, failure) in [
            (
                vec![query("*IDN?", "TEKTRONIX,AFG3022B,C010203")],
                ErrorKind::Parse,
            ),
            (
                vec![
                    query("*IDN?", LEGACY_ID),
                    ScriptStep::WriteFailure(
                        ":OUTP2:STAT OFF".into(),
                        DriverError::new(ErrorKind::Timeout, "Write may have arrived"),
                    ),
                ],
                ErrorKind::Timeout,
            ),
            (
                vec![
                    query("*IDN?", LEGACY_ID),
                    ScriptStep::Write(":OUTP2:STAT OFF".into()),
                    ScriptStep::Query(
                        "*OPC?".into(),
                        Err(DriverError::new(ErrorKind::Timeout, "Completion uncertain")),
                    ),
                ],
                ErrorKind::Timeout,
            ),
            (
                vec![
                    query("*IDN?", LEGACY_ID),
                    ScriptStep::Write(":OUTP2:STAT OFF".into()),
                    query("*OPC?", "1"),
                    query(":OUTP2:STAT?", "1"),
                ],
                ErrorKind::Device,
            ),
        ] {
            steps.extend((closes == 1).then_some(CLOSE));
            let fixture = script(steps);
            let handle = open(&fixture, ownership)?;
            expect_error(FunctionGenerator(&handle).output_enable(false), failure);
            let after_failure = fixture.events().len();
            expect_error(
                FunctionGenerator(&handle).query_identity(),
                ErrorKind::SessionNeedsRecovery,
            );
            expect_error(handle.recover(), ErrorKind::SessionNeedsRecovery);
            assert_eq!(
                fixture.events().len(),
                after_failure,
                "quarantine sent more traffic"
            );
            handle.close(false)?;
            handle.close(false)?;
            fixture.assert_complete()?;
            assert_eq!(fixture.closes(), closes);
        }
    }
    Ok(())
}

fn coordinated() -> Result<(BusCoordinator, BusKey, Vec<Binding>, Vec<BusBinding>)> {
    let coordinator = BusCoordinator::default();
    let board = BusKey {
        provider: "afg-proof-gpib".into(),
        board: 0,
    };
    coordinator.register_bus(board.clone(), None)?;
    let afg_bindings = vec![
        binding("gpib-primary", Channel::Ch2),
        binding("gpib-alias", Channel::Ch2),
        binding("gpib-neighbor", Channel::Ch1),
    ];
    let bus_bindings = afg_bindings
        .iter()
        .zip([PHYSICAL, PHYSICAL, NEIGHBOR])
        .map(|(binding, device)| BusBinding {
            endpoint: binding.endpoint.clone(),
            bus: board.clone(),
            device,
        })
        .collect();
    Ok((coordinator, board, afg_bindings, bus_bindings))
}

fn neighbor() -> Candidate {
    let mut selected = candidate("gpib-neighbor", "AFG3022B");
    selected.identity.serial = Some("C040506".into());
    selected
}

fn coordinated_reopen() -> Result<()> {
    let (coordinator, board, bindings, routes) = coordinated()?;
    let fixture = Script::new([
        query("*IDN?", LEGACY_ID),
        CLOSE,
        query("*IDN?", LEGACY_ID),
        ScriptStep::WriteFailure(
            ":OUTP2:STAT OFF".into(),
            DriverError::new(ErrorKind::Timeout, "Physical write may have arrived"),
        ),
        CLOSE,
        query("*IDN?", OTHER_ID),
        CLOSE,
        CLOSE,
    ])
    .with_capabilities(MessageCapabilities {
        bounded_queries: true,
        ..MessageCapabilities::default()
    });
    let connector =
        CoordinatedConnector::new(Arc::new(fixture.clone()), coordinator.clone(), routes)?;
    let factory = Factory::new(Model::Afg3022B, bindings, Arc::new(connector))?;
    let registry = DriverRegistry::new(vec![Arc::new(factory) as Arc<dyn DriverFactory>])?;
    let explicit = selection("tektronix.afg3022b");
    let required = BTreeSet::from([ENABLE]);
    let open = |candidate: &Candidate| {
        registry.open(
            candidate,
            &explicit,
            &required,
            ExecutionMode::Sync,
            ConnectionOwnership::Owned,
        )
    };
    let primary = candidate("gpib-primary", "AFG3022B");
    let alias = candidate("gpib-alias", "AFG3022B");

    let first = open(&primary)?;
    expect_error(open(&alias), ErrorKind::InvalidArgument);
    assert_eq!(fixture.opens(), 1, "physical alias reached the host");
    assert_eq!(
        FunctionGenerator(&first).query_identity()?.serial,
        "C010203"
    );
    first.close(false)?;

    let reopened = open(&alias)?;
    expect_error(
        FunctionGenerator(&reopened).output_enable(false),
        ErrorKind::Timeout,
    );
    assert!(coordinator.needs_recovery(&board, PHYSICAL)?);
    assert!(!coordinator.needs_recovery(&board, NEIGHBOR)?);
    reopened.close(false)?;

    let fenced = open(&primary)?;
    let events = fixture.events().len();
    expect_error(
        FunctionGenerator(&fenced).query_identity(),
        ErrorKind::SessionNeedsRecovery,
    );
    assert_eq!(
        fixture.events().len(),
        events,
        "reopening bypassed the physical-device fence"
    );
    let other = open(&neighbor())?;
    assert_eq!(
        FunctionGenerator(&other).query_identity()?.serial,
        "C040506"
    );
    other.close(false)?;
    fenced.close(false)?;
    fixture.assert_complete()?;
    assert_eq!((fixture.opens(), fixture.closes()), (4, 4));
    println!("PASS AFG coordinated physical aliases, resource release, and per-device quarantine across reopen");
    Ok(())
}

#[cfg(feature = "async")]
async fn coordinated_serialization() -> Result<()> {
    use instrument_scpi::coordination::CoordinatedAsyncConnector;
    use instrument_testkit::ScriptCheckpoint;
    use std::{
        future::{poll_fn, Future},
        task::Poll,
        time::Duration,
    };

    let (coordinator, board, bindings, routes) = coordinated()?;
    let checkpoint = ScriptCheckpoint::default();
    let fixture = Script::new([
        query("*IDN?", LEGACY_ID),
        ScriptStep::Write(":OUTP2:STAT OFF".into()),
        query("*OPC?", "1"),
        query(":OUTP2:STAT?", "0"),
        query("*IDN?", OTHER_ID),
        CLOSE,
        query("*IDN?", LEGACY_ID),
        CLOSE,
        CLOSE,
    ])
    .with_capabilities(MessageCapabilities {
        bounded_queries: true,
        ..MessageCapabilities::default()
    })
    .with_checkpoint(2, checkpoint.clone())?;
    let sync = CoordinatedConnector::new(
        Arc::new(fixture.clone()),
        coordinator.clone(),
        routes.clone(),
    )?;
    let native =
        CoordinatedAsyncConnector::new(Arc::new(fixture.clone()), coordinator.clone(), routes)?;
    let factory = Factory::new(Model::Afg3022B, bindings, Arc::new(sync))?
        .with_native_connector(Arc::new(native));
    let registry = DriverRegistry::new(vec![Arc::new(factory) as Arc<dyn DriverFactory>])?;
    let explicit = selection("tektronix.afg3022b");
    let required = BTreeSet::from([ENABLE]);
    let owned = ConnectionOwnership::Owned;
    let primary = candidate("gpib-primary", "AFG3022B");
    let alias = candidate("gpib-alias", "AFG3022B");
    let other = neighbor();
    let first = registry
        .open_native(&primary, &explicit, &required, owned)
        .await?;
    let second = registry
        .open_native(&other, &explicit, &required, owned)
        .await?;

    let mut mutation = Box::pin(
        first.invoke_async(CatalogRequest::FunctionGeneratorOutputEnable { enabled: false }),
    );
    tokio::time::timeout(
        Duration::from_secs(5),
        poll_fn(|cx| {
            assert!(mutation.as_mut().poll(cx).is_pending());
            if checkpoint.entered() {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        }),
    )
    .await
    .expect("AFG did not reach the completion checkpoint");
    assert!(coordinator.snapshot(&board)?.active);

    expect_error(
        registry.open(&alias, &explicit, &required, ExecutionMode::Sync, owned),
        ErrorKind::InvalidArgument,
    );
    let mut queued = Box::pin(second.invoke_async(CatalogRequest::QueryIdentity));
    poll_fn(|cx| {
        assert!(queued.as_mut().poll(cx).is_pending());
        Poll::Ready(())
    })
    .await;
    assert_eq!(coordinator.snapshot(&board)?.pending, 1);
    assert_eq!(
        fixture.events(),
        ["query:*IDN?", "write::OUTP2:STAT OFF", "query:*OPC?"]
    );
    assert_eq!(
        fixture.opens(),
        2,
        "alias opened the underlying resource during active IO"
    );

    checkpoint.release();
    tokio::time::timeout(Duration::from_secs(5), mutation)
        .await
        .expect("AFG mutation did not complete")?;
    let report = tokio::time::timeout(Duration::from_secs(5), queued)
        .await
        .expect("neighbor was not admitted")?;
    assert_eq!(report.into_identity()?.serial, "C040506");
    assert_eq!(fixture.events()[3..], ["query::OUTP2:STAT?", "query:*IDN?"]);
    assert_eq!(coordinator.snapshot(&board)?.pending, 0);
    expect_error(
        registry.open(&alias, &explicit, &required, ExecutionMode::Sync, owned),
        ErrorKind::InvalidArgument,
    );

    first.close(false).await?;
    assert!(first.resource_release_snapshot().resource_terminal);
    let reopened = registry.open(&alias, &explicit, &required, ExecutionMode::Sync, owned)?;
    assert_eq!(
        FunctionGenerator(&reopened).query_identity()?.serial,
        "C010203"
    );
    reopened.close(false)?;
    second.close(false).await?;
    fixture.assert_complete()?;
    assert_eq!((fixture.opens(), fixture.closes()), (3, 3));
    println!("PASS AFG coordinated native transaction keeps the same-board neighbor behind its complete readback");
    Ok(())
}

pub fn run() -> Result<()> {
    factory_admission()?;
    safe_refusals()?;
    ambiguous_mutation()?;
    coordinated_reopen()?;
    println!("PASS AFG factory admission, passive channel inspection, identity refusals, quarantine and ownership");
    Ok(())
}

#[cfg(feature = "async")]
pub async fn admission_async() -> Result<()> {
    use instrument_api::cancellation::CancellationFlag;
    use instrument_testkit::ScriptCheckpoint;
    use std::{
        future::Future,
        task::{Context, Waker},
    };

    let silent = script([]);
    let selected = candidate("fixture", "AFG3022B");
    let wrong = candidate("fixture", "AFG31022B");
    let explicit = selection("tektronix.afg3022b");
    let required = BTreeSet::from([ENABLE]);
    let owned = ConnectionOwnership::Owned;
    let registry = DriverRegistry::new(vec![
        Arc::new(factory(Model::Afg3022B, &silent)?) as Arc<dyn DriverFactory>
    ])?;
    expect_error(
        registry
            .open_native(&selected, &explicit, &required, owned)
            .await,
        ErrorKind::UnsupportedExecutionMode,
    );
    let native_factory =
        factory(Model::Afg3022B, &silent)?.with_native_connector(Arc::new(silent.clone()));
    let registry = DriverRegistry::new(vec![Arc::new(native_factory) as Arc<dyn DriverFactory>])?;
    expect_error(
        registry
            .open_native(&wrong, &explicit, &required, owned)
            .await,
        ErrorKind::InvalidArgument,
    );
    expect_error(
        registry
            .open_worker(&wrong, &explicit, &required, owned)
            .await,
        ErrorKind::InvalidArgument,
    );
    assert_eq!(silent.opens(), 0);
    silent.assert_complete()?;

    for ownership in [ConnectionOwnership::Owned, ConnectionOwnership::Borrowed] {
        let closes = usize::from(ownership == ConnectionOwnership::Owned);
        let checkpoint = ScriptCheckpoint::default();
        let mut steps = vec![
            query("*IDN?", LEGACY_ID),
            ScriptStep::Write(":OUTP2:STAT OFF".into()),
            query("*OPC?", "1"),
        ];
        steps.extend((closes == 1).then_some(CLOSE));
        let fixture = script(steps).with_checkpoint(2, checkpoint.clone())?;
        let native =
            factory(Model::Afg3022B, &fixture)?.with_native_connector(Arc::new(fixture.clone()));
        let registry = DriverRegistry::new(vec![Arc::new(native) as Arc<dyn DriverFactory>])?;
        let handle = registry
            .open_native(&selected, &explicit, &required, ownership)
            .await?;
        let request = CatalogRequest::FunctionGeneratorOutputEnable { enabled: false };
        drop(handle.invoke_async(request.clone()));
        assert!(fixture.events().is_empty());
        let mut pending = Box::pin(handle.invoke_async(request));
        for _ in 0..16 {
            assert!(pending
                .as_mut()
                .poll(&mut Context::from_waker(Waker::noop()))
                .is_pending());
            if checkpoint.entered() {
                break;
            }
        }
        assert!(
            checkpoint.entered(),
            "completion was not pending after a delivered write"
        );
        let cancellation = CancellationFlag::default();
        cancellation.cancel();
        let cancelled = std::future::poll_fn(|context| {
            let _scope = cancellation.enter();
            pending.as_mut().poll(context)
        })
        .await;
        expect_error(cancelled, ErrorKind::Cancelled);
        drop(pending);
        expect_error(
            handle.invoke_async(CatalogRequest::QueryIdentity).await,
            ErrorKind::SessionNeedsRecovery,
        );
        handle.close(false).await?;
        fixture.assert_complete()?;
        assert_eq!(fixture.closes(), closes);
    }
    coordinated_serialization().await?;
    println!("PASS AFG native and worker admission, pending post-write cancellation and resource ownership");
    Ok(())
}
