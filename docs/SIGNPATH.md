# Windows code signing with SignPath Foundation

Windows **Smart App Control** blocks unsigned executables with:

> Smart App Control blocked an app that may be unsafe … because we could not verify its publisher
> to confirm it was safe to run.

Sol's Windows binaries (`Sol.exe` and `Sol-<version>-Windows-x64-Setup.exe`) were unsigned through
**v0.4.1**, so Smart App Control blocks them. The fix is Authenticode signing with a trusted
certificate; this repository is wired for the free **SignPath Foundation** OSS code-signing
program. Signing stays inactive until the repository variables and secret below are configured
after SignPath approves the project.

## 1. Apply to SignPath Foundation

Apply at **https://signpath.org/apply** as the project maintainer. Copy-paste details:

- **Project name:** Sol
- **Repository:** https://github.com/AntlersLabs/sol
- **License:** MIT (OSI-approved, no dual licensing; all components are open source)
- **Download / release page:** https://github.com/AntlersLabs/sol/releases
- **Description:** Sol is a local-first notes, to-dos, alarms and release-notes desktop app built
  in Rust with Rune. It ships Windows and Linux builds from GitHub Actions.
- **Maintainer:** Fahad Bhuiyan (@eXeis-ixt), AntlersLabs
- **Build system:** GitHub Actions on GitHub-hosted runners
  (`.github/workflows/release.yml`, triggered by `v*` tags; `windows-latest` builds Windows).
- **Artifacts built by CI:**
  - `Sol-<version>-Windows-x64.exe` — portable app
  - `Sol-<version>-Windows-x64.zip` — portable app + README/LICENSE/icons
  - `Sol-<version>-Windows-x64-Setup.exe` — Inno Setup installer
  - `Sol-<version>-x86_64.AppImage` and `Sol-<version>-x86_64-linux` — Linux (not signed)
- **What to sign:** `Sol.exe`, Inno Setup's generated uninstaller/engine, and the Inno Setup
  installer, using Authenticode with a timestamp.
- **Test signing:** optional `test-signing` policy would be useful for dry runs; production uses
  `release-signing`.

## 2. Configure the SignPath project after approval

1. Add the predefined **GitHub.com** trusted build system to the SignPath organization and link it
   to the Sol project. Enable **origin verification** on the `release-signing` signing policy
   (required for open-source signing). Install the **SignPath GitHub App** on
   `AntlersLabs/sol` so SignPath can evaluate the repository.
2. Project slug: `sol` (or any slug — put the same value in the GitHub variable below).
3. Signing policy slug: `release-signing` (or your chosen policy; A release request may wait for
   manual approval in SignPath — the workflow waits up to 2 hours per request).
4. Add two **artifact configurations** with these slugs and paste the XML from this repository:
   - `sol-binaries` ← `signpath/sol-binaries.xml` — signs `Sol.exe` and `Uninstaller.exe`
     (Inno Setup's engine) in the first request.
   - `sol-setup` ← `signpath/sol-setup.xml` — signs `Setup.exe` in the second request.
   Keep the copies in SignPath and in `signpath/` in sync.
5. Create a CI user with **submitter** permission on the signing policy and create an API token
   for it.

## 3. Configure the GitHub repository

In **Settings → Secrets and variables → Actions** for `AntlersLabs/sol`:

| Type | Name | Value |
| --- | --- | --- |
| Variable | `SIGNPATH_ORGANIZATION_ID` | SignPath organization ID (this variable also enables signing) |
| Variable | `SIGNPATH_PROJECT_SLUG` | `sol` (or the project slug in SignPath) |
| Variable | `SIGNPATH_SIGNING_POLICY_SLUG` | `release-signing` |
| Variable (optional) | `SIGNPATH_ARTIFACT_CONFIGURATION_SLUG_BINARIES` | overrides `sol-binaries` |
| Variable (optional) | `SIGNPATH_ARTIFACT_CONFIGURATION_SLUG_SETUP` | overrides `sol-setup` |
| Secret | `SIGNPATH_API_TOKEN` | API token of the SignPath CI user |

With **no** `SIGNPATH_ORGANIZATION_ID` variable, the release workflow keeps building unsigned
artifacts exactly as before. Once it is set, the signed path is mandatory: if the token is
missing or SignPath fails or returns unsigned files, the Windows job fails and the release is not
published unsigned. CI (push/PR) still builds unsigned artifacts; only `release.yml` signs.

## 4. How the signed release flow works

`.github/workflows/release.yml` (Windows job, gated by `vars.SIGNPATH_ORGANIZATION_ID != ''`):

1. **Prepare** (`scripts/windows-installer.ps1 -Mode prepare-signing`) compiles `installer/sol.iss`
   once with `/DUninstallerDir=...`. Inno Setup switches to `SignedUninstaller=yes`, writes its
   unsigned engine/uninstaller `uninst-<inno>-<hash>.e32/.e64` to `signpath/uninstaller`, and stops
   asking for a signature. The engine is copied as `signpath/request/Uninstaller.exe` and
   `target/release/sol.exe` as `signpath/request/Sol.exe`.
2. **Request 1** (`.github/actions/signpath` → `signpath/github-action-submit-signing-request@v3`)
   uploads `signpath/request` as a temporary GitHub Actions artifact, SignPath verifies the run's
   origin with GitHub, signs both files with the SignPath Foundation certificate, and the workflow
   downloads them to `signpath/signed-binaries`.
3. **Finish** (`-Mode finish-signing`) checks both signatures with `Get-AuthenticodeSignature`
   (`Status = Valid`), installs the signed `Sol.exe` as `target/release/sol.exe` and overwrites the
   engine file with the signed one, then compiles `installer/sol.iss` a second time with the same
   Inno Setup version. Inno embeds the signed engine signature, so the installer's temporary
   self-copy at launch and the installed `unins000.exe` are signed too (signing only the outer
   `Setup.exe` is **not** enough for Smart App Control). The unsigned setup is staged as
   `signpath/setup-request/Setup.exe`.
4. **Request 2** signs the installer itself → `signpath/signed-setup/Setup.exe`.
5. **Install setup** (`-Mode install-setup`) verifies the installer signature and copies it to
   `dist/Sol-<version>-Windows-x64-Setup.exe`, then the existing Package step puts the signed
   `Sol.exe` into `dist/Sol-<version>-Windows-x64.exe` and the zip. A final check verifies both
   `dist` executables, the zip's `Sol.exe` signature, and that the zip's exe equals the portable exe.

Artifacts uploaded by SignPath requests use `retention-days: 1` and have unique names per run
attempt; the release only publishes the signed outputs from `dist/`.

### Files

- `.github/workflows/release.yml` — signed Windows job path (`actions: read` permission added for
  the SignPath action).
- `.github/actions/signpath/action.yml` — upload → submit → wait → download composite action.
- `scripts/windows-installer.ps1` — `unsigned`, `prepare-signing`, `finish-signing`,
  `install-setup` modes.
- `installer/sol.iss` — `#ifdef UninstallerDir` switches on `SignedUninstaller=yes` /
  `SignedUninstallerDir`; without it the script is unchanged.
- `signpath/sol-binaries.xml`, `signpath/sol-setup.xml` — SignPath artifact configurations.

## 5. Verifying a downloaded release on Windows

```powershell
Get-AuthenticodeSignature .\Sol-0.5.0-Windows-x64-Setup.exe | Format-List Status, StatusMessage, SignerCertificate
Get-AuthenticodeSignature .\Sol-0.5.0-Windows-x64.exe       | Format-List Status, StatusMessage, SignerCertificate
```

Expected: `Status : Valid`, signer `SignPath Foundation` (the signer shown is the certificate
subject). In the workflow the same check throws if `Status` is not `Valid`.

- **v0.4.1 and earlier** are unsigned; Smart App Control will keep blocking them. Install a signed
  release once it is published (you may need to wait while the release workflow's SignPath requests
  are approved).
- **Smart App Control** accepts validly signed apps; SmartScreen may still show a first-download
  reputation warning for a new publisher until enough downloads build reputation — that warning has
  a "Run anyway" option, unlike Smart App Control. Keep the exact signed bytes on the GitHub release
  rather than re-signing downloads, so reputation carries across versions.
- **Turning Smart App Control off** (Windows Security → App & browser control → Smart App Control)
  allows unsigned apps but cannot be undone without resetting or reinstalling Windows; signing is the
  supported fix.
- If a release is tagged while SignPath requests need manual approval, a maintainer must approve each
  request in SignPath while the workflow is waiting (two requests sequentially, 2-hour wait each).
