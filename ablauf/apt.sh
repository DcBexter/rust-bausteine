#!/bin/sh
# Installiert Pakete auf den Ubuntu-Runnern von GitHub: sh apt.sh <Paket>...
# Deren Spiegelserver antwortet manchmal minutenlang nicht, ohne dass apt-get aufgibt. Deshalb mit Zeitlimit und neuem Versuch.
set -eu
for versuch in 1 2 3; do
  if sudo timeout -k 10 120 apt-get update -q &&
    sudo timeout -k 10 240 apt-get install -qy --no-install-recommends "$@"; then exit; fi
  echo "::warning::Pakete installieren: Versuch $versuch von 3 gescheitert"
  # falls das Limit mitten im Einrichten kam
  sudo dpkg --configure -a || true
done
echo "::error::Diese Pakete ließen sich in 3 Versuchen nicht installieren: $*. Meist hängt nur der Server, dann hilft es, den Lauf zu wiederholen"
exit 1
