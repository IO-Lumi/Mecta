# Mecta — notes for release

- Added Authors in Settings, linking to the IO-Lumi/Mecta repository by copy.
- Installation ID is generated from OS randomness, persisted as `hwid`, and sent as `x-hwid` over HTTPS subscription requests. Existing valid IDs are retained. This ID does not contain hardware serial numbers.
- New installations default to local proxy mode. Configure the client using the displayed loopback port. System proxy settings are not automatically changed.
- DNS resolution runs outside the UI thread. The engine status indicates that the process is running, and does not verify end-to-end connectivity.
- Added Xray TUN DNS configuration and validation for custom DNS IP addresses.
- The legacy privileged Linux helper is disabled. Linux TUN requires launching with appropriate privileges. A secure authorization service is needed to restore automatic elevation.
- Configuration writes use a temporary file and atomic rename, with owner-only permissions on Unix.

## Verification

Windows Rust release build and unit tests were run. GPU tests remain ignored. Engine validation tests may skip when the engine binary is absent. Real TUN, remote connectivity, system DNS behavior and Linux permissions still require testing with the intended engine versions before publishing.
