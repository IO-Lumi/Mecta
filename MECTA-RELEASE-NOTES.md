# Mecta — notes for release

- Added Authors in Settings, linking to the IO-Lumi/Mecta repository by copy.
- Installation ID is generated from OS randomness, persisted as `hwid`, and sent as `x-hwid` over HTTPS subscription requests. Existing valid IDs are retained. This ID does not contain hardware serial numbers.
- New installations default to local proxy mode. Configure the client using the displayed loopback port. System proxy settings are not automatically changed.
- DNS resolution runs outside the UI thread. The engine status indicates that the process is running, and does not verify end-to-end connectivity.
- Added Xray TUN DNS configuration and validation for custom DNS IP addresses.
- Linux TUN and Mixed now request authorization through systemd and Polkit. Only the transient session gets CAP_NET_ADMIN. The legacy root helper remains disabled. The local proxy and latency tests need no elevation.
- Check one server, one subscription or the entire profile using two HTTP GET requests per node via an isolated proxy. The second request is timed. Refresh individual subscriptions or the full profile while keeping the last usable list on errors.
- Search and sort the virtualized server list. Personalize compact spacing, navigation, palette and materials in Settings. Tab switches, settings sections, selections, buttons and toasts animate on springs. Switching between the dock and the left or right sidebar animates the sidebar, top bar, dock bar, page bounds and toasts together; Settings → Effects → Motion adjusts animation speed and spring bounce or turns spring animations off.
- Added per-application split tunneling in Pro → Connection. Bypass sends listed applications directly and Only sends just those applications through the VPN. Rules are generated for Xray and sing-box in Mixed, TUN and Proxy modes, on Windows and Linux.
- Removed the “No subscription / No server selected” placeholders from the current-server card, sidebar status and subscription tiles. They now fall back to the active subscription or profile name, or the app name.
- Added a system tray on Linux and Windows. Closing the window hides it to the tray; left click toggles the window. The tray menu opens Mecta, connects or disconnects, selects a server or country grouped by subscription, switches mode, engine or DNS, toggles split tunneling, refreshes subscriptions and quits. Menu labels, checkmarks and tooltips follow the interface language, current server and engine state. Set `MECTA_NO_TRAY=1` to disable the tray.
- Configuration writes use a temporary file and atomic rename, with owner-only permissions on Unix.
- The subscription editor accepts Mecta and Incy `crypt1` links (`mecta://crypt1/...` and `incy://crypt1/...`), previews decoded destinations, and copies either scheme. The link envelope is compatible with `@incy/link-encoder` 1.3.0 and is not a secrecy mechanism.

## Verification

See [the Linux test report](OVERHAUL.md). Real TUN routing, privileged authorization, external endpoints and the updated Windows build still need validation before distribution.
