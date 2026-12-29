# Hiding Bytes in the Format of Others, and Agreeing on a Secret

**What:** Hiding bytes with an algorithm and a nonce that the program chooses (AES-128-GCM, AES-256-GCM, ChaCha20-Poly1305), agreeing on a secret with the public key of somebody else (X25519, ECDH), and making keys of a secret with HKDF and every salt.

**Why later:** No program needs it. It is for formats that others have set, and nobody has shown one. For its own data a program has `Key`, where nothing can be chosen wrongly: whoever has a parameter for a nonce uses one twice some day, and then both texts can be read. To send something that only one other program can read, TLS is there, and for files the tool `age`.

**What was there:** `std/crypto/aead` and `std/crypto/agreement` of the first library, with all cases of Project Wycheproof. They are in the history before decision 0084. X25519 and ECDH with a key that a program kept needed the part of `ring` that its authors want to remove; making a public key of P-256 and P-384 still does.

**How it would look:** one module for one format, such as HPKE (RFC 9180) or messages of Web Push (RFC 8291), with functions that a program cannot use wrongly, and the parts inside.

**Come back when:** A program has to read or write such a format.
