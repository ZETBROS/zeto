#!/bin/sh
# Offline tests for install.sh. Network, disk-image, signing and package tools are stubbed,
# and everything happens inside a throwaway directory: nothing is installed.
# Usage: sh packaging/installers/tests/test-install.sh
set -u

HERE="$(cd "$(dirname "$0")" && pwd)"
INSTALLER="$HERE/../../../install.sh"
ROOT="$(mktemp -d "${TMPDIR:-/tmp}/zeto-test.XXXXXX")"
SH="$(command -v sh)"
REAL_CP="$(command -v cp)"
REAL_MV="$(command -v mv)"
PASSED=0
FAILED=0
SKIPPED=0

cleanup() {
  if [ -d "$ROOT/gpg" ] && command -v gpgconf >/dev/null 2>&1; then
    gpgconf --homedir "$ROOT/gpg" --kill all >/dev/null 2>&1
  fi
  rm -rf "$ROOT"
}
trap cleanup EXIT

hash_of() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  else
    shasum -a 256 "$1" | awk '{print $1}'
  fi
}

stub() {
  cat >"$CASE/stubs/$1"
  chmod +x "$CASE/stubs/$1"
}

# new_case <name> <Linux|Darwin>
new_case() {
  NAME="$1"
  FAKE_OS="$2"
  CASE="$ROOT/$1"
  FIX="$CASE/fixtures"
  APPS="$CASE/Applications"
  mkdir -p "$CASE/stubs" "$FIX" "$CASE/home" "$CASE/tmp" "$APPS"
  if [ "$FAKE_OS" = Darwin ]; then
    ASSET="Zeto_9.9.9_x64.dmg"
    mkdir -p "$FIX/dmg-root/Zeto.app/Contents"
    echo new >"$FIX/dmg-root/Zeto.app/Contents/version"
  else
    ASSET="Zeto_9.9.9_amd64.deb"
  fi
  echo "fake installer payload" >"$FIX/$ASSET"
  printf '{"assets":[{"name": "%s"}]}\n' "$ASSET" >"$FIX/api.json"
  printf '%s  %s\n' "$(hash_of "$FIX/$ASSET")" "$ASSET" >"$FIX/SHA256SUMS"
  TEAM_PIN=""
  GPG_PIN=""
  FAKE_SIGN="TEAMTEST01"
  FAKE_SPCTL=0

  stub uname <<STUB
#!/bin/sh
case "\$1" in -s) echo "$FAKE_OS" ;; -m) echo x86_64 ;; esac
STUB
  stub curl <<STUB
#!/bin/sh
out=""; url=""
while [ \$# -gt 0 ]; do
  case "\$1" in -o) out="\$2"; shift ;; http*) url="\$1" ;; esac
  shift
done
case "\$url" in https://api.github.com/*) file=api.json ;; *) file="\${url##*/}" ;; esac
echo "\$url" >>"$CASE/curl.log"
[ -f "$FIX/\$file" ] || exit 22
if [ -n "\$out" ]; then "$REAL_CP" "$FIX/\$file" "\$out"; else cat "$FIX/\$file"; fi
STUB
  stub sudo <<STUB
#!/bin/sh
echo "\$*" >>"$CASE/sudo.log"
STUB
  stub hdiutil <<STUB
#!/bin/sh
echo "\$*" >>"$CASE/hdiutil.log"
if [ "\$1" = attach ]; then
  while [ \$# -gt 0 ]; do
    if [ "\$1" = -mountpoint ]; then "$REAL_CP" -R "$FIX/dmg-root/." "\$2/"; fi
    shift
  done
fi
STUB
  # FAKE_SIGN: "unsigned", "linker" (the linker's ad-hoc stamp), "adhoc", "adhoc-broken",
  # "broken", or the Team ID that signed the fake app.
  stub codesign <<'STUB'
#!/bin/sh
case "$*" in
  -dv*)
    case "$FAKE_SIGN" in
      unsigned) echo "code object is not signed at all" >&2; exit 1 ;;
      linker) printf 'flags=0x20002(adhoc,linker-signed)\nSignature=adhoc\nTeamIdentifier=not set\n' >&2 ;;
      adhoc*) printf 'flags=0x2(adhoc)\nSignature=adhoc\nTeamIdentifier=not set\n' >&2 ;;
      *) echo "TeamIdentifier=$FAKE_SIGN" >&2 ;;
    esac
    ;;
  *" -R "*)
    case "$*" in *"subject.OU] = \"$FAKE_SIGN\""*) exit 0 ;; *) exit 3 ;; esac
    ;;
  # A linker-signed bundle never passes verification.
  *) case "$FAKE_SIGN" in broken | adhoc-broken | linker) exit 1 ;; esac ;;
esac
STUB
  stub spctl <<'STUB'
#!/bin/sh
exit "$FAKE_SPCTL"
STUB
}

# run [installer args...]; sets STATUS and $CASE/output
run() {
  sed -e "s/^ZETO_GPG_FINGERPRINT=\"\"/ZETO_GPG_FINGERPRINT=\"$GPG_PIN\"/" \
    -e "s/^ZETO_APPLE_TEAM_ID=\"\"/ZETO_APPLE_TEAM_ID=\"$TEAM_PIN\"/" \
    "$INSTALLER" >"$CASE/install.sh"
  if [ "$FAKE_OS" = Darwin ]; then
    set -- --app-dir "$APPS" "$@"
  else
    set -- --format deb "$@"
  fi
  PATH="${RUN_PATH:-$CASE/stubs:$PATH}" HOME="$CASE/home" TMPDIR="$CASE/tmp" NO_COLOR=1 \
    FAKE_SIGN="$FAKE_SIGN" FAKE_SPCTL="$FAKE_SPCTL" \
    "$SH" "$CASE/install.sh" "$@" >"$CASE/output" 2>&1
  STATUS=$?
}

BAD=""
check() {
  # check <description> <command...>
  what="$1"
  shift
  "$@" >/dev/null 2>&1 || BAD="$BAD [$what]"
}
said() { check "output mentions '$1'" grep -qF -- "$1" "$CASE/output"; }
succeeded() { check "exit status 0, got $STATUS" test "$STATUS" -eq 0; }
refused() { check "non-zero exit, got $STATUS" test "$STATUS" -ne 0; }
no_temp_left() { check "temporary files removed" test -z "$(ls -A "$CASE/tmp")"; }
not_installed() {
  refused
  check "package manager not invoked" test ! -e "$CASE/sudo.log"
  no_temp_left
}

finish() {
  if [ -z "$BAD" ]; then
    PASSED=$((PASSED + 1))
    echo "ok   $NAME"
  else
    FAILED=$((FAILED + 1))
    echo "FAIL $NAME:$BAD"
    sed 's/^/     | /' "$CASE/output"
  fi
  BAD=""
}

# ── Checksum and signature verification (Linux path) ────────────────────────
new_case dry-run Linux
run --dry-run
succeeded
said "Dry run OK"
check "nothing downloaded" test "$(wc -l <"$CASE/curl.log")" -eq 1
finish

new_case checksums-unavailable Linux
rm "$FIX/SHA256SUMS"
run --allow-unsigned
not_installed
said "Could not download SHA256SUMS"
finish

new_case entry-absent Linux
printf '%s  other-%s\n' "$(hash_of "$FIX/$ASSET")" "$ASSET" >"$FIX/SHA256SUMS"
run --allow-unsigned
not_installed
said "found 0"
finish

new_case entry-duplicated Linux
cat "$FIX/SHA256SUMS" "$FIX/SHA256SUMS" >"$FIX/twice"
"$REAL_MV" "$FIX/twice" "$FIX/SHA256SUMS"
run --allow-unsigned
not_installed
said "found 2"
finish

new_case entry-malformed Linux
printf 'abc123  %s\n' "$ASSET" >"$FIX/SHA256SUMS"
run --allow-unsigned
not_installed
said "Malformed SHA-256 entry"
finish

new_case altered-download Linux
echo tampered >>"$FIX/$ASSET"
run --allow-unsigned
not_installed
said "SHA-256 mismatch"
finish

NOT_SIGNED="Zeto is not code signed. Only the SHA-256 checksum was verified."
PIN_FOR_TESTS=0000000000000000000000000000000000000000
installed_deb() {
  succeeded
  check "package manager invoked" grep -q "dpkg -i" "$CASE/sudo.log"
  no_temp_left
}
unsaid() { check "output lacks '$1'" sh -c '! grep -qF -- "$1" "$2"' sh "$1" "$CASE/output"; }

new_case unpinned-unsigned Linux
run
installed_deb
said "$NOT_SIGNED"
unsaid "WARNING"
finish

new_case unpinned-unsigned-with-flag Linux
run --allow-unsigned
installed_deb
said "$NOT_SIGNED"
finish

new_case unpinned-signature-without-key Linux
echo signature >"$FIX/SHA256SUMS.asc"
run
installed_deb
said "could not be checked"
unsaid "signature verified"
finish

new_case pinned-unsigned-rejected Linux
GPG_PIN="$PIN_FOR_TESTS"
run
not_installed
said "No SHA256SUMS.asc signature"
finish

new_case pinned-unsigned-allowed Linux
GPG_PIN="$PIN_FOR_TESTS"
run --allow-unsigned
installed_deb
said "publisher is NOT verified"
finish

# A PATH holding only what the script needs, without sha256sum or shasum.
new_case no-hash-tool Linux
mkdir "$CASE/tools"
for tool in mktemp rm grep sed tr head awk cat mkdir sleep chmod find; do
  printf '#!/bin/sh\nexec "%s" "$@"\n' "$(command -v "$tool")" >"$CASE/tools/$tool"
  chmod +x "$CASE/tools/$tool"
done
RUN_PATH="$CASE/stubs:$CASE/tools"
run --allow-unsigned
RUN_PATH=""
not_installed
said "No SHA-256 tool"
finish

# Real gpg with throwaway keys generated here.
if command -v gpg >/dev/null 2>&1; then
  (umask 077 && mkdir "$ROOT/gpg")
  for who in release stranger; do
    gpg --homedir "$ROOT/gpg" --batch --quiet --passphrase '' --pinentry-mode loopback \
      --quick-generate-key "$who <$who@example.invalid>" ed25519 sign never >/dev/null 2>&1
  done
  fingerprint() {
    gpg --homedir "$ROOT/gpg" --batch --with-colons --list-keys "$1@example.invalid" 2>/dev/null |
      awk -F: '$1 == "fpr" { print $10; exit }'
  }
  sign_sums() {
    gpg --homedir "$ROOT/gpg" --batch --yes --passphrase '' --pinentry-mode loopback \
      --local-user "$1@example.invalid" --armor --detach-sign \
      --output "$FIX/SHA256SUMS.asc" "$FIX/SHA256SUMS" >/dev/null 2>&1
    gpg --homedir "$ROOT/gpg" --batch --armor --export "$1@example.invalid" >"$FIX/zeto-release-key.asc"
  }

  new_case signed-by-pinned-key Linux
  sign_sums release
  GPG_PIN="$(fingerprint release)"
  run
  succeeded
  said "Release signature verified"
  check "package manager invoked" grep -q "dpkg -i" "$CASE/sudo.log"
  no_temp_left
  finish

  new_case unpinned-signed Linux
  sign_sums release
  run
  installed_deb
  said "pins no release key"
  unsaid "signature verified"
  finish

  new_case unpinned-broken-signature Linux
  sign_sums release
  echo "# edited" >>"$FIX/SHA256SUMS"
  run --allow-unsigned
  not_installed
  said "signature verification failed"
  finish

  new_case signed-by-other-key Linux
  sign_sums stranger
  GPG_PIN="$(fingerprint release)"
  run --allow-unsigned
  not_installed
  said "unexpected key"
  finish

  new_case checksums-altered-after-signing Linux
  sign_sums release
  echo "# edited" >>"$FIX/SHA256SUMS"
  GPG_PIN="$(fingerprint release)"
  run --allow-unsigned
  not_installed
  said "signature verification failed"
  finish
else
  SKIPPED=$((SKIPPED + 5))
  echo "SKIP gpg signature cases (gpg not installed)"
fi

# ── macOS replacement, in a disposable Applications directory ───────────────
with_existing_app() {
  mkdir -p "$APPS/Zeto.app/Contents"
  echo old >"$APPS/Zeto.app/Contents/version"
}
installed_version() {
  check "installed app is '$1'" test "$(cat "$APPS/Zeto.app/Contents/version")" = "$1"
  check "no staging or backup left" test "$(ls -A "$APPS")" = "Zeto.app"
}
detached() { check "disk image detached" grep -q '^detach ' "$CASE/hdiutil.log"; }
kept_old() {
  refused
  installed_version old
  detached
  no_temp_left
}
mac_case() {
  new_case "$1" Darwin
  TEAM_PIN="TEAMTEST01"
  with_existing_app
}

mac_case mac-upgrade
run
succeeded
installed_version new
detached
no_temp_left
finish

new_case mac-fresh-install Darwin
TEAM_PIN="TEAMTEST01"
run
succeeded
installed_version new
finish

# cp that leaves a partial bundle behind, then fails or interrupts the installer.
broken_cp() {
  stub cp <<STUB
#!/bin/sh
case "\$*" in
  *.zeto-staging.*)
    for dest in "\$@"; do :; done
    mkdir -p "\$dest/Contents"; echo partial >"\$dest/Contents/version"
    $1
    exit 1 ;;
esac
exec "$REAL_CP" "\$@"
STUB
}

mac_case mac-failed-copy
broken_cp ':'
run
kept_old
said "existing installation was not changed"
finish

mac_case mac-interrupted-copy
broken_cp 'kill -TERM "$PPID"'
run
kept_old
check "stopped by the signal, got $STATUS" test "$STATUS" -eq 143
finish

# mv that breaks the second rename, after the old app has already been moved aside.
broken_mv() {
  stub mv <<STUB
#!/bin/sh
case "\$1" in
  *.zeto-staging.*/Zeto.app)
    [ ! -e "\$2" ] && echo swap >>"$CASE/mv.log"
    $1
    exit 1 ;;
esac
exec "$REAL_MV" "\$@"
STUB
}

mac_case mac-failed-swap
broken_mv ':'
run
kept_old
check "old app had been moved aside" grep -q swap "$CASE/mv.log"
said "Restored the previous Zeto.app"
finish

mac_case mac-interrupted-swap
broken_mv 'kill -TERM "$PPID"'
run
kept_old
said "Restored the previous Zeto.app"
check "stopped by the signal, got $STATUS" test "$STATUS" -eq 143
finish

mac_case mac-unsigned-rejected
FAKE_SIGN=unsigned
run
kept_old
said "not signed with an Apple Developer ID"
finish

mac_case mac-unsigned-allowed
FAKE_SIGN=unsigned
run --allow-unsigned
succeeded
installed_version new
said "publisher is NOT verified"
finish

mac_case mac-linker-signed-rejected
FAKE_SIGN=linker
run
kept_old
said "not signed with an Apple Developer ID"
finish

# No Team ID pinned: unsigned and ad-hoc builds install, and say what was not checked.
for sign in unsigned linker adhoc; do
  mac_case "mac-unpinned-$sign"
  TEAM_PIN=""
  FAKE_SIGN="$sign"
  FAKE_SPCTL=3
  run
  succeeded
  installed_version new
  said "$NOT_SIGNED"
  detached
  no_temp_left
  finish
done

mac_case mac-unpinned-developer-signed
TEAM_PIN=""
run
succeeded
installed_version new
said "pins no Apple Team ID"
unsaid "signature verified"
finish

for sign in broken adhoc-broken; do
  mac_case "mac-unpinned-$sign"
  TEAM_PIN=""
  FAKE_SIGN="$sign"
  run --allow-unsigned
  kept_old
  said "failed code signature verification"
  finish
done

mac_case mac-wrong-team
FAKE_SIGN=OTHERTEAM9
run --allow-unsigned
kept_old
said "expected Apple Developer team"
finish

mac_case mac-broken-signature
FAKE_SIGN=broken
run --allow-unsigned
kept_old
said "failed code signature verification"
finish

mac_case mac-not-notarized
FAKE_SPCTL=3
run
kept_old
said "Gatekeeper rejected"
finish

mac_case mac-altered-download
echo tampered >>"$FIX/$ASSET"
run --allow-unsigned
refused
installed_version old
check "disk image never mounted" test ! -e "$CASE/hdiutil.log"
no_temp_left
finish

echo
echo "install.sh: $PASSED passed, $FAILED failed, $SKIPPED skipped"
[ "$FAILED" -eq 0 ]
