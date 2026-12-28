#!/bin/sh
set -eu
MICDROP_ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
if [ -x "$MICDROP_ROOT/.toolchain/cargo/bin/cargo" ]; then
  export CARGO_HOME="$MICDROP_ROOT/.toolchain/cargo"
  export RUSTUP_HOME="$MICDROP_ROOT/.toolchain/rustup"
  export PATH="$CARGO_HOME/bin:$PATH"
fi
if [ -x "$MICDROP_ROOT/.toolchain/cmake/bin/cmake" ]; then
    export PATH="$MICDROP_ROOT/.toolchain/cmake/bin:$PATH"
fi
cd "$MICDROP_ROOT"
exec cargo "$@"
