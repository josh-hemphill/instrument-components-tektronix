using InstrumentComponents.TestKit;
internal static class FixtureScripts { internal static Script Create(IEnumerable<ScriptStep> steps)=>new(steps,new(ExclusiveSession:true)); }
