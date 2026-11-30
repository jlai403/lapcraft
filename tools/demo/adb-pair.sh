#!/usr/bin/env bash
# Pair with a phone over wireless debugging and leave adb connected.
# Usage: ./tools/demo/adb-pair.sh [phone-ip]
set -euo pipefail

PHONE_IP="${1:-}"
if [[ -z "$PHONE_IP" ]]; then
  read -r -p "Phone IP (as shown under Wireless debugging): " PHONE_IP
fi

echo
echo "On the phone: Settings -> Developer options -> Wireless debugging -> Pair device with pairing code."
echo "Enter the pairing code and the pairing port (the one under 'Pair device with pairing code', not 5555)."
read -r -p "Pairing code: " PAIR_CODE
read -r -p "Pairing port: " PAIR_PORT

adb pair "${PHONE_IP}:${PAIR_PORT}" "$PAIR_CODE"

echo
echo "Resolving the stable mDNS serial..."
sleep 1
SERIAL="$(adb mdns services 2>/dev/null | grep -iE 'adb-tls-connect|_adb-tls-connect' | awk '{print $1}' | head -1)"
if [[ -z "$SERIAL" ]]; then
  echo "No mDNS serial found; falling back to ${PHONE_IP}:5555"
  SERIAL="${PHONE_IP}:5555"
fi
echo "Serial: $SERIAL"

adb connect "$SERIAL" >/dev/null 2>&1 || true
adb -s "$SERIAL" shell getprop ro.product.model
echo
echo "Connected. Use this for capture.sh:"
echo "  ADB_SERIAL=\"$SERIAL\" ./tools/demo/capture.sh --beat all"