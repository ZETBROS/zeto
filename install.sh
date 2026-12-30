#!/bin/sh
# Official macOS & Linux installer wrapper for Zeto by ZetBros.
# Usage: curl -fsSL https://zetbros.com/install.sh | sh
# Options: --version <tag>  --format <appimage|deb|rpm>  --dry-run

set -eu

REPO="ZETBROS/zeto"
VERSION="latest"
LINUX_FMT=""
DRY_RUN=0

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
    echo "Unsupported OS: $OS. On Windows, run: irm https://zetbros.com/install.ps1 | iex" >&2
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

DL_URL="$BASE_DL/$ASSET_NAME"
if [ "$DRY_RUN" -eq 1 ]; then
  zeto_say "Dry run OK — would download $ASSET_NAME from $DL_URL"
  exit 0
fi

TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/zeto-install.XXXXXX")"
trap 'rm -rf "$TMP_DIR"' EXIT
DEST="$TMP_DIR/$ASSET_NAME"

zeto_say "Downloading $ASSET_NAME..."
curl -fL "$DL_URL" -o "$DEST"

if curl -fsSL "$BASE_DL/SHA256SUMS" -o "$TMP_DIR/SHA256SUMS" 2>/dev/null; then
  EXPECTED="$(awk -v f="$ASSET_NAME" '$2 == f || $2 == "*"f {print $1; exit}' "$TMP_DIR/SHA256SUMS")"
  if [ -n "$EXPECTED" ]; then
    if command -v sha256sum >/dev/null 2>&1; then
      ACTUAL="$(sha256sum "$DEST" | awk '{print $1}')"
    else
      ACTUAL="$(shasum -a 256 "$DEST" | awk '{print $1}')"
    fi
    if [ "$ACTUAL" != "$EXPECTED" ]; then
      echo "ERROR: SHA-256 mismatch for $ASSET_NAME (expected $EXPECTED, got $ACTUAL)" >&2
      exit 1
    fi
    zeto_say "Checksum verified!"
  fi
fi

case "$OS" in
  Darwin)
    zeto_say "Mounting DMG and installing Zeto.app..."
    MNT="$TMP_DIR/mnt"
    mkdir -p "$MNT"
    hdiutil attach -nobrowse -readonly -mountpoint "$MNT" "$DEST" >/dev/null
    APP_SRC="$(find "$MNT" -maxdepth 1 -name '*.app' | head -n 1)"
    TARGET_DIR="/Applications"
    [ -w "$TARGET_DIR" ] || TARGET_DIR="$HOME/Applications"
    mkdir -p "$TARGET_DIR"
    rm -rf "$TARGET_DIR/Zeto.app"
    cp -R "$APP_SRC" "$TARGET_DIR/Zeto.app"
    hdiutil detach "$MNT" >/dev/null || true
    zeto_say "Installed Zeto.app into $TARGET_DIR!"
    ;;
  Linux)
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
