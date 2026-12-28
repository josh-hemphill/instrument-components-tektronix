using System.Globalization;
using InstrumentComponents.Drivers.Catalog;
using InstrumentComponents.Scpi;
using InstrumentComponents.Scpi.Procedural;
namespace InstrumentComponents.Drivers.Tektronix;
public sealed partial class Tds1002Factory
{
    private sealed partial class Core
    {
        private sealed class Epoch {internal AcquisitionMode Mode;internal uint Average,Visible;internal double Timebase;internal HorizontalView View;internal readonly Dictionary<string,double> Geometry=[];internal Pulse? Pulse;internal uint Count=>Mode==AcquisitionMode.Average?Average:1;}
        private Epoch? _draft,_pending,_completed;
        internal Core Clone()=>new(channel1,channel2,pollAndPulse);
        public MessageCapabilities Requirements(CatalogOperation operation)=>new(operation==CatalogOperation.OscilloscopeCaptureWaveform?12500:operation==CatalogOperation.DeviceClear?0:256,EndOfMessage:operation==CatalogOperation.OscilloscopeCaptureWaveform,RawMessages:operation==CatalogOperation.OscilloscopeCaptureWaveform,BoundedQueries:operation==CatalogOperation.OscilloscopeCaptureWaveform,AddressedClear:operation==CatalogOperation.DeviceClear,ExclusiveSession:true);
        public void Invalidate(){_draft=_pending=_completed=null;_delayedOwned=false;_view=null;_pulse=null;}
        public void FirstMutation(CatalogRequest request)
        {
            if(request is OscilloscopeWaitSingleRequest or OscilloscopePollSingleRequest or OscilloscopeCaptureWaveformRequest or OscilloscopeReadTimebaseScaleRequest or OscilloscopeReadChannelPositionRequest or OscilloscopeReadTriggerHoldoffRequest)return;
            _pending=_completed=null;
            // These replace the trigger, so the verified pulse settings no longer apply.
            if(request is OscilloscopeConfigurePulseWidthTriggerRequest or OscilloscopeSetTriggerModeRequest or OscilloscopeSetTriggerSourceRequest or OscilloscopeSetTriggerSlopeRequest or OscilloscopeSetTriggerCouplingRequest or OscilloscopeAutosetRequest)_pulse=null;
        }
        public void Commit(CatalogRequest request)
        {
            if(request is OscilloscopeSingleRequest){_pending=_draft??throw Parse();_pending.View=_view??throw Parse();_pending.Pulse=_armedPulse;_draft=null;}
            if(request is ResetRequest or DeviceClearRequest)Invalidate();
            if(request is OscilloscopeSetDelayedTimebaseScaleRequest)_delayedOwned=true;
            if(request is OscilloscopeWaitSingleRequest){_completed=_pending??throw Parse();_pending=null;}
            if(request is OscilloscopePollSingleRequest&&_idle){_completed=_pending??throw Parse();_pending=null;}
            if(request is OscilloscopeConfigurePulseWidthTriggerRequest)_pulse=_armedPulse;
        }
        private static AcquisitionMode Acquisition(string body)=>body switch {"SAMPLE"=>AcquisitionMode.Sample,"PEAKDETECT"=>AcquisitionMode.PeakDetect,"AVERAGE"=>AcquisitionMode.Average,_=>throw Parse()};
        private static string AcquisitionToken(AcquisitionMode mode)=>mode switch {AcquisitionMode.Sample=>"SAMPLE",AcquisitionMode.PeakDetect=>"PEAKDETECT",AcquisitionMode.Average=>"AVERAGE",_=>throw Bad()};
        private static List<MessageStep> Checked(IEnumerable<MessageStep> actions,bool headers=true)
        {
            List<MessageStep> result=[Query(":DESE?",b=>ExpectedInteger(b,255,255)),Query("*ESR?",b=>ExpectedInteger(b,255,0))];var normalized=!headers;
            foreach(var step in actions){var changes=step.MutatesState||step.Action==MessageAction.DeviceClear||step.Action==MessageAction.Message&&step.Decode is null&&step.DecodeBytes is null;if(changes&&!normalized){result.AddRange([Write(":HEAD OFF"),Write(":VERB ON")]);normalized=true;}result.Add(step);}
            result.Add(Query("*ESR?",b=>ExpectedInteger(b,255,0)));return result;
        }
        private static double ActualScale(string body,uint probe)
        {var scale=Nr3(body,false);if(!CompareProduct(.002,probe,scale,1)||!CompareProduct(scale,1,5,probe))throw Device();return scale;}
        private static void Position(double divisions,double scale,uint probe)
        {var limit=CompareProduct(scale,1,.2,probe)?2:50;if(!double.IsFinite(divisions)||!CompareProduct(Math.Abs(divisions),scale,limit,probe))throw Bad();}
        private List<MessageStep> StartSingle()
        {
            var epoch=new Epoch();_draft=epoch;
            List<MessageStep> steps=[ViewRead(),Query(":DISP:FORM?",b=>Token(b,"YT","YT","XY")),..ArmTrigger(),
                DraftGeometry(epoch,"MAIN:SCA"),DraftGeometry(epoch,"DEL:SCA"),DraftGeometry(epoch,"MAIN:POS"),DraftGeometry(epoch,"DEL:POS"),
                Query(":ACQ:MODE?",b=>{epoch.Mode=Acquisition(b);if(epoch.Mode==AcquisitionMode.PeakDetect&&epoch.Timebase<5e-6)throw Device();return null;}),
                Query(":ACQ:NUMAVG?",b=>{epoch.Average=Integer(b,128);if(!new uint[]{4,16,64,128}.Contains(epoch.Average))throw Device();return null;})];
            foreach(uint channel in new uint[]{1,2})steps.Add(Query($":SEL:CH{channel}?",b=>{if(Integer(b,1)==1)epoch.Visible|=1u<<(int)(channel-1);if(channel==2&&epoch.Visible==0)throw Device();return null;}));
            foreach(var channel in new uint[]{1,2}){var ch=channel;steps.Add(Query($":CH{ch}:PRO?",b=>ProbeValue(b,Probe(ch))) with {When=()=> (epoch.Visible&(1u<<(int)(ch-1)))!=0});}
            steps.AddRange([Write(":ACQ:STATE STOP"),Write(":ACQ:STOPA SEQ"),Query(":ACQ:STOPA?",b=>Token(b,"SEQUENCE","SEQUENCE","RUNSTOP")),Write(":ACQ:STATE RUN")]);return Checked(steps);
        }
        private MessageStep DraftGeometry(Epoch epoch,string key)=>Query(":HOR:"+key+"?",body=>{var n=Nr3(body,false);if(key.EndsWith(":SCA",StringComparison.Ordinal)&&!Timebases.Contains(n))throw Device();if(key.EndsWith(":POS",StringComparison.Ordinal)){try{ValidPosition(n,epoch.Geometry[key=="MAIN:POS"?"MAIN:SCA":"DEL:SCA"]);}catch(DriverException){throw Device();}}if(key=="DEL:SCA"&&_view==HorizontalView.Window&&n>epoch.Geometry["MAIN:SCA"])throw Device();epoch.Geometry.Add(key,n);if(key=="MAIN:SCA"&&_view!=HorizontalView.Window||key=="DEL:SCA"&&_view==HorizontalView.Window)epoch.Timebase=n;return null;});
        private static MessageStep OwnedGeometryField(Epoch epoch,string key)=>Query(":HOR:"+key+"?",b=>Nr3(b,false)==epoch.Geometry[key]?null:throw Device());
        private List<MessageStep> OwnedGeometry(Epoch epoch,bool includeView){List<MessageStep> steps=[];if(includeView)steps.Add(ViewRead(epoch.View));steps.AddRange(new[]{"MAIN:SCA","DEL:SCA","MAIN:POS","DEL:POS"}.Select(k=>OwnedGeometryField(epoch,k)));return steps;}
        private List<MessageStep> OwnedVisibility(Epoch epoch){List<MessageStep> steps=[];foreach(var ch in new uint[]{1,2})steps.Add(Query($":SEL:CH{ch}?",b=>ExpectedInteger(b,1,(epoch.Visible>>(int)(ch-1))&1)));foreach(var ch in new uint[]{1,2})if((epoch.Visible&(1u<<(int)(ch-1)))!=0)steps.Add(Query($":CH{ch}:PRO?",b=>ProbeValue(b,Probe(ch))));return steps;}
        private List<MessageStep> WaitSingle()
        {
            var epoch=_pending??throw Bad();
            List<MessageStep> steps=[Query("*OPC?",b=>b=="1"?null:throw Parse()),Query(":ACQ:STATE?",b=>ExpectedInteger(b,1,0)),Query(":ACQ:STOPA?",b=>Token(b,"SEQUENCE","SEQUENCE","RUNSTOP")),Query(":ACQ:MODE?",b=>Acquisition(b)==epoch.Mode?null:throw Device()),Query(":ACQ:NUMACQ?",b=>ExpectedInteger(b,2147483647,epoch.Count))];steps.AddRange(OwnedGeometry(epoch,true));steps.AddRange(OwnedVisibility(epoch));if(epoch.Pulse is not null)steps.AddRange(OwnedTrigger(epoch));return Checked(steps,false);
        }
        private IReadOnlyList<MessageStep>? Extended(CatalogRequest request)
        {
            if(_pending is not null&&request is OscilloscopeReadTimebaseScaleRequest or OscilloscopeReadChannelPositionRequest or OscilloscopeReadTriggerHoldoffRequest)throw Bad();
            switch(request)
            {
                case OscilloscopeSingleRequest:return StartSingle();
                case OscilloscopeWaitSingleRequest:return WaitSingle();
                case OscilloscopePollSingleRequest:return PollSingle();
                case OscilloscopeAbortAcquisitionRequest:return AbortAcquisition();
                case OscilloscopeConfigurePulseWidthTriggerRequest p:return ConfigurePulse(p);
                case OscilloscopeCaptureWaveformRequest p:return Capture(p.Channel);
                case OscilloscopeAutosetRequest p:
                    if(p.SettleSeconds<.001||p.SettleSeconds>60)throw Bad();return Checked([Write(":AUTOSET EXECUTE"),new("",Action:MessageAction.Settle,Duration:TimeSpan.FromSeconds(p.SettleSeconds))]);
                case OscilloscopeSetAcquisitionModeRequest p:
                    List<MessageStep> modes=[];if(p.Mode==AcquisitionMode.PeakDetect)modes.Add(Query(":HOR:MAIN:SCA?",b=>{if(Nr3(b,false)<5e-6)throw Bad();return null;}));modes.Add(Write(":ACQ:MODE "+AcquisitionToken(p.Mode)));modes.Add(Query(":ACQ:MODE?",b=>Acquisition(b)==p.Mode?null:throw Device()));return Checked(modes);
                case OscilloscopeSetAverageCountRequest p:
                    if(!new uint[]{4,16,64,128}.Contains(p.Count))throw Bad();return Checked([Write(":ACQ:NUMAVG "+p.Count.ToString(CultureInfo.InvariantCulture)),Query(":ACQ:NUMAVG?",b=>ExpectedInteger(b,128,p.Count))]);
                case OscilloscopeSetTimebaseScaleRequest p:
                    if(!Timebases.Contains(p.SecondsPerDiv))throw Bad();return Checked([Main(),Query(":ACQ:MODE?",b=>{if(Acquisition(b)==AcquisitionMode.PeakDetect&&p.SecondsPerDiv<5e-6)throw Bad();return null;}),Write(":HOR:MAIN:SCA "+Real12(p.SecondsPerDiv))]);
                case OscilloscopeSetChannelPositionRequest p:
                    var factor=Probe(p.Channel);var realizedScale=0.0;if(Math.Abs(p.Divisions)>1000)throw Bad();var positionWire=ExactReal12(p.Divisions);
                    return Checked([Query($":CH{p.Channel}:PRO?",b=>ProbeValue(b,factor)),Query($":CH{p.Channel}:SCA?",b=>{realizedScale=ActualScale(b,factor);Position(p.Divisions,realizedScale,factor);return null;}),Write($":CH{p.Channel}:POS "+positionWire),Query($":CH{p.Channel}:POS?",b=>{var actual=Nr3(b,false);try{Position(actual,realizedScale,factor);if(actual!=p.Divisions)throw Device();}catch(DriverException){throw Device();}return null;})]);
                case OscilloscopeReadChannelPositionRequest p:
                    var readProbe=Probe(p.Channel);var readScale=0.0;return Checked([Query($":CH{p.Channel}:PRO?",b=>ProbeValue(b,readProbe)),Query($":CH{p.Channel}:SCA?",b=>{readScale=ActualScale(b,readProbe);return null;}),Query($":CH{p.Channel}:POS?",b=>{var value=Nr3(b,false);try{Position(value,readScale,readProbe);}catch(DriverException){throw Device();}return new CatalogReply.Numeric(new(value,Unit.Division));})]);
                case OscilloscopeSetChannelBandwidthLimitRequest p:
                    Probe(p.Channel);return Checked([Write($":CH{p.Channel}:BAN "+(p.Enabled?"ON":"OFF"))]);
                case OscilloscopeSetChannelInvertedRequest p:
                    Probe(p.Channel);return Checked([Write($":CH{p.Channel}:INV "+(p.Inverted?"ON":"OFF"))]);
                case OscilloscopeSetTriggerModeRequest p:return Checked([Write(":TRIG:MAIN:TYPE EDGE"),Write(":TRIG:MAIN:MODE "+(p.Mode==TriggerMode.Normal?"NORMAL":"AUTO"))]);
                case OscilloscopeSetTriggerSourceRequest p:
                    var source=p.Source switch {"CH1"=>"CH1","CH2"=>"CH2","EXT"=>"EXT","EXT5"=>"EXT5","LINE" or "ACLINE"=>"AC LINE",_=>throw Bad()};return Checked([Write(":TRIG:MAIN:TYPE EDGE"),Write(":TRIG:MAIN:EDGE:SOU "+source)]);
                case OscilloscopeSetTriggerSlopeRequest p:
                    var slope=p.Slope switch {"POS" or "RISE"=>"RISE","NEG" or "FALL"=>"FALL",_=>throw Bad()};return Checked([Write(":TRIG:MAIN:TYPE EDGE"),Write(":TRIG:MAIN:EDGE:SLO "+slope)]);
                case OscilloscopeSetTriggerCouplingRequest p:
                    var coupling=p.Coupling switch {TriggerCoupling.Ac=>"AC",TriggerCoupling.Dc=>"DC",TriggerCoupling.HighFrequencyReject=>"HFREJ",TriggerCoupling.LowFrequencyReject=>"LFREJ",TriggerCoupling.NoiseReject=>"NOISEREJ",_=>throw Bad()};
                    return Checked([Query(":TRIG:MAIN:EDGE:SOU?",b=>{if(b is "ACLINE" or "AC LINE")throw Bad();if(b is not("CH1" or "CH2" or "EXT" or "EXT5" or "ACLINE" or "AC LINE"))throw Parse();return null;}),Write(":TRIG:MAIN:TYPE EDGE"),Write(":TRIG:MAIN:EDGE:COUP "+coupling)]);
                case OscilloscopeSetTriggerLevelRequest p:return TriggerLevel(p.Volts);
                case OscilloscopeSetTriggerHoldoffRequest p:
                    if(p.Seconds<500e-9||p.Seconds>10)throw Bad();var holdoffWire=ExactReal12(p.Seconds);return Checked([Write(":TRIG:MAIN:HOLD:VAL "+holdoffWire),Query(":TRIG:MAIN:HOLD:VAL?",b=>Holdoff(b)==p.Seconds?null:throw Device())]);
                case OscilloscopeReadTriggerHoldoffRequest:return Checked([Query(":TRIG:MAIN:HOLD:VAL?",b=>new CatalogReply.Numeric(new(Holdoff(b),Unit.Second)))]);
                default:return null;
            }
        }
        private static string ExactReal12(double value){var wire=Real12(value);if(Nr3(wire,false)!=value)throw new DriverException(DriverErrorKind.InvalidArgument,"Exact setting exceeds SDK 12-significant-digit wire precision");return wire;}
        private static double Holdoff(string body){var value=Nr3(body,false);if(value<500e-9||value>10)throw Device();return value;}
        // Ground-referenced internal level bounds are qualified for centered,
        // noninverted channels; EXT/EXT5 retain their documented absolute limits.
        private List<MessageStep> TriggerLevel(double volts)
        {
            if(!double.IsFinite(volts)||Math.Abs(volts)>90000)throw Bad();var wire=ExactReal12(volts);if(_pulse is not null)throw new DriverException(DriverErrorKind.UnsupportedOperation,"Configure the pulse-width trigger again to change its level");string? source=null;var scale=new double[2];var position=new double[2];var inverted=new bool[2];
            List<MessageStep> steps=[Query(":TRIG:MAIN:TYPE?",b=>Token(b,"EDGE","EDGE","PULSE","VIDEO")),Query(":TRIG:MAIN:EDGE:SOU?",b=>{source=b switch{"CH1"=>"CH1","CH2"=>"CH2","EXT"=>"EXT","EXT5"=>"EXT5","ACLINE" or "AC LINE"=>throw Bad(),_=>throw Parse()};return null;})];
            foreach(uint channel in new uint[]{1,2}){var i=(int)channel-1;var probe=Probe(channel);bool Active()=>source=="CH"+channel.ToString(CultureInfo.InvariantCulture);steps.AddRange([Query($":CH{channel}:PRO?",b=>ProbeValue(b,probe)) with{When=Active},Query($":CH{channel}:SCA?",b=>{scale[i]=ActualScale(b,probe);return null;}) with{When=Active},Query($":CH{channel}:POS?",b=>{position[i]=Nr3(b,false);Position(position[i],scale[i],probe);return null;}) with{When=Active},Query($":CH{channel}:INV?",b=>{inverted[i]=b switch{"OFF"=>false,"ON"=>true,_=>throw Parse()};return null;}) with{When=Active}]);}
            bool Within(double value){var i=source=="CH1"?0:1;return LevelAdmitted(source,value,scale[i],position[i],inverted[i]);}
            steps.Add(Query("*ESR?",b=>{ExpectedInteger(b,255,0);if(!Within(volts))throw Bad();return null;}));
            steps.Add(Write(":TRIG:MAIN:LEV "+wire));steps.Add(Query(":TRIG:MAIN:LEV?",b=>{var actual=Level(b);if(!Within(actual)||actual!=volts)throw Device();return null;}));return Checked(steps);
        }
        private static double Level(string b){if(b.Any(c=>!char.IsAsciiDigit(c)&&c is not('+' or '-' or '.' or 'E' or 'e'))||!double.TryParse(b,NumberStyles.AllowLeadingSign|NumberStyles.AllowDecimalPoint|NumberStyles.AllowExponent,CultureInfo.InvariantCulture,out var actual))throw Parse();if(actual==0&&b.Split('E','e')[0].Any(c=>c is >= '1' and <= '9'))throw Parse();if(!double.IsFinite(actual))throw Device();return actual;}
        private static bool LevelAdmitted(string? source,double value,double scale,double position,bool inverted){switch(source){case "CH1":case "CH2":if(inverted)throw new DriverException(DriverErrorKind.UnsupportedOperation,"Inverted trigger not qualified");return LevelWithin(value,scale,position);case "EXT":return Math.Abs(value)<=1.6;case "EXT5":return Math.Abs(value)<=8;default:throw Parse();}}
        private List<MessageStep> Capture(uint channel)
        {
            var probe=Probe(channel);var epoch=_completed??throw Bad();if((epoch.Visible&(1u<<(int)(channel-1)))==0)throw Bad();
            var fields=new Dictionary<string,double>(StringComparer.Ordinal);var expectedFormat=epoch.Mode==AcquisitionMode.PeakDetect?"ENV":"Y";
            CatalogReply? Quoted(string body,string expected){if(body.Length!=expected.Length+2||body[0] is not('"' or '\'')||body[^1]!=body[0]||body[1..^1]!=expected)throw Parse();return null;}
            MessageStep Number(string key,bool positive=false)=>Query(":WFMPRE:"+key+"?",body=>{var n=Nr3(body,false);if(positive&&n<=0||key=="YMULT"&&n==0)throw Parse();fields.Add(key,n);return null;});
            List<MessageStep> steps=[ViewRead(epoch.View),Query(":DISP:FORM?",b=>Token(b,"YT","YT","XY")),..OwnedTrigger(epoch),OwnedGeometryField(epoch,"MAIN:SCA"),OwnedGeometryField(epoch,"DEL:SCA"),OwnedGeometryField(epoch,"MAIN:POS"),OwnedGeometryField(epoch,"DEL:POS"),Query(":ACQ:STATE?",b=>ExpectedInteger(b,1,0)),Query(":ACQ:STOPA?",b=>Token(b,"SEQUENCE","SEQUENCE","RUNSTOP")),Query(":ACQ:MODE?",b=>Acquisition(b)==epoch.Mode?null:throw Device()),Query(":ACQ:NUMACQ?",b=>ExpectedInteger(b,2147483647,epoch.Count)),..OwnedVisibility(epoch),
                Write($":DATA:SOURCE CH{channel}"),Write(":DATA:ENCDG ASCII"),Write(":DATA:WIDTH 1"),Write(":DATA:START 1"),Write(":DATA:STOP 2500"),Query(":DATA:SOURCE?",b=>Token(b,$"CH{channel}","CH1","CH2")),Query(":DATA:START?",b=>ExpectedInteger(b,2500,1)),Query(":DATA:STOP?",b=>ExpectedInteger(b,2500,2500)),Query(":WFMPRE:BYT_NR?",b=>ExpectedInteger(b,2,1)),Query(":WFMPRE:BIT_NR?",b=>ExpectedInteger(b,16,8)),Query(":WFMPRE:ENCDG?",b=>Token(b,"ASC","ASC","BIN")),Query(":WFMPRE:NR_PT?",b=>ExpectedInteger(b,2500,2500)),Query(":WFMPRE:PT_FMT?",b=>Token(b,expectedFormat,"Y","ENV")),Query(":WFMPRE:PT_OFF?",b=>ExpectedInteger(b,2500,0)),Number("XINCR",true),Number("XZERO"),Query(":WFMPRE:XUNIT?",b=>Quoted(b,"s")),Number("YMULT"),Number("YOFF"),Number("YZERO"),Query(":WFMPRE:YUNIT?",b=>Quoted(b,"Volts")),Query("*ESR?",b=>ExpectedInteger(b,255,0))];
            steps.Add(new(":CURVE?",MaxBytes:12500,EndOfMessage:true,DecodeBytes:bytes=>{
                if(bytes.Length is <2 or >12500||bytes[^1]!=10||bytes[^2]==13||bytes.Any(b=>b>127))throw Parse();var body=System.Text.Encoding.ASCII.GetString(bytes,0,bytes.Length-1);
                var raw=body.Split(',');if(raw.Length!=2500)throw Parse();var codes=new int[2500];
                for(var i=0;i<raw.Length;i++){var value=raw[i];var digits=value.Length>0&&value[0] is '+' or '-'?value[1..]:value;if(digits.Length is <1 or >3||digits.Any(c=>!char.IsAsciiDigit(c))||!int.TryParse(value,NumberStyles.AllowLeadingSign,CultureInfo.InvariantCulture,out var code)||code is <-128 or >127)throw Parse();codes[i]=code;}
                var envelope=epoch.Mode==AcquisitionMode.PeakDetect;var times=new double[envelope?1250:2500];var volts=new double[2500];var dx=fields["XINCR"];var x0=fields["XZERO"];var dy=fields["YMULT"];var yoff=fields["YOFF"];var y0=fields["YZERO"];
                for(var i=0;i<2500;i++)volts[i]=(codes[i]-yoff)*dy+y0;
                for(var i=0;i<times.Length;i++)times[i]=x0+dx*(envelope?2*i:i);
                if(envelope)for(var i=0;i<2500;i+=2){if(codes[i]>codes[i+1])throw Parse();if(dy<0)(volts[i],volts[i+1])=(volts[i+1],volts[i]);}
                var result=new CalibratedWaveform(times,volts,envelope?WaveformRepresentation.MinMaxEnvelope:WaveformRepresentation.Samples,envelope?2*dx:null);if(!result.IsValid())throw Parse();return new CatalogReply.Waveform(result);
            }));
            steps.AddRange([Query(":ACQ:STATE?",b=>ExpectedInteger(b,1,0)),Query(":ACQ:NUMACQ?",b=>ExpectedInteger(b,2147483647,epoch.Count)),Query(":ACQ:MODE?",b=>Acquisition(b)==epoch.Mode?null:throw Device())]);steps.AddRange(OwnedGeometry(epoch,true));steps.AddRange(OwnedVisibility(epoch));return Checked(steps,false);
        }
    }
}
