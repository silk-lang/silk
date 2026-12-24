# OpenTelemetry over HTTP

Use `std.trace.otlp` to encode a batch as OTLP JSON. The optional `std.trace.exporter` sends one POST through a caller-owned HTTP pool. This example sends a synthetic span to a local collector.

```silk
import std.trace.exporter
import std.trace.otlp as otlp { Span, SpanKind, Resource, Batch }
import std.trace { Attribute, SpanContext }
import std.mem.system { SystemAllocator }
import std.net { TcpStream }
import std.http
import std.http.pool

fn main() -> i32 {
  var sys = SystemAllocator.new()
  var a = sys.syncAllocRef().asAllocRef()
  var options = http.Options.defaults()
  options.maxBody = 8192
  var client = pool.plain(a, options, pool.Limits.defaults())
  var service: Resource = { "compiler", "v1", "silk" }
  var ctx: SpanContext = { 1, 2, 3, 1 }
  var fields: [1]Attribute = { Attribute.ofStr("source", "main.silk") }
  var spans: [1]Span = { { ctx, 0, SpanKind.Internal, "compile", 1, 2, false, fields[..] } }
  var batch = Batch.Spans(spans[..])
  var receipt = match exporter.send<TcpStream>(a, &mut client, "http://127.0.0.1:27318", &service, &batch) {
    .Ok(r) => r, .Err(_) => { return 1 },
  }
  if (receipt.rejected != 0) return 2
  return 0
}
```

Use a verified HTTPS pool with its matching stream type for remote collectors. Set the pool's timeouts and response limits for your service. The base URL can include a path prefix. The exporter appends `/v1/traces`, `/v1/logs` or `/v1/metrics`. Credentials, query strings and fragments in the base URL are rejected.

- Keep borrowed records, attributes, bounds and strings alive through the call. Set the service name, optional service version and instrumentation scope on `Resource`. Use Unix nanoseconds from `std.time.unixNowNs()` for timestamps. A zero parent ID denotes a root span.
- Use `Batch.Logs` with optional span contexts and `Batch.Metrics` with gauges, cumulative monotonic counters or cumulative explicit-bucket histograms. Provide strictly increasing finite bounds and one extra count for the final bucket. Counters above signed 64-bit range use a double and may lose precision. Unsigned attributes above that range use decimal strings.
- Check both `receipt.rejected` and `receipt.message.asStr()`. A successful HTTP response can report partial acceptance or warnings. The exporter makes no automatic retry. Retrying a whole batch can duplicate accepted records.
- For custom transport, use `otlp.path(&batch)` and `otlp.encode(a, &service, &batch)` with content type `application/json`. Use `exporter.response` to check a collector's reply.
