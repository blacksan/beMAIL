# Vendored artifacts

`org.rustls:rustls-platform-verifier` 0.2.0 is the small Android component of the
[rustls-platform-verifier](https://github.com/rustls/rustls-platform-verifier) crate, which checks server
certificates with the phone's trust store. It is not on Maven Central; this is an unchanged copy of the file from
that repository's `maven-archive` branch (MIT or Apache-2.0).

Its version must match `rustls-platform-verifier-android` in the root `Cargo.lock`; CI checks that.
