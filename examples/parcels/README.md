# parcels

A service with gRPC that takes parcels and says where they are, and its caller. `proto/parcels.proto` says what one can ask, and `src/parcels.ast` is made from it with `asterion proto examples/parcels`.

    asterion run examples/parcels serve

Then, in another terminal:

    asterion run examples/parcels send Lund 500

Tools for gRPC find out what the service has, such as [`grpcurl`](https://github.com/fullstorydev/grpcurl):

    grpcurl -plaintext -d '{"to":"Lund","weight":500}' 127.0.0.1:50051 parcels.v1.Parcels/Send

The tests need no server: `asterion test examples/parcels`.
