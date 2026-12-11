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

### Android release key (one-time)

The APK is a release build signed with your own key. Android only installs an update signed
with the same key as the installed app, so create it once, keep it outside the repo and back it up:

```powershell
keytool -genkeypair -v -keystore $env:USERPROFILE\.android\dnevnikd-release.jks -keyalg RSA -keysize 2048 -validity 10000 -alias dnevnikd
```

Then create `app\src-tauri\gen\android\keystore.properties` (gitignored):

```properties
storeFile=C:\\Users\\<you>\\.android\\dnevnikd-release.jks
storePassword=…
keyAlias=dnevnikd
keyPassword=…
```

(or set `DNEVNIKD_KEYSTORE`, `DNEVNIKD_KEYSTORE_PASSWORD`, `DNEVNIKD_KEY_ALIAS`, `DNEVNIKD_KEY_PASSWORD`).
Phones that have an older debug-signed build must uninstall it once before installing the release build.
