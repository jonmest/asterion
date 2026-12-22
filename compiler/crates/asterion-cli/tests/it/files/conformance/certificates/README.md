# Certificates for tests only

Keys and certificates for the TLS servers of `../tls.rs`, `../tls_server.rs`,
and `../web/`. They protect nothing: the private key is
public here, so never trust `root.pem` outside of a test.

- `root.pem`: the root that the test gives to the client, through `SSL_CERT_FILE` on the native
  target and `NODE_EXTRA_CA_CERTS` on Node. Valid until 2126.
- `localhost.pem`: for `localhost`, from that root. Valid until 2126.
- `expired.pem`: for `localhost`, from that root, valid only in 2001.
- `stranger.pem`: for `localhost`, from another root that the client does not know.
- `clients.pem`: the root of the certificates of clients, which a server gets.
- `client.pem`: for the client `Ada Lövelace`, from that root. Valid until 2126.
- `client_without_name.pem`: from that root, for a subject without a common name.
- `client_stranger.pem`: for the client `Eve`, from another root that the server does not know.
- `odd_clients.pem`: another root of certificates of clients, for the next two.
- `client_with_zero.pem`: for a client whose name has a zero in the middle, `admin\0.guest`.
- `client_two_names.pem`: for a client with the two names `Ada` and `Eve`.
- `key.pem`: the private key of all that are not roots.

They were made with OpenSSL, with P-256 keys and these extensions: the roots with
`basicConstraints = critical, CA:TRUE`, the others with `CA:FALSE`, `extendedKeyUsage = serverAuth`,
and `subjectAltName = DNS:localhost`; those of clients with `extendedKeyUsage = clientAuth` and no
`subjectAltName`.
