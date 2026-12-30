#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# Put the update payloads of a published release on the `beta` page, which is
# where every installed copy looks, for `sign-published.yml`:
#
#   scripts/publish-payloads.sh v0.2.0
#
# The payloads are in the release's three packages: the program itself on Linux
# and Windows, the whole package on macOS. It ends by saying the build, which is
# what `sign-release.sh` is then to sign.
#
# **No package is opened before its attestation holds,** and nothing of one is
# run. A package can be replaced on the release's page after Publish; the
# attestation says that `release.yml` built these bytes, on this version's
# release branch, at the commit the tag is on. It is asked twice: of each
# package whole, which is what a person downloads, and of what is taken out of
# it for the page. The second names the file with its build in it, so the three
# are of one build.
#
# **Releases go one way.** A release below another that is out, or a build below
# one on the page, is refused before anything is uploaded: copies go by the
# build, and would be taken to it. A rollback that is meant is made with
# `sign-release.sh`.
#
# **A run that failed can be run again.** A payload that is there already with
# the same bytes is left as it is. One with other bytes stops the script: a
# payload never changes once it is published, for a signed manifest may name it.
set -euo pipefail

REPO="${HANI_RELEASE_REPO:-DanielJoyce/hanisculpt}"
PAGE=beta

die() { echo "publish-payloads: $*" >&2; exit 1; }

# From outside, so it is shown quoted and used only once it has this shape.
TAG="${1:-}"
[[ "$TAG" =~ ^v([0-9]+\.[0-9]+)\.[0-9]+$ ]] || die "a tag like v0.2.0 is needed, got $(printf %q "$TAG")"
VERSION=${TAG#v}
BRANCH=release/${BASH_REMATCH[1]}

work=$(mktemp -d "${TMPDIR:-/tmp}/hani-payloads-XXXXXX")
trap 'rm -rf "$work"' EXIT

# --- the release -------------------------------------------------------------

public=$(gh api --paginate "repos/$REPO/releases?per_page=100" \
    --jq '.[] | select(.draft or .prerelease | not) | .tag_name') \
    || die "GitHub did not say which releases are out; run this again"
grep -qxF -- "$TAG" <<<"$public" || die "$TAG is not a published release"
newest=$(grep -xE 'v[0-9]+\.[0-9]+\.[0-9]+' <<<"$public" | sort -V | tail -1)
[ "$newest" = "$TAG" ] \
    || die "$newest is out, and $TAG is below it: copies are offered the newest release alone.
Nothing was changed. If $newest is not signed yet, run this workflow for $newest"
commit=$(gh api "repos/$REPO/commits/tags/$TAG" --jq .sha) \
    || die "GitHub did not say which commit $TAG is on; run this again"

attested() { # FILE: what GitHub attests of it, as JSON
    gh attestation verify "$work/$1" --repo "$REPO" \
        --signer-workflow "$REPO/.github/workflows/release.yml" \
        --source-ref "refs/heads/$BRANCH" --source-digest "$commit" \
        --format json \
        || die "$1 of $TAG is not attested as built by release.yml on $BRANCH at $commit.
Nothing was changed. If GitHub did not answer, run this again. If it did, the
package is not the one that was drafted: do not sign it by hand"
}
package() {
    gh release download "$TAG" --repo "$REPO" --pattern "$1" --dir "$work" \
        || die "$1 of $TAG could not be fetched; run this again"
    attested "$1" >/dev/null
}
package HaniSculpt-Linux-x86_64.tar.gz
package HaniSculpt-Windows-x86_64.zip
package HaniSculpt-macOS-arm64.zip

# --- the payloads: one named member each, to a file --------------------------

KINDS=(linux-x86_64 windows-x86_64.exe macos-arm64.zip)
tar -xzOf "$work/HaniSculpt-Linux-x86_64.tar.gz" hanisculpt/hanisculpt > "$work/linux-x86_64" \
    || die "the Linux package of $TAG has no hanisculpt/hanisculpt"
unzip -p "$work/HaniSculpt-Windows-x86_64.zip" hanisculpt/hanisculpt.exe > "$work/windows-x86_64.exe" \
    || die "the Windows package of $TAG has no hanisculpt/hanisculpt.exe"
mv "$work/HaniSculpt-macOS-arm64.zip" "$work/macos-arm64.zip"

for kind in "${KINDS[@]}"; do
    attested "$kind" > "$work/$kind.json"
done

plist=$(unzip -p "$work/macos-arm64.zip" HaniSculpt.app/Contents/Info.plist) \
    || die "the macOS package of $TAG has no Info.plist"
value() { sed -n "s|.*<key>$1</key><string>\([^<]*\)</string>.*|\1|p" <<<"$plist"; }
is=$(value CFBundleShortVersionString)
[ "$is" = "$VERSION" ] || die "the macOS package of $TAG says it is version '$is'"
BUILD=$(value CFBundleVersion)
[[ "$BUILD" =~ ^[0-9]{1,9}$ ]] || die "the macOS package of $TAG gives no build, but '$BUILD'"

payloads=()
for kind in "${KINDS[@]}"; do
    name="update-$BUILD-$kind"
    jq -e --arg name "$name" --arg digest "$(sha256sum "$work/$kind" | cut -d' ' -f1)" \
        'any(.[].verificationResult.statement.subject[]; .name == $name and .digest.sha256 == $digest)' \
        "$work/$kind.json" >/dev/null \
        || die "the packages of $TAG are not of one build: $kind is not attested as $name. Nothing was changed"
    mv "$work/$kind" "$work/$name"
    payloads+=("$work/$name")
done

# --- the page ----------------------------------------------------------------

assets=$(gh api "repos/$REPO/releases/tags/$PAGE" --jq '.assets[] | [.name, .state] | @tsv') \
    || die "GitHub did not say what is on $REPO@$PAGE; run this again"
last=$(sed -nE 's/^update-([0-9]+)-.*$/\1/p' <<<"$assets" | sort -rn | head -1)
[ "${last:-0}" -le "$BUILD" ] \
    || die "build $last is on the page, and $TAG is build $BUILD: no copy that has the one would take the other.
Nothing was changed. If build $last is not ours, delete its files from the page and
run this again. If it is, release $TAG again, with the next number"

mkdir "$work/there"
for file in "${payloads[@]}"; do
    name=$(basename "$file")
    case "$(awk -F'\t' -v name="$name" '$1 == name { print $2 }' <<<"$assets")" in
        "") ;;
        uploaded)
            gh release download "$PAGE" --repo "$REPO" --pattern "$name" --dir "$work/there" \
                || die "$name is published and could not be fetched to compare; run this again"
            cmp -s "$file" "$work/there/$name" \
                || die "$name is published with other bytes, and is not replaced"
            echo "$name is there already, the same"
            continue ;;
        *)
            # An upload that died leaves a name with no file behind it.
            echo "$name was never uploaded whole; it goes first"
            gh release delete-asset "$PAGE" "$name" --repo "$REPO" --yes ;;
    esac
    gh release upload "$PAGE" "$file" --repo "$REPO"
done

echo "the payloads of $TAG, build $BUILD, are on $REPO@$PAGE"
printf 'build=%s\n' "$BUILD" >> "${GITHUB_OUTPUT:-/dev/stdout}"
