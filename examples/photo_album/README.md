# photo_album

A photo album whose photos go from the browser straight to an object storage. The service asks the storage for a link for one photo, of one kind and one size, for five minutes, and the page sends the photo there. So no photo passes through the service, and no key leaves it.

    asterion run --target native examples/photo_album

Then open http://localhost:8092. The photos are in the folder `photos`, and the service answers its own links.

With a server that speaks the protocol of S3, the same program uses that:

    export OBJECTS_ADDRESS=https://storage.example.com OBJECTS_BUCKET=photos
    export OBJECTS_KEY=... OBJECTS_SECRET=... OBJECTS_REGION=...

The bucket has to allow `PUT` with the headers `content-type`, `cache-control`, and `if-none-match` from the address of the page (its CORS rules), because the browser sends the photo to another server.

`asterion test --target native examples/photo_album` tests the service with a storage in memory.
