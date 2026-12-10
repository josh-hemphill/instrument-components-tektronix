using InstrumentComponents.Drivers;
using InstrumentComponents.Drivers.Catalog;
using InstrumentComponents.Runtime;
using InstrumentComponents.Scpi;
using InstrumentComponents.TestKit;
using InstrumentComponents.Drivers.Tektronix;
using Vendor=InstrumentComponents.Drivers.Tektronix.Drivers;
using Identity=InstrumentComponents.Drivers.DeviceIdentity;
await ProcedureProof.RunAsync();
await Proof.Run();
await ExtendedProof.RunAsync();
internal static class Proof {
    private static Dictionary<string,InventoryBinding> Bindings()=>Vendor.Profiles().ToDictionary(p=>p.Id,p=>{
        var psu=p.Operations.Contains(Operation.CatalogDcPowerSupplySetVoltage);var fgen=p.Operations.Contains(Operation.CatalogFunctionGeneratorOutputEnable);var outputs=new List<Output>();
        if(psu){outputs.Add(new(OutputKind.DcPowerSupply,1));outputs.Add(new(OutputKind.DcPowerSupply,3));}if(fgen)outputs.Add(new(OutputKind.FunctionGenerator));
        var sparse=p.Operations.Contains(Operation.CatalogOscilloscopeSetTriggerSource)||p.Operations.Contains(Operation.CatalogSwitchCloseRoute);
        return new InventoryBinding(psu||sparse?[1,3]:p.ChannelIds,outputs);
    });
    private static DeviceCandidate Candidate=>new(new("scpi","fixture"),new());
    private static AfgFactory? QualifiedAfg(string id, Script script, bool native)
    {
        var fields = id.Split('|');
        AfgModel? model = fields[0] switch {
            "tektronix.afg3022b" => AfgModel.Afg3022B,
            "tektronix.afg31022" => AfgModel.Afg31022,
            _ => null,
        };
        if (model is null) return null;
        var channel = fields[1] switch {
            "C1" => AfgChannel.Ch1,
            "C2" => AfgChannel.Ch2,
            _ => throw new InvalidOperationException($"Missing qualified AFG channel in {id}"),
        };
        var binding = new AfgBinding(Candidate.Endpoint, channel, AfgCommissioning.BasicContinuousOutputProgrammingAuthorized);
        return new AfgFactory(model.Value, [binding], script, native ? script : null);
    }
    public static async Task Run(){
        AfgProof.Run();
        await AfgProof.AdmissionAsync();
        TdsExamples.Run();
        TdsProof.Run();
        await TdsProof.AdmissionAsync();
        await TdsPendingProof.Run();
        var empty=FixtureScripts.Create([]);
        IDriverFactory[] registration = [.. Vendor.Factories(empty),
            QualifiedAfg("tektronix.afg3022b|C1", empty, false)!,
            QualifiedAfg("tektronix.afg31022|C2", empty, false)!];
        var passive=new DriverRegistry(registration);
        foreach(var factory in registration)foreach(var rule in factory.Descriptor.Rules){
            var identity=rule switch {ExactIdentityRule r=>new Identity(r.Manufacturer,r.Model),ExactProductRule r=>new Identity(VendorId:r.VendorId,ProductId:r.ProductId),_=>throw new InvalidOperationException("Expected exact migrated hint")};
            if(passive.Select(Candidate with{Identity=identity}).DriverId!=factory.Descriptor.Id)throw new InvalidOperationException("Identity ambiguity");
        }
        try
        {
            _ = passive.Select(Candidate with { Identity = new Identity("TEKTRONIX", "AFG31022B") });
            throw new InvalidOperationException("Unverified Tektronix suffix matched a registered factory");
        }
        catch (DriverException error) when (error.Kind == DriverErrorKind.DriverNotFound) {}
        if(empty.Opens!=0)throw new InvalidOperationException("Passive selection opened IO");
        for(var mode=0;mode<4;mode++)foreach(var test in GeneratedDrivers.GeneratedCases.Create()){
            var bounded = test.Id.StartsWith("tektronix.afg3022b|", StringComparison.Ordinal)
                || test.Id.StartsWith("tektronix.afg31022|", StringComparison.Ordinal);
            var script = new Script(test.Script, new(BoundedQueries: bounded, ExclusiveSession: true));
            var bindings=test.Id.Split('|')[1]=="U"?null:Bindings();
            var connections=bindings?.Select(p=>new InstrumentComponents.Drivers.Tektronix.ConnectionBinding(p.Key,Candidate.Endpoint,p.Value)).ToArray();
            var afg = QualifiedAfg(test.Id, script, mode == 1);
            IReadOnlyList<IDriverFactory> factories = afg is not null ? [afg]
                : test.Id.StartsWith("tektronix.tds1002|",StringComparison.Ordinal) ? [TdsFixture.Factory(script,mode==1)]
                : mode==1 ? Vendor.NativeFactories(script,connections:connections) : Vendor.Factories(script,connections:connections);
            var registry=new DriverRegistry(factories);var selection=new DriverSelection(DriverId:test.Id.Split('|')[0]);
            var sync=mode==0?registry.Open(Candidate,selection):null;var native=mode==1?await registry.OpenNativeAsync(Candidate,selection):null;var worker=mode>=2?await registry.OpenWorkerAsync(Candidate,selection):null;
            for(var i=0;i<test.Calls.Count;i++){
                CatalogReply? actual=null;DriverException? failure=null;
                try{actual=mode switch{0=>sync!.Invoke(test.Calls[i]),1=>await native!.InvokeAsync(test.Calls[i]),2=>await worker!.InvokeAsync(test.Calls[i]),_=>worker!.Invoke(test.Calls[i])};}catch(DriverException error){failure=error;}
                if(i==test.Calls.Count-1 && test.ExpectedError is {} expected){if(failure?.Kind!=expected)throw new InvalidOperationException(test.Id+": wrong error "+failure?.Kind);}
                else{if(failure is not null)throw new InvalidOperationException(test.Id+$": unexpected {failure.Kind} at call {i} in frontend {mode}",failure);if(i==test.Calls.Count-1 && !Equal(actual!,test.Expected!))throw new InvalidOperationException(test.Id+": wrong value/unit/status");}
            }
            if(sync is not null)sync.Close();else if(native is not null)await native.CloseAsync();else{await worker!.CloseAsync();script.AssertThreadAffinity();}
            DriverException? closed=null;try{if(mode==0)sync!.Invoke(new QueryIdentityRequest());else if(mode==1)await native!.InvokeAsync(new QueryIdentityRequest());else worker!.Invoke(new QueryIdentityRequest());}catch(DriverException error){closed=error;}
            if(closed?.Kind!=DriverErrorKind.SessionClosed)throw new InvalidOperationException(test.Id+": closed handle accepted operation");
            script.AssertComplete();if(script.Opens!=1 || script.Closes!=1)throw new InvalidOperationException("Resource lifetime");
        }
        Console.WriteLine($"PASS Tektronix conformance: {GeneratedDrivers.GeneratedCases.Create().Count} independent cases x 4 frontends; exact traffic, values, units, errors and lifetime");
    }
    private static bool Equal(CatalogReply actual,CatalogReply expected)=>(actual,expected) switch{(CatalogReply.Trace a,CatalogReply.Trace b)=>a.Value.Unit==b.Value.Unit && a.Value.SampleIntervalS==b.Value.SampleIntervalS && a.Value.Values.SequenceEqual(b.Value.Values),_=>actual==expected};
}
