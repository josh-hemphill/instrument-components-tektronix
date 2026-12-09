using InstrumentComponents.Drivers;
using InstrumentComponents.Drivers.Catalog;
using InstrumentComponents.Drivers.Tektronix;
using InstrumentComponents.Runtime;
using InstrumentComponents.Scpi;
using InstrumentComponents.TestKit;
using Identity = InstrumentComponents.Drivers.DeviceIdentity;

internal static class AfgProof
{
    private const string LegacyIdentity = "TEKTRONIX,AFG3022B,C010203,SCPI:99.0 FV:3.2.4";
    private const string OtherIdentity = "TEKTRONIX,AFG3022B,C040506,SCPI:99.0 FV:3.2.4";
    private static readonly BusDeviceAddress Physical = new(7);
    private static readonly BusDeviceAddress NeighborAddress = new(8);
    private const Operation Enable = Operation.CatalogFunctionGeneratorOutputEnable;
    private static readonly DriverSelection LegacySelection = new(DriverId: "tektronix.afg3022b");
    private static readonly MessageCapabilities Qualified = new(BoundedQueries: true, ExclusiveSession: true);
    private static readonly FunctionGeneratorOutputEnableRequest Disable = new(false);

    private static DeviceCandidate Candidate(string address = "fixture", string model = "AFG3022B") =>
        new(new("scpi", address), new Identity("tektronix", model, "C010203"));

    private static AfgBinding Binding(string address = "fixture", AfgChannel channel = AfgChannel.Ch2) =>
        new(Candidate(address).Endpoint, channel, AfgCommissioning.BasicContinuousOutputProgrammingAuthorized);

    private static AfgFactory Factory(Script script, AfgModel model = AfgModel.Afg3022B, bool native = false) =>
        new(model, [Binding(), Binding("other", AfgChannel.Ch1)], script, native ? script : null);

    private static DeviceHandle Open(Script script, ConnectionOwnership ownership) =>
        new DriverRegistry([Factory(script)]).Open(Candidate(), LegacySelection, [Enable], ownership: ownership);

    private static void Require(bool condition, string message)
    {
        if (!condition)
            throw new InvalidOperationException(message);
    }

    private static void Error(DriverErrorKind expected, Action action)
    {
        try { action(); }
        catch (DriverException error) when (error.Kind == expected) { return; }
        throw new InvalidOperationException($"Expected AFG driver error {expected}");
    }

    private static async Task ErrorAsync(DriverErrorKind expected, Func<Task> action)
    {
        try { await action(); }
        catch (DriverException error) when (error.Kind == expected) { return; }
        throw new InvalidOperationException($"Expected AFG driver error {expected}");
    }

    private static void FactoryAdmission()
    {
        var silent = new Script([], Qualified);
        AfgFactory Make(IEnumerable<AfgBinding> entries) => new(AfgModel.Afg3022B, entries, silent);
        Error(DriverErrorKind.InvalidArgument, () => Make([]));
        Error(DriverErrorKind.InvalidArgument, () => new AfgFactory((AfgModel)99, [Binding()], silent));
        Error(DriverErrorKind.InvalidArgument, () => Make([Binding(channel: (AfgChannel)99)]));
        foreach (var commissioning in new[] { AfgCommissioning.Unknown, (AfgCommissioning)99 })
            Error(DriverErrorKind.InvalidArgument, () => Make([Binding() with { Commissioning = commissioning }]));
        foreach (var scheme in new[] { "usb", " SCPI", "scpi\u00a0" })
            Error(DriverErrorKind.InvalidArgument, () => Make([Binding() with { Endpoint = new(scheme, "fixture") }]));
        foreach (var address in new[] { "", " fixture", "fixture\n", "fixtüré" })
            Error(DriverErrorKind.InvalidArgument, () => Make([Binding(address)]));
        Error(DriverErrorKind.InvalidArgument, () => Make([
            Binding(), Binding(channel: AfgChannel.Ch1) with { Endpoint = new("SCPI", "fixture") }
        ]));
        var boundary = Enumerable.Range(0, 4096).Select(i => Binding($"address-{i}")).ToArray();
        Make(boundary);
        Error(DriverErrorKind.InvalidArgument, () => Make(boundary.Append(Binding("last"))));

        foreach (var (model, label, id) in new[]
        {
            (AfgModel.Afg3022B, "AFG3022B", "tektronix.afg3022b"),
            (AfgModel.Afg31022, "AFG31022", "tektronix.afg31022")
        })
        {
            var entries = new List<AfgBinding> { Binding(), Binding("other", AfgChannel.Ch1) };
            var factory = new AfgFactory(model, entries, silent);
            entries[0] = Binding("replacement", AfgChannel.Ch1);
            entries.Clear();
            var registry = new DriverRegistry([factory]);
            var selection = new DriverSelection(DriverId: id);
            var known = Candidate(model: label);
            Require(registry.Select(known).DriverId == id, "Exact AFG identity did not select the factory");
            var required = new HashSet<Operation> { Enable };
            var context = new DriverOpenContext(known, ConnectionOwnership.Owned, required);
            foreach (var wrong in new[]
            {
                Candidate(model: "AFG31022B"),
                Candidate(model: "AFG31000"),
                known with { Identity = new Identity("other", label) }
            })
            {
                Error(DriverErrorKind.DriverNotFound, () => registry.Select(wrong));
                Error(DriverErrorKind.InvalidArgument, () => registry.Open(wrong, selection, required));
                Error(DriverErrorKind.InvalidArgument, () => factory.Open(context with { Candidate = wrong }));
                Error(DriverErrorKind.InvalidArgument, () => factory.InspectOperations(context with { Candidate = wrong }, Qualified));
            }
            Error(DriverErrorKind.InvalidArgument, () => registry.Open(Candidate("unbound", label), selection, required));
            Error(DriverErrorKind.InvalidArgument, () => factory.Open(context with { Ownership = (ConnectionOwnership)99 }));
            Error(DriverErrorKind.UnsupportedOperation, () => registry.Open(known, selection, [Operation.Reset]));
            foreach (var missing in new[]
            {
                Qualified with { BoundedQueries = false },
                Qualified with { ExclusiveSession = false },
                Qualified with { MaxBodyBytes = 255 }
            })
            {
                Error(DriverErrorKind.UnsupportedOperation, () => factory.InspectOperations(context, missing));
                Error(DriverErrorKind.UnsupportedOperation, () => factory.InspectNumericChannels(context, missing));
            }
            foreach (var (address, channel) in new[] { ("fixture", 2U), ("other", 1U) })
            {
                var bound = context with { Candidate = Candidate(address, label) };
                Require(factory.InspectNumericChannels(bound, Qualified).Channels.SetEquals([channel]),
                    "AFG inspection returned an unbound channel");
                Require(factory.InspectOperations(bound, Qualified).SetEquals(factory.Descriptor.Operations),
                    "AFG inspection differed from the declared qualified surface");
            }
        }
        Require(silent.Opens == 0 && silent.Events.Count == 0, "AFG admission used the connector");
        silent.AssertComplete();

        var limited = new Script([ScriptStep.Close()], Qualified with { ExclusiveSession = false });
        Error(DriverErrorKind.UnsupportedOperation, () => Open(limited, ConnectionOwnership.Owned));
        limited.AssertComplete();
        Require(limited.Opens == 1 && limited.Closes == 1 && limited.Events.Count == 1,
            "Missing capability did not close cleanly or emitted a SCPI message");
    }

    private static void SafeRefusals()
    {
        var script = new Script([
            ScriptStep.Query("*IDN?", "TEKTRONIX,AFG3022C,C010203,SCPI:99.0 FV:3.2.4"),
            ScriptStep.Query("*IDN?", "TEKTRONIX,AFG3022B,C000000,SCPI:99.0 FV:3.2.4"),
            ScriptStep.Query("*IDN?", LegacyIdentity),
            ScriptStep.Write(":OUTP2:STAT OFF"),
            ScriptStep.Query("*OPC?", "1"),
            ScriptStep.Query(":OUTP2:STAT?", "0"),
            ScriptStep.Close()
        ], Qualified);
        using var handle = Open(script, ConnectionOwnership.Owned);
        var generator = new FunctionGenerator(handle);
        Require(script.Events.Count == 0, "AFG open sent SCPI");
        foreach (var value in new[] { double.NaN, double.PositiveInfinity, -1.0 })
            Error(DriverErrorKind.InvalidArgument, () => generator.SetFrequency(value));
        Error(DriverErrorKind.InvalidArgument, () => generator.SetWaveform((Waveform)99));
        Error(DriverErrorKind.InvalidArgument, () => generator.SetAmplitudeUnit((AmplitudeUnit)99));
        Require(script.Events.Count == 0, "Invalid AFG configuration sent SCPI");
        for (var count = 0; count < 2; count++)
            Error(DriverErrorKind.UnsupportedOperation, () => generator.OutputEnable(false));
        Require(!handle.RecoveryRequired, "A recognized identity disagreement quarantined the session");
        generator.OutputEnable(false);
        handle.Close();
        Error(DriverErrorKind.SessionClosed, () => generator.QueryIdentity());
        handle.Close();
        script.AssertComplete();
        Require(script.Closes == 1, "AFG disposed an owned session twice");
    }

    private static void AmbiguousMutation()
    {
        var valid = ScriptStep.Query("*IDN?", LegacyIdentity);
        var write = ScriptStep.Write(":OUTP2:STAT OFF");
        var completion = ScriptStep.Query("*OPC?", "1");
        (DriverErrorKind Failure, ScriptStep[] Steps)[] cases =
        [
            (DriverErrorKind.Parse, [ScriptStep.Query("*IDN?", "TEKTRONIX,AFG3022B,C010203")]),
            (DriverErrorKind.Timeout, [valid, write with { Failure = DriverErrorKind.Timeout }]),
            (DriverErrorKind.Timeout, [valid, write, completion with { Failure = DriverErrorKind.Timeout }]),
            (DriverErrorKind.Device, [valid, write, completion, ScriptStep.Query(":OUTP2:STAT?", "1")])
        ];
        foreach (var ownership in new[] { ConnectionOwnership.Owned, ConnectionOwnership.Borrowed })
        {
            var owns = ownership == ConnectionOwnership.Owned;
            foreach (var (failure, prefix) in cases)
            {
                var script = new Script(owns ? prefix.Append(ScriptStep.Close()) : prefix, Qualified);
                using var handle = Open(script, ownership);
                Error(failure, () => handle.Invoke(Disable));
                Require(handle.RecoveryRequired, "Ambiguous AFG operation did not quarantine the session");
                var afterFailure = script.Events.Count;
                Error(DriverErrorKind.SessionNeedsRecovery, () => handle.Invoke(new QueryIdentityRequest()));
                Error(DriverErrorKind.SessionNeedsRecovery, handle.Recover);
                Require(script.Events.Count == afterFailure, "Quarantine sent more traffic");
                handle.Close();
                handle.Close();
                script.AssertComplete();
                Require(script.Closes == (owns ? 1 : 0), "AFG closed the wrong resource");
            }
        }
    }

    private static DeviceCandidate Neighbor() =>
        Candidate("gpib-neighbor") with { Identity = new Identity("tektronix", "AFG3022B", "C040506") };

    private static (BusCoordinator Coordinator, BusKey Board, DriverRegistry Registry) Coordinated(Script script, bool native)
    {
        var coordinator = new BusCoordinator();
        var board = new BusKey("afg-proof-gpib", 0);
        coordinator.RegisterBus(board);
        AfgBinding[] bindings = [
            Binding("gpib-primary"),
            Binding("gpib-alias"),
            Binding("gpib-neighbor", AfgChannel.Ch1)
        ];
        BusBinding[] routes = [
            new(bindings[0].Endpoint, board, Physical),
            new(bindings[1].Endpoint, board, Physical),
            new(bindings[2].Endpoint, board, NeighborAddress)
        ];
        var sync = new CoordinatedConnector(script, coordinator, routes);
        var async = native ? new CoordinatedAsyncConnector(script, coordinator, routes) : null;
        var factory = new AfgFactory(AfgModel.Afg3022B, bindings, sync, async);
        return (coordinator, board, new DriverRegistry([factory]));
    }

    private static void CoordinatedReopen()
    {
        var script = new Script([
            ScriptStep.Query("*IDN?", LegacyIdentity),
            ScriptStep.Close(),
            ScriptStep.Query("*IDN?", LegacyIdentity),
            ScriptStep.Write(":OUTP2:STAT OFF") with { Failure = DriverErrorKind.Timeout },
            ScriptStep.Close(),
            ScriptStep.Query("*IDN?", OtherIdentity),
            ScriptStep.Close(),
            ScriptStep.Close()
        ], new(BoundedQueries: true));
        var (coordinator, board, registry) = Coordinated(script, false);
        DeviceHandle Open(DeviceCandidate candidate) => registry.Open(candidate, LegacySelection, [Enable]);
        var primary = Candidate("gpib-primary");
        var alias = Candidate("gpib-alias");
        using var first = Open(primary);
        Error(DriverErrorKind.InvalidArgument, () => Open(alias));
        Require(script.Opens == 1, "Physical alias reached the host");
        Require(new FunctionGenerator(first).QueryIdentity().Serial == "C010203", "Physical identity changed");
        first.Close();

        using var reopened = Open(alias);
        Error(DriverErrorKind.Timeout, () => reopened.Invoke(Disable));
        Require(coordinator.NeedsRecovery(board, Physical) && !coordinator.NeedsRecovery(board, NeighborAddress),
            "Ambiguous write did not isolate physical-device quarantine");
        reopened.Close();

        using var fenced = Open(primary);
        var events = script.Events.Count;
        Error(DriverErrorKind.SessionNeedsRecovery, () => fenced.Invoke(new QueryIdentityRequest()));
        Require(script.Events.Count == events, "Reopening bypassed the physical-device fence");
        using var other = Open(Neighbor());
        Require(new FunctionGenerator(other).QueryIdentity().Serial == "C040506", "Neighboring bus device was blocked");
        other.Close();
        fenced.Close();
        script.AssertComplete();
        Require(script.Opens == 4 && script.Closes == 4, "Coordinated resource ownership was not released");
        Console.WriteLine("PASS AFG coordinated physical aliases, resource release, and per-device quarantine across reopen");
    }

    private static async Task CoordinatedSerialization()
    {
        var limit = TimeSpan.FromSeconds(5);
        var checkpoint = new ScriptCheckpoint();
        var script = new Script([
            ScriptStep.Query("*IDN?", LegacyIdentity),
            ScriptStep.Write(":OUTP2:STAT OFF"),
            ScriptStep.Query("*OPC?", "1") with { Checkpoint = checkpoint },
            ScriptStep.Query(":OUTP2:STAT?", "0"),
            ScriptStep.Query("*IDN?", OtherIdentity),
            ScriptStep.Close(),
            ScriptStep.Query("*IDN?", LegacyIdentity),
            ScriptStep.Close(),
            ScriptStep.Close()
        ], new(BoundedQueries: true));
        var (coordinator, board, registry) = Coordinated(script, true);
        var primary = Candidate("gpib-primary");
        var alias = Candidate("gpib-alias");
        await using var first = await registry.OpenNativeAsync(primary, LegacySelection, [Enable]);
        await using var second = await registry.OpenNativeAsync(Neighbor(), LegacySelection, [Enable]);
        var mutation = first.InvokeAsync(Disable);
        Task<CatalogReply> queued;
        try
        {
            await checkpoint.Entered.WaitAsync(limit);
            Require(coordinator.Snapshot(board).Active && !mutation.IsCompleted,
                "AFG was not pending inside a held board transaction");
            Error(DriverErrorKind.InvalidArgument, () => registry.Open(alias, LegacySelection, [Enable]));
            queued = second.InvokeAsync(new QueryIdentityRequest());
            Require(SpinWait.SpinUntil(() => coordinator.Snapshot(board).Pending == 1, limit),
                "Neighbor did not queue at the shared board");
            Require(!queued.IsCompleted && script.Events.SequenceEqual(["query:*IDN?", "write::OUTP2:STAT OFF", "query:*OPC?"]),
                "Neighbor interleaved before AFG readback");
            Require(script.Opens == 2, "Alias opened its underlying resource during active IO");
        }
        finally
        {
            checkpoint.Release();
        }

        await mutation.WaitAsync(limit);
        var report = await queued.WaitAsync(limit);
        Require(report.IntoIdentity().Serial == "C040506", "Neighbor returned the wrong physical identity");
        Require(script.Events.Skip(3).SequenceEqual(["query::OUTP2:STAT?", "query:*IDN?"])
            && coordinator.Snapshot(board).Pending == 0, "Neighbor did not follow the complete AFG readback");
        Error(DriverErrorKind.InvalidArgument, () => registry.Open(alias, LegacySelection, [Enable]));
        await first.CloseAsync();
        Require(first.ResourceReleaseSnapshot.ResourceTerminal, "Alias test did not wait for actual resource release");
        using var reopened = registry.Open(alias, LegacySelection, [Enable]);
        Require(new FunctionGenerator(reopened).QueryIdentity().Serial == "C010203",
            "Reopened alias did not reach the same physical instrument");
        reopened.Close();
        await second.CloseAsync();
        script.AssertComplete();
        Require(script.Opens == 3 && script.Closes == 3, "Coordinated native ownership did not release");
        Console.WriteLine("PASS AFG coordinated native transaction keeps the same-board neighbor behind its complete readback");
    }

    public static void Run()
    {
        FactoryAdmission();
        SafeRefusals();
        AmbiguousMutation();
        CoordinatedReopen();
        Console.WriteLine("PASS AFG factory admission, passive channel inspection, identity refusals, quarantine and ownership");
    }

    public static async Task AdmissionAsync()
    {
        var silent = new Script([], Qualified);
        var selected = Candidate();
        var wrong = Candidate(model: "AFG31022B");
        var syncRegistry = new DriverRegistry([Factory(silent)]);
        await ErrorAsync(DriverErrorKind.UnsupportedExecutionMode,
            () => syncRegistry.OpenNativeAsync(selected, LegacySelection, [Enable]));
        var nativeRegistry = new DriverRegistry([Factory(silent, native: true)]);
        await ErrorAsync(DriverErrorKind.InvalidArgument, () => nativeRegistry.OpenNativeAsync(wrong, LegacySelection, [Enable]));
        await ErrorAsync(DriverErrorKind.InvalidArgument, () => nativeRegistry.OpenWorkerAsync(wrong, LegacySelection, [Enable]));
        Require(silent.Opens == 0 && silent.Events.Count == 0, "AFG async metadata rejection opened the connector");
        silent.AssertComplete();

        foreach (var ownership in new[] { ConnectionOwnership.Owned, ConnectionOwnership.Borrowed })
        {
            var owns = ownership == ConnectionOwnership.Owned;
            var checkpoint = new ScriptCheckpoint();
            ScriptStep[] prefix =
            [
                ScriptStep.Query("*IDN?", LegacyIdentity),
                ScriptStep.Write(":OUTP2:STAT OFF"),
                ScriptStep.Query("*OPC?", "1") with { Checkpoint = checkpoint }
            ];
            var script = new Script(owns ? prefix.Append(ScriptStep.Close()) : prefix, Qualified);
            var registry = new DriverRegistry([Factory(script, native: true)]);
            var handle = await registry.OpenNativeAsync(selected, LegacySelection, [Enable], ownership: ownership);
            using (var before = new CancellationTokenSource())
            {
                before.Cancel();
                try
                {
                    await handle.InvokeAsync(Disable, before.Token);
                    throw new InvalidOperationException("Pre-dispatch cancellation was ignored");
                }
                catch (OperationCanceledException) { }
            }
            Require(script.Events.Count == 0 && !handle.RecoveryRequired, "Pre-cancellation affected the AFG");
            using (var during = new CancellationTokenSource())
            {
                var pending = handle.InvokeAsync(Disable, during.Token);
                await checkpoint.Entered.WaitAsync(TimeSpan.FromSeconds(5));
                Require(!pending.IsCompleted && script.Events.Count == 3, "Post-write query was not actually pending");
                during.Cancel();
                try
                {
                    await pending.WaitAsync(TimeSpan.FromSeconds(5));
                    throw new InvalidOperationException("Pending AFG cancellation was ignored");
                }
                catch (OperationCanceledException) { }
            }
            Require(handle.RecoveryRequired, "Cancellation after writing did not quarantine");
            await ErrorAsync(DriverErrorKind.SessionNeedsRecovery, () => handle.InvokeAsync(new QueryIdentityRequest()));
            await handle.CloseAsync();
            script.AssertComplete();
            Require(script.Closes == (owns ? 1 : 0), "Native AFG closed the wrong resource");
        }
        await CoordinatedSerialization();
        Console.WriteLine("PASS AFG native and worker admission, pending post-write cancellation and resource ownership");
    }
}
