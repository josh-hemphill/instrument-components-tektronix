global using MessageStep=InstrumentComponents.Scpi.Procedural.MessageStep;
global using IMessageEngine=InstrumentComponents.Scpi.Procedural.IMessageEngine;
global using MessageDevice=InstrumentComponents.Scpi.Procedural.MessageDevice;
global using AsyncMessageDevice=InstrumentComponents.Scpi.Procedural.AsyncMessageDevice;
using System.Collections.Frozen;
using InstrumentComponents.Scpi;
namespace InstrumentComponents.Drivers.Tektronix;
internal static class NativeMessages
{
    internal static DriverException Error(DriverErrorKind kind, string message) => new(kind, message);
    internal static (string, string) Key(Endpoint endpoint) => (string.Concat(endpoint.Scheme.Trim().Select(c => c is >= 'A' and <= 'Z' ? (char)(c + 32) : c)), endpoint.Address);
    internal static void CheckBody(string body)
    {
        if (body.Length is 0 or > 256 || body.Any(c => !char.IsAscii(c) || char.IsControl(c)))
            throw Error(DriverErrorKind.Parse, "Expected bounded complete ASCII scalar body without control characters");
    }
    internal static IReadOnlySet<ExecutionMode> Modes(bool native) => (native
        ? new[] { ExecutionMode.Sync, ExecutionMode.WorkerAsync, ExecutionMode.NativeAsync }
        : new[] { ExecutionMode.Sync, ExecutionMode.WorkerAsync }).ToFrozenSet();
}
