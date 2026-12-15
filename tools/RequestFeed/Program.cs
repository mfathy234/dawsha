using Microsoft.Diagnostics.NETCore.Client;
using Microsoft.Diagnostics.Tracing;
using System.Diagnostics;
using System.Diagnostics.Tracing;
using System.Text.Json;

if (args.Length != 2 || !int.TryParse(args[0], out var pid) || !long.TryParse(args[1], out var started)) return 1;
try
{
    using var target = Process.GetProcessById(pid);
    var start = new DateTimeOffset(target.StartTime).ToUnixTimeMilliseconds();
    if (Math.Abs(start - started) > 1000 || !DiagnosticsClient.GetPublishedProcesses().Contains(pid)) return 2;
    var client = new DiagnosticsClient(pid);
    const string stop = "Microsoft.AspNetCore.Hosting.HttpRequestIn.Stop";
    var events = new EventPipeProvider("Microsoft-Diagnostics-DiagnosticSource", EventLevel.Verbose, 0x3,
        new Dictionary<string,string> { ["FilterAndPayloadSpecs"] =
            $"Microsoft.AspNetCore/{stop}:-Method=Request.Method;Url=Request.Path;Status=Response.StatusCode;Port=Connection.LocalPort" });
    using var session = client.StartEventPipeSession(new[] { events }, false, 4);
    using var source = new EventPipeEventSource(session.EventStream);
    source.Dynamic.All += data =>
    {
        if (data.ProviderName != events.Name || data.EventName != "Event" ||
            data.PayloadByName("EventName")?.ToString() != stop) return;
        var fields = new Dictionary<string,string>();
        if (data.PayloadByName("Arguments") is not object[] arguments) return;
        foreach (var arg in arguments.OfType<IDictionary<string,object>>())
            fields[arg["Key"].ToString()!] = arg["Value"]?.ToString() ?? "";
        if (!fields.TryGetValue("Url", out var path) || !fields.TryGetValue("Method", out var method)) return;
        path = path.Split('?')[0];
        Console.WriteLine(JsonSerializer.Serialize(new {
            time = data.TimeStamp.ToString("HH:mm:ss.fff"),
            request = method + " " + path[..Math.Min(path.Length, 1024)],
            status = fields.GetValueOrDefault("Status"), port = fields.GetValueOrDefault("Port")
        }));
    };
    _ = Task.Run(() => { Console.ReadLine(); try { session.Stop(); } catch { } });
    Console.WriteLine("ready");
    source.Process();
    return 0;
}
catch { return 3; }
