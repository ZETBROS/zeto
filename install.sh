#!/bin/sh
# Official macOS & Linux installer wrapper for Zeto by ZetBros.
# Usage: curl -fsSL https://raw.githubusercontent.com/ZETBROS/zeto/main/install.sh | sh
# Options: --version <tag>  --format <appimage|deb|rpm>  --dry-run
#          --app-dir <dir> (macOS install folder)  --allow-unsigned
# Nothing is installed until the SHA-256 matches SHA256SUMS. A signature that is present but
# broken is always refused. Where a signing pin is set below it is enforced too;
# --allow-unsigned accepts an unsigned build despite the pin, never despite the checksum.

set -eu

REPO="ZETBROS/zeto"
# Release signing pins, set by the maintainer. While one is empty, only the checksum is
# enforced on that platform and the script says so.
ZETO_GPG_FINGERPRINT="" # full fingerprint of the GPG key that signs SHA256SUMS (Linux)
ZETO_APPLE_TEAM_ID=""   # 10-character Apple Developer Team ID that signs Zeto.app (macOS)
VERSION="latest"
LINUX_FMT=""
DRY_RUN=0
APP_DIR=""
ALLOW_UNSIGNED=0

while [ $# -gt 0 ]; do
  case "$1" in
    --version)
      VERSION="${2:?Missing version value}"
      shift 2
      ;;
    --format)
      LINUX_FMT="${2:?Missing format value}"
      shift 2
      ;;
    --dry-run)
      DRY_RUN=1
      shift
      ;;
    --app-dir)
      APP_DIR="${2:?Missing app directory value}"
      shift 2
      ;;
    --allow-unsigned)
      ALLOW_UNSIGNED=1
      shift
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 2
      ;;
  esac
done

zeto_logo_banner() {
  if [ -t 1 ] && [ -z "${NO_COLOR:-}" ]; then
    BG="$(printf '\033[48;2;8;20;38m')"
    WH="$(printf '\033[38;2;240;246;252m')"
    BL="$(printf '\033[38;2;0;174;207m')"
    RS="$(printf '\033[0m')"
    printf "%s                                                                  %s\n" "$BG" "$RS"
    printf "%s                %s███████╗███████╗████████╗%s ██████╗ %s                %s\n" "$BG" "$WH" "$BL" "$BG" "$RS"
    printf "%s                %s╚══███╔╝██╔════╝╚══██╔══╝%s██╔═══██╗%s                %s\n" "$BG" "$WH" "$BL" "$BG" "$RS"
    printf "%s                %s  ███╔╝ █████╗     ██║   %s██║   ██║%s                %s\n" "$BG" "$WH" "$BL" "$BG" "$RS"
    printf "%s                %s ███╔╝  ██╔══╝     ██║   %s██║   ██║%s                %s\n" "$BG" "$WH" "$BL" "$BG" "$RS"
    printf "%s                %s███████╗███████╗   ██║   %s╚██████╔╝%s                %s\n" "$BG" "$WH" "$BL" "$BG" "$RS"
    printf "%s                %s╚══════╝╚══════╝   ╚═╝   %s ╚═════╝ %s                %s\n" "$BG" "$WH" "$BL" "$BG" "$RS"
    printf "%s                                                                  %s\n" "$BG" "$RS"
    printf "%s                         %s██████╗ ██╗   ██╗%s                        %s\n" "$BG" "$WH" "$BG" "$RS"
    printf "%s                         %s██╔══██╗╚██╗ ██╔╝%s                        %s\n" "$BG" "$WH" "$BG" "$RS"
    printf "%s                         %s██████╔╝ ╚████╔╝ %s                        %s\n" "$BG" "$WH" "$BG" "$RS"
    printf "%s                         %s██╔══██╗  ╚██╔╝  %s                        %s\n" "$BG" "$WH" "$BG" "$RS"
    printf "%s                         %s██████╔╝   ██║   %s                        %s\n" "$BG" "$WH" "$BG" "$RS"
    printf "%s                         %s╚═════╝    ╚═╝   %s                        %s\n" "$BG" "$WH" "$BG" "$RS"
    printf "%s                                                                  %s\n" "$BG" "$RS"
    printf "%s    %s███████╗███████╗████████╗██████╗ ██████╗ %s ██████╗ %s███████╗    %s\n" "$BG" "$WH" "$BL" "$WH" "$RS"
    printf "%s    %s╚══███╔╝██╔════╝╚══██╔══╝██╔══██╗██╔══██╗%s██╔═══██╗%s██╔════╝    %s\n" "$BG" "$WH" "$BL" "$WH" "$RS"
    printf "%s    %s  ███╔╝ █████╗     ██║   ██████╔╝██████╔╝%s██║   ██║%s███████╗    %s\n" "$BG" "$WH" "$BL" "$WH" "$RS"
    printf "%s    %s ███╔╝  ██╔══╝     ██║   ██╔══██╗██╔══██╗%s██║   ██║%s╚════██║    %s\n" "$BG" "$WH" "$BL" "$WH" "$RS"
    printf "%s    %s███████╗███████╗   ██║   ██████╔╝██║  ██║%s╚██████╔╝%s███████║    %s\n" "$BG" "$WH" "$BL" "$WH" "$RS"
    printf "%s    %s╚══════╝╚══════╝   ╚═╝   ╚═════╝ ╚═╝  ╚═╝%s ╚═════╝ %s╚══════╝    %s\n" "$BG" "$WH" "$BL" "$WH" "$RS"
    printf "%s                                                                  %s\n\n" "$BG" "$RS"
  else
    cat <<'EOF'
                ███████╗███████╗████████╗ ██████╗
                ╚══███╔╝██╔════╝╚══██╔══╝██╔═══██╗
                  ███╔╝ █████╗     ██║   ██║   ██║
                 ███╔╝  ██╔══╝     ██║   ██║   ██║
                ███████╗███████╗   ██║   ╚██████╔╝
                ╚══════╝╚══════╝   ╚═╝    ╚═════╝

                         ██████╗ ██╗   ██╗
                         ██╔══██╗╚██╗ ██╔╝
                         ██████╔╝ ╚████╔╝
                         ██╔══██╗  ╚██╔╝
                         ██████╔╝   ██║
                         ╚═════╝    ╚═╝

    ███████╗███████╗████████╗██████╗ ██████╗  ██████╗ ███████╗
    ╚══███╔╝██╔════╝╚══██╔══╝██╔══██╗██╔══██╗██╔═══██╗██╔════╝
      ███╔╝ █████╗     ██║   ██████╔╝██████╔╝██║   ██║███████╗
     ███╔╝  ██╔══╝     ██║   ██╔══██╗██╔══██╗██║   ██║╚════██║
    ███████╗███████╗   ██║   ██████╔╝██║  ██║╚██████╔╝███████║
    ╚══════╝╚══════╝   ╚═╝   ╚═════╝ ╚═╝  ╚═╝ ╚═════╝ ╚══════╝

EOF
  fi
}

zeto_say() {
  msg="$1"
  if [ -t 1 ] && [ -z "${NO_COLOR:-}" ]; then
    for glyph in "◜" "◠" "◝" "◞" "◡" "◟"; do
      printf "\r  \033[38;2;240;246;252mZet\033[38;2;0;174;207m%s\033[0m  %s" "$glyph" "$msg"
      sleep 0.05
    done
    printf "\r  \033[38;2;240;246;252mZet\033[38;2;0;174;207mO\033[0m  %s   \n" "$msg"
  else
    printf "  ZetO  %s\n" "$msg"
  fi
}

die() {
  echo "ERROR: $*" >&2
  exit 1
}

# For a platform without a pin, where the checksum is all that vouches for the build.
checksum_only() {
  echo "Note: $1. Only the SHA-256 checksum was verified."
}

# For a pinned platform: stops unless the user opted in to a build that cannot satisfy the pin.
unsigned_or_die() {
  if [ "$ALLOW_UNSIGNED" -ne 1 ]; then
    die "$1. Nothing was installed. To accept an unsigned build, re-run with --allow-unsigned."
  fi
  echo "WARNING: $1." >&2
  echo "WARNING: --allow-unsigned: installing a build whose publisher is NOT verified. The checksum only shows it matches the release listing." >&2
}

verify_checksum() {
  curl -fsSL "$BASE_DL/SHA256SUMS" -o "$TMP_DIR/SHA256SUMS" ||
    die "Could not download SHA256SUMS from $BASE_DL. Refusing to install an unverified download."
  MATCHES="$(awk -v f="$ASSET_NAME" '{
    sub(/\r$/, ""); digest = $1; name = $0
    sub(/^[ \t]*[^ \t]+[ \t]+/, "", name); sub(/^\*/, "", name)
    if (name == f) print digest
  }' "$TMP_DIR/SHA256SUMS")"
  COUNT="$(printf '%s\n' "$MATCHES" | grep -c . || true)"
  [ "$COUNT" -eq 1 ] ||
    die "Expected exactly one SHA256SUMS entry for $ASSET_NAME, found $COUNT. Refusing to install."
  printf '%s\n' "$MATCHES" | grep -Eq '^[0-9a-fA-F]{64}$' ||
    die "Malformed SHA-256 entry for $ASSET_NAME in SHA256SUMS. Refusing to install."
  EXPECTED="$(printf '%s' "$MATCHES" | tr 'A-F' 'a-f')"
  if command -v sha256sum >/dev/null 2>&1; then
    ACTUAL="$(sha256sum "$DEST" | awk '{print $1}')"
  elif command -v shasum >/dev/null 2>&1; then
    ACTUAL="$(shasum -a 256 "$DEST" | awk '{print $1}')"
  else
    die "No SHA-256 tool (sha256sum or shasum) is available. Refusing to install."
  fi
  [ "$ACTUAL" = "$EXPECTED" ] ||
    die "SHA-256 mismatch for $ASSET_NAME (expected $EXPECTED, got $ACTUAL)"
  zeto_say "Checksum verified!"
}

# Linux: a SHA256SUMS.asc signature must verify, and with a pin it must come from that key.
# The public key may come from the release itself because only the pinned fingerprint is
# trusted; without a pin, verifying still catches a signature that does not match.
verify_gpg_signature() {
  if ! curl -fsSL "$BASE_DL/SHA256SUMS.asc" -o "$TMP_DIR/SHA256SUMS.asc"; then
    if [ -z "$ZETO_GPG_FINGERPRINT" ]; then
      checksum_only "Zeto is not code signed"
    else
      unsigned_or_die "No SHA256SUMS.asc signature could be downloaded"
    fi
    return 0
  fi
  if ! command -v gpg >/dev/null 2>&1; then
    [ -n "$ZETO_GPG_FINGERPRINT" ] ||
      { checksum_only "The release signature could not be checked without gpg"; return 0; }
    die "gpg is required to verify the release signature. Install gnupg and re-run."
  fi
  if ! curl -fsSL "$BASE_DL/zeto-release-key.asc" -o "$TMP_DIR/zeto-release-key.asc"; then
    [ -n "$ZETO_GPG_FINGERPRINT" ] ||
      { checksum_only "The release signature could not be checked without its public key"; return 0; }
    die "Could not download the release public key. Refusing to install."
  fi
  GPG_DIR="$TMP_DIR/gnupg"
  (umask 077 && mkdir "$GPG_DIR")
  gpg --homedir "$GPG_DIR" --batch --quiet --import "$TMP_DIR/zeto-release-key.asc" >/dev/null 2>&1 ||
    die "Could not import the release public key. Refusing to install."
  GPG_STATUS="$(gpg --homedir "$GPG_DIR" --batch --status-fd 1 --verify "$TMP_DIR/SHA256SUMS.asc" "$TMP_DIR/SHA256SUMS" 2>/dev/null)" ||
    die "SHA256SUMS signature verification failed. Refusing to install."
  printf '%s\n' "$GPG_STATUS" | grep -q '^\[GNUPG:\] GOODSIG ' ||
    die "SHA256SUMS signature is not from a current, unrevoked key. Refusing to install."
  if [ -z "$ZETO_GPG_FINGERPRINT" ]; then
    checksum_only "This script pins no release key"
    return 0
  fi
  PIN="$(printf '%s' "$ZETO_GPG_FINGERPRINT" | tr -d ' ' | tr 'a-f' 'A-F')"
  printf '%s\n' "$GPG_STATUS" |
    awk -v pin="$PIN" '$2 == "VALIDSIG" && ($3 == pin || $NF == pin) { found = 1 } END { exit !found }' ||
    die "SHA256SUMS is signed by an unexpected key. Refusing to install."
  zeto_say "Release signature verified!"
}

# macOS: a signed app must pass codesign. With a pin it must also be signed by that
# Developer ID team and be accepted by Gatekeeper (notarized).
verify_mac_app() {
  SIGN_INFO="$(codesign -dv --verbose=4 "$1" 2>&1 || true)"
  DEVELOPER_SIGNED=1
  if printf '%s\n' "$SIGN_INFO" | grep -Eq 'not signed at all|linker-signed'; then
    # Unsigned. The Apple Silicon linker stamps an ad-hoc signature on the bare program,
    # which does not cover the bundle, so there is nothing that could be verified.
    DEVELOPER_SIGNED=0
  else
    codesign --verify --deep --strict "$1" ||
      die "Zeto.app failed code signature verification. Refusing to install."
    if printf '%s\n' "$SIGN_INFO" | grep -Eq 'Signature=adhoc|TeamIdentifier=not set'; then
      DEVELOPER_SIGNED=0
    fi
  fi
  if [ -z "$ZETO_APPLE_TEAM_ID" ]; then
    if [ "$DEVELOPER_SIGNED" -eq 1 ]; then
      checksum_only "This script pins no Apple Team ID"
    else
      checksum_only "Zeto is not code signed"
    fi
    return 0
  fi
  if [ "$DEVELOPER_SIGNED" -ne 1 ]; then
    unsigned_or_die "Zeto.app is not signed with an Apple Developer ID"
    return 0
  fi
  codesign --verify --deep --strict \
    -R "=anchor apple generic and certificate leaf[subject.OU] = \"$ZETO_APPLE_TEAM_ID\"" "$1" ||
    die "Zeto.app is not signed by the expected Apple Developer team. Refusing to install."
  spctl --assess --type execute "$1" ||
    die "Gatekeeper rejected Zeto.app (not notarized?). Refusing to install."
  zeto_say "Developer ID signature verified!"
}

TMP_DIR=""
MNT=""
STAGE=""
TARGET=""
COMMITTED=0

# Runs on every exit: restores the previous app after a failed or interrupted swap,
# detaches the DMG and removes temporary files.
cleanup() {
  set +e
  trap '' HUP INT TERM
  if [ -n "$STAGE" ] && [ -d "$STAGE" ]; then
    if [ "$COMMITTED" -ne 1 ] && { [ -e "$STAGE/previous.app" ] || [ -L "$STAGE/previous.app" ]; }; then
      if rm -rf "$TARGET" && mv "$STAGE/previous.app" "$TARGET"; then
        echo "Restored the previous Zeto.app." >&2
        rm -rf "$STAGE"
      else
        echo "ERROR: could not restore the previous app. It is preserved at $STAGE/previous.app" >&2
      fi
    else
      rm -rf "$STAGE"
    fi
  fi
  if [ -n "$MNT" ]; then
    hdiutil detach "$MNT" >/dev/null 2>&1 || hdiutil detach -force "$MNT" >/dev/null 2>&1
  fi
  if [ -n "$TMP_DIR" ]; then
    rm -rf "$TMP_DIR"
  fi
}

# Stage and verify next to the destination (same volume), then swap with renames.
install_mac_app() {
  zeto_say "Mounting DMG and installing Zeto.app..."
  mkdir -p "$TMP_DIR/mnt"
  MNT="$TMP_DIR/mnt"
  hdiutil attach -nobrowse -readonly -mountpoint "$MNT" "$DEST" >/dev/null ||
    die "Could not mount $ASSET_NAME."
  APP_SRC="$(find "$MNT" -maxdepth 1 -name '*.app' | head -n 1)"
  [ -n "$APP_SRC" ] || die "No application bundle found inside $ASSET_NAME."
  TARGET_DIR="$APP_DIR"
  if [ -z "$TARGET_DIR" ]; then
    TARGET_DIR="/Applications"
    [ -w "$TARGET_DIR" ] || TARGET_DIR="$HOME/Applications"
  fi
  mkdir -p "$TARGET_DIR"
  TARGET="$TARGET_DIR/Zeto.app"
  STAGE="$(mktemp -d "$TARGET_DIR/.zeto-staging.XXXXXX")"
  cp -R "$APP_SRC" "$STAGE/Zeto.app" ||
    die "Could not copy the new app. The existing installation was not changed."
  verify_mac_app "$STAGE/Zeto.app"
  if [ -e "$TARGET" ] || [ -L "$TARGET" ]; then
    mv "$TARGET" "$STAGE/previous.app" ||
      die "Could not move the existing app aside. The existing installation was not changed."
  fi
  mv "$STAGE/Zeto.app" "$TARGET" || die "Could not move the new app into place."
  COMMITTED=1
  zeto_say "Installed Zeto.app into $TARGET_DIR!"
}

zeto_logo_banner

OS="$(uname -s)"
ARCH="$(uname -m)"

case "$OS" in
  Darwin)
    if [ "$ARCH" = "arm64" ]; then
      ASSET_PATTERN="aarch64\.dmg$"
      PLATFORM_LABEL="macOS (Apple Silicon)"
    else
      ASSET_PATTERN="x64\.dmg$"
      PLATFORM_LABEL="macOS (Intel)"
    fi
    ;;
  Linux)
    if [ -z "$LINUX_FMT" ]; then
      if command -v apt-get >/dev/null 2>&1; then
        LINUX_FMT="deb"
      elif command -v dnf >/dev/null 2>&1 || command -v yum >/dev/null 2>&1; then
        LINUX_FMT="rpm"
      else
        LINUX_FMT="appimage"
      fi
    fi
    case "$LINUX_FMT" in
      deb) ASSET_PATTERN="\.deb$" ;;
      rpm) ASSET_PATTERN="\.rpm$" ;;
      appimage) ASSET_PATTERN="\.AppImage$" ;;
      *) echo "Unsupported Linux format: $LINUX_FMT (use deb, rpm, or appimage)" >&2; exit 2 ;;
    esac
    PLATFORM_LABEL="Linux ($ARCH / $LINUX_FMT)"
    ;;
  *)
    echo "Unsupported OS: $OS. On Windows, run: irm https://raw.githubusercontent.com/$REPO/main/install.ps1 | iex" >&2
    exit 1
    ;;
esac

if [ "$VERSION" = "latest" ]; then
  API_URL="https://api.github.com/repos/$REPO/releases/latest"
  BASE_DL="https://github.com/$REPO/releases/latest/download"
else
  case "$VERSION" in
    v*) TAG="$VERSION" ;;
    *) TAG="v$VERSION" ;;
  esac
  API_URL="https://api.github.com/repos/$REPO/releases/tags/$TAG"
  BASE_DL="https://github.com/$REPO/releases/download/$TAG"
fi

zeto_say "Checking latest Zeto release for $PLATFORM_LABEL..."
REL_JSON="$(curl -fsSL "$API_URL")"
ASSET_NAME="$(printf '%s' "$REL_JSON" | tr ',' '\n' | sed -n 's/.*"name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | grep -E "$ASSET_PATTERN" | head -n 1 || true)"

if [ -z "$ASSET_NAME" ]; then
  echo "No $PLATFORM_LABEL installer asset is published yet on $REPO ($VERSION)." >&2
  exit 1
fi
case "$ASSET_NAME" in
  */* | .*) die "Release asset has an unsafe file name: $ASSET_NAME" ;;
esac

DL_URL="$BASE_DL/$ASSET_NAME"
if [ "$DRY_RUN" -eq 1 ]; then
  zeto_say "Dry run OK — would download $ASSET_NAME from $DL_URL"
  exit 0
fi

trap cleanup EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/zeto-install.XXXXXX")"
DEST="$TMP_DIR/$ASSET_NAME"

zeto_say "Downloading $ASSET_NAME..."
curl -fL "$DL_URL" -o "$DEST" || die "Download failed: $DL_URL"
verify_checksum

case "$OS" in
  Darwin)
    install_mac_app
    ;;
  Linux)
    verify_gpg_signature
    case "$LINUX_FMT" in
      deb)
        zeto_say "Installing DEB package..."
        sudo dpkg -i "$DEST" || sudo apt-get install -f -y
        ;;
      rpm)
        zeto_say "Installing RPM package..."
        if command -v dnf >/dev/null 2>&1; then
          sudo dnf install -y "$DEST"
        else
          sudo rpm -Uvh "$DEST"
        fi
        ;;
      appimage)
        mkdir -p "$HOME/.local/bin"
        chmod +x "$DEST"
        cp "$DEST" "$HOME/.local/bin/zeto"
        zeto_say "Installed AppImage to $HOME/.local/bin/zeto!"
        ;;
    esac
    zeto_say "Zeto is ready!"
    ;;
esac
