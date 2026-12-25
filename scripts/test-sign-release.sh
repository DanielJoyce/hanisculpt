#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# sign-release.sh from end to end, with throwaway keys and a folder in place of
# the release on GitHub:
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
# The three things sign-release.sh asks of gh, done on a folder.
set -euo pipefail
echo "$1 $2 $*" >> "$TOY_RELEASE.asked"
case "$1 $2" in
    "release download")
        while [ $# -gt 0 ]; do
            case "$1" in --pattern) pattern=$2 ;; --dir) dir=$2 ;; esac
            shift
        done
        [ -f "$TOY_RELEASE/$pattern" ] || exit 1
        mkdir -p "$dir"
        cp "$TOY_RELEASE/$pattern" "$dir/" ;;
    "release upload")
        for file in "$@"; do [ ! -f "$file" ] || cp "$file" "$TOY_RELEASE/"; done ;;
    "attestation verify") ;;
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

cp "$root/scripts/sign-release.sh" "$toy/tree/scripts/"
trusting() { # EPOCH-0-KEY EPOCH-1-KEY: the client's own file, trusting these
    sed -e "/^const TRUSTED_KEYS/,/^];/{s|(0, \"[^\"]*\")|(0, \"$1\")|;s|(1, \"[^\"]*\")|(1, \"$2\")|}" \
        "$root/crates/hani-app/src/update.rs" > "$toy/tree/crates/hani-app/src/update.rs"
}
trusting "$(public live)" "$(public standby)"

for build in 1005 1006; do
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
run() { # BUILD KEY EPOCH
    "$toy/tree/scripts/sign-release.sh" "$1" --requires-reinstall 0 --yes \
        --secret-key "$toy/keys/$2.key" --key-epoch "$3" >"$toy/said" 2>&1 </dev/null
}
published() { # KEY SEQ BUILD EPOCH: signed by KEY, and saying so
    local manifest="$TOY_RELEASE/latest.conf"
    minisign -V -q -P "$(public "$1")" -m "$manifest" -x "$manifest.minisig2" \
        && [ "$(sed -n 1,3p "$manifest" | tr '\n' ' ')" = "seq = $2 build = $3 key_epoch = $4 " ] \
        && grep -qx "linux-x86_64.sha256 = $(sha256sum "$TOY_RELEASE/update-$3-linux-x86_64" | cut -d' ' -f1)" "$manifest" \
        && [ "$(grep -c '\.name = ' "$manifest")" = 3 ]
}
signs() { run "$1" "$2" "$4" && published "$2" "$3" "$1" "$4"; }
refuses() { # WHY BUILD KEY EPOCH: refused for WHY, with gh never asked
    local before after
    before=$(cd "$TOY_RELEASE" && sha256sum -- *)
    rm -f "$TOY_RELEASE.asked"
    ! run "${@:2}" || return 1
    after=$(cd "$TOY_RELEASE" && sha256sum -- *)
    grep -q -- "$1" "$toy/said" && [ "$before" = "$after" ] && [ ! -e "$TOY_RELEASE.asked" ]
}

rule "the first manifest is seq 1, with the passphrase from the environment" signs 1005 live 1 0
rule "the next is seq 2" signs 1006 live 2 0
rule "a rollback names the older build at a higher seq" signs 1005 live 3 0
rule "a key of another epoch is refused" refuses "not the secret half" 1006 live 1
rule "a key update.rs does not trust is refused" refuses "not the secret half" 1006 standby 0
rule "an epoch update.rs does not have is refused" refuses "found no one key" 1006 live 7
MINISIGN_PASSWORD=wrong rule "a wrong passphrase is refused" refuses "did not sign" 1006 live 0
MINISIGN_PASSWORD='' rule "no passphrase and nobody to ask is refused" refuses "did not sign" 1006 live 0
trusting "$(public old)" "$(public standby)"
rule "an Ed25519 key is refused, were it even trusted" refuses "is 'ED', not 'SL'" 1006 old 0
trusting "$(public live)" "$(public standby)"
rule "the standby signs at epoch 1" signs 1006 standby 4 1

[ "$failed" -eq 0 ] || { echo "$failed failed"; exit 1; }
