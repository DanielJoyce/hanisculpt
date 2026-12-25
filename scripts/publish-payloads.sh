#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# Put a build's payloads on the rolling release, for `release.yml`:
#
#   scripts/publish-payloads.sh check <build>
#   scripts/publish-payloads.sh upload <build> FILE...
#
# **A run that failed after its upload can be run again.** A payload that is
# there already with the same bytes is left as it is. One with other bytes
# stops the script: a payload never changes once it is published, for a signed
# manifest may name it.
#
# **An old run, run again, publishes nothing.** Signing would give its build a
# higher `seq` than the newer one has, and every copy would go back to it.
# `check` says so before anything on the release is touched. A rollback that is
# meant is made with `sign-release.sh`.
set -euo pipefail

REPO="${HANI_RELEASE_REPO:-DanielJoyce/hanisculpt}"
TAG=beta

die() { echo "publish-payloads: $*" >&2; exit 1; }

verb="${1:-}"
BUILD="${2:-}"
[[ "$BUILD" =~ ^[0-9]+$ ]] || die "a build ordinal is needed, got '$BUILD'"
shift 2

work=$(mktemp -d "${TMPDIR:-/tmp}/hani-payloads-XXXXXX")
trap 'rm -rf "$work"' EXIT

# Each asset's name and state. "Not there yet" is an answer; any other failure
# is not one, and must not pass for it.
if ! assets=$(gh api "repos/$REPO/releases/tags/$TAG" \
        --jq '.assets[] | [.name, .state] | @tsv' 2>"$work/why"); then
    grep -q 'HTTP 404' "$work/why" || die "GitHub did not say what is on $REPO@$TAG: $(cat "$work/why")"
    assets=""
fi

case "$verb" in
    check)
        newest=$(sed -nE 's/^update-([0-9]+)-.*$/\1/p' <<<"$assets" | sort -rn | head -1)
        [ "${newest:-0}" -le "$BUILD" ] \
            || die "build $newest is published, and this is build $BUILD: an old run, run again.
Nothing was changed. Start the workflow anew on main instead"
        ;;
    upload)
        for file in "$@"; do
            name=$(basename "$file")
            case "$(awk -F'\t' -v name="$name" '$1 == name { print $2 }' <<<"$assets")" in
                "") ;;
                uploaded)
                    gh release download "$TAG" --repo "$REPO" --pattern "$name" --dir "$work" \
                        || die "$name is published and could not be fetched to compare; run this again"
                    cmp -s "$file" "$work/$name" \
                        || die "$name is published with other bytes, and is not replaced.
Use \"Re-run failed jobs\", which keeps what was built, or start the workflow anew"
                    echo "$name is there already, the same"
                    continue ;;
                *)
                    # An upload that died leaves a name with no file behind it.
                    echo "$name was never uploaded whole; it goes first"
                    gh release delete-asset "$TAG" "$name" --repo "$REPO" --yes ;;
            esac
            gh release upload "$TAG" "$file" --repo "$REPO"
        done ;;
    *) die "check or upload, got '$verb'" ;;
esac
