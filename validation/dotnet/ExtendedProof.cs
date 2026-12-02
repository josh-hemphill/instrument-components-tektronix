using InstrumentComponents.Drivers;
using InstrumentComponents.Drivers.Catalog;
using InstrumentComponents.Runtime;
using InstrumentComponents.Scpi;
using InstrumentComponents.TestKit;
internal static class ExtendedProof {
static void Compare(CatalogReply actual,CatalogReply expected,string id){
 if(actual is CatalogReply.Waveform a&&expected is CatalogReply.Waveform e){Require(a.Value.Representation==e.Value.Representation&&a.Value.EnvelopeBinDurationS==e.Value.EnvelopeBinDurationS,id+" waveform shape");Require(a.Value.TimeS.Count==e.Value.TimeS.Count&&a.Value.Volts.Count==e.Value.Volts.Count,id+" waveform size");Require(a.Value.TimeS.Zip(e.Value.TimeS).All(p=>Math.Abs(p.First-p.Second)<=1e-18),id+" calibrated time");Require(a.Value.Volts.Zip(e.Value.Volts).All(p=>Math.Abs(p.First-p.Second)<=1e-12),id+" calibrated volts");return;}
 if(actual is CatalogReply.Spectrum x&&expected is CatalogReply.Spectrum y){Require(x.Value.FrequencyHz.SequenceEqual(y.Value.FrequencyHz)&&x.Value.AmplitudeDbm.SequenceEqual(y.Value.AmplitudeDbm),id+" spectrum values");Require(x.Value with{FrequencyHz=y.Value.FrequencyHz,AmplitudeDbm=y.Value.AmplitudeDbm}==y.Value,id+" spectrum metadata");return;}
 Require(Equals(actual,expected),id+" expected "+expected+" actual "+actual);
}
static void Require(bool value,string message){if(!value)throw new InvalidOperationException(message);}
static void Check(CatalogReply? value,DriverException? error,CatalogCase test,bool last){if(!last){if(error is not null)throw new InvalidOperationException(test.Id+" setup: "+error,error);return;}if(test.ExpectedError is {} kind){Require(error?.Kind==kind,test.Id+" expected "+kind+" actual "+error);return;}if(error is not null)throw new InvalidOperationException(test.Id+": "+error,error);Compare(value!,test.Expected!,test.Id);}
public static async Task RunAsync(){
var verified=0;var faults=0;
foreach(var mode in new[]{"sync","native","worker","worker-sync"})foreach(var (test,injected) in Cases()){
 var observedFailure=false;var id=test.Id.Split('|')[0];var endpoint=new Endpoint(id.Contains("hp3585",StringComparison.Ordinal)?"hpib":"scpi","manual-fixture");var script=new Script(test.Script,new(65536,EndOfMessage:true,RawMessages:true,StatusByte:true,AddressedClear:true,BoundedQueries:true,ExclusiveSession:true));var factory=Factory(id,endpoint,script);var registry=new DriverRegistry([factory]);var candidate=new DeviceCandidate(endpoint,new());var selection=new DriverSelection(DriverId:id);
 if(mode=="sync"){var handle=registry.Open(candidate,selection);for(var i=0;i<test.Calls.Count;i++){CatalogReply? value=null;DriverException? error=null;try{value=handle.Invoke(test.Calls[i]);}catch(DriverException e){error=e;}if(injected&&error is not null){Require(error.Kind==DriverErrorKind.Timeout,test.Id+" injected failure: "+error);observedFailure=true;break;}Check(value,error,test,i+1==test.Calls.Count);}handle.Close();}
 else if(mode=="native"){var handle=await registry.OpenNativeAsync(candidate,selection);for(var i=0;i<test.Calls.Count;i++){CatalogReply? value=null;DriverException? error=null;try{value=await handle.InvokeAsync(test.Calls[i]);}catch(DriverException e){error=e;}if(injected&&error is not null){Require(error.Kind==DriverErrorKind.Timeout,test.Id+" injected failure: "+error);observedFailure=true;break;}Check(value,error,test,i+1==test.Calls.Count);}await handle.CloseAsync();}
 else{var handle=await registry.OpenWorkerAsync(candidate,selection);for(var i=0;i<test.Calls.Count;i++){CatalogReply? value=null;DriverException? error=null;try{value=mode=="worker"?await handle.InvokeAsync(test.Calls[i]):handle.Invoke(test.Calls[i]);}catch(DriverException e){error=e;}if(injected&&error is not null){Require(error.Kind==DriverErrorKind.Timeout,test.Id+" injected failure: "+error);observedFailure=true;break;}Check(value,error,test,i+1==test.Calls.Count);}await handle.CloseAsync();script.AssertThreadAffinity();}
 Require(!injected||observedFailure,test.Id+" missing injected failure");script.AssertComplete();verified++;if(injected)faults++;if(!injected)Console.WriteLine("PASS "+mode+" "+test.Id);
}
Console.WriteLine($"PASS extended registered scenarios: {verified}, injected timeouts: {faults}");
}
static IEnumerable<(CatalogCase,bool)> Cases(){foreach(var test in ExtendedDrivers.GeneratedCases.Create()){yield return(test,false);if(test.ExpectedError is not null)continue;for(var i=0;i<test.Script.Count;i++){var step=test.Script[i];if(step.Kind is not("write" or "query" or "raw" or "status" or "clear"))continue;yield return(test with{Id=test.Id+"|timeout-"+i,Script=test.Script.Take(i).Append(step with{Failure=DriverErrorKind.Timeout}).Append(ScriptStep.Close()).ToArray()},true);}}}
static IDriverFactory Factory(string id,Endpoint e,Script script)=>new InstrumentComponents.Drivers.Tektronix.Tds1002Factory([new(e,new(InstrumentComponents.Drivers.Tektronix.Tds1002CommunicationModule.Tds2Cma,InstrumentComponents.Drivers.Tektronix.Tds1002Probe.X1,InstrumentComponents.Drivers.Tektronix.Tds1002Probe.X1,InstrumentComponents.Drivers.Tektronix.Tds1002Commissioning.QualifiedGpibNormalModeConfirmed))],script,script);
}
