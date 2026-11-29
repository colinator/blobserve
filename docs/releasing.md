# Building and releasing Blobserve

The Python distribution packages the Rust executable using maturin's `bin` mode.
There is no Python extension or runtime dependency. `Cargo.toml` supplies the single
version; `pyproject.toml` supplies Python metadata. The executable embeds the maintained
skill and helpers and exports them through `blobserve skill export DIRECTORY`.

## Local verification

Use Rust 1.91.1 and Python 3.12 for the release toolchain. Install build tools into a
separate environment:

```sh
python3.12 -m venv /tmp/blobserve-build
/tmp/blobserve-build/bin/python -m pip install 'maturin==1.16.0' 'twine>=6,<8'
/tmp/blobserve-build/bin/maturin build --release --locked --out dist
/tmp/blobserve-build/bin/maturin sdist --out dist
/tmp/blobserve-build/bin/python -m twine check --strict dist/*
python3.12 scripts/check_wheel.py dist/*.whl
```

The wheel check creates a fresh environment, installs only the wheel offline, runs from
an unrelated directory without Rust/Cargo on PATH, and tests CLI discovery, skill export,
authenticated Unicode upload/download and shutdown. It refuses skill overwrites and
checks that informational commands do not create server state. It uses temporary
storage and loopback ports; it does not contact a registry.

Also rebuild the source archive to catch omitted source files:

```sh
/tmp/blobserve-build/bin/python -m pip wheel --no-deps --wheel-dir rebuilt dist/*.tar.gz
python3.12 scripts/check_wheel.py rebuilt/*.whl
```

Keep build outputs from separate runs in separate directories. The source inclusion list
in Cargo.toml deliberately excludes local notes, caches and generated output. Packaging
uses the working tree, so review exactly what is present before releasing.

## Build the four-platform release

The `release` GitHub workflow is manual (`workflow_dispatch`). Select `build`, its default,
to build and test artifacts without publishing. It produces:

- macOS ARM64 and Intel wheels, deployment target 11.0.
- Linux ARM64 and x86-64 manylinux_2_28 wheels, requiring glibc 2.28+.
- One source distribution, rebuilt and tested independently.

Every wheel is installed and exercised on a runner of its own architecture. Metadata,
versions and the complete platform set are checked before either publishing job can run.
Linux wheels are built in manylinux containers rather than tagged from the host's glibc.
The pure executable wheel uses `py3-none-PLATFORM`, not a CPython-specific ABI.

The matrix must pass remotely before claiming these platforms are verified. A local macOS
wheel test does not prove the Linux or Intel builds. This workflow does not create tags,
commits, GitHub releases or agent registrations. Existing source checks remain separate.

## Registry setup (owner)

1. Confirm the desired PyPI name `blobserve` is available or owned by you. If another name is
   necessary, update the Python project name, checks and installation examples before
   release; the Rust executable name need not change.
2. Create/log into PyPI and TestPyPI accounts and configure required account security.
   They are separate services with separate project/publisher configuration.
3. Create GitHub environments named `testpypi` and `pypi`. Configure required approval
   for production publication if available for your repository/account.
4. In each registry, add a GitHub Trusted Publisher (or pending publisher for a new
   project): your repository owner/name, workflow filename `release.yml`, and the exact
   environment `testpypi` or `pypi`. No PyPI API token belongs in GitHub secrets.

Reference: [PyPI's new-project Trusted Publishing setup](https://docs.pypi.org/trusted-publishers/creating-a-project-through-oidc/).

## TestPyPI, then PyPI

Run the manual workflow with destination `testpypi`. This explicitly publishes only
after the builds/tests pass. Test the published wheel in a fresh tool environment:

```sh
uv tool install --index-url https://test.pypi.org/simple/ 'blobserve==0.1.0'
blobserve --version
blobserve skill show
```

Use the intended version in place of `0.1.0`. Avoid adding PyPI as an extra index for
this dependency-free executable; the smoke test should fetch this exact project from
TestPyPI. Inspect and exercise that installed version before production publication.

For production, set the intended version in Cargo.toml, create/push the matching
`vVERSION` tag yourself, then dispatch `release` on that tag with destination `pypi`.
The validation job rejects production publication from a branch or mismatched tag.
Select the tag explicitly in GitHub's workflow UI. Uploaded versions cannot be replaced;
corrections require a new version. Review the exact artifact set before approving the
production environment. Neither preparing these files nor selecting `build` uploads
anything to a registry.

After production release, update the README's unpublished-installation notice and verify
`uv tool install 'blobserve==VERSION'` independently. Repeat the real transfer test with
the exported helpers; successful download of a wheel alone is not a server smoke test.
