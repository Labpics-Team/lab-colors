#!/usr/bin/env bash
# Run one command on the oldest supported Ubuntu, with the runner's checkout and tools.
# A job container is pulled before the first step, so one refusing registry fails the job.
# Here either official registry can supply the same digest.
#
#   IMAGE=ubuntu:20.04@sha256:... PACKAGES="python3" in_ubuntu.sh command [argument...]
set -euo pipefail

: "${IMAGE:?declare the digest-pinned Ubuntu image}"
[[ "$IMAGE" =~ @sha256:[0-9a-f]{64}$ ]]

image=
for registry in public.ecr.aws/docker docker.io; do
  candidate="$registry/library/$IMAGE"
  if timeout --kill-after=30s 5m docker pull --quiet "$candidate"; then
    image="$candidate"
    break
  fi
done
if [[ -z "$image" ]]; then
  echo "Neither ECR Public nor Docker Hub supplied $IMAGE" >&2
  exit 1
fi

# Tools keep their host paths, so PATH and every absolute path stay valid inside.
options=()
declare -A mounted=()
for path in "$HOME" "$GITHUB_WORKSPACE" "$RUNNER_TEMP" "${RUNNER_TOOL_CACHE:-}" \
    "${JAVA_HOME:-}" "${CARGO_HOME:-}" "${RUSTUP_HOME:-}"; do
  [[ -n "$path" ]] || continue
  path="$(realpath "$path")"
  [[ -z "${mounted[$path]:-}" ]] || continue
  mounted[$path]=1
  options+=(--volume "$path:$path")
done
while read -r name; do
  options+=(--env "$name")
done < <(compgen -e | grep -E '^(CARGO|RUST|JAVA_HOME$|HOME$|PATH$)')

exec docker run --rm "${options[@]}" --workdir "$GITHUB_WORKSPACE" \
  --env "PACKAGES=${PACKAGES:-}" --env "NEW_GIT=${NEW_GIT:-}" --env "OWNER=$(id -u):$(id -g)" \
  "$image" bash -euc '
    export DEBIAN_FRONTEND=noninteractive
    install_packages() {
      apt-get update && apt-get -y --no-install-recommends install "$@"
    }
    read -ra packages <<< "$PACKAGES"
    sources=/etc/apt/sources.list
    downloaded=
    if [ "$(dpkg --print-architecture)" = amd64 ]; then
      cp "$sources" "$sources.image"
      sed -i -E "s@(archive|security)\.ubuntu\.com/ubuntu@azure.archive.ubuntu.com/ubuntu@g" "$sources"
      # Bound the whole download. A slow mirror can keep every HTTP connection alive.
      if timeout -k 5s 120s sh -ec "apt-get update && apt-get -y --no-install-recommends --download-only install \"\$@\"" sh "${packages[@]}"; then
        downloaded=1
      else
        echo "Retrying the download from the Ubuntu image archives" >&2
        mv "$sources.image" "$sources"
      fi
    fi
    if [ -n "$downloaded" ]; then
      apt-get -y --no-install-recommends --no-download install "${packages[@]}"
    else
      install_packages "${packages[@]}"
    fi
    if [ -n "$NEW_GIT" ]; then
      # Ubuntu 20.04 ships a Git without offline source verification.
      keyring=/usr/share/keyrings/git-core-ppa.asc
      fingerprint=F911AB184317630C59970973E363C90F8F1B6217
      curl --proto "=https" --connect-timeout 10 --max-time 30 --retry 3 -fsSL \
        "https://keyserver.ubuntu.com/pks/lookup?op=get&search=0x$fingerprint" -o "$keyring"
      echo "deb [signed-by=$keyring,$fingerprint] https://ppa.launchpadcontent.net/git-core/ppa/ubuntu focal main" \
        > /etc/apt/sources.list.d/git-core.list
      install_packages git
      git --no-lazy-fetch --version
    fi
    # Files written to the mounts must stay writable for the later host steps.
    exec setpriv --reuid "${OWNER%:*}" --regid "${OWNER#*:}" --clear-groups "$@"
  ' bash "$@"
