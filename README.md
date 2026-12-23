# Crypt

A fast, private, standalone desktop and browser email client written in [Blood](https://github.com/anomalyco/blood) — zero built-in AI, deterministic local storage, and ready for OpenCode and MCP.

## Layout
- `client/` — Native desktop app (Metal on macOS, wgpu-native/Vulkan on Linux, D3D12 on Windows), `inboxctl` CLI, MCP server, and pluggable UI layouts (`Crypt`, `Classic`, `Wide`).
- `libs/` — Local mail store and lossless `0.1.0` migration (`post`), embedded HTTP/WS server (`depot`), sync/transport (`provider`, `relay`), MIME/HTML (`letter`, `paper`, `page`, `scribe`).
- `web/` — Lightweight zero-framework TypeScript + Vite browser web UI bundled into `Contents/Resources/web` (macOS), `/usr/share/crypt/web` (Linux), and `web/` (Windows).
- `site/` — Static marketing site for [anoma.ly/crypt](https://anoma.ly/crypt).

## Building (macOS arm64)
```sh
bash scripts/install-toolchain.sh
(cd web && bun install --frozen-lockfile && bun run build)
./scripts/b --all-errors check
./scripts/test
./scripts/build --release
./scripts/bundle-mac
```

Run `./out/Crypt.app/Contents/MacOS/inbox --demo` to open a sandboxed sample mailbox, or `--demo --serve` to serve the browser web UI on `127.0.0.1`.