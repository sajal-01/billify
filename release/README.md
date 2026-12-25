# Windows and Android release workflow

Run locally in PowerShell from a clean `main` checkout. The workflow uses the existing Windows and Android SDKs and your local signing keys. It does not push or publish anything.

| Type     | Builds                                                                                    | Notes file                          | Git tag        |
| -------- | ----------------------------------------------------------------------------------------- | ----------------------------------- | -------------- |
| `stable` | Signed Windows x64 NSIS installer and Android ARM64 APK, production update manifest       | `release/stable/vX.Y.Z [stable].md` | `vX.Y.Z`       |
| `patch`  | Same signed full installers, with the production `bugfix` update flag; not a binary delta | `release/patch/vX.Y.Z [patch].md`   | `vX.Y.Z`       |
| `debug`  | Windows debug installer and Android debug APK for testers; no updater manifest            | `release/debug/vX.Y.Z [debug].md`   | `vX.Y.Z-debug` |

1. Prepare an unused version newer than the current app version and all local release tags:
   ```powershell
   npm run release:workflow -- -Type stable -Version 0.1.4 -Prepare
   ```
   The workflow generates the notes template and syncs the npm, Tauri and Cargo versions and lockfiles. It assigns the next Android `versionCode` from the highest value in the checkout and local release tags. Use one canonical `main` checkout for release preparation; the workflow rejects missing or mismatched tags from the configured GitHub release repo. Do not run simultaneous release preparations on different clones. Retrying a build of the same commit keeps its already-allocated number.
2. Replace the `TODO` in the generated Markdown with release notes. Review and commit the notes and version files before the build; the workflow never commits on your behalf.
3. For `stable` and `patch`, load your usual Tauri and Android signing configuration in the same PowerShell session. Android signing is required, not optional. Debug builds use a separate application identifier and are not for production distribution.
4. Check the plan, then build:
   ```powershell
   npm run release:workflow -- -Type stable -Version 0.1.4 -DryRun
   npm run release:workflow -- -Type stable -Version 0.1.4
   ```
   Stable and patch run `test:release`; debug runs `test:patch`. A passing test run creates a local annotated tag before packaging. If packaging fails, retry on the same commit. The workflow refuses to move an existing tag. Use a new version after a tag is published.
5. Follow the printed paths and upload instructions. Smoke-test both installers. After publishing stable or patch, check that `/releases/latest/download/latest.json` points to the intended release. Publish debug packages as a pre-release and never set them as latest.

The older `npm run release:stage` entry point remains available for a manually prepared and tagged release.


######  [windows host] build files : ".\src-tauri\target\x86_64-pc-windows-msvc\release\bundle\release-staging"