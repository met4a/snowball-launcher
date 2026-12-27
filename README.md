<div align="center">

<img src=".github/media/RepoBanner.png" alt="Repository Banner" />

# Snowball Client

An open source Minecraft launcher, written in Rust.

</div>

### Requirements

The project targets **Rust 1.97** or later. You can install Rust via [rustup](https://rustup.rs/).


### Building & Running

```sh
# Run the app
cargo run -p oneclient_app

# Build a release binary
cargo build -p oneclient_app --release
```


### Packaging / Releasing

Installers are produced with [**cargo-packager**](https://github.com/crabnebula-dev/cargo-packager)
(the standalone bundler spun out of the Tauri bundler). Config lives in
[`packages/oneclient_app/Cargo.toml`](./packages/oneclient_app/Cargo.toml) under
`[package.metadata.packager]`.

```sh
cargo install cargo-packager --locked

# Build the binary, then bundle it for the current OS:
cargo build --release -p oneclient_app
cargo packager --release -p oneclient_app --formats <targets>
#   Windows: nsis      macOS: app,dmg      Linux: deb,appimage
```


### Versioning

The workspace shares a single version, defined in the root [`Cargo.toml`](./Cargo.toml) under `[workspace.package]`.

A Windows release is made with [`tools/release.py`](./tools/release.py). It takes the notes from the top of
[`CHANGELOG.md`](./CHANGELOG.md) and puts the signed installer, `latest.json` for the updater and `changelog.json`
for the launcher's changelog page into `dist/`.


## License

GPL-3.0-only, see [LICENSE](./LICENSE). Copyright notices are in [ATTRIBUTION.md](./ATTRIBUTION.md).

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
