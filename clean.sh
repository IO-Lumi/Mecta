#!/bin/sh
# Mecta cleaner: removes build artifacts and non-Rust leftovers.
set -eu

SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
cd "$SCRIPT_DIR"

DRY_RUN=0
KEEP_TARGET=0

usage() {
    cat <<'EOF'
Использование: ./clean.sh [параметры]

Удаляет из проекта Mecta всё лишнее:
  - target/ и прочие артефакты сборки;
  - оставшиеся файлы Flutter/Karing и исходники Xray-core-main;
  - логи, временные файлы и мусор редакторов/ОС.

Параметры:
  -n, --dry-run    показать, что будет удалено, ничего не удаляя
      --keep-target не удалять target/ (кэш сборки Rust)
  -h, --help       показать эту справку
EOF
}

for arg in "$@"; do
    case "$arg" in
        -n|--dry-run) DRY_RUN=1 ;;
        --keep-target) KEEP_TARGET=1 ;;
        -h|--help) usage; exit 0 ;;
        *)
            echo "Неизвестный параметр: $arg" >&2
            usage >&2
            exit 2
            ;;
    esac
done

removed=0

remove_path() {
    path=$1
    if [ ! -e "$path" ] && [ ! -L "$path" ]; then
        return 0
    fi
    if [ "$DRY_RUN" -eq 1 ]; then
        printf '  удалил бы: %s\n' "$path"
    else
        rm -rf -- "$path"
        printf '  удалено: %s\n' "$path"
    fi
    removed=$((removed + 1))
}

remove_patterns() {
    for path in "$@"; do
        remove_path "$path"
    done
}

echo "Mecta cleaner: $SCRIPT_DIR"

# 1. Build artifacts and caches.
if [ "$KEEP_TARGET" -eq 0 ]; then
    remove_path "target"
fi
remove_patterns \
    build dist \
    .dart_tool .pub-cache .pub .packages \
    .flutter-plugins .flutter-plugins-dependencies \
    .sentry-native .cxx .kotlin .gradle \
    "*.log" "*.tmp" "*.bak" "*~" \
    build_log.txt build_output.txt notary_log.json

# 2. Leftovers from the old Flutter/Karing app and Xray Go sources.
remove_patterns \
    android ios macos tvos windows linux web \
    lib bind assets third_party Xray-core-main \
    README_assets README_examples .github \
    analysis_options.yaml build.yaml devtools_options.yaml \
    pubspec.yaml pubspec.lock pkg_android.bat .metadata \
    logo-round*.png README_*.md

# 3. Editor/OS junk inside the tree (never touch .git).
if [ "$DRY_RUN" -eq 1 ]; then
    find . -path './.git' -prune -o \
        \( -name '.DS_Store' -o -name 'Thumbs.db' \
        -o -name '*.swp' -o -name '*.swo' -o -name '*~' \
        -o -name '__pycache__' -o -name '*.pyc' \) \
        -print | while IFS= read -r path; do
            printf '  удалил бы: %s\n' "$path"
        done
else
    find . -path './.git' -prune -o \
        \( -name '.DS_Store' -o -name 'Thumbs.db' \
        -o -name '*.swp' -o -name '*.swo' -o -name '*~' \
        -o -name '__pycache__' -o -name '*.pyc' \) \
        -exec rm -rf -- {} + -print | while IFS= read -r path; do
            printf '  удалено: %s\n' "$path"
        done
fi

if [ "$DRY_RUN" -eq 1 ]; then
    echo "Готово (dry-run): найдено элементов — $removed."
else
    echo "Готово: удалено элементов — $removed."
fi
