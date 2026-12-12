#!/bin/sh
# Run from a source checkout or an unpacked Linux artifact. No elevated privileges.
set -eu
cd "$(dirname "$0")/.."
app_id=com.surfside.Redline
data="${XDG_DATA_HOME:-$HOME/.local/share}"
app="$data/Redline"
binary=target/release/redline
[ -f "$binary" ] || binary=./redline
if ! [ -f "$binary" ]; then
  echo 'Build first with cargo build --release --locked' >&2
  exit 1
fi
install -d "$app/bin" "$data/applications" "$data/icons/hicolor/scalable/apps"
install -m755 "$binary" "$app/bin/redline.new"
mv -f "$app/bin/redline.new" "$app/bin/redline"
cp -R assets/notices "$app/"
install -m644 LICENSE "$app/LICENSE"
install -m644 assets/redline.svg "$data/icons/hicolor/scalable/apps/$app_id.svg"
cat > "$data/applications/$app_id.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Redline
Comment=Mark up a plan and record a narrated review
Exec="$app/bin/redline" %f
Icon=$app_id
Terminal=false
Categories=Graphics;Viewer;Engineering;
Keywords=Plan;Markup;PDF;Review;Drawing;
MimeType=application/pdf;image/svg+xml;
StartupWMClass=$app_id
EOF
if command -v update-desktop-database >/dev/null; then
  update-desktop-database "$data/applications"
fi
printf 'Installed %s\n' "$app/bin/redline"
