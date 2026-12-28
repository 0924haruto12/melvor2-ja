#!/bin/bash
cd "$(dirname "$0")" || exit 1
if ! ./melvor2-ja; then
  echo ""
  echo "起動に失敗しました。quarantine 属性を解除してから再実行してください:"
  echo "  xattr -d com.apple.quarantine ./melvor2-ja ./install-mac.command"
  read -r -p "Enterキーを押して終了..." _
fi
