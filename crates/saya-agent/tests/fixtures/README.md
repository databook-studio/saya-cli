# Test fixtures

`test_only_rsa_2048_pkcs8_pem.txt` is a throwaway 2048-bit RSA key in PKCS#8 PEM
form, generated once for the unit tests of the Google service-account grant. It
protects nothing and is never packaged: the crate's `Cargo.toml` excludes it,
and `scripts/check-artifact-content.py` rejects any crate that contains a PEM
private-key block. The `.txt` name keeps it out of the `*.pem` ignore rule that
guards against committing real keys.
