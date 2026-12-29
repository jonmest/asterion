# links_database

A web service that keeps short links in DynamoDB, with the package [`dynamodb`](../../packages/dynamodb): a condition so that no code is taken twice, a counter that many requests change at once, links that end, and the links of an owner page by page.

Start a DynamoDB for tests first, for example one that Docker removes again when it stops:

    docker run --rm -d --name links -p 127.0.0.1:8000:8000 amazon/dynamodb-local
    export AWS_ENDPOINT_URL_DYNAMODB=http://127.0.0.1:8000
    export AWS_REGION=eu-north-1 AWS_ACCESS_KEY_ID=test AWS_SECRET_ACCESS_KEY=test
    asterion run examples/links_database

Then keep a link and follow it:

    curl -s -H 'content-type: application/json' http://127.0.0.1:8085/links -d '{"code":"tea","url":"https://example.com/tea","owner":"ada","days":7}'
    curl -si http://127.0.0.1:8085/tea
    curl -s 'http://127.0.0.1:8085/links?owner=ada'

A code that is taken answers 409. Without the first of the variables, the service uses the DynamoDB of AWS in the region, with the keys of the environment, the container, or the virtual machine, and makes the table `links` there if there is none.
The tests answer `Dynamo` themselves and need no server: `asterion test examples/links_database`.
