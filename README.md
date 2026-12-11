# dnevnikd

Personal, unofficial client for the Edukom e-diary (ucenik.edukom.org).

| folder | what |
|---|---|
| [`app/`](app) | the app: Leptos UI + Tauri 2 shell, Rust backend. Windows and Android. |

The download website lives in its own repo, [dnevnikd-web](https://github.com/Nikolaaa24/dnevnikd-web).

## Releases and updates

`app\release.ps1 -Version x.y.z -Notes "…" -Publish` builds the Windows installer and the
Android APK, signs both with the updater key and publishes GitHub release `vx.y.z` with a
`latest.json`. Installed apps check `releases/latest/download/latest.json`, verify the
signature and offer the update (Postavke → Ažuriranja).

The same build runs on GitHub Actions without a local toolchain: bump the version in
`app/src-tauri/Cargo.toml`, push, then Actions → release → Run workflow (tick "publish").
It needs the secrets listed at the top of `.github/workflows/release.yml`.
