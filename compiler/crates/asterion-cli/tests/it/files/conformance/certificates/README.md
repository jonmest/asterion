# Certificates for tests only

Keys and certificates for the TLS servers of `../tls.rs`. They protect nothing: the private key is
public here, so never trust `root.pem` outside of a test.

- `root.pem`: the root that the test gives to the client, through `SSL_CERT_FILE` on the native
  target and `NODE_EXTRA_CA_CERTS` on Node. Valid until 2126.
- `localhost.pem`: for `localhost`, from that root. Valid until 2126.
- `expired.pem`: for `localhost`, from that root, valid only in 2001.
- `stranger.pem`: for `localhost`, from another root that the client does not know.
- `key.pem`: the private key of all three.

They were made with OpenSSL, with P-256 keys and these extensions: the roots with
`basicConstraints = critical, CA:TRUE`, the others with `CA:FALSE`, `extendedKeyUsage = serverAuth`,
and `subjectAltName = DNS:localhost`.
