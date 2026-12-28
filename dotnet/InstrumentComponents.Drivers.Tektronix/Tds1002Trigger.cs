using InstrumentComponents.Drivers.Catalog;
using InstrumentComponents.Scpi;
using InstrumentComponents.Scpi.Procedural;
namespace InstrumentComponents.Drivers.Tektronix;
public sealed partial class Tds1002Factory
{
    private sealed partial class Core
    {
        /// <summary>Verified pulse-width trigger settings. Vertical values are those observed when the owning step
        /// last checked the level envelope; external sources have none.</summary>
        private sealed record Pulse(string Source,string Polarity,string When,double Width,double Level,(double Scale,double Position)? Vertical)
        {
            internal uint? Channel=>Source switch{"CH1"=>1,"CH2"=>2,_=>null};
        }
        private Pulse? _pulse,_armedPulse;
        private bool _idle;

        private static MessageStep TriggerType(string expected)=>Query(":TRIG:MAIN:TYPE?",b=>Token(b,expected,"EDGE","PULSE","VIDEO"));
        private static MessageStep TriggerNormal()=>Query(":TRIG:MAIN:MODE?",b=>Token(b,"NORMAL","NORMAL","AUTO"));
        private static MessageStep Exact(string message,double expected)=>Query(message,b=>Nr3(b,false)==expected?null:throw Device());
        private static MessageStep NotBusy()=>Query(":BUSY?",b=>ExpectedInteger(b,1,0));
        private static MessageStep Sequence()=>Query(":ACQ:STOPA?",b=>Token(b,"SEQUENCE","SEQUENCE","RUNSTOP"));
        private static bool PulseRange(double seconds)=>seconds is >=33e-9 and <=10;
        private static List<MessageStep> PulsePredicate(Pulse pulse)=>
        [
            Query(":TRIG:MAIN:PUL:SOU?",b=>Token(b,pulse.Source,"CH1","CH2","EXT","EXT5")),
            Query(":TRIG:MAIN:PUL:WID:POL?",b=>Token(b,pulse.Polarity,"POSITIVE","NEGATIVE")),
            Query(":TRIG:MAIN:PUL:WID:WHEN?",b=>Token(b,pulse.When,"EQUAL","NOTEQUAL","INSIDE","OUTSIDE")),
        ];

        /// <summary>Reads the settings that bound an internal trigger level, then hands them to the level check.</summary>
        private (List<MessageStep> Steps,Func<double,bool> Admitted) LevelEnvelope(Pulse pulse)
        {
            var scale=0.0;var position=0.0;var inverted=false;
            bool Admitted(double level)
            {
                if(!LevelAdmitted(pulse.Source,level,scale,position,inverted))return false;
                _armedPulse=pulse with{Vertical=pulse.Channel is null?null:(scale,position)};
                return true;
            }
            if(pulse.Channel is not {} channel)return([],Admitted);
            var probe=Probe(channel);
            return(
            [
                Query($":CH{channel}:PRO?",b=>ProbeValue(b,probe)),
                Query($":CH{channel}:SCA?",b=>{scale=ActualScale(b,probe);return null;}),
                Query($":CH{channel}:POS?",b=>{position=Nr3(b,false);Position(position,scale,probe);return null;}),
                Query($":CH{channel}:INV?",b=>{inverted=b switch{"OFF"=>false,"ON"=>true,_=>throw Parse()};return null;}),
            ],Admitted);
        }

        private List<MessageStep> ConfigurePulse(OscilloscopeConfigurePulseWidthTriggerRequest request)
        {
            // The manual spells longer-than OUTside and shorter-than INside. Its equality comparisons use an
            // unqualified 5% band, so they are refused before any I/O.
            var when=request.Condition switch
            {
                PulseWidthCondition.LongerThan=>"OUTSIDE",
                PulseWidthCondition.ShorterThan=>"INSIDE",
                PulseWidthCondition.Equal or PulseWidthCondition.NotEqual=>throw new DriverException(DriverErrorKind.UnsupportedOperation,"Pulse-width equality comparisons are not qualified"),
                _=>throw Bad(),
            };
            var source=request.Source switch{PulseTriggerSource.Channel1=>"CH1",PulseTriggerSource.Channel2=>"CH2",PulseTriggerSource.External=>"EXT",PulseTriggerSource.External5=>"EXT5",_=>throw Bad()};
            var polarity=request.Polarity switch{PulsePolarity.Positive=>"POSITIVE",PulsePolarity.Negative=>"NEGATIVE",_=>throw Bad()};
            var requested=request.WidthSeconds;var tolerance=request.MaximumErrorSeconds;
            if(!PulseRange(requested)||!double.IsFinite(request.LevelVolts)||Math.Abs(request.LevelVolts)>90000)throw Bad();
            var width=Real12(requested);
            if(Math.Abs(Nr3(width,false)-requested)>tolerance)throw new DriverException(DriverErrorKind.InvalidArgument,"Width tolerance is finer than SDK 12-significant-digit wire precision");
            var level=ExactReal12(request.LevelVolts);
            var pulse=new Pulse(source,polarity,when,requested,request.LevelVolts,null);
            var (steps,admitted)=LevelEnvelope(pulse);
            steps.AddRange(
            [
                Query("*ESR?",b=>{ExpectedInteger(b,255,0);if(!admitted(request.LevelVolts))throw Bad();return null;}),
                Write(":TRIG:MAIN:TYPE PULSE"),Write(":TRIG:MAIN:MODE NORMAL"),Write(":TRIG:MAIN:PUL:SOU "+source),
                Write(":TRIG:MAIN:PUL:WID:POL "+polarity),Write(":TRIG:MAIN:PUL:WID:WHEN "+when),
                Write(":TRIG:MAIN:PUL:WID:WID "+width),Write(":TRIG:MAIN:LEV "+level),
                TriggerType("PULSE"),TriggerNormal(),..PulsePredicate(pulse),
                Query(":TRIG:MAIN:PUL:WID:WID?",b=>{var actual=Nr3(b,false);if(!PulseRange(actual)||Math.Abs(actual-requested)>tolerance)throw Device();_armedPulse=_armedPulse! with{Width=actual};return new CatalogReply.Numeric(new(actual,Unit.Second));}),
                LevelRead(pulse),
            ]);
            return Checked(steps);
        }
        private static MessageStep LevelRead(Pulse pulse)=>Query(":TRIG:MAIN:LEV?",b=>Level(b)==pulse.Level?null:throw Device());

        /// <summary>Trigger admission while arming. EDGE stays the default; pulse settings must still match exactly.</summary>
        private List<MessageStep> ArmTrigger()
        {
            _armedPulse=null;
            if(_pulse is not {} pulse)return[TriggerType("EDGE"),TriggerNormal()];
            var (vertical,admitted)=LevelEnvelope(pulse);
            return[TriggerType("PULSE"),TriggerNormal(),..PulsePredicate(pulse),Exact(":TRIG:MAIN:PUL:WID:WID?",pulse.Width),..vertical,
                Query(":TRIG:MAIN:LEV?",b=>{var actual=Level(b);bool ok;try{ok=admitted(actual);}catch(DriverException){throw Device();}if(!ok||actual!=pulse.Level)throw Device();return null;})];
        }

        /// <summary>Trigger proof for an owned epoch, after its acquisition has stopped.</summary>
        private List<MessageStep> OwnedTrigger(Epoch epoch)
        {
            if(epoch.Pulse is not {} pulse)return[TriggerType("EDGE"),TriggerNormal()];
            List<MessageStep> steps=[TriggerType("PULSE"),TriggerNormal(),..PulsePredicate(pulse),Exact(":TRIG:MAIN:PUL:WID:WID?",pulse.Width)];
            if(pulse is {Channel:{} channel,Vertical:{} vertical})
                steps.AddRange([Query($":CH{channel}:PRO?",b=>ProbeValue(b,Probe(channel))),Exact($":CH{channel}:SCA?",vertical.Scale),Exact($":CH{channel}:POS?",vertical.Position),Query($":CH{channel}:INV?",b=>Token(b,"OFF","ON","OFF"))]);
            steps.Add(LevelRead(pulse));
            return steps;
        }

        /// <summary>BUSY? answers at once while a sequence is running, unlike *OPC?. Idle alone also follows a
        /// front-panel stop, so it only admits the full completion proof.</summary>
        private List<MessageStep> PollSingle()
        {
            var epoch=_pending??throw Bad();
            _idle=false;
            List<MessageStep> proof=
            [
                Query(":DESE?",b=>ExpectedInteger(b,255,255)),Query(":ACQ:STATE?",b=>ExpectedInteger(b,1,0)),Sequence(),
                Query(":ACQ:MODE?",b=>Acquisition(b)==epoch.Mode?null:throw Device()),Query(":ACQ:NUMACQ?",b=>ExpectedInteger(b,2147483647,epoch.Count)),
                ..OwnedGeometry(epoch,true),..OwnedVisibility(epoch),..OwnedTrigger(epoch),Query("*ESR?",b=>ExpectedInteger(b,255,0)),
            ];
            return
            [
                Query(":BUSY?",b=>{_idle=Integer(b,1)==0;return null;}),
                Query("*ESR?",b=>{ExpectedInteger(b,255,0);return new CatalogReply.State(_idle);}),
                ..proof.Select(step=>step with{When=()=>_idle}),
            ];
        }

        /// <summary>Stop first: a stale status event must not leave the scope armed.</summary>
        private List<MessageStep> AbortAcquisition()
        {
            if(_pending is null)throw Bad();
            return[Write(":ACQ:STATE STOP"),Query(":ACQ:STATE?",b=>ExpectedInteger(b,1,0)),NotBusy(),Sequence(),Query(":DESE?",b=>ExpectedInteger(b,255,255)),Query("*ESR?",b=>ExpectedInteger(b,255,0))];
        }
    }
}
