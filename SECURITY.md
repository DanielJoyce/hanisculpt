<!-- SPDX-License-Identifier: AGPL-3.0-only -->

# Security Policy

## Reporting a vulnerability

Please use GitHub's private reporting: the **Report a vulnerability** button
under the repository's
[Security tab](https://github.com/DanielJoyce/hanisculpt/security/advisories/new).
Do not open a public issue for anything security-sensitive.

HaniSculpt is a solo project. I read every report, and I aim to acknowledge
within a few days. If a report is valid, the fix lands on `main` and the
advisory is credited to you (unless you prefer otherwise).

## Supported versions

Two are supported, on Linux, Windows and macOS:

| Version | How a fix reaches it |
|---|---|
| **The newest release**, [on its own page](https://github.com/DanielJoyce/hanisculpt/releases/latest) | in the next release: one that is out is never changed, and every installed copy is offered the next |
| **The rolling [`beta`](https://github.com/DanielJoyce/hanisculpt/releases/tag/beta)** | at the next merge into `main` that changes code. Its Windows and macOS packages are made less often, and can be some builds behind. A copy is not offered it: download it again |

A fix lands on `main`. An older release gets none, and nor does an older build
of the beta: take the newest.
A build says its version and its build number in Help > About. The rolling beta
has the version of the release it is on the way to: the build number says which
build it is.

Neither is signed by Apple or Microsoft. That is a cost
decision rather than an oversight, and the release notes say what each
operating system will show you and what to do about it. Building `main` from
source remains supported and is the same code.

## Scope

In scope:

- the desktop application: `hani-app` (iced shell, input), `hani-gpu`
  (wgpu renderer), `hani-core` (engine, file formats), `hani-evdev` (Linux
  input, over libc)
- **parsing untrusted files**: `.hani` project containers, imported STL, OBJ
  and 3MF, OpenEXR maps, PNG and JPEG pictures, and brush and rack files. This is the largest attack surface here: a 3MF is a ZIP of
  XML, and a project file is raw binary that describes its own allocations.
  The readers are mutation-fuzzed and the growth paths are bounded, but a file
  that panics, hangs, exhausts memory or reads out of bounds is a valid report.
- the bug report and *Snip and report*, which send nothing themselves.
  Each opens GitHub's new-issue page for this repository in your browser
  with a title and a body in its address, and puts the rest on the
  clipboard (the bug report its whole body, shown first and passed through
  path redaction; Snip and report its picture). Nothing leaves the machine
  until you press GitHub's own button, and the issue it makes is public.
- **the update check on startup.** Two unauthenticated GETs to ordinary
  release-asset URLs on `github.com`, a signed manifest and its signature,
  which together say which release is the newest.

  **If one names a newer build and you accept it, the payload is downloaded,
  its SHA-256 checked against the signed manifest, and the application replaced
  with it**: the executable on Linux and Windows, the whole `.app` on macOS.
  Nothing is made executable before the digest matches. `HANI_NO_SELF_UPDATE=1`
  downloads and verifies without installing.

  It has **its own switch**, on the welcome screen and in the Help menu, and it
  is on by default. Two surfaces on purpose: the default is to check on every
  launch, so a control reachable only from a screen you can turn off would not
  be a control. Setting `HANI_UPDATE_EXPLANATION`, the packager kill switch,
  suppresses the check, and its text is shown where the switch would be.

  It is skipped entirely for a build made from a dirty tree, made outside a
  checkout, or carrying no build ordinal, so a development machine never makes
  the call.

  The requests are made by the system's own `curl` (`net.rs`), one hop at a
  time with redirects refused, so that the updater checks the host of every
  redirect itself; the trust store is the system's. What `curl` hands back is
  trusted no further than its signature and its digest. A fault in how the
  application calls `curl` or reads its reply is in scope; a fault in `curl`
  itself belongs to its own project.

  This replaced a single GET to `api.github.com` that asked which commit the
  published beta was built from. The API is rate limited to 60 requests an hour
  per address, which one makerspace behind one NAT is enough to exhaust for
  everyone in it, and failure was deliberately silent, so the symptom was an
  update check that simply stopped working with nothing said. Asset URLs have
  no such limit. See **Updates, signing and trust** below. Worth stating
  plainly either way, because it is a third
  party: GitHub learns that an address is running HaniSculpt, and the
  request names the application in its user agent rather than disguising
  itself.
- the read-only Moonraker query to a printer you configure on your own LAN.
  This leg is plain HTTP by necessity and is deliberately kept separate from
  the HTTPS one; the host is validated when it is read from the settings, not
  only when it is typed.
- reading input devices directly, below the window system, on all three
  platforms: `evdev` (`/dev/input`) on Linux for a SpaceMouse, and for a pen
  under X11 (under Wayland the compositor gives the pen), which requires membership of the
  `input` group; Raw Input on Windows; IOKit on macOS, which requires Input
  Monitoring. A pen and a six-axis puck are the only devices matched, and only
  their own usages are read
- files the application writes without being asked: the autosave and recent
  list, under `$XDG_STATE_HOME` / `$XDG_CONFIG_HOME` on Linux,
  `%LOCALAPPDATA%` / `%APPDATA%` on Windows, and Application Support on macOS;
  the last crash's report beside the autosave; and on Linux a `.desktop` entry
  and its icons under `$XDG_DATA_HOME`

Out of scope:

- vulnerabilities that require an already-compromised machine or an attacker
  who can already write to the user's config directory
- reports from automated scanners with no plausible impact
- the `input` group requirement itself. Reading a SpaceMouse, or a tablet under
  X11, means reading `/dev/input`; that is a documented prerequisite, not a defect.
- geometry that is *wrong* rather than unsafe. A model that imports with holes
  in it is a bug (please file it as one), but it is not a security issue.

## Updates, signing and trust

**This describes what an installed copy does, a release or a beta.** It checks for
updates on launch, downloads them, verifies them, and, on Linux and Windows,
replaces its own executable; on macOS it replaces the whole `.app` bundle. The
check has a tick on the welcome screen and in the Help menu and is on by
default. `HANI_NO_SELF_UPDATE=1` downloads and verifies without installing,
and `update.check = false` in `settings.conf`, which is what the tick writes,
stops it entirely.

One thing to weigh, stated here rather than buried: **the swap itself has only
been performed for real on Linux.** Windows and macOS share the same signed
manifest, the same download and the same digest check; what has not been
exercised on real hardware is the replacement step. Both keep the build they
replaced and write a `RECOVER-HANISCULPT.txt` beside the application saying
how to restore it. How each step is done is in the module documentation of
`crates/hani-app/src/update.rs` (checking, fetching, verifying) and
`update/apply.rs` (putting a verified file in place).

### The trust model

There is no operating-system code signing anywhere in this: no Apple Developer
ID, no Authenticode certificate. macOS and Windows will not vouch for these
builds, and Linux has no such gate at all. The only root of trust is a minisign
public key **compiled into the binary**, which means the first install is
trust-on-first-use however careful you are: if the copy you first downloaded
was not ours, nothing that happens afterwards can tell you so.

What gets signed is the **manifest**, not the individual downloads: one
signature over one small file carrying the build ordinal, the byte length and
the SHA-256 of each platform's payload. That binds the bytes to the release
they claim to belong to. Signing the bytes alone would not: anyone controlling
the endpoint could then serve a genuinely signed *old* build under a new
version number.

Each trusted key carries an **epoch** beside it, and a client refuses any epoch
below the highest it has ever accepted. That is what lets a leaked key actually
be revoked, rather than merely joined on the list by its replacement. There are
two keys from the first signed release onwards, a live one and a standby whose
secret half is kept off the machine that builds and publishes, because a
rotation path cannot be added to copies that are already installed. Both are
minisign 2 keys, of the post-quantum scheme SLH-DSA (SLH-DSA-SHA2-128s), and a
copy takes no other kind of signature: an Ed25519 one, minisign's older kind, is
refused. Signing a
manifest with the standby is the recovery path, and every client that takes it
refuses the old epoch from then on.

### What a leaked signing key can and cannot do

Someone holding the private key and nothing else can **sign** a manifest. They
cannot **serve** it. The download location is a GitHub release they cannot write
to, and the URL prefix is compiled into the binary: the manifest supplies a
*filename*, never a URL, and a name containing `/`, `\`, `..` or anything
outside `[A-Za-z0-9._-]` is rejected. If they get a copy to read their manifest
all the same, the worst outcome is a **downgrade to one of our own previously
published builds**, because every digest in it still has to match a file on our
release.

Someone who has the key **and** can write to the release can publish any program
and have every copy install it. In CI the two are together: a workflow
(`sign-published.yml`) signs each release once it is published, with the live key
and its passphrase held as two secrets of one environment that only `main` may
use, so a compromised runner is that someone. The builds of the rolling beta are
not signed, and the workflow that makes them has no key. Nothing
prevents it beforehand. What ends it is the standby, which is never in CI and
whose first manifest revokes the live key.

The payloads are taken out of the published packages. The build provenance
attestation of each package is checked before it is opened, that of each payload
before it goes onto the page, and again before it is signed: made by the release
workflow, on the branch of that release and, for the first two, from the commit
of its tag. That catches a package replaced on the page before the release is
signed. One replaced after that reaches no installed copy, but it does reach
whoever downloads it from the page: nothing looks at the page again. The
attestation is no defence against the runner, which makes it itself, and no copy
looks at one. The script also downloads each payload and hashes it itself rather
than reading digests back from the GitHub API, and it checks its own signature
against the key compiled into the client before anything is uploaded.

### Stopping a bad build

Four mechanisms, in the order they should be reached for:

1. **Delete `latest.conf.minisig2` from the release.**
   No key, no command line, no build: a browser and thirty seconds. Clients get
   a 404 for the signature and fall silent. An unsigned `latest.conf` is not
   counted from: the next build has numbers of its own, above those of every
   build before it. The stop lasts until the next release is published and
   signed, unless the key is taken away too (4). This is the emergency stop, it is the only one a
   co-maintainer can perform, and it is the only one available when I am
   unreachable.
2. **Publish the next manifest naming the last good release.** Every copy of
   the bad release walks backwards, and every older one is offered the good
   release too; a beta built after the bad release is offered nothing. This works
   only because payloads are stamped with their build ordinal and those of every
   signed release are kept. It is done by hand, with
   `scripts/sign-release.sh <build>`, and the good release is then set as the
   latest on its page, since that is where an offer leads. After 1 there is
   no signed manifest to count on from, and the script asks for the last number:
   `--after-seq N`, with the N of "published seq N" in the log of the last
   run that signed, or, if that was a rollback, in the terminal it was made in.
   A live manifest that is signed and further on is counted from all the same.
   The script refuses to count from below the numbers of the newest build on
   the page, signed or not, since no copy of that one would walk back.
3. **`minimum_build`.** Warns every client below a named build, naming both
   numbers, and offers it the build of the manifest, which is not warned itself:
   a beta built after the bad release too, which 2 alone leaves in peace. It never blocks launching: refusing to start a sculpting
   application that someone already has installed is worse than the bug.
4. **Take the key away from the environment `release`.** A release can still be
   published, its signing fails, and no copy is offered it. This stops the next one, not the one already signed.

### If it refuses to update

An update can be refused permanently and entirely correctly (that is what the
anti-rollback floor is for), and nothing on the screen says why: no update is
offered, and About says that none is available. The documented reset is to **delete `update.state`** from the
application's state directory (`$XDG_STATE_HOME` on Linux, `%LOCALAPPDATA%` on
Windows, Application Support on macOS). That clears the floor this install
recorded for itself. It disables no signature check.
