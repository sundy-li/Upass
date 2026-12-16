#!/bin/bash
set -eu
cd "$(dirname "$0")/.."
export UPASS_QA_ROOT="$(mktemp -d "${TMPDIR:-/tmp}/upass-qa.XXXXXXXX")"
suite="UpassQA-$$.test.tsx"
trap 'rm -f "$suite"; rm -rf "$UPASS_QA_ROOT"' EXIT
cp qa/persistence.test.template "$suite"
nsh test "$suite" --target macos
nsh test App.test.tsx --target macos
python3 qa/v3-copy.py
if [[ $(uname -m) == arm64 ]]; then
  mkdir -p "$UPASS_QA_ROOT/models"
  cp models/field-label-v1.upmodel "$UPASS_QA_ROOT/models/"
  cp qa/field-ai.test.template "$suite"
  nsh test "$suite" --target macos
fi
cp qa/preferences.test.template "$suite"
nsh test "$suite" --target macos
