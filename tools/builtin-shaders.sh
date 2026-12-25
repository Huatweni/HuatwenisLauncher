#!/bin/bash
# Compiles shaders/builtin/*.hlsl into crates/larp-gpu/src/shader_replace/builtin (Windows SDK dxc). Run it after a change of a source.
cd "$(dirname "$0")/.."
DXC="${DXC:-/c/Program Files (x86)/Windows Kits/10/bin/10.0.26100.0/x64/dxc.exe}"
o=crates/larp-gpu/src/shader_replace/builtin
for f in shaders/builtin/*.compute.hlsl; do h=$(basename "$f" .compute.hlsl)
  for v in "O3 1000000 o3" "O3 2097152 o3-wide" "Od 1000000 od" "Od 2097152 od-wide"; do set -- $v
    "$DXC" -nologo -T cs_6_6 -E main -HV 2021 -$1 -Qstrip_debug -D LARP_VIEW_HEAP_SIZE=$2u -I shaders/builtin -Fo "$o/$h.$3.dxil" "$f" || exit 1
  done
done
