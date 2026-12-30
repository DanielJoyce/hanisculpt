#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# The road from a published release to a signed `latest.conf`, which is
# publish-payloads.sh and then sign-release.sh, with throwaway keys and folders
# in place of GitHub:
#
#   scripts/test-sign-release.sh
#
# Needs minisign 2 on the PATH (`sign-published.yml` says where it is from), so
# it is not in the gate. It reaches no network and no real key: a stand-in for `gh`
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
export TOY_RELEASE="$toy/release" # the `beta` page
export TOY_OUT="$toy/out"         # the named releases: a folder of packages for each tag
export TOY_ATTESTED="$toy/attested"
mkdir -p "$TOY_OUT"
mkdir -p "$toy/bin" "$toy/keys" "$TOY_RELEASE" "$toy/tree/scripts" "$toy/tree/crates/hani-app/src"
chmod 700 "$toy/keys"

cat > "$toy/bin/gh" <<'GH'
#!/usr/bin/env bash
# What the two scripts ask of gh, done on folders. TOY_DOWN names what GitHub
# does not answer about: "list", "releases", "commit", "attestations", or an
# asset; TOY_DIES the asset whose upload dies. A file NAME.starter is one whose
# upload died.
set -euo pipefail
echo "$*" >> "$TOY_RELEASE.asked"
down() { [ "${TOY_DOWN:-}" != "$1" ] || { echo "gh: Bad Gateway (HTTP 502)" >&2; exit 1; }; }
case "$1 $2" in
    "api --paginate")
        down releases
        [[ "$3" = repos/*"/releases?per_page=100" ]] && [ "$4" = --jq ]
        jq -r "$5" "$TOY_OUT/releases.json" ;;
    "api repos/"*"/commits/tags/"*)
        down commit
        [ "$3 $4" = "--jq .sha" ]
        cat "$TOY_OUT/${2##*/}.commit" ;;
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
        from="$TOY_OUT/$3"
        [ "$3" != beta ] || from=$TOY_RELEASE
        while [ $# -gt 0 ]; do
            case "$1" in --pattern) pattern=$2 ;; --dir) dir=$2 ;; esac
            shift
        done
        down "$pattern"
        [ -f "$from/$pattern" ] || { echo "no assets match" >&2; exit 1; }
        mkdir -p "$dir"
        cp "$from/$pattern" "$dir/" ;;
    "release upload")
        tag=$3
        shift 3
        [ "$tag" = beta ]
        case " $* " in *" --clobber "*) clobber=1 ;; *) clobber=0 ;; esac
        for file in "$@"; do
            [ -f "$file" ] || continue
            there="$TOY_RELEASE/$(basename "$file")"
            [ "$(basename "$file")" != "${TOY_DIES:-}" ] || { : > "$there.starter"; exit 1; }
            if [ "$clobber" = 0 ] && { [ -e "$there" ] || [ -e "$there.starter" ]; }; then
                echo "HTTP 422: ReleaseAsset.name already exists" >&2
                exit 1
            fi
            rm -f "$there.starter"
            cp "$file" "$there"
        done ;;
    "release delete-asset") rm -f "$TOY_RELEASE/$4" "$TOY_RELEASE/$4.starter" ;;
    "attestation verify")
        down attestations
        file=$3 commit='[^ ]*' ref='[^ ]*'
        case " $* " in
            *" --signer-workflow "*"/.github/workflows/release.yml "*) ;;
            *) echo "asked for no workflow: $*" >&2; exit 1 ;;
        esac
        while [ $# -gt 0 ]; do
            case "$1" in --source-ref) ref=$2 ;; --source-digest) commit=$2 ;; esac
            shift
        done
        digest=$(sha256sum "$file" | cut -d' ' -f1)
        names=$(sed -n "s|^$digest $ref $commit ||p" "$TOY_ATTESTED")
        [ -n "$names" ] || { echo "gh: Not Found (HTTP 404)" >&2; exit 1; }
        jq -Rn --arg digest "$digest" \
            '[inputs | {verificationResult: {statement: {subject: [{name: ., digest: {sha256: $digest}}]}}}]' <<<"$names" ;;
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

attest() { # FILE NAME [BRANCH [COMMIT]]: release.yml made these bytes there, under NAME
    echo "$(sha256sum "$1" | cut -d' ' -f1) refs/heads/${3:-release/0.2} ${4:-c0} $2" >> "$TOY_ATTESTED"
}
plist() { # VERSION BUILD: as release.yml writes it
    sed -n '/<<PLIST$/,/^ *PLIST$/p' "$root/.github/workflows/release.yml" | sed '1d;$d;s/^ *//' \
        | sed -e "s/\${version}/$1/" -e "s/\${HANI_BUILD:?}/$2/"
}
app() { # VERSION BUILD ZIP: the macOS package, as release.yml packs it
    local stage="$toy/app"
    rm -rf "$stage" "$3"
    mkdir -p "$stage/HaniSculpt.app/Contents"
    plist "$1" "$2" > "$stage/HaniSculpt.app/Contents/Info.plist"
    (cd "$stage" && python3 -m zipfile -c "$3" HaniSculpt.app)
}
payloads_of() { # BUILD: on the page, and attested
    local name
    app 0.2.0 "$1" "$TOY_RELEASE/update-$1-macos-arm64.zip"
    for name in linux-x86_64 windows-x86_64.exe macos-arm64.zip; do
        [ "$name" = macos-arm64.zip ] || echo "build $1 for $name" > "$TOY_RELEASE/update-$1-$name"
        attest "$TOY_RELEASE/update-$1-$name" "update-$1-$name"
    done
}
payloads_of 1005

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

rule "the first manifest has its build's first number, with the passphrase from the environment" signs 1005 live 10050 0
payloads_of 1006
rule "so has the next" signs 1006 live 10060 0
rule "a rollback names the older build at a higher seq" signs 1005 live 10061 0
payloads_of 1007
rule "a build that is on the page and was not signed stops the next rollback" stops "begin at 10070" 1005 live 0
rule "and one from a seq that it is above" stops "begin at 10070" 1005 live 0 --after-seq 10065
rule "the next build has its own number after a rollback" signs 1007 live 10070 0
rule "a run that is run again takes the next number" signs 1007 live 10071 0
rule "the manifest has the version its macOS payload says" grep -qx "version = 0.2.0" "$live"
keep

# The version is the payload's own, and says which branch made all three.
mac="$TOY_RELEASE/update-1007-macos-arm64.zip"
for version in "" "two words" 0.2 0.2.0-beta; do
    app "$version" 1007 "$mac"
    attest "$mac" update-1007-macos-arm64.zip
    rule "a payload of version '$version' is refused" stops "says it is version '$version'" 1007 live 0
done
app 0.3.0 1007 "$mac"
attest "$mac" update-1007-macos-arm64.zip
rule "one that says 0.3.0 and was made on release/0.2 is refused" stops "provenance check failed" 1007 live 0
app 0.2.0 1007 "$mac"
echo "not attested" >> "$mac"
rule "one nobody attested is refused" stops "provenance check failed for update-1007-macos" 1007 live 0
echo "no package" > "$mac"
rule "and is not opened before that is known" stops "provenance check failed for update-1007-macos" 1007 live 0
attest "$mac" update-1007-macos-arm64.zip
rule "one with no Info.plist is refused" stops "no HaniSculpt.app with an Info.plist" 1007 live 0
again
for name in linux-x86_64 windows-x86_64.exe; do
    echo "made by a merge" > "$TOY_RELEASE/update-1007-$name"
    attest "$TOY_RELEASE/update-1007-$name" "update-1007-$name" main
    rule "a payload for $name that main made is refused" stops "provenance check failed for update-1007-$name" 1007 live 0
    again
done
TOY_DOWN=attestations rule "no answer about them stops it" stops "provenance check failed" 1007 live 0
TOY_DOWN=attestations rule "but a person who says not to ask" signs 1007 live 10072 0 --no-attestation
again
rm "$TOY_RELEASE/update-1007-macos-arm64.zip"
rule "a release without one platform is not signed" stops "no update-1007-macos-arm64.zip" 1007 live 0
again
rule "a key of another epoch is refused" refuses "not the secret half" 1007 live 1
rule "a key update.rs does not trust is refused" refuses "not the secret half" 1007 standby 0
rule "an epoch update.rs does not have is refused" refuses "found no one key" 1007 live 7
MINISIGN_PASSWORD=wrong rule "a wrong passphrase is refused" refuses "did not sign" 1007 live 0
MINISIGN_PASSWORD='' rule "no passphrase and nobody to ask is refused" refuses "did not sign" 1007 live 0
trusting "$(public old)" "$(public standby)"
rule "an Ed25519 key is refused, were it even trusted" refuses "is 'ED', not 'SL'" 1007 old 0
trusting "$(public live)" "$(public standby)"

client="$toy/tree/crates/hani-app/src/update.rs"
sed -i '/^const SEQ_PER_BUILD/d' "$client"
rule "a client that does not say how many numbers a build has is refused" refuses "found no SEQ_PER_BUILD" 1007 live 0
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
again; rm "$live.minisig2"
rule "but not from one that build 1007 is above" stops "begin at 10070" 1006 live 0 --after-seq 10060
rule "nor from the last before its first" stops "begin at 10070" 1006 live 0 --after-seq 10069
rule "its first will do" signs 1006 live 10071 0 --after-seq 10070
again; rm "$live.minisig2"
rule "and the newest build itself is signed after any" signs 1007 live 10070 0 --after-seq 129

# Files put on the page without a key, named for a build we never made.
for stray in 123456 18446744073709551616; do
    again; : > "$TOY_RELEASE/update-$stray-linux-x86_64"
    rule "a stray update-$stray is not counted from" stops "no build of ours has that number" 1006 live 0
    rm "$live" "$live.minisig2"
    rule "nor with a seq that is given" stops "no build of ours has that number" 1006 live 0 --after-seq 10071
    rule "nor with nothing" stops "no live manifest of ours" 1006 live 0
done
again; : > "$TOY_RELEASE/update-99999-linux-x86_64"
rule "one that could be ours is to be deleted if it is not" stops "delete its files" 1006 live 0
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

# --- the whole road, from a published release ---------------------------------
#
# The page as it is before the first signed release: payloads of the rolling
# build 1254 left on it, which copies had at seq 12540, and no manifest.
rm -rf "$TOY_RELEASE"
mkdir "$TOY_RELEASE"
echo "a rolling build" > "$TOY_RELEASE/update-1254-linux-x86_64"

says() { grep -q -- "$1" "$toy/said"; }
package() { # TAG BUILD [VERSION]: the three packages of a release, as release.yml packs them
    local to="$TOY_OUT/$1" stage="$toy/stage"
    rm -rf "$stage" "$to"
    mkdir -p "$to" "$stage/hanisculpt"
    echo "the program of build $2 on Linux" > "$stage/hanisculpt/hanisculpt"
    tar -C "$stage" -czf "$to/HaniSculpt-Linux-x86_64.tar.gz" hanisculpt
    rm "$stage/hanisculpt/hanisculpt"
    echo "the program of build $2 on Windows" > "$stage/hanisculpt/hanisculpt.exe"
    (cd "$stage" && python3 -m zipfile -c "$to/HaniSculpt-Windows-x86_64.zip" hanisculpt)
    app "${3:-${1#v}}" "$2" "$to/HaniSculpt-macOS-arm64.zip"
}
made() { # TAG BUILD [BRANCH [COMMIT]]: what the `draft` job says of them
    local to="$TOY_OUT/$1" one="$toy/one" name
    for name in "$to"/*; do
        attest "$name" "$(basename "$name")" "${@:3}"
    done
    tar -xzOf "$to/HaniSculpt-Linux-x86_64.tar.gz" hanisculpt/hanisculpt > "$one"
    attest "$one" "update-$2-linux-x86_64" "${@:3}"
    unzip -p "$to/HaniSculpt-Windows-x86_64.zip" hanisculpt/hanisculpt.exe > "$one"
    attest "$one" "update-$2-windows-x86_64.exe" "${@:3}"
    attest "$to/HaniSculpt-macOS-arm64.zip" "update-$2-macos-arm64.zip" "${@:3}"
}
out() { # TAG[:draft|:prerelease]...: what the page of releases has, beside the beta
    local it
    for it in beta:prerelease "$@"; do
        jq -n --arg tag "${it%:*}" --arg is "${it#*:}" \
            '{tag_name: $tag, draft: ($is == "draft"), prerelease: ($is == "prerelease")}'
    done | jq -s . > "$TOY_OUT/releases.json"
}
released() { # TAG BUILD: packed, attested and on a commit of its own
    package "$1" "$2"
    echo "commit-$2" > "$TOY_OUT/$1.commit"
    local version=${1#v}
    made "$1" "$2" "release/${version%.*}" "commit-$2"
}
puts() { # TAG
    : > "$toy/output"
    GITHUB_OUTPUT="$toy/output" "$toy/tree/scripts/publish-payloads.sh" "$1" >"$toy/said" 2>&1 </dev/null
}
signs_what_was_put() { # as the second step of the workflow does
    "$toy/tree/scripts/sign-release.sh" "$(sed -n 's/^build=//p' "$toy/output")" \
        --requires-reinstall 0 --key-epoch 0 \
        --secret-key "$toy/keys/live.key" --yes >"$toy/said" 2>&1 </dev/null
}
offers() { # TAG SEQ BUILD: the whole of it, and a copy would take it
    puts "$1" && signs_what_was_put && published live "$2" "$3" 0 && grep -qx "version = ${1#v}" "$live"
}
quiet() { # WHY TAG: refused for WHY, before anything is put on the page
    unchanged puts "$2" && says "$1"
}
no_word_to_github() { # TAG
    rm -f "$TOY_RELEASE.asked"
    quiet "a tag like" "$1" && [ ! -e "$TOY_RELEASE.asked" ]
}

released v0.2.0 1260
out v0.2.0 v0.1.1 v0.1.0
for tag in "" beta 0.2.0 v0.2 v0.2.0-rc1 ../v0.2.0 "v0.2.0;touch $toy/ran" "v0.2.0\$(touch $toy/ran)" $'v0.2.0\nbuild=1'; do
    rule "the tag $(printf %q "$tag") is refused, and GitHub not asked" no_word_to_github "$tag"
done
rule "and nothing in one was run" test ! -e "$toy/ran"

# What is no release, or not the newest.
rule "a version nobody released is refused" quiet "not a published release" v0.3.0
out v0.2.0:draft v0.1.1
rule "so is a draft" quiet "not a published release" v0.2.0
out v0.2.0:prerelease v0.1.1
rule "and a prerelease" quiet "not a published release" v0.2.0
out v0.2.0 v0.10.0
rule "a release below one that is out is refused, by its number and not its text" quiet "v0.10.0 is out" v0.2.0
out v0.2.0 v0.1.1 v0.1.0

# No answer.
for what in releases commit HaniSculpt-macOS-arm64.zip attestations list; do
    TOY_DOWN=$what rule "no answer about $what stops it" quiet "again" v0.2.0
done

# What is in the packages.
cp -r "$TOY_OUT" "$toy/good"
cp "$TOY_ATTESTED" "$toy/attested-good"
good() { rm -rf "$TOY_OUT"; cp -r "$toy/good" "$TOY_OUT"; cp "$toy/attested-good" "$TOY_ATTESTED"; }
for name in HaniSculpt-Linux-x86_64.tar.gz HaniSculpt-Windows-x86_64.zip HaniSculpt-macOS-arm64.zip; do
    package v0.2.0 6666
    cp "$TOY_OUT/v0.2.0/$name" "$toy/swapped"
    good
    cp "$toy/swapped" "$TOY_OUT/v0.2.0/$name"
    rule "$name replaced on the release's page is refused" quiet "is not attested" v0.2.0
    echo "no package" > "$TOY_OUT/v0.2.0/$name"
    rule "and is not opened before that is known" quiet "$name of v0.2.0 is not attested" v0.2.0
    rm "$TOY_OUT/v0.2.0/$name"
    rule "and so is a release without it" quiet "$name of v0.2.0 could not be fetched" v0.2.0
    good
done

# The program a copy is offered is the one that was drafted, and the package a
# person downloads has something beside it.
beside() { # NAME FILE: the package NAME, packed again with FILE in it
    local stage="$toy/beside" package="$TOY_OUT/v0.2.0/$1"
    rm -rf "$stage"
    mkdir "$stage"
    case "$1" in
        *.tar.gz) tar -C "$stage" -xzf "$package" ;;
        *) unzip -q "$package" -d "$stage" ;;
    esac
    echo "something else" > "$stage/hanisculpt/$2"
    rm "$package"
    case "$1" in
        *.tar.gz) tar -C "$stage" -czf "$package" hanisculpt ;;
        *) (cd "$stage" && python3 -m zipfile -c "$package" hanisculpt) ;;
    esac
}
while read -r name file; do
    beside "$name" "$file"
    rule "$name with $file put into it is refused" quiet "$name of v0.2.0 is not attested" v0.2.0
    good
done <<'BESIDE'
HaniSculpt-Linux-x86_64.tar.gz install.sh
HaniSculpt-Linux-x86_64.tar.gz hanisculpt.real
HaniSculpt-Windows-x86_64.zip version.dll
BESIDE
beside HaniSculpt-Linux-x86_64.tar.gz hanisculpt
attest "$TOY_OUT/v0.2.0/HaniSculpt-Linux-x86_64.tar.gz" HaniSculpt-Linux-x86_64.tar.gz release/0.2 commit-1260
rule "a package that is attested with a program that is not is refused" quiet "linux-x86_64 of v0.2.0 is not attested" v0.2.0
good
package v0.2.0 1259
made v0.2.0 1259 release/0.2 commit-1260
cp "$TOY_OUT/v0.2.0/HaniSculpt-Linux-x86_64.tar.gz" "$toy/swapped"
cp "$TOY_ATTESTED" "$toy/attested-two"
good
cp "$toy/swapped" "$TOY_OUT/v0.2.0/HaniSculpt-Linux-x86_64.tar.gz"
cp "$toy/attested-two" "$TOY_ATTESTED"
rule "a package of another draft of the same commit is refused" quiet "not of one build" v0.2.0
good
mkdir -p "$toy/bare"
tar -C "$toy/bare" -czf "$TOY_OUT/v0.2.0/HaniSculpt-Linux-x86_64.tar.gz" .
attest "$TOY_OUT/v0.2.0/HaniSculpt-Linux-x86_64.tar.gz" HaniSculpt-Linux-x86_64.tar.gz release/0.2 commit-1260
rule "a package without the program is refused" quiet "has no hanisculpt/hanisculpt" v0.2.0
good
package v0.2.0 1260 0.1.9
made v0.2.0 1260 release/0.2 commit-1260
rule "a package that says another version is refused" quiet "says it is version '0.1.9'" v0.2.0
good
for from in "main commit-1260" "release/0.1 commit-1260" "claude/work commit-1260" "release/0.2 commit-1255"; do
    : > "$TOY_ATTESTED"
    # shellcheck disable=SC2086 # the branch and the commit
    made v0.2.0 1260 $from
    rule "a release built on ${from% *} at ${from#* } is refused" quiet "is not attested as built by release.yml on release/0.2 at commit-1260" v0.2.0
done
good

# What is on the page.
echo "newer" > "$TOY_RELEASE/update-1261-linux-x86_64"
rule "a build below one on the page is refused" quiet "build 1261 is on the page" v0.2.0
rm "$TOY_RELEASE/update-1261-linux-x86_64"
: > "$TOY_RELEASE/update-99999-linux-x86_64"
rule "and one that may be a stray file's says to delete it first" \
    quiet "If build 99999 is not ours, delete its files from the page and" v0.2.0
rm "$TOY_RELEASE/update-99999-linux-x86_64"
echo "other" > "$TOY_RELEASE/update-1260-linux-x86_64"
rule "other bytes under a published name are refused" quiet "other bytes" v0.2.0
TOY_DOWN=update-1260-linux-x86_64 rule "and what does not come is not taken for the same" \
    quiet "could not be fetched to compare" v0.2.0
rm "$TOY_RELEASE/update-1260-linux-x86_64"

# The first signed release, dying at each place on its way.
fails() { ! "$@"; }
TOY_DIES=update-1260-windows-x86_64.exe rule "an upload that dies stops it" fails puts v0.2.0
rule "with nothing signed" test ! -e "$live"
rule "run again, it puts that right" puts v0.2.0
rule "and dead before the signing it is run again whole: seq 12600, above the 12540 copies had" offers v0.2.0 12600 1260
rule "the page has the bytes of the packages" \
    test "$(cat "$TOY_RELEASE/update-1260-windows-x86_64.exe")" = "the program of build 1260 on Windows"
rule "a signing run once more takes the next number" offers v0.2.0 12601 1260

# The next ones.
released v0.2.1 1270
released v0.3.0 1280
out v0.3.0 v0.2.1 v0.2.0 v0.1.1 v0.1.0
rule "of two that came out together the lower is not signed" quiet "v0.3.0 is out" v0.2.1
rule "and the higher is, over a live manifest" offers v0.3.0 12800 1280
rule "a rollback by hand names the release before it" signs 1260 live 12801 0
rule "and one that was never signed cannot be named" stops "no update-1270-linux-x86_64" 1270 live 0
released v0.4.0 1290
out v0.4.0 v0.3.0 v0.2.1 v0.2.0 v0.1.1 v0.1.0
rule "the next release goes over the rollback" offers v0.4.0 12900 1290

[ "$failed" -eq 0 ] || { echo "$failed failed"; exit 1; }
