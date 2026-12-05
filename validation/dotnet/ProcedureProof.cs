using InstrumentComponents.Drivers;
using InstrumentComponents.Drivers.Catalog;
using InstrumentComponents.Runtime;
using InstrumentComponents.Scpi;
using InstrumentComponents.TestKit;
internal static class ProcedureProof {
static void Require(bool condition,string message){if(!condition)throw new InvalidOperationException(message);}
static void Compare(CatalogReply actual,CatalogReply expected,string id){
 if(actual is CatalogReply.TimeTrace a&&expected is CatalogReply.TimeTrace b){Require(a.Value.NominalTimeS.SequenceEqual(b.Value.NominalTimeS)&&a.Value.Amplitudes.SequenceEqual(b.Value.Amplitudes),id+" time trace data");Require(a.Value with{NominalTimeS=b.Value.NominalTimeS,Amplitudes=b.Value.Amplitudes}==b.Value,id+" time trace metadata");return;}
 if(actual is CatalogReply.Waveform w&&expected is CatalogReply.Waveform e){Require(w.Value.Representation==e.Value.Representation&&w.Value.EnvelopeBinDurationS==e.Value.EnvelopeBinDurationS,id+" waveform shape");Require(w.Value.TimeS.Count==e.Value.TimeS.Count&&w.Value.Volts.Count==e.Value.Volts.Count,id+" waveform size");Require(w.Value.TimeS.Zip(e.Value.TimeS).All(p=>Math.Abs(p.First-p.Second)<=1e-18),id+" calibrated time");Require(w.Value.Volts.Zip(e.Value.Volts).All(p=>Math.Abs(p.First-p.Second)<=1e-12),id+" calibrated volts");return;}
 Require(Equals(actual,expected),id+" expected "+expected+" actual "+actual);
}
public static async Task RunAsync(){var count=0;foreach(var mode in Enumerable.Range(0,4))foreach(var test in ProcedureDrivers.GeneratedCases.Create()){
 var id=test.Id.Split('|')[0];var endpoint=new Endpoint(id.Contains("hp5334",StringComparison.Ordinal)||id.Contains("hp3585",StringComparison.Ordinal)?"hpib":"scpi","procedure-fixture");var script=new Script(test.Script,new(65536,EndOfMessage:true,RawMessages:true,StatusByte:true,AddressedClear:true,BoundedQueries:true,ExclusiveSession:true));var registry=new DriverRegistry([Factory(test.Id,endpoint,script)]);var candidate=new DeviceCandidate(endpoint,new());var select=new DriverSelection(DriverId:id);
 var sync=mode==0?registry.Open(candidate,select):null;var native=mode==1?await registry.OpenNativeAsync(candidate,select):null;var worker=mode>=2?await registry.OpenWorkerAsync(candidate,select):null;
 async Task<CatalogReply> Invoke(CatalogRequest request)=>mode==0?sync!.Invoke(request):mode==1?await native!.InvokeAsync(request):mode==2?await worker!.InvokeAsync(request):worker!.Invoke(request);
 try{for(var i=0;i<test.Calls.Count;i++){CatalogReply? actual=null;DriverException? failure=null;try{actual=await Invoke(test.Calls[i]);}catch(DriverException e){failure=e;}var label=test.Id+" mode"+mode+" call"+i;if(i+1==test.Calls.Count&&test.ExpectedError is(DriverErrorKind.Parse or DriverErrorKind.Device or DriverErrorKind.Timeout or DriverErrorKind.Transport)&&test.Calls[i] is not(DeviceClearRequest or AbortAndResetRequest)){var after=script.Events.Count;DriverException? follow=null;try{await Invoke(test.Calls[i]);}catch(DriverException e){follow=e;}Require(follow?.Kind==DriverErrorKind.SessionNeedsRecovery,label+" terminal failure follow-up");Require(script.Events.Count==after,label+" terminal failure replay");}if(i+1==test.Calls.Count&&test.ExpectedError is {} kind)Require(failure?.Kind==kind,label+" expected "+kind+" actual "+failure);else{if(failure is not null)throw new InvalidOperationException(label+": "+failure,failure);if(i+1==test.Calls.Count)Compare(actual!,test.Expected!,label);}}}
 finally{if(sync is not null)sync.Close();if(native is not null)await native.CloseAsync();if(worker is not null)await worker.CloseAsync();}
 script.AssertComplete();if(mode>=2)script.AssertThreadAffinity();count++;
}Console.WriteLine("PASS procedure registered scenarios: "+count);}
static IDriverFactory Factory(string test,Endpoint e,Script script)=>new InstrumentComponents.Drivers.Tektronix.Tds1002Factory([new(e,new(InstrumentComponents.Drivers.Tektronix.Tds1002CommunicationModule.Tds2Cma,test.Contains("probe100-",StringComparison.Ordinal)?InstrumentComponents.Drivers.Tektronix.Tds1002Probe.X100:InstrumentComponents.Drivers.Tektronix.Tds1002Probe.X10,InstrumentComponents.Drivers.Tektronix.Tds1002Probe.X1,InstrumentComponents.Drivers.Tektronix.Tds1002Commissioning.QualifiedGpibNormalModeConfirmed))],script,script);
}
