# sloppy-diff

## Packaging

- `scripts/bundle-mac.sh` builds the release binary and stages a signed `target/release/bundle/sloppy-diff.app` (nothing installed).
- `scripts/bundle-mac.sh --install [-- APP ARGS]` installs to `~/Applications` and relaunches (vendored Rune `scripts/mac-app`, see `scripts/mac-app.md`).
- Signing uses `MAC_APP_SIGN` (identity) or falls back to ad hoc; the Info.plist version is the workspace version.
- The icon is `packaging/icon.icns`; in a bundle `resources_dir()` is `Contents/Resources`.
- `scripts/mac_app_install.py --out DIR` is the only local change to the vendored installer (stage only).
