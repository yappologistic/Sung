#!/bin/bash
# Fetches Sung for Linux from its releases on GitHub and installs it:
#   curl -fsSL https://raw.githubusercontent.com/yappologistic/Sung/main/install.sh | bash
# `--prefix DIR` is another place than ~/.local, `--version 1.2.3` or SUNG_VERSION another version
# than the latest, and `--remove` takes it away again. Your library stays.
#
# Everything is in functions and the last line calls them, so a script that arrives cut off does
# nothing at all.
set -euo pipefail

repo=yappologistic/Sung
releases=https://github.com/$repo/releases

fail() {
  printf '%s\n' "$@" >&2
  exit 1
}

usage() {
  echo "Usage: install.sh [--prefix DIR] [--version X.Y.Z] [--remove]"
  echo "Installs Sung from its releases on GitHub, under ~/.local unless you name another place."
}

# fetch ADDRESS FILE
fetch() {
  if command -v curl > /dev/null; then
    curl --proto '=https' --fail --silent --show-error --location --retry 3 --output "$2" "$1"
  else
    wget --https-only --quiet --tries=3 --output-document="$2" "$1"
  fi
}

# The archive runs where glibc is as new as where it was built.
fits() {
  local has major minor
  has=$(getconf GNU_LIBC_VERSION 2> /dev/null) || return 1
  IFS=. read -r major minor _ <<< "${has#glibc }"
  [ "$major" -gt 2 ] || { [ "$major" -eq 2 ] && [ "${minor%%[^0-9]*}" -ge 39 ]; }
}

main() {
  local version=${SUNG_VERSION:-} prefix='' remove='' machine name dir tool
  while [ $# -gt 0 ]; do
    case $1 in
      --remove) remove=yes ;;
      --version)
        version=${2:?--version needs a value}
        shift
        ;;
      --help | -h)
        usage
        exit
        ;;
      --prefix | [!-]*)
        [ -z "$prefix" ] || fail "Name one place only"
        [ "$1" != --prefix ] || shift
        prefix=${1:?--prefix needs a value}
        ;;
      *) fail "Unknown: $1" "$(usage)" ;;
    esac
    shift
  done
  prefix=${prefix:-${HOME:?}/.local}
  [[ $prefix == /* ]] || fail "Name a full path, not $prefix"

  [ "$(uname -s)" = Linux ] || fail "This is for Linux. For Windows and macOS see $releases/latest"
  machine=$(uname -m)
  case $machine in
    x86_64 | aarch64) ;;
    *) fail "There is no release for $machine. It can be built: https://github.com/$repo#built-here" ;;
  esac
  for tool in tar gzip sha256sum; do
    command -v "$tool" > /dev/null || fail "This needs $tool"
  done
  command -v curl > /dev/null || command -v wget > /dev/null || fail "This needs curl or wget"
  [ -n "$remove" ] || fits ||
    fail "Sung needs glibc 2.39 or later (Arch, Fedora 40, Ubuntu 24.04, Debian 13)." \
      "On an older system it can be built: https://github.com/$repo#built-here"

  work=$(mktemp -d)
  trap 'rm -rf -- "$work"' EXIT

  # What is taken away are the files of the version that is there.
  if [ -n "$remove" ] && [ -z "$version" ]; then
    [ -x "$prefix/bin/sung-next" ] || fail "There is no Sung at $prefix"
    version=$("$prefix/bin/sung-next" --version 2> /dev/null | grep -oE '[0-9]+\.[0-9]+\.[0-9]+' | head -n 1) || true
  fi
  if [ -z "$version" ]; then
    fetch "https://api.github.com/repos/$repo/releases/latest" "$work/latest" ||
      fail "GitHub does not say which version is the latest. Name one with --version, see $releases"
    version=$(sed -n 's/.*"tag_name": *"\([^"]*\)".*/\1/p' "$work/latest" | head -n 1)
  fi
  version=${version#v}
  [[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "\"$version\" is no version such as 1.1.0"

  name=sung-next-$version-linux-$machine
  echo "Fetching Sung $version for $machine"
  fetch "$releases/download/v$version/$name.tar.gz" "$work/$name.tar.gz" ||
    fail "$name.tar.gz could not be fetched. See $releases"
  # Nothing is unpacked, let alone started, that is not what the release names.
  fetch "$releases/download/v$version/SHA256SUMS" "$work/SHA256SUMS" ||
    fail "The checksums of $version could not be fetched, so nothing was installed"
  grep -E "^[0-9a-f]{64} [ *]$name\.tar\.gz\$" "$work/SHA256SUMS" > "$work/sum" ||
    fail "The release has no checksum for $name.tar.gz, so nothing was installed"
  (cd -- "$work" && sha256sum --check --quiet --strict sum) ||
    fail "$name.tar.gz is not what the release says it is, so nothing was installed"

  tar -xzf "$work/$name.tar.gz" -C "$work"
  dir=$work/$name
  [ -x "$dir/install.sh" ] || fail "There is no installer in $name.tar.gz"
  "$dir/install.sh" ${remove:+--remove} "$prefix"
}

main "$@"
