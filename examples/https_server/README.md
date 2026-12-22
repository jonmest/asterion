# https_server

A web server that speaks TLS, with `http.serve_with` and the keys in its settings.

Make a certificate and key for local use with `openssl`:

    openssl req -x509 -newkey rsa:2048 -nodes -keyout key.pem -out cert.pem -days 365 -subj '/CN=localhost' -addext 'subjectAltName=DNS:localhost,IP:127.0.0.1'

Run it with `asterion run examples/https_server -- cert.pem key.pem` (the defaults are `cert.pem` and `key.pem`), then open `https://localhost:8443/hello?name=Ada` or run `curl -k https://localhost:8443/files/`.
The tests ask the routes without sockets: `asterion test examples/https_server`.
