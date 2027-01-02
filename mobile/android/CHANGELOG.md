# Fushiguro megumi · Android fixes

- Desktop welcome lettering, language control and eight color schemes are available on first launch and from About.
- The Home avatar opens a profile sheet. Each profile keeps its own subscriptions and connection preferences. Switching waits for disconnection. Existing subscriptions remain together in the initial profile.
- See [Android Studio](STUDIO.md) for the separate x86_64 emulator run configuration.

- Three destinations remain in the dock. Home has one power control, a server selector with Ping and a flat list of subscriptions. Profile management is under the server menu.
- Import, provider confirmation, settings input and confirmations now use a custom sheet. Rust Glass renders the sheet and its buttons behind native text editing. Clipboard access requires a tap.
- Disconnect and cancel close the native core and TUN directly instead of waiting behind connection/DNS jobs. Closing is idempotent.
- Country prefixes use the shared desktop flag painter with a visibility switch.
- Ping is available before connecting and from each server row. Ping all runs up to two checks at once and can be stopped. The connected route uses its local HTTP listener. Other routes use temporary loopback-only Xray processes. Results measure the second HTTPS request to www.gstatic.com/generate_204 with keep-alive requested, using HEAD and falling back to GET on 405 or 501.
- TUN-only mode also opens loopback SOCKS and HTTP listeners for the measurement. They are bound to 127.0.0.1 and use the configured local port.

- Android VIEW intents and manual paste now use the existing desktop crypt1 decoder for Mecta and Incy links. A provider confirmation precedes fetching the subscription.
- Resolve the proxy server through Android before establishing the VPN, retaining the original TLS/Reality server name. Keep TUN routes and lifetime under VpnService.
- Native core failures use fixed diagnostic messages. Raw core output is no longer written to vpn.log.
- The Android resolver now handles current flat Xray endpoint settings as well as older nested configurations.

Install Mecta-Android-arm64.apk over the existing installation signed with the same certificate to retain app data. Keep the existing signing key for future releases.
