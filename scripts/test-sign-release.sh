#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# sign-release.sh and publish-payloads.sh from end to end, with throwaway keys
# and a folder in place of the release on GitHub:
#
#   scripts/test-sign-release.sh
#
# Needs minisign 2 on the PATH (`release.yml` says where it is from), so it is
# not in the gate. It reaches no network and no real key: a stand-in for `gh`
# copies to and from the folder, and the script runs in a copy of the tree whose
# `update.rs` is this checkout's with the throwaway keys put in for the real
# ones. So it also fails when the list there is no longer one the script reads.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
case "$(minisign -v 2>/dev/null || true)" in
    "minisign 2."*) ;;
    *) echo "test-sign-release: needs minisign 2 on the PATH" >&2; exit 1 ;;
esac

toy=$(mktemp -d "${TMPDIR:-/tmp}/hani-sign-test-XXXXXX")
trap 'rm -rf "$toy"' EXIT
export TOY_RELEASE="$toy/release"
mkdir -p "$toy/bin" "$toy/keys" "$TOY_RELEASE" "$toy/tree/scripts" "$toy/tree/crates/hani-app/src"
chmod 700 "$toy/keys"

cat > "$toy/bin/gh" <<'GH'
#!/usr/bin/env bash
# What the two scripts ask of gh, done on a folder. TOY_DOWN names what GitHub
# does not answer about: "list", or an asset. A file NAME.starter is an asset
# whose upload died.
set -euo pipefail
echo "$*" >> "$TOY_RELEASE.asked"
down() { [ "${TOY_DOWN:-}" != "$1" ] || { echo "gh: Bad Gateway (HTTP 502)" >&2; exit 1; }; }
case "$1 $2" in
    "api repos/"*"/releases/tags/beta")
        down list
        [ -d "$TOY_RELEASE" ] || { echo "gh: Not Found (HTTP 404)" >&2; exit 1; }
        [ "$3" = --jq ]
        cd "$TOY_RELEASE"
        for name in *; do
            state=uploaded
            case "$name" in *.starter) state=starter name=${name%.starter} ;; esac
            jq -n --arg name "$name" --arg state "$state" '{$name, $state}'
        done | jq -s '{assets: .}' | jq -r "$4" ;;
    "release download")
        while [ $# -gt 0 ]; do
            case "$1" in --pattern) pattern=$2 ;; --dir) dir=$2 ;; esac
            shift
        done
        down "$pattern"
        [ -f "$TOY_RELEASE/$pattern" ] || { echo "no assets match" >&2; exit 1; }
        mkdir -p "$dir"
        cp "$TOY_RELEASE/$pattern" "$dir/" ;;
    "release upload")
        tag=$3
        shift 3
        [ "$tag" = beta ]
        case " $* " in *" --clobber "*) clobber=1 ;; *) clobber=0 ;; esac
        for file in "$@"; do
            [ -f "$file" ] || continue
            there="$TOY_RELEASE/$(basename "$file")"
            if [ "$clobber" = 0 ] && { [ -e "$there" ] || [ -e "$there.starter" ]; }; then
                echo "HTTP 422: ReleaseAsset.name already exists" >&2
                exit 1
            fi
            rm -f "$there.starter"
            cp "$file" "$there"
        done ;;
    "release delete-asset") rm -f "$TOY_RELEASE/$4" "$TOY_RELEASE/$4.starter" ;;
    "attestation verify")
        case " $* " in
            *" --signer-workflow "*"/.github/workflows/release.yml --source-ref refs/heads/main "*) ;;
            *) echo "attested for no workflow or no branch: $*" >&2; exit 1 ;;
        esac ;;
    *) echo "gh stand-in: $*" >&2; exit 1 ;;
esac
GH
chmod +x "$toy/bin/gh"
export PATH="$toy/bin:$PATH"

export MINISIGN_PASSWORD=throwaway
key() { # NAME [-E]
    printf '%s\n%s\n' "$MINISIGN_PASSWORD" "$MINISIGN_PASSWORD" \
        | minisign -G "${@:2}" -p "$toy/keys/$1.pub" -s "$toy/keys/$1.key" >/dev/null 2>&1
}
public() { sed -n 2p "$toy/keys/$1.pub"; }
key live
key standby
key old -E

cp "$root/scripts/sign-release.sh" "$root/scripts/publish-payloads.sh" "$toy/tree/scripts/"
trusting() { # EPOCH-0-KEY EPOCH-1-KEY: the client's own file, trusting these
    sed -e "/^const TRUSTED_KEYS/,/^];/{s|(0, \"[^\"]*\")|(0, \"$1\")|;s|(1, \"[^\"]*\")|(1, \"$2\")|}" \
        "$root/crates/hani-app/src/update.rs" > "$toy/tree/crates/hani-app/src/update.rs"
}
trusting "$(public live)" "$(public standby)"

for build in 1005 1006 1007; do
    for name in linux-x86_64 windows-x86_64.exe macos-arm64.zip; do
        echo "build $build for $name" > "$TOY_RELEASE/update-$build-$name"
    done
done

failed=0
rule() { # NAME COMMAND...: the rule holds when the command succeeds
    local name=$1
    shift
    if "$@"; then
        echo "ok      $name"
    else
        echo "FAILED  $name"
        sed 's/^/        /' "$toy/said"
        failed=$((failed + 1))
    fi
}
run() { # BUILD KEY EPOCH [OPTION...]
    "$toy/tree/scripts/sign-release.sh" "$1" --requires-reinstall 0 --yes \
        --secret-key "$toy/keys/$2.key" --key-epoch "$3" "${@:4}" >"$toy/said" 2>&1 </dev/null
}
published() { # KEY SEQ BUILD EPOCH: signed by KEY, and saying so
    local manifest="$TOY_RELEASE/latest.conf"
    minisign -V -q -P "$(public "$1")" -m "$manifest" -x "$manifest.minisig2" \
        && [ "$(sed -n 1,3p "$manifest" | tr '\n' ' ')" = "seq = $2 build = $3 key_epoch = $4 " ] \
        && grep -qx "linux-x86_64.sha256 = $(sha256sum "$TOY_RELEASE/update-$3-linux-x86_64" | cut -d' ' -f1)" "$manifest" \
        && [ "$(grep -c '\.name = ' "$manifest")" = 3 ]
}
signs() { # BUILD KEY SEQ EPOCH [OPTION...]
    run "$1" "$2" "$4" "${@:5}" && published "$2" "$3" "$1" "$4"
}
unchanged() { # COMMAND...: it fails, and the release is what it was
    local before
    before=$(cd "$TOY_RELEASE" && sha256sum -- *)
    ! "$@" || return 1
    [ "$before" = "$(cd "$TOY_RELEASE" && sha256sum -- *)" ]
}
stops() { # WHY BUILD KEY EPOCH [OPTION...]: stopped for WHY, with nothing published
    unchanged run "${@:2}" && grep -q -- "$1" "$toy/said"
}
refuses() { # WHY BUILD KEY EPOCH: stopped for WHY, with gh never asked
    rm -f "$TOY_RELEASE.asked"
    stops "$@" && [ ! -e "$TOY_RELEASE.asked" ]
}
lacks() { ! grep -q -- "$1" "$toy/said"; }
live="$TOY_RELEASE/latest.conf"
claims() { sed -i "s/^seq = .*/seq = $1/" "$live"; } # a number put there with no key
keep() { rm -rf "$toy/kept"; cp -r "$TOY_RELEASE" "$toy/kept"; }
again() { rm -rf "$TOY_RELEASE"; cp -r "$toy/kept" "$TOY_RELEASE"; }

payloads_of() { # BUILD
    local name
    for name in linux-x86_64 windows-x86_64.exe macos-arm64.zip; do
        echo "build $1 for $name" > "$TOY_RELEASE/update-$1-$name"
    done
}
rm "$TOY_RELEASE"/update-100[67]-*
rule "the first manifest has its build's first number, with the passphrase from the environment" signs 1005 live 10050 0
payloads_of 1006
payloads_of 1007
rule "so has the next" signs 1006 live 10060 0
rule "a rollback names the older build at a higher seq" signs 1005 live 10061 0
rule "the next build has its own number after a rollback" signs 1007 live 10070 0
rule "a run that is run again takes the next number" signs 1007 live 10071 0
rule "with no version given the manifest has none" lacks "version = "
keep
rule "a version that is given is in the manifest" signs 1007 live 10072 0 --version 0.2.0-beta
rule "as it was given" grep -qx "version = 0.2.0-beta" "$live"
rule "a version that is none is refused" refuses "must be a version" 1007 live 0 --version "two words"
again
rule "a key of another epoch is refused" refuses "not the secret half" 1007 live 1
rule "a key update.rs does not trust is refused" refuses "not the secret half" 1007 standby 0
rule "an epoch update.rs does not have is refused" refuses "found no one key" 1007 live 7
MINISIGN_PASSWORD=wrong rule "a wrong passphrase is refused" refuses "did not sign" 1007 live 0
MINISIGN_PASSWORD='' rule "no passphrase and nobody to ask is refused" refuses "did not sign" 1007 live 0
trusting "$(public old)" "$(public standby)"
rule "an Ed25519 key is refused, were it even trusted" refuses "is 'ED', not 'SL'" 1007 old 0
trusting "$(public live)" "$(public standby)"

# No answer is not "not there".
TOY_DOWN=list rule "no list of the release stops it" stops "did not say what is on" 1007 live 0
for name in latest.conf latest.conf.minisig2 update-1007-linux-x86_64; do
    TOY_DOWN=$name rule "$name that is there and does not come stops it" stops "$name is on .* could not be fetched" 1007 live 0
done

# The live manifest without a signature of ours. It says 10071 here, one more
# than its build's first number.
keep
rm "$live" "$live.minisig2"
rule "with no live manifest the seq is the build's first number" signs 1007 live 10070 0
again; rm "$live" "$live.minisig2"
rule "an older build with no live manifest is stopped" stops "older than build 1007" 1006 live 0
rule "with no word of deleting what is not there" lacks "delete"
rule "and goes on from a seq that is given" signs 1006 live 10072 0 --after-seq 10071
again; rm "$live" "$live.minisig2"; : > "$live.starter"
rule "a manifest whose upload died is not there" signs 1007 live 10070 0
again; claims 999999
rule "a number put there without a key is not counted from" stops "no key of ours signed" 1007 live 0
rule "nor does it stop a person who gives the last one" signs 1007 live 10072 0 --after-seq 10071
again; claims 99999999999999999999
rule "a number of any length is an answer" stops "nothing readable" 1007 live 0

# A signing that died half way: its manifest is there and its signature is not,
# or is the last one's.
again; rm "$live.minisig2"; claims 10070
rule "a signing that died half way can be run again" signs 1007 live 10070 0
again; claims 10070
rule "and beside the signature of the manifest before it" signs 1007 live 10070 0
again; rm "$live.minisig2"
rule "one number more stops it" stops "the next" 1007 live 0

# After a rollback, whatever is lost, the next build is above what is out.
payloads_of 1008
rule "the emergency stop after a rollback is ended by the next build" signs 1008 live 10080 0
rule "two rollbacks" signs 1006 live 10081 0
rule "two rollbacks, the second" signs 1006 live 10082 0
payloads_of 1009
rm "$live" "$live.minisig2"
rule "and both files lost: the next build is above them" signs 1009 live 10090 0

# --after-seq does not hide a live manifest of ours.
rule "a seq given that is behind the live one is not counted from" signs 1008 live 10091 0 --after-seq 129
rule "one given with a nought before it is the same number" signs 1008 live 10099 0 --after-seq 010098
again

rule "the standby starts the count anew at epoch 1" signs 1007 standby 10070 1
rule "and goes on from its own" signs 1006 standby 10071 1
rule "the old epoch is refused from then on" stops "refuses epoch 0 for ever" 1007 live 0
rule "whatever seq is given" stops "refuses epoch 0 for ever" 1007 live 0 --after-seq 20000
again
rule "the largest seq is signed" signs 1007 live 1000000 0 --after-seq 999999
rule "and none after it" stops "exceeds MAX_SEQ" 1007 live 0
rule "but by the standby" signs 1007 standby 10070 1

# publish-payloads.sh
again
mkdir -p "$toy/dist"
built() { echo "$2" > "$toy/dist/update-$1-linux-x86_64"; }
payloads() { # check|upload BUILD
    local files=()
    [ "$1" = check ] || files=("$toy/dist/update-$2-linux-x86_64")
    "$toy/tree/scripts/publish-payloads.sh" "$1" "$2" "${files[@]}" >"$toy/said" 2>&1
}
puts() { payloads upload "$1" && cmp -s "$toy/dist/update-$1-linux-x86_64" "$TOY_RELEASE/update-$1-linux-x86_64"; }
says() { grep -q -- "$1" "$toy/said"; }
quiet() { unchanged payloads "${@:2}" && says "$1"; }
built 1008 new
rule "a new build may be published" payloads check 1008
rule "its payload is put there" puts 1008
rule "and once more, when the run is run again" puts 1008
built 1008 other
rule "other bytes under a published name are refused" quiet "other bytes" upload 1008
TOY_DOWN=update-1008-linux-x86_64 rule "a published payload that does not come is not taken for the same" \
    quiet "could not be fetched to compare" upload 1008
rule "the newest build may be run again" payloads check 1008
rule "an older one may not" quiet "an old run, run again" check 1007
built 1009 whole; : > "$TOY_RELEASE/update-1009-linux-x86_64.starter"
rule "an upload that died is put right" puts 1009
TOY_DOWN=list rule "no list of the release stops the check" quiet "did not say" check 1010
mv "$TOY_RELEASE" "$toy/away"
rule "a release that is not there yet stops nothing" payloads check 1010
mv "$toy/away" "$TOY_RELEASE"

[ "$failed" -eq 0 ] || { echo "$failed failed"; exit 1; }
