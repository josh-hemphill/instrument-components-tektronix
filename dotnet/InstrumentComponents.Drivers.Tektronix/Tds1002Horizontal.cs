using System.Globalization;
using System.Numerics;
using InstrumentComponents.Drivers.Catalog;
using InstrumentComponents.Scpi.Procedural;
namespace InstrumentComponents.Drivers.Tektronix;
public sealed partial class Tds1002Factory {
    private sealed partial class Core {
        private HorizontalView? _view;private AcquisitionMode? _modeBefore;private double _main,_delay;private bool _delayedOwned;
        private static string Canonical(string path)=>string.Join(':',path.TrimStart(':').TrimEnd('?').ToUpperInvariant().Split(':').Select(p=>p switch {"MAI"=>"MAIN","HORIZONTAL"=>"HOR","DELAY"=>"DEL","SCALE"=>"SCA","POSITION"=>"POS","TRIGGER"=>"TRIG","SOURCE"=>"SOU","COUPLING"=>"COUP","ACQUIRE"=>"ACQ","NUMACQUIRE" or "NUMAC"=>"NUMACQ","NUMAV"=>"NUMAVG","SELECT"=>"SEL","DISPLAY"=>"DISP","FORMAT"=>"FORM","PROBE"=>"PRO","INVERT"=>"INV","BANDWIDTH"=>"BAN","STOPAFTER"=>"STOPA","WAVEFORMPREAMBLE"=>"WFMPRE","MEASUREMENT"=>"MEASU","IMMEDIATE"=>"IMM","TYPE"=>"TYP","UNITS"=>"UNI","VALUE"=>"VAL","HOLDOFF"=>"HOLD","SLOPE"=>"SLO","MOD"=>"MODE",_=>p}));
        private static string Scalar(string path,string body){
            if(body.Length>256||body.IndexOfAny(['\r','\n',';'])>=0)throw Parse();var value=body;var split=body.IndexOf(' ');
            if(split>0){var h=body[..split];if(h.StartsWith(':')||h.Contains(':')||h.StartsWith('*')||Canonical(h)==Canonical(path)){if(path.StartsWith('*')||h.Contains('?')||h.StartsWith("::",StringComparison.Ordinal)||Canonical(h)!=Canonical(path)||split+1>=body.Length||body[split+1]==' ')throw Parse();value=body[(split+1)..];}}
            return (Canonical(path),value) switch {("HOR:VIEW","MAI")=>"MAIN",("HOR:VIEW","WIN")=>"WINDOW",("HOR:VIEW","ZON")=>"ZONE",("ACQ:MODE","SAM" or "SAMP")=>"SAMPLE",("ACQ:MODE","PEAK")=>"PEAKDETECT",("ACQ:MODE","AVE")=>"AVERAGE",("MEASU:IMM:TYP","FREQ")=>"FREQUENCY",("MEASU:IMM:TYP","PERI")=>"PERIOD",("MEASU:IMM:TYP","PK2")=>"PK2PK",("MEASU:IMM:TYP","CRM")=>"CRMS",("MEASU:IMM:TYP","MINI")=>"MINIMUM",("MEASU:IMM:TYP","MAXI")=>"MAXIMUM",("MEASU:IMM:TYP","RIS")=>"RISE",("MEASU:IMM:TYP","PWI")=>"PWIDTH",("MEASU:IMM:TYP","NWI")=>"NWIDTH",("TRIG:MAIN:MODE","NORM")=>"NORMAL",("TRIG:MAIN:TYPE","PUL")=>"PULSE",("TRIG:MAIN:TYPE","VID")=>"VIDEO",("ACQ:STOPA","SEQ")=>"SEQUENCE",("ACQ:STOPA","RUNST")=>"RUNSTOP",_=>value};
        }
        private static (BigInteger N,BigInteger D) Rational(double value){if(!double.IsFinite(value))throw Bad();var text=value.ToString("R",CultureInfo.InvariantCulture);var e=text.IndexOfAny(['E','e']);var exponent=e<0?0:int.Parse(text[(e+1)..],CultureInfo.InvariantCulture);var mantissa=e<0?text:text[..e];var point=mantissa.IndexOf('.');var fractional=point<0?0:mantissa.Length-point-1;var numerator=BigInteger.Parse(mantissa.Replace(".",""),CultureInfo.InvariantCulture);var power=fractional-exponent;return power>=0?(numerator,BigInteger.Pow(10,power)):(numerator*BigInteger.Pow(10,-power),BigInteger.One);}
        private static bool CompareProduct(double a,double b,double c,double d){var(an,ad)=Rational(a);var(bn,bd)=Rational(b);var(cn,cd)=Rational(c);var(dn,dd)=Rational(d);return an*bn*cd*dd<=cn*dn*ad*bd;}
        private static bool LevelWithin(double value,double scale,double position){var(v,vd)=Rational(value);var(s,sd)=Rational(scale);var(p,pd)=Rational(position);var x=v*pd*sd+p*s*vd;var bound=8*s*vd*pd;return x>=-bound&&x<=bound;}
        private static void ValidPosition(double value,double scale){var max=scale<=1e-8?.02:scale<=1e-4?.05:50;if(!double.IsFinite(value)||!CompareProduct(-value,1,4,scale)||value>max)throw Bad();}
        private CatalogReply? SameMode(string b)=>Acquisition(b)==_modeBefore?null:throw Device();
        private static HorizontalView View(string b)=>b switch {"MAIN"=>HorizontalView.Main,"WINDOW"=>HorizontalView.Window,"ZONE"=>HorizontalView.Zone,_=>throw Parse()};
        private MessageStep ViewRead(HorizontalView? expected=null)=>Query(":HOR:VIEW?",b=>{var v=View(b);if(expected is {} e&&v!=e)throw Device();_view=v;return null;});
        private static double Scale(string b){var t=Nr3(b,false);if(!Timebases.Contains(t))throw Device();return t;}
        private List<MessageStep> Geometry()=>[ViewRead(),Query(":HOR:MAIN:SCA?",b=>{_main=Scale(b);return null;}),Query(":HOR:DEL:SCA?",b=>{_delay=Scale(b);return null;})];
        private void Peak(string body,double main,double delay,HorizontalView view){var mode=Acquisition(body);_modeBefore=mode;if(view==HorizontalView.Window&&delay>main||mode==AcquisitionMode.PeakDetect&&(view==HorizontalView.Window?delay:main)<5e-6)throw Bad();}
        private IReadOnlyList<MessageStep>? Horizontal(CatalogRequest request){
            if(request is ResetRequest)return [Write("*RST"),Query("*OPC?",b=>b=="1"?null:throw Parse()),Query("*ESR?",b=>(Integer(b,255)&0x3c)==0?null:throw Device())];
            if(request is OscilloscopeReadProbeFactorRequest rp){Probe(rp.Channel);return Checked([Query($":CH{rp.Channel}:PRO?",b=>{var p=Integer(b,1000);if(!new uint[]{1,10,100,1000}.Contains(p))throw Parse();return new CatalogReply.Count(p);})]);}
            if(request is OscilloscopeSetProbeFactorRequest sp){if(sp.Factor!=Probe(sp.Channel))throw Bad();return Checked([Write($":CH{sp.Channel}:PRO {sp.Factor}"),Query($":CH{sp.Channel}:PRO?",b=>ProbeValue(b,sp.Factor))]);}
            if(request is OscilloscopeReadTimebaseScaleRequest)return Checked([Query(":HOR:MAIN:SCA?",b=>new CatalogReply.Numeric(new(Scale(b),Unit.Second)))]);
            if(request is OscilloscopeReadDelayedTimebaseScaleRequest)return Checked([Query(":HOR:DEL:SCA?",b=>new CatalogReply.Numeric(new(Scale(b),Unit.Second)))]);
            if(request is not(OscilloscopeSetTimebaseScaleRequest or OscilloscopeSetDelayedTimebaseScaleRequest or OscilloscopeSetHorizontalViewRequest or OscilloscopeSetHorizontalPositionRequest or OscilloscopeReadHorizontalPositionRequest or OscilloscopeSetAcquisitionModeRequest))return null;
            var steps=Geometry();
            switch(request){
                case OscilloscopeSetTimebaseScaleRequest p:
                    if(!Timebases.Contains(p.SecondsPerDiv))throw Bad();steps.AddRange([Query(":ACQ:MODE?",b=>{if((_view!=HorizontalView.Main||_delayedOwned)&&p.SecondsPerDiv<_delay)throw Bad();Peak(b,p.SecondsPerDiv,_delay,_view??throw Parse());return null;}),Write(":HOR:MAIN:SCA "+Real12(p.SecondsPerDiv)),Query(":HOR:MAIN:SCA?",b=>{if(Scale(b)!=p.SecondsPerDiv)throw Device();_main=p.SecondsPerDiv;return null;}),Query(":HOR:DEL:SCA?",b=>{var v=Scale(b);if((_delayedOwned||_view!=HorizontalView.Main)&&v!=_delay)throw Device();_delay=v;return null;}),Query(":ACQ:MODE?",SameMode),Query(":HOR:VIEW?",b=>View(b)==_view?null:throw Device())]);break;
                case OscilloscopeSetDelayedTimebaseScaleRequest p:
                    if(!Timebases.Contains(p.SecondsPerDiv))throw Bad();steps.AddRange([Query(":ACQ:MODE?",b=>{if(p.SecondsPerDiv>_main)throw Bad();Peak(b,_main,p.SecondsPerDiv,_view??throw Parse());return null;}),Write(":HOR:DEL:SCA "+Real12(p.SecondsPerDiv)),Query(":HOR:DEL:SCA?",b=>{var v=Scale(b);if(v!=p.SecondsPerDiv)throw Device();_delay=v;return new CatalogReply.Numeric(new(v,Unit.Second));}),Query(":HOR:MAIN:SCA?",b=>Scale(b)==_main?null:throw Device()),Query(":ACQ:MODE?",SameMode),Query(":HOR:VIEW?",b=>View(b)==_view?null:throw Device())]);break;
                case OscilloscopeSetHorizontalViewRequest p:steps.AddRange([Query(":ACQ:MODE?",b=>{Peak(b,_main,_delay,p.View);return null;}),Write(":HOR:VIEW "+p.View.ToString().ToUpperInvariant()),ViewRead(p.View),Query(":HOR:MAIN:SCA?",b=>Scale(b)==_main?null:throw Device()),Query(":HOR:DEL:SCA?",b=>Scale(b)==_delay?null:throw Device()),Query(":ACQ:MODE?",SameMode)]);break;
                case OscilloscopeSetAcquisitionModeRequest p:
                    if(p.Mode==AcquisitionMode.PeakDetect)steps.Add(Query(":ACQ:MODE?",b=>{Acquisition(b);if((_view==HorizontalView.Window?_delay:_main)<5e-6)throw Bad();return null;}));steps.AddRange([Write(":ACQ:MODE "+AcquisitionToken(p.Mode)),Query(":ACQ:MODE?",b=>Acquisition(b)==p.Mode?null:throw Device())]);break;
                default:
                    if(request is OscilloscopeSetHorizontalPositionRequest pos){steps.Add(Query(":TRIG:MAIN:MODE?",b=>{if(b is not("NORMAL" or "AUTO"))throw Parse();var scale=_view==HorizontalView.Main?_main:_delay;var acquiring=_view==HorizontalView.Window?_delay:_main;var max=scale<=1e-8?.02:scale<=1e-4?.05:50;if(b=="AUTO"&&acquiring>=.1||!CompareProduct(-pos.Seconds,1,4,scale)||pos.Seconds>max)throw Bad();return null;}));foreach(var target in new[]{"MAIN","DEL"}){var delayed=target=="DEL";steps.Add(Write($":HOR:{target}:POS "+Real12(pos.Seconds)) with {When=()=> (_view!=HorizontalView.Main)==delayed});}}
                    foreach(var target in new[]{"MAIN","DEL"}){var delayed=target=="DEL";steps.Add(Query($":HOR:{target}:POS?",b=>{var v=Nr3(b,false);try{ValidPosition(v,_view==HorizontalView.Main?_main:_delay);}catch(DriverException){throw Device();}return new CatalogReply.Numeric(new(v,Unit.Second));}) with{When=()=> (_view!=HorizontalView.Main)==delayed});}if(request is OscilloscopeSetHorizontalPositionRequest)steps.AddRange([Query(":HOR:VIEW?",b=>View(b)==_view?null:throw Device()),Query(":HOR:MAIN:SCA?",b=>Scale(b)==_main?null:throw Device()),Query(":HOR:DEL:SCA?",b=>Scale(b)==_delay?null:throw Device())]);break;
            }
            return Checked(steps);
        }
    }
}
