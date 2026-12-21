# Releasing SysDash

Release runbook for **SysDash** (`sys-dashboard`) across GitHub and the Arch User Repository (AUR).

## Repositories

| Target | URL | Branch | Tracked files |
| --- | --- | --- | --- |
| Upstream source | `https://github.com/Alejopek/Sys-Dashboard-` | `main` | Source, `Cargo.toml`/`Cargo.lock`, `assets/`, `sys-dashboard.desktop`, mirrored `PKGBUILD`, `docs/` |
| AUR (push) | `ssh://aur@aur.archlinux.org/sys-dashboard.git` | `master` | `PKGBUILD` and `.SRCINFO` only |
| AUR (read-only) | `https://aur.archlinux.org/sys-dashboard.git` | `master` | Same as above |

Never commit tarballs, `*.pkg.tar.zst`, `src/`, or `pkg/` to the AUR repository.

Tags `v1.0.0`–`v1.0.4` belong to the legacy Electron implementation. Native Rust releases pin the AUR `PKGBUILD` to an immutable source commit SHA (`_commit`) and its verified SHA-256 checksum—not a Git tag.

## Prerequisites

- **Build & verification**: Rust/Cargo (edition 2024), `git`, `ssh`, `desktop-file-utils` (`desktop-file-validate`)
- **AUR packaging**: `pacman` (`makepkg`), `pacman-contrib` (`updpkgsums`), `namcap`
- **Optional**: `devtools` (`pkgctl build` for clean chroot builds), `github-cli` (`gh`) for HTTPS GitHub credentials

Check authentication without exposing tokens:

```sh
ssh -T -o BatchMode=yes aur@aur.archlinux.org
ssh -T -o BatchMode=yes git@github.com
gh auth status   # optional, when origin uses HTTPS via gh credential helper
```

> Non-interactive SSH to AUR and GitHub prints a greeting and exits with status `1`; that confirms authentication succeeded.

## Versioning Policy

- **New release**: bump `version` in `Cargo.toml`, update `Cargo.lock`, set `pkgver=X.Y.Z`, reset `pkgrel=1`, and update `_commit` and `sha256sums`.
- **Packaging-only change** (same `_commit`): keep `pkgver` and `_commit` unchanged, increment `pkgrel`.
- Never change the source behind a published `pkgver-pkgrel`.

## Release Procedure

### 1. Bump version and verify upstream

Update `version` in `Cargo.toml` to `X.Y.Z`, then sync `Cargo.lock` and run checks:

```sh
cargo fmt --check
cargo clippy --locked --all-targets
cargo test --locked
desktop-file-validate sys-dashboard.desktop
```

Confirm before committing:

- `Cargo.toml` and `Cargo.lock` match `X.Y.Z`.
- Only intended source/asset/doc changes are staged (`git status -sb`).
- Do **not** include `PKGBUILD` edits in the release source commit; mirror `PKGBUILD` separately in step 4.
- `assets/hicolor/` contains the full icon set matching `Icon=sys-dashboard`.

### 2. Commit and push source to GitHub `main`

```sh
git commit -m "chore(release): prepare vX.Y.Z"
git push origin main
git rev-parse HEAD
```

Record the full 40-character SHA printed by `git rev-parse HEAD` as `_commit`.

Verify it is reachable on GitHub before fetching the archive:

```sh
git ls-remote https://github.com/Alejopek/Sys-Dashboard-.git refs/heads/main
```

### 3. Update, verify, and push the AUR package

In a dedicated AUR clone:

```sh
cd /path/to/aur/sys-dashboard
git pull --ff-only origin master
```

Update `PKGBUILD`:

- Set `pkgver=X.Y.Z` and `pkgrel=1`.
- Set `_commit=<40-char-sha>` (with `_srcname="Sys-Dashboard--${_commit}"`).
- Keep `source=("${pkgname}-${pkgver}.tar.gz::${url}/archive/${_commit}.tar.gz")`.
- Preserve `options=('!lto')` and `cargo build --release --locked`.
- Ensure `package()` installs the binary, `sys-dashboard.desktop`, `assets/hicolor`, and `LICENSE` (once a root `LICENSE` file exists upstream).

Download the immutable commit archive from GitHub, update `sha256sums`, and regenerate `.SRCINFO`:

```sh
updpkgsums
makepkg --printsrcinfo > .SRCINFO
```

Build, lint, and inspect the archive:

```sh
makepkg -sCf
namcap PKGBUILD
namcap "sys-dashboard-${pkgver}-${pkgrel}-$(uname -m).pkg.tar.zst"
pacman -Qlp "sys-dashboard-${pkgver}-${pkgrel}-$(uname -m).pkg.tar.zst"
```

Confirm the archive contains:

- `/usr/bin/sys-dashboard`
- `/usr/share/applications/sys-dashboard.desktop`
- `/usr/share/icons/hicolor/*/apps/sys-dashboard.*`
- `/usr/share/licenses/sys-dashboard/LICENSE` (when `LICENSE` is present in `_commit`)

Optionally run `pkgctl build` for a clean chroot build.

Stage and push only `PKGBUILD` and `.SRCINFO`:

```sh
git status -sb
git diff PKGBUILD .SRCINFO
git add PKGBUILD .SRCINFO
git commit -m "Update to ${pkgver}-${pkgrel}"
git push origin master
```

### 4. Mirror `PKGBUILD` to GitHub in a separate commit

Copy the exact published AUR `PKGBUILD` into the upstream repository root and commit it separately from the source release:

```sh
cp /path/to/aur/sys-dashboard/PKGBUILD ./PKGBUILD
git diff PKGBUILD
git add PKGBUILD
git commit -m "chore(aur): mirror PKGBUILD for X.Y.Z-1"
git push origin main
```

### 5. Post-release verification

Confirm the AUR remote updated:

```sh
git ls-remote https://aur.archlinux.org/sys-dashboard.git HEAD
```

Install and smoke-test the built package:

```sh
sudo pacman -U "sys-dashboard-${pkgver}-${pkgrel}-$(uname -m).pkg.tar.zst"
pacman -Q sys-dashboard
/usr/bin/sys-dashboard
SYSDASH_OPENGL=1 /usr/bin/sys-dashboard
```

Verify desktop launcher integration and icon resolution.

## Packaging Notes

- **Archive directory**: GitHub commit archives extract to `Sys-Dashboard--${_commit}/` (note the double hyphen from the trailing `-` in the repository name).
- **LTO**: `options=('!lto')` is intentional for the Rust + bundled SQLite build.
- **`namcap` runtime warnings**: `gcc-libs`, `libglvnd`, `libx11`, `libxcb`, `libxkbcommon`, and `wayland` are loaded via `dlopen` by `eframe`/`winit`/`glutin`/`wgpu`/`ash`, so `namcap` may flag them as unused; keep them in `depends`.
- **License**: `Cargo.toml` and `PKGBUILD` declare `ISC`. Arch packaging expects a root `LICENSE` file installed at `/usr/share/licenses/$pkgname/LICENSE`.
- **Optional runtime tools**: `iproute2` (`ip`) and `iputils` (`ping`) power network probes; `pipewire` (`pw-play`) or `libpulse` (`paplay`) power audio feedback; `vulkan-icd-loader` enables the default Vulkan backend (OpenGL fallback works without it).
- **User-local override**: `./install-local.sh` writes `~/.local/lib/sys-dashboard/sys-dashboard` and `~/.local/share/applications/sys-dashboard.desktop`, which shadow `/usr`. Invoke `/usr/bin/sys-dashboard` explicitly (or remove the override) when verifying the AUR package.

## Hotfixes & Rollback

- AUR rejects force pushes; never rewrite `master` history.
- **Packaging fix**: edit `PKGBUILD`, increment `pkgrel`, rerun `makepkg --printsrcinfo > .SRCINFO`, rebuild/lint, push to AUR `master`, then mirror `PKGBUILD` on GitHub `main` in a separate commit.
- **Source fix**: push a new commit on `main`, bump `Cargo.toml`/`Cargo.lock` to the next patch version, reset `pkgrel=1`, repin `_commit`, rerun `updpkgsums`, and follow the normal procedure.

## Checklist

- [ ] `Cargo.toml` and `Cargo.lock` updated to `X.Y.Z`
- [ ] `cargo fmt --check`, `cargo clippy --locked --all-targets`, `cargo test --locked`, and `desktop-file-validate sys-dashboard.desktop` pass
- [ ] Source commit (without `PKGBUILD` edits) pushed to GitHub `main`; full `_commit` SHA recorded
- [ ] AUR `PKGBUILD` updated (`pkgver`, `pkgrel`, `_commit`, `source`, `package()`, `options=('!lto')`)
- [ ] `updpkgsums` and `makepkg --printsrcinfo > .SRCINFO` run against the pushed `_commit`
- [ ] Clean build (`makepkg -sCf` or `pkgctl build`), `namcap`, and `pacman -Qlp` verified
- [ ] Only `PKGBUILD` and `.SRCINFO` committed and pushed to AUR `master`
- [ ] Updated `PKGBUILD` mirrored to GitHub `main` in a separate commit
- [ ] Package installed and smoke-tested with Vulkan and `SYSDASH_OPENGL=1` (accounting for `~/.local` override)
