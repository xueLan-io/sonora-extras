# QQKWK backend for Sonora

Upstream: https://github.com/Acooldog/QQKWKG-TriMusicDecrypt
Author license note: https://gitee.com/daoges_x/QQKWKG-TriMusicDecrypt#许可证

Imported from the upstream QQKWK 1.4.3 source on 2026-10-17.
`vendor/UPSTREAM-SHA256.json` records the imported file hashes. Upstream code
retains its GPLv3 license, README and third-party notices in `vendor/`.
Only the platform backends and required data are used. No Qt UI, FFmpeg binary,
transcoding, automatic key downloads or upstream application configuration is used.

Before public release, the upstream author's local default paths were removed
and one optional runtime report was excluded. See `MODIFICATIONS.md` for the
exact list; decryption algorithms and the JSON protocol are unchanged.

`bridge.py` is the Sonora integration: JSON file protocol, source staging,
content-addressed output, non-overwriting publication and local sidecar copies.
The backend is distributed with corresponding source under GPLv3; see
`vendor/LICENSE`. Sonora launches this separate executable using argument lists.
The desktop GUI is rendered by Sonora's existing Tauri frontend.

Upstream local changes: `transcoder.fast_detect_container` reads only the first
64 bytes instead of loading the whole audio file. All other imported source is
unchanged except the NCM adapter disables online artwork fetching, so metadata
URLs cannot trigger network requests. Runtime-specific QQ/Kuwo support remains
dependent on client versions. Python 3.13 uses the standard-imghdr compatibility
package required by ncmdump-py.

Build: run `.\build.ps1` in this directory, or `npm run decrypt:build` in the
main Sonora repository. This creates an isolated build environment and an onedir
executable with its Python runtime. End users do not install Python.
When redistributing, include this folder's source, the native backend source,
requirements, and license notices alongside the backend binary.
