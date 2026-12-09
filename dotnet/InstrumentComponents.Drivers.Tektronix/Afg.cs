using System.Collections.Frozen;
using System.Globalization;
using System.Numerics;
using InstrumentComponents.Drivers.Catalog;
using InstrumentComponents.Scpi;

namespace InstrumentComponents.Drivers.Tektronix;

public enum AfgModel { Afg3022B, Afg31022 }
public enum AfgChannel { Ch1 = 1, Ch2 = 2 }
public enum AfgCommissioning { Unknown, BasicContinuousOutputProgrammingAuthorized }
public sealed record AfgBinding(Endpoint Endpoint, AfgChannel Channel, AfgCommissioning Commissioning);

/// <summary>Explicit basic continuous output support for the exact AFG3022B or AFG31022.</summary>
public sealed class AfgFactory : IDriverFactory, IScpiFactoryInspection
{
    /// <summary>Finite catalog argument for Tektronix load scaling above 10 kΩ.</summary>
    public const double HighImpedanceLoadOhms = 9.9e37;

    private static readonly FrozenSet<Operation> Supported = new[]
    {
        Operation.CatalogQueryIdentity,
        Operation.CatalogFunctionGeneratorSetWaveform,
        Operation.CatalogFunctionGeneratorReadFrequency,
        Operation.CatalogFunctionGeneratorSetFrequency,
        Operation.CatalogFunctionGeneratorReadAmplitude,
        Operation.CatalogFunctionGeneratorSetAmplitude,
        Operation.CatalogFunctionGeneratorProgramAmplitude,
        Operation.CatalogFunctionGeneratorSetAmplitudeUnit,
        Operation.CatalogFunctionGeneratorReadOffset,
        Operation.CatalogFunctionGeneratorSetOffset,
        Operation.CatalogFunctionGeneratorSetLoad,
        Operation.CatalogFunctionGeneratorSetOutputInverted,
        Operation.CatalogFunctionGeneratorReadRampSymmetry,
        Operation.CatalogFunctionGeneratorSetRampSymmetry,
        Operation.CatalogFunctionGeneratorOutputEnable
    }.ToFrozenSet();

    private readonly AfgModel _model;
    private readonly FrozenDictionary<string, AfgChannel> _routes;
    private readonly IScpiConnector _connector;
    private readonly IAsyncScpiConnector? _native;

    public AfgFactory(AfgModel model, IEnumerable<AfgBinding> bindings, IScpiConnector connector,
        IAsyncScpiConnector? nativeConnector = null)
    {
        if (!Enum.IsDefined(model) || bindings is null || connector is null)
            throw Invalid("AFG model, endpoint bindings and connector are required");

        var entries = bindings.Take(4097).ToArray();
        if (entries.Length is 0 or > 4096)
            throw Invalid("Expected 1 to 4096 exact AFG endpoint bindings");

        var routes = new Dictionary<string, AfgChannel>(StringComparer.Ordinal);
        foreach (var binding in entries)
        {
            if (binding is null || binding.Channel is not (AfgChannel.Ch1 or AfgChannel.Ch2)
                || binding.Commissioning != AfgCommissioning.BasicContinuousOutputProgrammingAuthorized)
                throw Invalid("AFG output programming commissioning is required");
            ValidateEndpoint(binding.Endpoint);
            if (!routes.TryAdd(binding.Endpoint.Address, binding.Channel))
                throw Invalid("One channel may be bound per physical endpoint");
        }
        _model = model;
        _routes = routes.ToFrozenDictionary(StringComparer.Ordinal);
        _connector = connector;
        _native = nativeConnector;
    }

    public DriverDescriptor Descriptor => new(_model == AfgModel.Afg3022B ? "tektronix.afg3022b" : "tektronix.afg31022",
        DriverContract.Major, [new ExactIdentityRule("scpi", "TEKTRONIX", ModelName(_model))], Supported);

    public IReadOnlySet<ExecutionMode> ExecutionModes => NativeMessages.Modes(_native is not null);

    public IReadOnlySet<Operation> InspectOperations(DriverOpenContext context, MessageCapabilities declared) =>
        MessageOperationInspection.Inspect(Selected(context), declared, context.RequiredOperations);

    public NumericChannelInventory InspectNumericChannels(DriverOpenContext context, MessageCapabilities declared)
    {
        var core = Selected(context);
        _ = MessageOperationInspection.Inspect(core, declared, context.RequiredOperations);
        return new([(uint)core.Channel]);
    }

    public IDeviceBackend Open(DriverOpenContext context)
    {
        var core = Selected(context);
        return new MessageDevice(core, _connector.Open(context), context.Ownership);
    }

    public async ValueTask<IAsyncDeviceBackend> OpenNativeAsync(DriverOpenContext context,
        CancellationToken cancellationToken = default)
    {
        cancellationToken.ThrowIfCancellationRequested();
        var core = Selected(context);
        var connector = _native ?? throw NativeMessages.Error(DriverErrorKind.UnsupportedExecutionMode,
            "AFG native connector is not configured");
        var session = await connector.OpenAsync(context, cancellationToken).ConfigureAwait(false);
        return new AsyncMessageDevice(core, session, context.Ownership);
    }

    private Core Selected(DriverOpenContext context)
    {
        var candidate = context.Candidate;
        ValidateEndpoint(candidate.Endpoint);
        if (!Enum.IsDefined(context.Ownership) || !_routes.TryGetValue(candidate.Endpoint.Address, out var channel))
            throw Invalid("AFG endpoint has no commissioned channel or valid ownership");
        var identity = candidate.Identity;
        if (identity.Manufacturer is {} m && !string.Equals(m, "TEKTRONIX", StringComparison.OrdinalIgnoreCase)
            || identity.Model is {} name && !string.Equals(name, ModelName(_model), StringComparison.OrdinalIgnoreCase))
            throw Invalid("Candidate identity contradicts the commissioned AFG model");
        if (context.RequiredOperations is {} required && !required.IsSubsetOf(Supported))
            throw Unsupported("Required operation is outside the qualified AFG surface");
        return new Core(_model, channel, identity.Serial);
    }

    private static void ValidateEndpoint(Endpoint endpoint)
    {
        if (endpoint is null || !string.Equals(endpoint.Scheme, "scpi", StringComparison.OrdinalIgnoreCase)
            || endpoint.Scheme.Any(c => !char.IsAscii(c))
            || endpoint.Address is not { Length: > 0 and <= 256 } address || address.Trim() != address
            || address.Any(c => c is < ' ' or > '~'))
            throw Invalid("Expected an exact printable SCPI endpoint");
    }

    private static string ModelName(AfgModel model) => model == AfgModel.Afg3022B ? "AFG3022B" : "AFG31022";

    private static DriverException Invalid(string message) => NativeMessages.Error(DriverErrorKind.InvalidArgument, message);
    private static DriverException Unsupported(string message) => NativeMessages.Error(DriverErrorKind.UnsupportedOperation, message);
    private static DriverException Parse() => NativeMessages.Error(DriverErrorKind.Parse, "Malformed Tektronix AFG reply");

    private static void Require(bool condition, string message)
    {
        if (!condition) throw Unsupported(message);
    }

    private static void Confirm(bool condition)
    {
        if (!condition) throw NativeMessages.Error(DriverErrorKind.Device, "Tektronix AFG did not confirm the requested setting");
    }

    private static void Range(double value, double min, double max)
    {
        if (!double.IsFinite(value) || value < min || value > max)
            throw Invalid("Value outside the qualified AFG range");
    }

    private static double Number(string body)
    {
        if (body.Any(c => !char.IsAsciiDigit(c) && c is not ('+' or '-' or '.' or 'E' or 'e'))
            || !double.TryParse(body, NumberStyles.Float, CultureInfo.InvariantCulture, out var value)
            || !double.IsFinite(value))
            throw Parse();
        return value;
    }

    // Compare as decimal voltages at a common scale, including all finite
    // request exponents and documented instrument replies.
    private static BigInteger Voltage(string body)
    {
        const int scale = 650;
        _ = Number(body);
        var marker = body.IndexOfAny(['E', 'e']);
        var mantissa = marker < 0 ? body : body[..marker];
        int exponent = 0;
        if (marker >= 0 && !int.TryParse(body.AsSpan(marker + 1), NumberStyles.AllowLeadingSign,
                CultureInfo.InvariantCulture, out exponent))
            throw Parse();
        if (!BigInteger.TryParse(mantissa.Replace(".", ""), NumberStyles.AllowLeadingSign,
                CultureInfo.InvariantCulture, out var digits))
            throw Parse();
        if (digits.IsZero) return digits;
        var point = mantissa.IndexOf('.');
        var fraction = point < 0 ? 0 : mantissa.Length - point - 1;
        var power = (long)exponent + scale - fraction;
        if (power is < 0 or > 1000) throw Parse();
        return digits * BigInteger.Pow(10, (int)power);
    }

    private static bool Bit(string body) => body switch { "0" => false, "1" => true, _ => throw Parse() };
    private static AmplitudeUnit ReadUnit(string body) => body switch
    {
        "VPP" => AmplitudeUnit.Vpp, "VRMS" => AmplitudeUnit.Vrms, "DBM" => AmplitudeUnit.Dbm, _ => throw Parse()
    };

    private enum Shape { Sine, Square, Ramp }
    private static Shape ReadShape(string body) => body switch
    {
        "SIN" or "SINUSOID" => Shape.Sine,
        "SQU" or "SQUARE" => Shape.Square,
        "RAMP" => Shape.Ramp,
        "PULS" or "PULSE" or "PRN" or "PRNOISE" or "DC" or "SINC" or "GAUS" or "GAUSSIAN" or "LOR" or "LORENTZ"
        or "ERIS" or "ERISE" or "EDEC" or "EDECAY" or "HAV" or "HARV" or "HAVERSINE" or "USER" or "USER1" or "USER2" or
        "USER3" or "USER4" or "EMEM" or "EMEM1" or "EMEM2" or "EMEMORY" or "EMEMORY1" or "EMEMORY2" or "EFIL" or "EFILE"
            => throw Unsupported("AFG waveform is outside the qualified continuous subset"),
        _ => throw Parse()
    };

    private static string ShapeToken(Shape shape) => shape switch
    {
        Shape.Sine => "SIN", Shape.Square => "SQU", _ => "RAMP"
    };

    private static string Real(double value)
    {
        var text = value.ToString("E11", CultureInfo.InvariantCulture);
        var marker = text.IndexOf('E');
        var exponent = int.Parse(text.AsSpan(marker + 1), CultureInfo.InvariantCulture);
        return text[..(marker + 1)] + (exponent < 0 ? "-" : "+")
            + Math.Abs(exponent).ToString("00", CultureInfo.InvariantCulture);
    }

    private static void Guard(List<MessageStep> plan, string path, Action<string> check) =>
        plan.Add(new(path, body => { check(body.Trim()); return null; }));

    private static void Complete(List<MessageStep> plan, string command)
    {
        plan.Add(new(command));
        Guard(plan, "*OPC?", body => Confirm(Bit(body)));
    }

    private static CatalogReply Quantity(double value, Unit unit) =>
        new CatalogReply.Numeric(new(value, unit, MeasurementStatus.Valid));

    private sealed class Core(AfgModel model, AfgChannel channel, string? serial) : IMessageEngine
    {
        public AfgChannel Channel => channel;
        public IReadOnlySet<Operation> Operations => Supported;
        public MessageCapabilities Requirements(CatalogOperation operation) => new(BoundedQueries: true, ExclusiveSession: true);
        public bool CanRecover => false;

        private string Source(string suffix) => FormattableString.Invariant($":SOUR{(int)channel}:{suffix}");
        private string Output(string suffix) => FormattableString.Invariant($":OUTP{(int)channel}:{suffix}");

        private double MaxFrequency(Shape shape) => (model, shape) switch
        {
            (_, Shape.Sine) => 25_000_000,
            (AfgModel.Afg3022B, Shape.Square) => 12_500_000,
            (AfgModel.Afg31022, Shape.Square) => 20_000_000,
            (AfgModel.Afg3022B, Shape.Ramp) => 250_000,
            (AfgModel.Afg31022, Shape.Ramp) => 500_000,
            _ => throw Unsupported("Unknown AFG model or waveform")
        };

        private CatalogReply? Identification(string body, bool returnIdentity)
        {
            var fields = body.Split(',', StringSplitOptions.TrimEntries);
            if (fields.Length != 4 || fields.Any(string.IsNullOrEmpty)) throw Parse();
            var (manufacturer, actualModel, actualSerial, revision) = (fields[0], fields[1], fields[2], fields[3]);
            Require(manufacturer.Equals("TEKTRONIX", StringComparison.OrdinalIgnoreCase)
                && actualModel.Equals(ModelName(model), StringComparison.OrdinalIgnoreCase)
                && (serial is null || actualSerial == serial), "Live identity does not match the commissioned Tektronix AFG");
            return returnIdentity ? new CatalogReply.Identity(new(manufacturer, actualModel, actualSerial, revision)) : null;
        }

        private void Continuous(List<MessageStep> plan)
        {
            if (model == AfgModel.Afg31022)
            {
                Guard(plan, Source("RMOD?"), body =>
                {
                    if (body is not ("CONT" or "MOD" or "SWE" or "BURS")) throw Parse();
                    Require(body == "CONT", "Require continuous AFG operation");
                });
                return;
            }
            Guard(plan, Source("FREQ:MODE?"), body =>
            {
                if (body is not ("CW" or "FIX" or "FIXED" or "SWE" or "SWEEP")) throw Parse();
                Require(body is "CW" or "FIX" or "FIXED", "Require fixed AFG frequency mode");
            });
            foreach (var mode in new[] { "BURS", "AM", "FM", "PM", "FSK", "PWM" })
                Guard(plan, Source(mode + ":STAT?"), body => Require(!Bit(body), "Require burst and modulation disabled"));
        }

        private void Setup(List<MessageStep> plan)
        {
            Continuous(plan);
            Guard(plan, Output("STAT?"), body => Require(!Bit(body),
                "Explicitly disable the selected output before changing settings"));
            foreach (var index in new[] { 1, 2 })
                foreach (var parameter in new[] { "FREQ", "VOLT" })
                    Guard(plan, FormattableString.Invariant($":SOUR{index}:{parameter}:CONC:STAT?"),
                        body => Require(!Bit(body), "Concurrent channel updates are active"));
        }

        private void PeerOff(List<MessageStep> plan)
        {
            var peer = channel == AfgChannel.Ch1 ? 2 : 1;
            Guard(plan, FormattableString.Invariant($":OUTP{peer}:STAT?"), body =>
                Require(!Bit(body), "Disable the peer output before changing waveform or frequency"));
        }

        private void Vpp(List<MessageStep> plan) => Guard(plan, Source("VOLT:UNIT?"),
            body => Require(ReadUnit(body) == AmplitudeUnit.Vpp, "Select Vpp before programming the voltage envelope"));

        private void Envelope(List<MessageStep> plan, double? amplitude, double? offset)
        {
            Vpp(plan);
            var observedAmplitude = Voltage(Real(amplitude ?? 0));
            var observedOffset = Voltage(Real(offset ?? 0));
            BigInteger peak = 0, minimum = 0, lowLimit = 0;
            Guard(plan, Output("IMP?"), body => (peak, minimum) = Number(body) switch
            {
                50 => (Voltage("5"), Voltage("0.02")),
                HighImpedanceLoadOhms => (Voltage("10"), Voltage("0.04")),
                _ => throw Unsupported("Require confirmed 50 ohm or high-impedance load scaling")
            });
            if (amplitude is null)
                Guard(plan, Source("VOLT:AMPL?"), body => observedAmplitude = Voltage(body));
            if (offset is null)
                Guard(plan, Source("VOLT:OFFS?"), body => observedOffset = Voltage(body));
            Guard(plan, Source("VOLT:LIM:LOW?"), body => lowLimit = Voltage(body));
            Guard(plan, Source("VOLT:LIM:HIGH?"), body =>
            {
                var highLimit = Voltage(body);
                var low = 2 * observedOffset - observedAmplitude;
                var high = 2 * observedOffset + observedAmplitude;
                Require(observedAmplitude >= minimum && low >= -2 * peak && high <= 2 * peak
                    && low >= 2 * lowLimit && high <= 2 * highLimit,
                    "Requested or current voltage exceeds the configured AFG envelope");
            });
        }

        private static void SetNumber(List<MessageStep> plan, string path, double value, double tolerance, bool reply = false)
        {
            Complete(plan, $"{path} {Real(value)}");
            plan.Add(new(path + "?", body =>
            {
                var read = Number(body.Trim());
                Confirm(reply ? Math.Abs(read - value) <= tolerance
                    : read >= Math.BitDecrement(value - tolerance) && read <= Math.BitIncrement(value + tolerance));
                return reply ? new CatalogReply.Amplitude(new(read, AmplitudeUnit.Vpp)) : null;
            }));
        }

        public IReadOnlyList<MessageStep> Prepare(CatalogRequest request)
        {
            bool identify = request is QueryIdentityRequest;
            var plan = new List<MessageStep> { new("*IDN?", body => Identification(body, identify)) };
            if (identify) return plan;
            if (model == AfgModel.Afg31022)
                Guard(plan, ":SEQC:STAT?", body => Require(!Bit(body), "Require the AFG31022 Basic mode"));
            var shape = Source("FUNC:SHAP?");
            var frequency = Source("FREQ:FIX?");
            var ramp = Source("FUNC:RAMP:SYMM");
            switch (request)
            {
                case FunctionGeneratorReadFrequencyRequest:
                    Continuous(plan);
                    plan.Add(new(frequency, body =>
                    {
                        var value = Number(body.Trim());
                        if (value <= 0) throw Parse();
                        return Quantity(value, Unit.Hertz);
                    }));
                    break;
                case FunctionGeneratorReadOffsetRequest:
                    plan.Add(new(Source("VOLT:OFFS?"), body => Quantity(Number(body.Trim()), Unit.Volt)));
                    break;
                case FunctionGeneratorReadAmplitudeRequest:
                    var selectedUnit = AmplitudeUnit.Vpp;
                    Guard(plan, Source("VOLT:UNIT?"), body => selectedUnit = ReadUnit(body));
                    plan.Add(new(Source("VOLT:AMPL?"), body => new CatalogReply.Amplitude(new(Number(body.Trim()), selectedUnit))));
                    break;
                case FunctionGeneratorReadRampSymmetryRequest:
                    Continuous(plan);
                    Guard(plan, shape, body => Require(ReadShape(body) == Shape.Ramp, "Select a ramp before reading symmetry"));
                    plan.Add(new(ramp + "?", body =>
                    {
                        var value = Number(body.Trim());
                        if (value is < 0 or > 100) throw Parse();
                        return Quantity(value, Unit.Percent);
                    }));
                    break;
                case FunctionGeneratorSetWaveformRequest wave:
                    var desired = wave.Waveform switch
                    {
                        Waveform.Sine => Shape.Sine, Waveform.Square => Shape.Square, Waveform.Ramp => Shape.Ramp,
                        _ => throw Unsupported("Qualified waveforms are sine, square and ramp")
                    };
                    Setup(plan);
                    PeerOff(plan);
                    Vpp(plan);
                    Guard(plan, shape, body => _ = ReadShape(body));
                    double previous = 0;
                    Guard(plan, frequency, body =>
                    {
                        previous = Number(body);
                        Require(previous >= 1e-6 && previous <= MaxFrequency(desired),
                            "Current frequency is outside the requested AFG waveform range");
                    });
                    Complete(plan, $"{Source("FUNC:SHAP")} {ShapeToken(desired)}");
                    Guard(plan, shape, body =>
                    {
                        try { Confirm(ReadShape(body) == desired); }
                        catch (DriverException error) when (error.Kind == DriverErrorKind.UnsupportedOperation) { Confirm(false); }
                    });
                    Guard(plan, frequency, body => Confirm(Number(body) == previous));
                    break;
                case FunctionGeneratorSetFrequencyRequest freq:
                    Range(freq.Hz, 1e-6, MaxFrequency(Shape.Sine));
                    Setup(plan);
                    PeerOff(plan);
                    Guard(plan, shape, body => Require(freq.Hz <= MaxFrequency(ReadShape(body)),
                        "Frequency exceeds the selected AFG waveform range"));
                    SetNumber(plan, Source("FREQ:FIX"), freq.Hz, Math.Max(5e-7, freq.Hz * 5e-12));
                    break;
                case FunctionGeneratorSetAmplitudeRequest amp:
                    Range(amp.Vpp, 0.02, 20);
                    SetAmplitude(plan, amp.Vpp, Math.Max(0.00005, amp.Vpp * 0.0005), false);
                    break;
                case FunctionGeneratorProgramAmplitudeRequest program:
                    Range(program.Value, 0.02, 20);
                    Require(program.AmplitudeUnit == AmplitudeUnit.Vpp, "Qualified programming uses Vpp");
                    Range(program.MaximumError, 0, 20);
                    SetAmplitude(plan, program.Value, program.MaximumError, true);
                    break;
                case FunctionGeneratorSetAmplitudeUnitRequest setting:
                    Require(setting.AmplitudeUnit == AmplitudeUnit.Vpp, "Qualified amplitude unit selection is Vpp");
                    Setup(plan);
                    Complete(plan, Source("VOLT:UNIT") + " VPP");
                    Guard(plan, Source("VOLT:UNIT?"), body => Confirm(ReadUnit(body) == AmplitudeUnit.Vpp));
                    break;
                case FunctionGeneratorSetOffsetRequest off:
                    Range(off.Volts, -10, 10);
                    Setup(plan);
                    Guard(plan, shape, body => _ = ReadShape(body));
                    Envelope(plan, null, off.Volts);
                    SetNumber(plan, Source("VOLT:OFFS"), off.Volts, Math.Max(0.0005, Math.Abs(off.Volts) * 0.0005));
                    break;
                case FunctionGeneratorSetLoadRequest load:
                    var wire = load.Ohms switch
                    {
                        50 => "50", HighImpedanceLoadOhms => "INF",
                        _ => throw Invalid("Qualified load scaling is 50 ohms or high impedance")
                    };
                    Setup(plan);
                    Vpp(plan);
                    Complete(plan, $"{Output("IMP")} {wire}");
                    Guard(plan, Output("IMP?"), body => Confirm(Number(body) == load.Ohms));
                    break;
                case FunctionGeneratorSetOutputInvertedRequest polarity:
                    Setup(plan);
                    var expected = polarity.Inverted ? "INV" : "NORM";
                    Complete(plan, $"{Output("POL")} {expected}");
                    Guard(plan, Output("POL?"), body =>
                    {
                        if (body is not ("INV" or "NORM")) throw Parse();
                        Confirm(body == expected);
                    });
                    break;
                case FunctionGeneratorSetRampSymmetryRequest symmetry:
                    Range(symmetry.Percent, 0, 100);
                    if (symmetry.Percent != Math.Round(symmetry.Percent * 10, MidpointRounding.AwayFromZero) / 10)
                        throw Invalid("AFG ramp symmetry must lie on the 0.1 percent grid");
                    Setup(plan);
                    Guard(plan, shape, body => Require(ReadShape(body) == Shape.Ramp, "Select a ramp before setting symmetry"));
                    SetNumber(plan, ramp, symmetry.Percent, 1e-10);
                    break;
                case FunctionGeneratorOutputEnableRequest output:
                    if (output.Enabled)
                    {
                        Continuous(plan);
                        Shape observed = Shape.Sine;
                        Guard(plan, shape, body => observed = ReadShape(body));
                        Guard(plan, frequency, body =>
                        {
                            var value = Number(body);
                            Require(value >= 1e-6 && value <= MaxFrequency(observed),
                                "Current waveform frequency exceeds the qualified AFG range");
                        });
                        Guard(plan, Source("COMB:FEED?"), body =>
                        {
                            if (body is not ("\"\"" or "\"NOIS\"" or "\"EXT\"" or "\"BOTH\"")) throw Parse();
                            Require(body == "\"\"", "Disable added signals before enabling AFG output");
                        });
                        Envelope(plan, null, null);
                    }
                    Complete(plan, $"{Output("STAT")} {(output.Enabled ? "ON" : "OFF")}");
                    Guard(plan, Output("STAT?"), body => Confirm(Bit(body) == output.Enabled));
                    break;
                default:
                    throw Unsupported("Operation is outside the qualified AFG surface");
            }
            return plan;
        }

        private void SetAmplitude(List<MessageStep> plan, double value, double tolerance, bool reply)
        {
            if (reply && Math.Abs(Number(Real(value)) - value) > tolerance)
                throw Invalid("AFG wire precision exceeds the requested amplitude error");
            Setup(plan);
            Guard(plan, Source("FUNC:SHAP?"), body => _ = ReadShape(body));
            Envelope(plan, value, null);
            SetNumber(plan, Source("VOLT:AMPL"), value, tolerance, reply);
        }
    }
}
