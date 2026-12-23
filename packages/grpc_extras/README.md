# grpc_extras

What a few services with gRPC need besides `std/net/grpc`: the details of failures that programs in all languages know, and reflection for tools such as `grpcurl`. It uses only what `std` gives to everyone.

```toml
[dependencies]
grpc_extras = { git = "https://github.com/JonCavallie/asterion", tag = "grpc_extras-0.1.0" }
```

## Details of a failure
A `Status` has a code, a text for people, and messages for programs. `with_detail` adds a message, and `detail` finds the first of a type. These are the types that Google describes in [`google/rpc/error_details.proto`](https://github.com/googleapis/googleapis/blob/master/google/rpc/error_details.proto):

| Type | Says |
|---|---|
| `BadRequest` | which fields of the request are wrong |
| `ErrorInfo` | a reason that never changes its name, such as `CARD_EXPIRED` |
| `RetryInfo` | how long the caller should wait. `async.retry` reads it |
| `QuotaFailure`, `PreconditionFailure` | which limit was reached, or what has to be true before |
| `ResourceInfo`, `RequestInfo` | what the call is about, and what finds it in the logs |
| `Help`, `LocalizedMessage` | links, and a text for the person who uses the program |
| `DebugInfo` | where it happened. It is for your own network only |

The service refuses a parcel:

```ml
import std/net/grpc with Status

import grpc_extras with BadRequest, BadRequestFieldViolation

fn wrong(field: String, reason: String) -> Status {
  let violation = { BadRequestFieldViolation.empty() with field: field, description: reason }
  Status.new(InvalidArgument, "the parcel cannot be sent: ${reason}")
    .with_detail({ BadRequest.empty() with field_violations: [violation] })
}
```

The caller reads which field it was:

```ml
let fields = match status.detail() {
  Some({ field_violations, .. }: BadRequest) => field_violations.map(fn(one) one.field)
  None => []
}
```

## Reflection
`with_reflection` adds the services `grpc.reflection.v1.ServerReflection` and, for older tools, `grpc.reflection.v1alpha.ServerReflection`:

```ml
grpc.serve("0.0.0.0:50051", grpc_extras.with_reflection([parcels.parcels_service(carrying)]))?
```

    grpcurl -plaintext 127.0.0.1:50051 list
    grpcurl -plaintext -d '{"to":"Lund","weight":500}' 127.0.0.1:50051 parcels.v1.Parcels/Send

Everyone who can call the server can then read what its `.proto` files say, without their comments. Extensions of `proto2` are not found.

## Working on it
`src/google` and `src/grpc` are made from the files in `proto/` with `asterion proto`. The tests are run with `asterion test`.
