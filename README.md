# SigmaOS-dpkg-statoverride

dpkg-statoverride-compatible binary control file generator

- **Category:** system
- **Engine:** component
- **Language:** rust
- **Provides:** dpkg-statoverride, sigmaos-dpkg-statoverride

Part of the SigmaOS multi-repository component ecosystem.

## Build & Test

```sh
cargo build
cargo test
```

## Contract

This component declares its interface in `COMPONENT.toml`:

- `provides` — capabilities other components may depend on
- `depends_on` — component names this component requires

## License

GPL-3.0-or-later — see [LICENSE](LICENSE).
