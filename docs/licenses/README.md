# Third-party notices for ProjectFCG 0.16

## Microsoft Project reader

ProjectFCG links the unmodified [mpp-reader 0.1.0](https://crates.io/crates/mpp-reader/0.1.0) by XB Software (Copyright © XB Software). The reader is licensed under the [GNU Lesser General Public License, version 3 or later](LGPL-3.0-only.txt). See also the [GNU General Public License, version 3](GPL-3.0-only.txt).

The exact [library source archive](mpp-reader-0.1.0.tar.gz) is included here. The application's MIT license allows modification and rebuilding, including debugging changes to this library. To link a modified reader, unpack the archive, edit the library and add the following to the end of the application's Cargo.toml, adjusting the path to the extracted directory.

```toml
[patch.crates-io]
mpp-reader = { path = "docs/licenses/mpp-reader-0.1.0" }
```

Rebuild with `cargo build --release` without `--locked` so Cargo can record the replacement. For the offline web app, follow the [web build instructions](../../web/README.md) with that same change. The [release workflow](../../.github/workflows/release.yml) includes the packaging commands.

## PDF fallback glyphs

[unifont-rs](https://crates.io/crates/unifont/1.1.0) is distributed under the [MIT license](unifont-rs.txt). The font data is GNU Unifont 15.1.05. See [GNU Unifont](https://unifoundry.com/unifont/) for font sources and licensing.
