#!/bin/sh
# Prüft apt.sh mit nachgestellten Befehlen: apt-get hängt HAENGT-mal, das Zeitlimit ist auf eine Sekunde gekürzt.
set -eu
ordner=$(cd "$(dirname "$0")" && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/bin"
echt=$(command -v timeout)
printf '#!/bin/sh\nexec "$@"\n' > "$tmp/bin/sudo"
printf '#!/bin/sh\n' > "$tmp/bin/dpkg"
# die ersten drei Argumente sind -k, dessen Frist und das Limit
printf '#!/bin/sh\nshift 3\nexec "%s" -k 1 1 "$@"\n' "$echt" > "$tmp/bin/timeout"
cat > "$tmp/bin/apt-get" <<'APT'
#!/bin/sh
echo "$*" >> "$TMP_APT/aufrufe"
if [ "$(wc -l < "$TMP_APT/aufrufe")" -le "$HAENGT" ]; then exec sleep 20; fi
APT
chmod +x "$tmp"/bin/*

probe() { # $1 so oft hängt apt-get, $2 erwartetes Ergebnis, $3 erwartete Warnungen
  rm -f "$tmp/aufrufe"
  ergebnis=0
  TMP_APT=$tmp HAENGT=$1 PATH="$tmp/bin:$PATH" sh "$ordner/apt.sh" rpm zsh > "$tmp/ausgabe" 2>&1 || ergebnis=$?
  warnungen=$(grep -c '^::warning::' "$tmp/ausgabe" || true)
  if [ "$ergebnis $warnungen" != "$2 $3" ]; then
    cat "$tmp/ausgabe"
    echo "apt-get hängt $1-mal: Ergebnis $ergebnis mit $warnungen Warnungen, erwartet $2 mit $3"
    exit 1
  fi
}
probe 0 0 0
grep -qx 'install -qy --no-install-recommends rpm zsh' "$tmp/aufrufe"
probe 1 0 1
grep -qx 'install -qy --no-install-recommends rpm zsh' "$tmp/aufrufe"
probe 99 1 3
tail -1 "$tmp/ausgabe" | grep -q '^::error::.*rpm zsh'
if grep -q '^install' "$tmp/aufrufe"; then echo 'installiert trotz gescheitertem update'; exit 1; fi
echo 'apt.sh in Ordnung'
