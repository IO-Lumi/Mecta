
# MECTA

<div align="center">

<img src="https://github.com/na-raika/Mecta/blob/main/banner.png" width="100%" alt="MECTA Banner">

### Your traffic. Your rules.

A modern VPN client. No drama, just connection.

</div>

---

## About

**MECTA** is a modern VPN client built around one simple idea: your connection should work the way you want it to.


With bullshit

## Features

| Feature | Description |
|:--|:--|
| **Traffic Replacement** | Take control of how your traffic is handled. |
| **Auto Select** | Automatically find a suitable server. |
| **Smart Routing** | Send traffic where it actually belongs. |
| **Server Selection** | Pick your own way out. |
| **Modern UI** | Clean, minimal and easy on the eyes. |


## Installation

Not ready yet. Good things take time.

## Development

MECTA is currently under active development.

Expect new features, occasional bugs and the occasional questionable decision. That's part of the process.

### Build from source (Windows x64)

Requirements: Rust (MSVC toolchain + Visual Studio C++ Build Tools) and the engine binaries.

```powershell
# 1. Engine binaries into %APPDATA%\Mecta\bin (sing-box + Xray)
powershell -ExecutionPolicy Bypass -File scripts\get-engines.ps1

# 2. Build and run
cargo run --release

# binary: target\release\mecta.exe
```

Settings and subscriptions live in `%APPDATA%\Mecta\config.json`. On Windows, TUN mode needs Mecta started as administrator; proxy and mixed modes work without elevation.

## Contributing

Got an idea? Found something broken?

Contributions, suggestions and pull requests are welcome.

## License

See [LICENSE](https://github.com/na-raika/Mecta/blob/main/LICENSE) for licensing information.

---

<div align="center">

### MECTA

**With bullshit. Less control.**

<sub>Made with questionable amounts of caffeine.</sub>

</div>
>>>>>>> 83e52c1 (Update Mecta)
