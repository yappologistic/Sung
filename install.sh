#!/bin/bash
# Installs Sung from a GitHub release: curl -fsSL https://raw.githubusercontent.com/yappologistic/Sung/main/install.sh | bash
# Give a place as the first word, or --remove to take it away. Your library stays.
# SUNG_VERSION=v1.1.0 picks a version; otherwise the latest release is used.
set -euo pipefail

repo=yappologistic/Sung
version=${SUNG_VERSION:-}
remove=
prefix=${PREFIX:-$HOME/.local}

while [ $# -gt 0 ]; do
  case $1 in
    --remove) remove=yes; shift ;;
    --version) version=${2:?--version needs a value}; shift 2 ;;
    --prefix) prefix=${2:?--prefix needs a value}; shift 2 ;;
    --help|-h)
      echo "Usage: install.sh [--remove] [--prefix DIR] [--version vX.Y.Z]"
      echo "Installs Sung from a GitHub release. Set SUNG_VERSION or PREFIX instead of the flags."
      exit 0
      ;;
    *)
      if [ -z "${prefix_set:-}" ] && [ "${1#-}" = "$1" ]; then
        prefix=$1; prefix_set=yes; shift
      else
        echo "Unknown argument: $1" >&2; exit 1
      fi
      ;;
  esac
done

case $prefix in
  /*) ;;
  *) echo "Name a full path, not $prefix" >&2; exit 1 ;;
esac

os=$(uname -s)
arch=$(uname -m)
case $os in
  Linux) os_name=linux ;;
  Darwin)
    echo "On macOS, download the .dmg from https://github.com/$repo/releases/latest instead." >&2
    exit 1
    ;;
  MINGW*|MSYS*|CYGWIN*|Windows_NT)
    echo "On Windows, download the installer from https://github.com/$repo/releases/latest instead." >&2
    exit 1
    ;;
  *) echo "No release is built for $os. See https://github.com/$repo/releases/latest" >&2; exit 1 ;;
esac

case $arch in
  x86_64|amd64) arch=x86_64 ;;
  aarch64|arm64) arch=aarch64 ;;
  *) echo "No release is built for $arch. See https://github.com/$repo/releases/latest" >&2; exit 1 ;;
esac

if ! command -v curl >/dev/null 2>&1 && ! command -v wget >/dev/null 2>&1; then
  echo "curl or wget is needed to download Sung." >&2
  exit 1
fi

fetch() {
  local url=$1 out=$2
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL -L -o "$out" "$url"
  else
    wget -q -O "$out" "$url"
  fi
}

fetch_stdout() {
  local url=$1
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL -L "$url"
  else
    wget -q -O - "$url"
  fi
}

if [ -z "$version" ]; then
  echo "Finding the latest Sung release..."
  api=$(fetch_stdout "https://api.github.com/repos/$repo/releases/latest") || {
    echo "Could not reach GitHub to find the latest release." >&2
    exit 1
  }
  version=$(printf '%s\n' "$api" | grep -o '"tag_name"[[:space:]]*:[[:space:]]*"[^"]*"' | head -1 | sed 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/')
  if [ -z "$version" ]; then
    echo "Could not read the latest release version from GitHub." >&2
    exit 1
  fi
fi

case $version in
  v*) ;;
  *) version="v$version" ;;
esac

asset="sung-next-${version#v}-${os_name}-${arch}.tar.gz"
base="https://github.com/$repo/releases/download/$version"
url="$base/$asset"

tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT

echo "Downloading Sung $version for ${os_name}/${arch}..."
fetch "$url" "$tmp/$asset" || {
  echo "Could not download $url" >&2
  echo "Check the version and your connection, or see https://github.com/$repo/releases" >&2
  exit 1
}

if command -v sha256sum >/dev/null 2>&1 || command -v shasum >/dev/null 2>&1; then
  if fetch "$base/SHA256SUMS" "$tmp/SHA256SUMS" 2>/dev/null; then
    expected=$(grep "  $asset\$" "$tmp/SHA256SUMS" | awk '{print $1}' || true)
    if [ -n "$expected" ]; then
      if command -v sha256sum >/dev/null 2>&1; then
        actual=$(sha256sum "$tmp/$asset" | awk '{print $1}')
      else
        actual=$(shasum -a 256 "$tmp/$asset" | awk '{print $1}')
      fi
      if [ "$actual" != "$expected" ]; then
        echo "The download did not match its checksum." >&2
        echo "Expected: $expected" >&2
        echo "Got:      $actual" >&2
        exit 1
      fi
      echo "Checksum OK."
    fi
  fi
fi

echo "Unpacking..."
tar -xf "$tmp/$asset" -C "$tmp"
dir=$(find "$tmp" -maxdepth 1 -type d -name 'sung-next-*' | head -1)
if [ -z "$dir" ] || [ ! -x "$dir/install.sh" ]; then
  echo "The archive did not contain the expected installer." >&2
  exit 1
fi

if [ -n "$remove" ]; then
  "$dir/install.sh" --remove "$prefix"
else
  "$dir/install.sh" "$prefix"
fi
