#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# Sign the update manifest for a release whose payloads are on the `beta` page,
# where every installed copy looks (`publish-payloads.sh` puts them there).
#
# `sign-published.yml` runs it after each release, with the live key, epoch 0,
# out of the `release` environment's secrets. The maintainer runs it by hand for
# what a workflow should not decide: a rollback to an older release, and a
# manifest signed with the standby, epoch 1, which is never in CI.
#
# Every payload is DOWNLOADED and hashed here, with sha256sum, rather than its
# digest being taken from `gh release view --json assets`: what is signed is
# what is published. By hand, that also means a runner or a token that uploaded
# a backdoored payload cannot have it signed on the word of an API. In CI the
# runner is the signer, so nothing here stands against that one: only the
# standby does, afterwards, by revoking the live key.
#
# **Nothing is published that a copy would refuse.** A copy trusts the keys
# compiled into `crates/hani-app/src/update.rs` and no others, and it refuses in
# silence. So the public half is read out of that file, never from a `.pub`
# beside the secret one, and every signature is checked against it: first one
# over a line of no meaning, before anything is downloaded, then the manifest's.
#
# **"Not there" and "no answer" are two things.** What is on the release is
# asked once, as a list. What the list names and cannot be fetched stops the
# script; only what it does not name counts as absent.
#
# Usage:
#   scripts/sign-release.sh <build> --requires-reinstall <0|1> [options]
#
#   <build>                     the build ordinal to publish, e.g. 1260
#   --requires-reinstall 0|1    REQUIRED, see below
#   --minimum-build N           warn every client below N (default 0, no floor)
#   --key-epoch N               sign with ~/.minisign/hanisculpt-N.key
#                               and declare epoch N (default 0, the live key)
#   --no-attestation            skip `gh attestation verify` -- see below
#   --after-seq N               count from N, or from the live manifest if it is
#                               ours and further on
#
# `--requires-reinstall` has no default on purpose. It is the manifest field
# that says "this build cannot be reached by replacing one file", and forgetting
# to set it is the entire failure mode: the client would copy one executable
# over another and produce a half-updated install that nothing detects. The
# script cannot work the answer out for itself.
#
# The version, which copies call the build by, is not asked for: it is read out
# of the build's own macOS package. It also says which branch the payloads must
# have been built on, so a slip of the hand cannot name one release as another.
#
# `HANI_RELEASE_REPO` overrides the repository, for a rehearsal on another one.
set -euo pipefail

REPO="${HANI_RELEASE_REPO:-DanielJoyce/hanisculpt}"
TAG=beta

die() { echo "$*" >&2; exit 1; }
is_number() { [[ "$1" =~ ^[0-9]{1,9}$ ]]; }

usage() {
    cat <<'USAGE'
scripts/sign-release.sh <build> --requires-reinstall <0|1> [options]

  <build>                     the build ordinal to publish, e.g. 1260
  --requires-reinstall 0|1    required; no default, deliberately
  --minimum-build N           warn every client below N (default 0, no floor)
  --key-epoch N               sign with ~/.minisign/hanisculpt-N.key
                              and declare epoch N (default 0, the live key)
  --no-attestation            skip `gh attestation verify`
  --after-seq N               count from N, the last seq known to be ours, or
                              from the live manifest if it is ours and further on
  --yes                       do not ask; for CI, which has nobody to ask
  --secret-key PATH           sign with this key instead of ~/.minisign/...
USAGE
}

# --- arguments ---------------------------------------------------------------

BUILD=""
REQUIRES_REINSTALL=""
MINIMUM_BUILD=0
KEY_EPOCH=0
ATTEST=1
AFTER_SEQ=""
# Non-interactive, for `sign-published.yml`. A human running this still gets the
# manifest printed and the typed confirmation; only CI skips it, and only
# because there is nobody there to type.
ASSUME_YES=0
SECRET_KEY_OVERRIDE=""

while [ $# -gt 0 ]; do
    case "$1" in
        --requires-reinstall) REQUIRES_REINSTALL="${2:-}"; shift 2 ;;
        --minimum-build)      MINIMUM_BUILD="${2:-}"; shift 2 ;;
        --key-epoch)          KEY_EPOCH="${2:-}"; shift 2 ;;
        --no-attestation)     ATTEST=0; shift ;;
        --yes)                ASSUME_YES=1; shift ;;
        --after-seq)          AFTER_SEQ="${2:-}"; shift 2
                              is_number "$AFTER_SEQ" || die "--after-seq must be a number, got '$AFTER_SEQ'"
                              AFTER_SEQ=$((10#$AFTER_SEQ)) ;;
        --secret-key)         SECRET_KEY_OVERRIDE="${2:-}"; shift 2 ;;
        -h|--help)            usage; exit 0 ;;
        -*)                   usage >&2; die "unknown option: $1" ;;
        *)
            [ -z "$BUILD" ] || die "expected exactly one build ordinal"
            BUILD="$1"; shift ;;
    esac
done

[ -n "$BUILD" ] || die "no build ordinal given: scripts/sign-release.sh <build> --requires-reinstall <0|1>"
is_number "$BUILD" || die "build ordinal must be a number, got '$BUILD'"

if [ -z "$REQUIRES_REINSTALL" ]; then
    die "refusing to sign without --requires-reinstall 0|1.
It has no default because forgetting to set it is the failure mode: a build
that needs a full reinstall, published with the flag clear, produces a
half-updated install on every machine that takes it. Pass 0 for an ordinary
release -- one executable is a complete update today."
fi
case "$REQUIRES_REINSTALL" in
    0|1) ;;
    *) die "--requires-reinstall must be 0 or 1, got '$REQUIRES_REINSTALL'" ;;
esac
is_number "$MINIMUM_BUILD" || die "--minimum-build must be a number, got '$MINIMUM_BUILD'"
is_number "$KEY_EPOCH" || die "--key-epoch must be a number, got '$KEY_EPOCH'"

# The key file name carries its own epoch, so the two cannot disagree. A
# manifest signed by one key and declaring another is refused by the client at
# step 2d -- not as an attack, but because it would otherwise persist a
# floor_epoch that no key can ever satisfy again.
SECRET_KEY="${SECRET_KEY_OVERRIDE:-$HOME/.minisign/hanisculpt-${KEY_EPOCH}.key}"

# What the client trusts at that epoch, from the list the client is built with.
UPDATER="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/crates/hani-app/src/update.rs"

# --- preflight ---------------------------------------------------------------

for tool in gh minisign sha256sum unzip; do
    command -v "$tool" >/dev/null || die "$tool is not installed"
done

# minisign 2, from its author's release (`sign-published.yml` has the address
# and the checksum): the keys are SLH-DSA, which 0.12 and older, as most
# distributions still have it, cannot sign with. Not `cargo install` of
# anything: that builds an external crate tree, with arbitrary build-script
# execution, next to the secret material.
[ -f "$SECRET_KEY" ] || die "no secret key at $SECRET_KEY"

[ -f "$UPDATER" ] || die "no $UPDATER, so there is no telling what a copy would accept"
# Each trusted key, as "epoch key".
trusted_keys=$(sed -n '/^const TRUSTED_KEYS/,/^];/s|^ *(\([0-9]*\), "\([A-Za-z0-9+/=]*\)"),$|\1 \2|p' "$UPDATER")
public_key=$(awk -v epoch="$KEY_EPOCH" '$1 == epoch { print $2 }' <<<"$trusted_keys")
[[ "$public_key" =~ ^[A-Za-z0-9+/=]+$ ]] \
    || die "found no one key for epoch $KEY_EPOCH in TRUSTED_KEYS of $UPDATER; no copy would accept this"

# The client rejects any seq above this, so signing one would publish a manifest
# that every copy in the field refuses, silently.
MAX_SEQ=$(sed -n 's/^const MAX_SEQ: u64 = \([0-9_]*\);$/\1/p' "$UPDATER" | tr -d _)
is_number "$MAX_SEQ" || die "found no MAX_SEQ in $UPDATER"
# How many numbers a build has. The client divides by it to tell a release older
# than itself from a rollback, so it is written there and read here.
SEQ_PER_BUILD=$(sed -n 's/^const SEQ_PER_BUILD: u64 = \([0-9_]*\);$/\1/p' "$UPDATER" | tr -d _)
is_number "$SEQ_PER_BUILD" || die "found no SEQ_PER_BUILD in $UPDATER"

# A signing script that cannot ask a question must not sign.
[ "$ASSUME_YES" -eq 1 ] || [ -t 0 ] \
    || die "not a terminal: this script requires a typed confirmation (or --yes, which is for CI)"

work=$(mktemp -d /tmp/hani-sign-XXXXXX)
trap 'rm -rf "$work"' EXIT

# --- the key, tried before anything else --------------------------------------

# Sign FILE, into FILE.minisig2, and check it as a copy will.
#
# The passphrase comes from the environment when there is one, so this can run
# unattended; minisign reads it from standard input (seen with 2.0.1). When
# MINISIGN_PASSWORD is unset -- a human at a terminal -- minisign prompts, once
# for each of the two signatures.
#
# Deliberately NOT a passphrase-less key for CI: the encrypted key and its
# passphrase are two separate secrets, so a runner compromise has to take both.
sign() {
    local file=$1 alg
    if [ -n "${MINISIGN_PASSWORD:-}" ]; then
        printf '%s\n' "$MINISIGN_PASSWORD" \
            | minisign -S -s "$SECRET_KEY" -m "$file" -x "$file.minisig2"
    else
        minisign -S -s "$SECRET_KEY" -m "$file" -x "$file.minisig2"
    fi || die "minisign did not sign with $SECRET_KEY; nothing was uploaded"

    # The first two bytes of the signature are its algorithm: "SL" is SLH-DSA,
    # the one kind the client takes. An Ed25519 key gives "ED".
    alg=$(sed -n 2p "$file.minisig2" | base64 -d 2>/dev/null | head -c 2 || true)
    [ "$alg" = "SL" ] \
        || die "the signature is '$alg', not 'SL' (SLH-DSA) -- every copy would refuse it; nothing was uploaded"

    minisign -V -q -P "$public_key" -m "$file" -x "$file.minisig2" \
        || die "$SECRET_KEY is not the secret half of the key update.rs trusts at epoch $KEY_EPOCH
($public_key) -- every copy would refuse what it signs; nothing was uploaded"
}

echo "trying the key of epoch $KEY_EPOCH against the one in update.rs"
echo "a line signed to try the key, and nothing else" > "$work/key-check"
sign "$work/key-check"

# --- what is on the release --------------------------------------------------

assets=$(gh api "repos/$REPO/releases/tags/$TAG" \
    --jq '.assets[] | select(.state == "uploaded") | .name') \
    || die "GitHub did not say what is on $REPO@$TAG; nothing was signed. Run this again"
listed() { grep -qxF -- "$1" <<<"$assets"; }
fetch() { # NAME DIR
    gh release download "$TAG" --repo "$REPO" --pattern "$1" --dir "$2" >/dev/null \
        || die "$1 is on $REPO@$TAG and could not be fetched; nothing was signed. Run this again"
}

# --- the seq -----------------------------------------------------------------
#
# `seq` puts the MANIFESTS in order and only rises: a copy refuses one that is
# not above the last it took. A rollback publishes a higher seq naming an older
# build, which is legal and is mechanism 2 for stopping a bad build.
#
# **Each build has ten numbers of its own** (`SEQ_PER_BUILD`), from its number
# x 10. The new seq is that, or the live one + 1 if that is greater: a rollback, or a run that is
# run again, takes the next number, and the next build is above up to nine of
# those. So the order goes on when there is no live manifest to read: after one
# was deleted, or after an upload that died between deleting and writing. With
# one number a build, a single rollback put the live seq ahead of the builds for
# good, and a build's number could be one that copies already had. What is left:
# the SAME build signed once more after a rollback from it, with both files gone,
# has its first number again, and copies wait for the next release.
#
# **The live manifest is counted from only when one of our keys signed it.**
# Whoever can write to the release can put a number there without a key, and
# counting from it would sign that number + 1, up to MAX_SEQ and the end of the
# channel. It is read whatever --after-seq says: an N that is behind it, or an
# epoch that copies have left, is then seen.

own_seq=$((10#$BUILD * 10#$SEQ_PER_BUILD))
last_seq=0
live_epoch=""
live_seq=""
if listed latest.conf; then
    fetch latest.conf "$work/live"
    live_seq=$(sed -n 's/^[[:space:]]*seq[[:space:]]*=[[:space:]]*\([0-9]\{1,9\}\)[[:space:]]*$/\1/p' \
        "$work/live/latest.conf" | head -1)
    [ -z "$live_seq" ] || live_seq=$((10#$live_seq))
    if listed latest.conf.minisig2; then
        fetch latest.conf.minisig2 "$work/live"
        while read -r epoch key; do
            if minisign -V -q -P "$key" -m "$work/live/latest.conf" \
                    -x "$work/live/latest.conf.minisig2" >/dev/null 2>&1; then
                live_epoch=$epoch
            fi
        done <<<"$trusted_keys"
    fi
else
    echo "no live latest.conf on $REPO@$TAG"
fi

if [ -n "$live_epoch" ]; then
    [ "$live_epoch" -le "$KEY_EPOCH" ] \
        || die "the live manifest is signed at epoch $live_epoch: a copy that took it refuses epoch $KEY_EPOCH for ever; nothing was signed"
    [ -n "$live_seq" ] || die "the live manifest is signed by our key and has no readable 'seq'; nothing was signed"
    if [ "$live_epoch" -lt "$KEY_EPOCH" ]; then
        # A copy drops its floor at a new epoch. What a leaked key signed must
        # not have a say in the count of the key that replaces it.
        echo "live manifest: seq = $live_seq at epoch $live_epoch; the count starts anew at epoch $KEY_EPOCH"
    else
        last_seq=$live_seq
        echo "live manifest: seq = $live_seq"
    fi
elif [ -n "$AFTER_SEQ" ]; then
    :
elif listed latest.conf; then
    # Two halves of two manifests, after an upload that died; the signature
    # deleted, to stop a bad build; or somebody else's. Up to this build's own
    # first number it does not matter which: what is signed here is above
    # every build before this one.
    { [ -n "$live_seq" ] && [ "$live_seq" -le "$own_seq" ]; } \
        || die "the live latest.conf says seq ${live_seq:-(nothing readable)}, build $BUILD begins at seq $own_seq, and no key of ours signed that.
Nothing was signed. If a rollback or a repeated run left that number, the next
release gets past it: change nothing. If it is not ours, delete latest.conf and
latest.conf.minisig2 from the page, and the next release gets past that too.
Not to wait for one: by hand, --after-seq N, with the last N that was ours. It
is in \"published seq N\", in the log of the last run that signed, or for a
rollback in the terminal it was made in."
    echo "::warning::no key of ours signed the live manifest (seq $live_seq), so it is not counted from"
fi

if [ -n "$AFTER_SEQ" ]; then
    if [ "$AFTER_SEQ" -gt "$last_seq" ]; then
        last_seq=$AFTER_SEQ
        echo "counting from seq $last_seq, as told"
    else
        echo "counting from the live seq $last_seq, which is not below the $AFTER_SEQ given"
    fi
fi

# An older build's numbers are below what copies have already taken, and a copy
# of the newest build on the page takes none below its own: the count has to have
# come that far, whoever says what it is. It may not have: a build is put on the
# page before it is signed, and its signing can fail. Not asked when the live
# manifest is of an older epoch, since the first of a new one is offered to every
# copy whatever its number.
#
# The count is not moved up by itself. The page can be written to without a key,
# and a file named for a very high build would use up the numbers there are.
newest=$(sed -nE 's/^update-([0-9]+)-.*$/\1/p' <<<"$assets" | sort -rn | head -1)
newest=${newest:-0}
if [ "${live_epoch:-$KEY_EPOCH}" -eq "$KEY_EPOCH" ] \
        && { ! is_number "$newest" || [ "$newest" -gt "$BUILD" ]; }; then
    where="\"published seq N\" is
in the log of the last run that signed, or for a rollback in the terminal it
was made in."
    [ -n "$live_epoch$AFTER_SEQ" ] \
        || die "build $BUILD is older than build $newest on the release, and there is no live manifest of ours to count from.
Nothing was signed. By hand, --after-seq N counts from N: $where"
    { is_number "$newest" && [ $((10#$newest * 10#$SEQ_PER_BUILD)) -lt "$MAX_SEQ" ]; } \
        || die "update-$newest-... is on the page, and no build of ours has that number.
Nothing was signed. Delete the files of that name from the page and run this again"
    newest_seq=$((10#$newest * 10#$SEQ_PER_BUILD))
    [ "$last_seq" -ge "$newest_seq" ] \
        || die "build $newest is on the page and its numbers begin at $newest_seq: a copy of it takes nothing below that, and the count is at $last_seq.
Nothing was signed. If build $newest is not ours, delete its files from the page and
run this again. If it is, --after-seq N, with the last N that was ours, or with
$newest_seq if that is higher: $where"
fi

new_seq=$((last_seq + 1))
[ "$new_seq" -ge "$own_seq" ] || new_seq=$own_seq
[ "$new_seq" -le "$MAX_SEQ" ] || die "new seq $new_seq exceeds MAX_SEQ ($MAX_SEQ); every client would refuse it"

# --- payloads: download, attest, hash locally --------------------------------

linux="update-$BUILD-linux-x86_64"
windows="update-$BUILD-windows-x86_64.exe"
macos="update-$BUILD-macos-arm64.zip"

# A copy reads a manifest without its platform as "no update for you", and says
# nothing, for good. A release has all three.
for name in "$linux" "$windows" "$macos"; do
    listed "$name" || die "no $name on $REPO@$TAG, and a release has all three platforms; nothing was signed"
    fetch "$name" "$work"
done

# Provenance of FILE, checked before its bytes are read or blessed. This is the
# independent trust root a locally-held signing key cannot provide: it says the
# payload came out of our workflow in our repository, not merely that someone
# with push access uploaded it. More of `gh attestation verify`'s options after
# the name ask for more.
#
# `--no-attestation` is for a day when GitHub's attestations do not answer and a
# rollback cannot wait. The flag is explicit rather than a silent fallback: a
# verification step that quietly succeeds when there is nothing to verify is
# worse than no step at all.
attested() {
    local name=$1
    shift
    [ "$ATTEST" -eq 1 ] || return 0
    echo "verifying provenance of $name"
    gh attestation verify "$work/$name" --repo "$REPO" \
        --signer-workflow "$REPO/.github/workflows/release.yml" "$@" \
        || die "provenance check failed for $name -- refusing to sign it"
}

# The version, from the one payload that carries it. Our workflow made the file,
# which is enough to read it by; that the branch is that version's own is asked
# next, of all three.
attested "$macos"
VERSION=$(unzip -p "$work/$macos" HaniSculpt.app/Contents/Info.plist \
    | sed -n 's|.*<key>CFBundleShortVersionString</key><string>\([^<]*\)</string>.*|\1|p') \
    || die "no HaniSculpt.app with an Info.plist in $macos; nothing was signed"
# At most nine digits a part, so it is one `valid_version` in update.rs takes.
[[ "$VERSION" =~ ^[0-9]{1,9}\.[0-9]{1,9}\.[0-9]{1,9}$ ]] \
    || die "$macos says it is version '$VERSION', which is not one of a release, like 0.2.0; nothing was signed"

manifest="$work/latest.conf"
{
    printf 'seq = %s\n' "$new_seq"
    printf 'build = %s\n' "$BUILD"
    printf 'key_epoch = %s\n' "$KEY_EPOCH"
    printf 'minimum_build = %s\n' "$MINIMUM_BUILD"
    printf 'requires_reinstall = %s\n' "$REQUIRES_REINSTALL"
    printf 'version = %s\n' "$VERSION"
} > "$manifest"

# On this version's release branch. The commit is not pinned here:
# `publish-payloads.sh` did that, against the release's tag, before it put the
# payload on the page.
bless() { # SLUG NAME
    local size digest
    attested "$2" --source-ref "refs/heads/release/${VERSION%.*}"
    size=$(stat -c %s "$work/$2")
    digest=$(sha256sum "$work/$2" | cut -d' ' -f1)
    {
        printf '%s.name = %s\n' "$1" "$2"
        printf '%s.size = %s\n' "$1" "$size"
        printf '%s.sha256 = %s\n' "$1" "$digest"
    } >> "$manifest"
}
bless linux-x86_64 "$linux"
bless windows-x86_64 "$windows"
bless macos-arm64 "$macos"

# --- show it, then ask -------------------------------------------------------

echo
echo "about to sign and publish this manifest to $REPO@$TAG:"
echo
sed 's/^/    /' "$manifest"
echo
echo "  key:                $SECRET_KEY"
echo "  seq:                $last_seq -> $new_seq"
[ "$ATTEST" -eq 1 ] || echo "  provenance:         NOT CHECKED (--no-attestation)"
[ "$REQUIRES_REINSTALL" -eq 0 ] || echo "  requires_reinstall: 1 -- clients will NOT self-update to this build"
[ "$MINIMUM_BUILD" -eq 0 ] || echo "  minimum_build:      $MINIMUM_BUILD -- every client below this is warned"
echo
if [ "$ASSUME_YES" -eq 1 ]; then
    reply=sign
    echo 'signing without asking (--yes)'
else
    printf 'type "sign" to sign and upload, anything else to abort: '
    read -r reply
fi
[ "$reply" = "sign" ] || die "aborted; nothing was uploaded"

# --- sign --------------------------------------------------------------------

sign "$manifest"

# --- upload ------------------------------------------------------------------
#
# Both assets in one call, and the order genuinely does not matter: they are
# replaced separately, so no publish order removes the window in which a client
# fetches one new and one old. That is why a failed verification is a transient
# outcome on the client and not an alarm -- it writes no floor, says nothing,
# and retries at the next check.
gh release upload "$TAG" "$manifest" "$manifest.minisig2" --repo "$REPO" --clobber

echo "published seq $new_seq for build $BUILD"
