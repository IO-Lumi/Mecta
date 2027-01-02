#!/usr/bin/env bash
# Explicit one-time enrollment. Never silently replace a lost signing key.
set -euo pipefail
umask 077
dir="${MECTA_SIGNING_DIR:-$HOME/.local/share/mecta-signing}"
mkdir -p "$(dirname "$dir")"
mkdir -m 700 "$dir" || { echo "Signing directory exists. Refusing to replace it." >&2; exit 1; }
python3 -c 'import secrets; print(secrets.token_urlsafe(42))' > "$dir/password"
keytool -genkeypair -storetype PKCS12 -keystore "$dir/mecta.p12" -storepass:file "$dir/password" \
    -alias mecta -keyalg RSA -keysize 3072 -validity 12000 -dname "CN=Mecta Android"
