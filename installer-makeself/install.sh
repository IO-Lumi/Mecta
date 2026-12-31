#!/usr/bin/env bash
set -Eeuo pipefail

cd "$(dirname "$0")"
BASE="$PWD"

VERSION="1.0.0"
INSTALL_DIR="$HOME/.local/opt/Mecta"
APP_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/applications"

if ! command -v yad >/dev/null 2>&1; then
    echo "Error: YAD is required."
    exit 1
fi

export GTK_THEME=Adwaita:dark

UI=(
    --title="Mecta • Setup"
    --window-icon="$BASE/logo.png"
    --gtkrc="$BASE/style.css"
    --center
    --width=720
    --height=460
    --borders=28
)

error_dialog() {
    yad "${UI[@]}" \
        --image=dialog-error \
        --text="Installation failed. Check terminal output." \
        --button="Close:0" || true
}

# 01 — Welcome

yad "${UI[@]}" \
    --image="$BASE/banner.png" \
    --text="<span size='28000' weight='bold'>Mecta</span>

<span foreground='#8199ff' weight='bold'>DESKTOP EDITION</span>

<span size='large'>Welcome to the setup wizard.</span>

Install Mecta on your Linux desktop.

<span foreground='#929aab'>Version $VERSION  •  Linux x86_64
No administrator permissions required.</span>" \
    --button="Cancel:1" \
    --button="Get started →:0" || exit 0

# 02 — License

yad "${UI[@]}" \
    --text-info \
    --filename="$BASE/LICENSE" \
    --wrap \
    --text="<span foreground='#8199ff'>STEP 01 / 03</span>

<span size='xx-large' weight='bold'>License agreement</span>

Please review the license before installing." \
    --button="Decline:1" \
    --button="Accept and continue →:0" || exit 0

# 03 — Destination

INSTALL_DIR=$(yad "${UI[@]}" \
    --entry \
    --entry-text="$INSTALL_DIR" \
    --text="<span foreground='#8199ff'>STEP 02 / 03</span>

<span size='xx-large' weight='bold'>Installation location</span>

Choose where Mecta will be installed." \
    --button="Cancel:1" \
    --button="Continue →:0") || exit 0

if [[ "$INSTALL_DIR" != /* ||
      "$INSTALL_DIR" == "/" ||
      "$INSTALL_DIR" == "$HOME" ||
      "$INSTALL_DIR" == *$'\n'* ||
      "$INSTALL_DIR" == *'"'* ||
      "$INSTALL_DIR" == *'\'* ||
      "$INSTALL_DIR" == *'%'* ]]; then
    error_dialog
    exit 1
fi

# 04 — Confirmation

yad "${UI[@]}" \
    --text="<span foreground='#8199ff'>STEP 03 / 03</span>

<span size='xx-large' weight='bold'>Ready to install</span>

Mecta $VERSION
Linux x86_64

An application shortcut and uninstaller
will be created automatically." \
    --button="Cancel:1" \
    --button="Install Mecta:0" || exit 0

# 05 — Installation

set +e

(
    set -e

    echo 10
    echo "# Preparing directories..."

    mkdir -p "$INSTALL_DIR" "$APP_DIR"

    echo 30
    echo "# Installing application..."

    cp "$BASE/mecta" "$INSTALL_DIR/mecta"
    cp "$BASE/logo.png" "$INSTALL_DIR/logo.png"
    cp "$BASE/LICENSE" "$INSTALL_DIR/LICENSE"

    chmod +x "$INSTALL_DIR/mecta"

    echo 60
    echo "# Creating desktop integration..."

    cat > "$APP_DIR/mecta.desktop" <<DESKTOP
[Desktop Entry]
Name=Mecta
Comment=Mecta Desktop Application
Exec="$INSTALL_DIR/mecta"
Icon=$INSTALL_DIR/logo.png
Type=Application
Categories=Network;
Terminal=false
StartupNotify=true
DESKTOP

    echo 80
    echo "# Creating maintenance tools..."

    cat > "$INSTALL_DIR/uninstall.sh" <<'UNINSTALL'
#!/usr/bin/env bash
set -e

DIR="$(cd "$(dirname "$0")" && pwd)"
export GTK_THEME=Adwaita:dark

yad --center \
    --width=480 \
    --title="Mecta • Uninstall" \
    --text="<span size='x-large' weight='bold'>Uninstall Mecta?</span>

Application files will be removed." \
    --button="Cancel:1" \
    --button="Uninstall:0" || exit 0

rm -f "${XDG_DATA_HOME:-$HOME/.local/share}/applications/mecta.desktop"
rm -f "$DIR/mecta"
rm -f "$DIR/logo.png"
rm -f "$DIR/LICENSE"
rm -f "$DIR/uninstall.sh"

rmdir "$DIR" 2>/dev/null || true

yad --center \
    --title="Mecta" \
    --text="Mecta has been successfully removed." \
    --button="Close:0"
UNINSTALL

    chmod +x "$INSTALL_DIR/uninstall.sh"

    echo 100
    echo "# Installation completed."

) | yad "${UI[@]}" \
    --progress=0 \
    --auto-close \
    --no-buttons \
    --text="<span size='xx-large' weight='bold'>Installing Mecta</span>

Please wait while setup prepares your application."

RESULT=("${PIPESTATUS[@]}")
set -e

if [[ "${RESULT[0]}" != 0 ||
      "${RESULT[1]}" != 0 ]]; then
    error_dialog
    exit 1
fi

# 06 — Success

if yad "${UI[@]}" \
    --image="$BASE/banner.png" \
    --text="<span foreground='#63dda0' weight='bold'>INSTALLATION SUCCESSFUL</span>

<span size='28000' weight='bold'>You're all set.</span>

Mecta has been installed successfully.

You can now launch it from your application menu.

<span foreground='#929aab'>Mecta $VERSION • Desktop Edition</span>" \
    --button="Finish:1" \
    --button="Launch Mecta →:0"; then

    nohup "$INSTALL_DIR/mecta" \
        >"$HOME/.mecta-launch.log" 2>&1 &
fi

exit 0
