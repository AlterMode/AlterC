#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
# Create a self-signed code signing certificate for THIS Mac only.
#
# CN: AlterC Local Signing. The private key stays in the login keychain; nothing
# is written to the repository. Public distribution still needs an Apple
# Developer ID and notarization (this certificate is not trusted by other Macs).
#
# Usage: apps/alterc-desktop/scripts/local_signing.sh
set -euo pipefail

CN="${ALTERC_LOCAL_SIGN_CN:-AlterC Local Signing}"
KEYCHAIN="${HOME}/Library/Keychains/login.keychain-db"

identity_is_trusted() {
  security find-identity -v -p codesigning "$KEYCHAIN" 2>/dev/null \
    | grep -F "\"$CN\"" | grep -Fvq "CSSMERR_TP_NOT_TRUSTED"
}
if identity_is_trusted; then
  echo "Local signing identity already valid: $CN"
  exit 0
fi

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
chmod 700 "$TMP"

if ! security find-certificate -c "$CN" "$KEYCHAIN" >/dev/null 2>&1; then
  cat > "$TMP/openssl.cnf" <<'CNF'
[req]
distinguished_name = dn
x509_extensions = codesign
prompt = no
[dn]
CN = AlterC Local Signing
[codesign]
basicConstraints = critical,CA:false
keyUsage = critical,digitalSignature
extendedKeyUsage = critical,codeSigning
subjectKeyIdentifier = hash
CNF
  # The CN substitution keeps a custom ALTERC_LOCAL_SIGN_CN working.
  sed -i '' "s/CN = AlterC Local Signing/CN = ${CN}/" "$TMP/openssl.cnf"
  openssl req -x509 -newkey rsa:2048 -nodes -days 3650 \
    -config "$TMP/openssl.cnf" -extensions codesign \
    -keyout "$TMP/key.pem" -out "$TMP/cert.pem" >/dev/null 2>&1
  PASS="$(openssl rand -hex 24)"
  # LibreSSL/OpenSSL: use legacy PKCS#12 algorithms so security import reads it.
  if ! openssl pkcs12 -export -legacy -inkey "$TMP/key.pem" -in "$TMP/cert.pem" \
      -name "$CN" -out "$TMP/identity.p12" -passout "pass:$PASS" >/dev/null 2>&1; then
    openssl pkcs12 -export -inkey "$TMP/key.pem" -in "$TMP/cert.pem" \
      -name "$CN" -out "$TMP/identity.p12" -passout "pass:$PASS" >/dev/null 2>&1
  fi
  unset PASS_PLACEHOLDER 2>/dev/null || true
  security import "$TMP/identity.p12" -k "$KEYCHAIN" -P "$PASS" \
    -T /usr/bin/codesign -T /usr/bin/security >/dev/null
  unset PASS
  echo "Imported certificate and key into the login keychain (key stays private)."
else
  echo "Certificate already present; checking trust."
fi

# Trust only for code signing in the user's trust settings. macOS may show a
# Keychain/password prompt here once; it is never printed or stored by AlterC.
if identity_is_trusted; then
  echo "Local signing identity is valid: $CN"
  exit 0
fi

if security find-certificate -c "$CN" -p "$KEYCHAIN" > "$TMP/cert.pem" 2>/dev/null; then
  if [[ "${ALTERC_LOCAL_TRUST:-0}" == "1" ]]; then
    # This asks macOS for your login password/keychain confirmation once.
    if security add-trusted-cert -r trustRoot -p codeSign -k "$KEYCHAIN" "$TMP/cert.pem" >/dev/null 2>&1; then
      echo "Trusted $CN for code signing."
    else
      echo "warning: could not set trust automatically (the macOS prompt may have been dismissed)." >&2
    fi
  else
    echo "Certificate and key are in the login keychain, but user trust is not set yet."
    echo "codesign can already use it; for Gatekeeper/trust, do either:"
    echo "  1) Keychain Access → login → Certificates → '$CN' → Trust → Always Trust (Code Signing), or"
    echo "  2) ALTERC_LOCAL_TRUST=1 apps/alterc-desktop/scripts/local_signing.sh and approve the one-time prompt."
  fi
fi

if identity_is_trusted; then
  echo "Local signing identity is valid: $CN"
else
  echo "error: '$CN' is not a valid codesigning identity yet. Trust it in Keychain Access (Always Trust, Code Signing) and rerun." >&2
  exit 2
fi
