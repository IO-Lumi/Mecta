# Mecta

![Mecta](banner.png)

Mecta is a native Rust desktop client for managing subscriptions, profiles and local sing-box or Xray sessions. It renders with Rust Glass and wgpu. The interface is available in Russian and English.

## Mecta 1.2.1 · Fushiguro megumi

Glass text now extends to buttons, navigation, lists, wrapped labels and editable text. A narrow edge reflection follows the letter contours. Move the pointer across a label to catch a brief shifting highlight. Reduced Motion keeps the reflection still. Turn off **Settings → Interface → Glass text** to restore solid text everywhere.

New letters spring into place as you type. The cursor moves immediately. Multi-character pastes and input method composition stay still. Reduced Motion also disables the typing animation.

**Settings → Interface → Advanced → Developer mode → Multithreading · Beta** prepares a search and alphabetical sort index in a background thread for lists of 256 or more servers. It is off by default and lasts for the current developer session. Search remains available while the index builds.

## Mecta 1.2.0 · Infinity

- **Home and navigation.** The connection control, active server and searchable subscription list share one workspace. Hold a tab and drag across the dock or either sidebar to move the glass selection. The narrow sidebar keeps a square selection. Choose labels, text or icons under **Settings → Interface**.
- **Glass and typography.** Refraction follows the edges of controls and the strokes of display text. **Settings → Interface → Glass text** switches the effect on or off instantly. Small text stays solid. Higher contrast, reduced transparency and power saving also use solid lettering.
- **Motion and startup.** Spring transitions keep their velocity when redirected. Choose one of three launch animations, skip with Esc or disable them. The updated first launch lets you preview colors and set up a profile.
- **Backgrounds.** Browse 30 live wallpapers across six collections. Adjust color, motion and detail or keep a personal image.
- **About and diagnostics.** The new About page pairs the Mecta mark with interactive ASCII art. An optional developer panel shows frame times, rendering resources and local runtime diagnostics. Its previews leave discovery progress unchanged.
- **Linux.** Improved Wayland and X11 library discovery on NixOS systems with both 32-bit and 64-bit libraries.

### Desktop installers

- Linux x86-64 — run `chmod +x Mecta-Setup-linux-x64.run` followed by `./Mecta-Setup-linux-x64.run` in a desktop session with Bash and YAD installed.
- Windows x64 — run `Mecta-Setup-x64.exe`. The NSIS wizard installs for the current user.

Both installers ship without profiles, subscriptions, installation IDs, personal images, discovery progress or proxy engines. A new user gets the first-launch setup. Updating an existing installation preserves that user's local configuration.

## Getting started

Build with a recent stable Rust toolchain supporting edition 2024. Windows builds support MSVC or MinGW-w64. The NSIS script expects the x86_64-pc-windows-gnu release executable. Linux needs a working desktop session and a compatible graphics driver.

```sh
cargo build --release --locked
cargo run --release --locked
```

The client can open without a core. Connecting and measuring latency require the selected core. Place trusted binaries in the application's configuration directory under `bin`, alongside the executable under `bin`, or on `PATH`. Explicit paths can be set with `MECTA_SINGBOX_BIN` and `MECTA_XRAY_BIN`. See [engine discovery](src/runtime.rs) for platform fallbacks. A Windows provisioning script is available at [scripts/get-engines.ps1](scripts/get-engines.ps1).

On first launch choose Simple or Pro and name your profile. Add a subscription or a share link. Click the current server card or press **Ctrl+F** to search and switch servers. Once a subscription exists, both layouts expose the connection mode. Pro also exposes the engine, DNS and port controls. The default local proxy does not change system routing.

On Linux and Windows Mecta adds a system tray icon. Closing the window hides it to the tray instead of exiting. A left click toggles the window. The tray menu opens Mecta, connects or disconnects, selects a server or country grouped by subscription, switches the mode, engine or DNS preset, toggles split tunneling, refreshes subscriptions and quits the application. Menu labels, checkmarks and the tooltip follow the interface language, current server and engine state. The Linux tray uses the pure-Rust StatusNotifierItem backend and needs a StatusNotifier host; no GTK or libappindicator libraries are required. Set `MECTA_NO_TRAY=1` to disable the tray and make closing the window exit.

**Pro → Connection → Split tunneling** can route selected applications around the VPN (Bypass) or send only those applications through it (Only). Add a process name or full path to the list; the rule is written as Xray `process` or sing-box `process_name` / `process_path` routing on Windows and Linux. In Mixed and TUN modes it applies to all traffic from the process; in Proxy-only mode it applies to applications that use Mecta’s local proxy. Split tunneling is disabled until at least one application is listed, and the tray toggle mirrors that state.

On Linux, TUN and Mixed use a transient systemd service. A graphical Polkit agent handles authorization according to local policy. The service runs under the caller’s user ID with only `CAP_NET_ADMIN`. The app does not collect a password. Use trusted binaries and a system with TUN support. There is no automatic privileged fallback on other Unix systems. See [the implementation report](OVERHAUL.md) for what was tested.

## Updating and testing servers

- **Refresh** reloads a subscription. **Refresh all** reloads each subscription in the active profile. A failed refresh keeps the last usable list.
- **Ping** on a row tests just that server. In a group header it tests the subscription. **Ping all** tests the full active profile, including rows hidden by search. **Stop tests** cancels the batch.
- Each check starts an isolated loopback HTTP proxy with the selected engine. It sends a warm-up GET and times a second GET through the same HTTP agent with Keep-Alive. The endpoint is `https://www.gstatic.com/generate_204`. Both replies must have status 204. The endpoint sees the proxy's egress IP. No subscription URL or installation ID is added to the requests.
- Results show the last measurement in milliseconds. They include the route to the test endpoint and can change with network conditions. They do not measure throughput. An incompatible protocol, missing engine, or unavailable endpoint can prevent a measurement.

## Subscription links

The add/edit sheet accepts ordinary subscription addresses and configuration text, and also the encrypted `crypt1` envelopes used for sharing a subscription: `mecta://crypt1/...` for Mecta and `incy://crypt1/...` for INCY. The destination URL and optional display name are decoded before saving, so the same subscription refreshes normally afterwards. For a valid HTTP(S) address or envelope, the sheet can also copy the destination as either a Mecta or an Incy link.

The envelope format is compatible with `@incy/link-encoder` 1.3.0. It uses AES-256-GCM with public key material shipped inside the clients, so it hides links from casual inspection and chat scanners rather than providing secrecy. The interoperability fixtures and MIT notice are in [assets/incy](assets/incy). Mecta links use `mecta://crypt1/` and share the same wire format.

## Appearance and layout

**Settings → Effects** includes four color schemes, compact spacing, graphics quality and expandable sections for motion, materials, layout and theme transfer. Tab switches, section changes, selections, buttons and toasts move on springs. Switching between the dock and the left or right sidebar animates the sidebar, top bar, dock bar, page bounds and toasts together through the same springs, so moving from the dock to either sidebar side, or from one side to the other, is continuous. **Motion** lets you tune animation speed and spring bounce or turn spring animations off for instant state changes. The compact layout is the default. The narrow sidebar option is under Interface. **Settings → Appearance** offers theme, accent, accessibility and navigation options. **Background** supports live scenes, images, solid colors and gradients. The server picker remembers provider order, alphabetical order or lowest measured delay first, within each subscription.

## Storage

`MECTA_CONFIG_DIR` overrides the settings directory. The defaults are `%APPDATA%\Mecta` on Windows, `~/Library/Application Support/Mecta` on macOS and `$XDG_CONFIG_HOME/mecta` or `~/.config/mecta` on Linux. Keep `config.json` and runtime files private. They can contain credentials. To share the visual style use **Settings → Effects → Copy**. The appearance code excludes profiles, subscription data and photo paths.

## Development

```sh
cargo fmt --check
cargo check --locked
cargo clippy --locked --all-targets
cargo test --locked
cargo test --release --locked -- --ignored --test-threads=1 --nocapture
```

The last command needs a Vulkan-capable renderer, loopback sockets and both cores. Run the tests sequentially because rendering fixtures share a test configuration override. Generated images are under `target/mecta-tests/shots`. The [implementation report](OVERHAUL.md) describes the measurements and limitations.

See [LICENSE](LICENSE) and [LICENSES](LICENSES) for licensing information.
