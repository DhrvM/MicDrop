#!/bin/sh
# Explicit one-time opt-in: creates a local identity, trusted for code signing
# only. Does not change Accessibility grants or any other TCC permission.
set -eu
if [ "${1:-}" != --install ]; then
    printf 'Usage: %s --install\n' "$0"
    printf 'Creates MicDrop Local Development in your login Keychain and trusts it for code signing only. macOS may request approval.\n'
    exit 0
fi
identity='MicDrop Local Development'
keychain="$HOME/Library/Keychains/login.keychain-db"
if security find-certificate -c "$identity" "$keychain" >/dev/null 2>&1; then
    printf 'An identity named %s already exists. Inspect it in Keychain Access; no replacement was created.\n' "$identity"
    exit 0
fi
umask 077
scratch=$(mktemp -d "${TMPDIR:-/tmp}/micdrop-signing.XXXXXX")
trap 'rm -rf -- "$scratch"' EXIT
trap 'exit 130' INT TERM
cat > "$scratch/certificate.conf" <<'EOF'
[req]
distinguished_name = name
x509_extensions = signing
prompt = no
[name]
CN = MicDrop Local Development
[signing]
basicConstraints = critical,CA:FALSE
keyUsage = critical,digitalSignature
extendedKeyUsage = critical,codeSigning
subjectKeyIdentifier = hash
authorityKeyIdentifier = keyid
EOF
openssl req -new -newkey rsa:3072 -x509 -sha256 -nodes -days 1825 \
    -config "$scratch/certificate.conf" -keyout "$scratch/key.pem" \
    -out "$scratch/certificate.pem" 2>"$scratch/generation.log"
openssl rand -hex 32 > "$scratch/export-password"
# Legacy-compatible encryption is needed by macOS Security's PKCS#12 importer.
openssl pkcs12 -export -inkey "$scratch/key.pem" -in "$scratch/certificate.pem" \
    -name "$identity" -keypbe PBE-SHA1-3DES -certpbe PBE-SHA1-3DES -macalg sha1 \
    -passout "file:$scratch/export-password" -out "$scratch/identity.p12"
security import "$scratch/identity.p12" -k "$keychain" \
    -P "$(cat "$scratch/export-password")" -T /usr/bin/codesign
security add-trusted-cert -r trustRoot -p codeSign -k "$keychain" "$scratch/certificate.pem"
security find-identity -v -p codesigning "$keychain" | grep -F "$identity"
printf 'Local signing identity installed. Run scripts/bundle.sh; macOS may ask you to allow codesign to use its private key.\n'
