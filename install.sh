#!/bin/sh
# Adds Serenity (Rust) to your app menu, for your account only. Run it again to update.
set -e
cd "$(dirname "$0")"
program=target/release/serenity
[ -x "$program" ] || program=bin/serenity
[ -x "$program" ] || { echo "Build it first: cargo build --release"; exit 1; }
missing=$(ldd "$program" | awk '/not found/ {print $1}')
if [ -n "$missing" ]; then
  echo "These are missing:" $missing
  echo "On CachyOS: sudo pacman -S --needed qt6-base qt6-declarative qt6-wayland mpv"
  exit 1
fi
install -Dm644 app/assets/icon.png "$HOME/.local/share/icons/hicolor/512x512/apps/serenity-rust.png"
mkdir -p "$HOME/.local/share/applications"
cat > "$HOME/.local/share/applications/serenity-rust.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Serenity (Rust)
Comment=Watch your Jellyfin library
Exec=$HOME/.local/bin/serenity-rust
Icon=serenity-rust
Categories=AudioVideo;Video;Player;
StartupWMClass=serenity-rust
DESKTOP
for file in LICENSE*; do
  [ ! -f "$file" ] || install -Dm644 "$file" "$HOME/.local/share/serenity-rust/licenses/$file"
done
# Last, so the old one stays if anything before this fails. It goes next to the old one first, so there's always a whole one.
install -Dm755 "$program" "$HOME/.local/bin/serenity-rust.new"
mv -f "$HOME/.local/bin/serenity-rust.new" "$HOME/.local/bin/serenity-rust"
echo "Done. Open Serenity (Rust) from your app menu, or run: $HOME/.local/bin/serenity-rust"
