#!/usr/bin/env bash
# Tone: сборка release-бинарника при необходимости и запуск.
set -euo pipefail

DIR="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
cd "$DIR"
export PATH="$HOME/.cargo/bin:$PATH"

case "${1:-}" in
  --help|-h)
    cat <<'HELP'
Tone — файловый менеджер для Linux (Rust + egui/eframe).

  ./run.sh           собрать (если нужно) и запустить
  ./run.sh --build   только собрать release-бинарник
  ./run.sh --clean   очистить сборку

Переменные окружения:
  TON_START_DIR=/path        стартовая папка (по умолчанию ~)
  TON_WALLPAPER=/path        вручную указать файл обоев
  TON_NO_OPEN=1              не запускать системные приложения (для тестов)
HELP
    exit 0
    ;;
  --clean)
    cargo clean
    exit 0
    ;;
esac

BIN="$DIR/target/release/ton"
NEED_BUILD=0
if [ ! -x "$BIN" ]; then
  NEED_BUILD=1
elif [ -n "$(find "$DIR/src" "$DIR/Cargo.toml" "$DIR/assets/fonts" -newer "$BIN" -print -quit 2>/dev/null)" ]; then
  NEED_BUILD=1
fi

if [ "$NEED_BUILD" = "1" ]; then
  if ! command -v cargo >/dev/null 2>&1; then
    echo "Tone: не найден cargo. Установите Rust: https://rustup.rs" >&2
    exit 1
  fi
  echo "Сборка Tone (cargo build --release)…" >&2
  cargo build --release
fi

if [ "${1:-}" = "--build" ]; then
  exit 0
fi

exec "$BIN" "$@"
