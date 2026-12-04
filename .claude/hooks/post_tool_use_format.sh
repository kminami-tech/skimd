#!/usr/bin/env bash
# Claude が .rs ファイルを書き込んだあとに cargo fmt を実行する。
# rustfmt を単体で呼ぶと Cargo.toml の edition を読まないため、cargo fmt でクレート全体を整形する。

set -u

input="$(cat)"

if [[ "$input" =~ \"file_path\"[[:space:]]*:[[:space:]]*\"([^\"]+)\" ]]; then
  file_path="${BASH_REMATCH[1]}"
else
  echo "Hook input missing required field: tool_input.file_path" >&2
  exit 0
fi

case "$file_path" in
  *.rs)
    ;;
  *)
    exit 0
    ;;
esac

if ! command -v cargo >/dev/null 2>&1; then
  echo "Skipped: cargo is not available" >&2
  exit 0
fi

cd "${CLAUDE_PROJECT_DIR:-.}" || exit 0

echo "Running cargo fmt (target: $file_path)..." >&2
if ! cargo fmt >&2; then
  echo "cargo fmt failed" >&2
fi

exit 0
