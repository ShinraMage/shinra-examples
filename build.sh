#!/bin/sh
# Build the site into _site/ with the latest released engine. Needs rustc with
# the wasm32-unknown-unknown target.
set -eu
cd "$(dirname "$0")"
rm -rf _engine _site
mkdir _engine
curl -fsSL https://github.com/shinra-engine/shinra-engine/releases/latest/download/shinra-linux-x86_64.tar.gz \
    | tar -xz -C _engine --strip-components=1
echo "engine $(cat _engine/VERSION)"
ENGINE=_engine sh web/site.sh _site
