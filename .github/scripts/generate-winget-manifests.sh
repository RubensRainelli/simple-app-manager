#!/usr/bin/env bash
set -euo pipefail

# Generate WinGet manifest files (schema 1.28.0) for RubensRainelli.SimpleAppManager.
# Compatible with Bash 3.2+ (no mapfile, no ${var^^}).
#
# Usage:
#   bash .github/scripts/generate-winget-manifests.sh <version> <installer_url> <installer_sha256> <output_dir> [release_date]

usage() {
  echo "Usage: $0 <version> <installer_url> <installer_sha256> <output_dir> [release_date]" >&2
  exit 1
}

if [ "$#" -lt 4 ] || [ "$#" -gt 5 ]; then
  usage
fi

RAW_VERSION="$1"
INSTALLER_URL="$2"
RAW_SHA256="$3"
OUTPUT_DIR="$4"
RELEASE_DATE="${5:-$(date -u +%Y-%m-%d)}"

VERSION="${RAW_VERSION#v}"
INSTALLER_SHA256="$(printf '%s' "$RAW_SHA256" | tr '[:lower:]' '[:upper:]')"

if [ -z "$VERSION" ]; then
  echo "Error: version must not be empty." >&2
  exit 1
fi
if [ -z "$INSTALLER_URL" ]; then
  echo "Error: installer_url must not be empty." >&2
  exit 1
fi
if ! printf '%s' "$INSTALLER_SHA256" | grep -Eq '^[0-9A-F]{64}$'; then
  echo "Error: installer_sha256 must be a 64-character hex SHA-256 digest (got: '$RAW_SHA256')." >&2
  exit 1
fi
if ! printf '%s' "$RELEASE_DATE" | grep -Eq '^[0-9]{4}-[0-9]{2}-[0-9]{2}$'; then
  echo "Error: release_date must be YYYY-MM-DD (got: '$RELEASE_DATE')." >&2
  exit 1
fi

MANIFEST_DIR="${OUTPUT_DIR}/manifests/r/RubensRainelli/SimpleAppManager/${VERSION}"
mkdir -p "$MANIFEST_DIR"

PKG_ID="RubensRainelli.SimpleAppManager"
SCHEMA_VERSION="1.28.0"
PRODUCT_CODE="{B7F4D8C2-9A3E-4F1D-8E6A-3C2D5F9B7A1E}_is1"
REPO_URL="https://github.com/RubensRainelli/simple-app-manager"
RELEASE_NOTES_URL="${REPO_URL}/releases/tag/v${VERSION}"
PRIVACY_URL="https://rubensrainelli.github.io/simple-app-manager/privacy"
DOCS_URL="https://rubensrainelli.github.io/simple-app-manager/"

cat > "${MANIFEST_DIR}/${PKG_ID}.yaml" <<EOF
# Created with generate-winget-manifests.sh
# yaml-language-server: \$schema=https://aka.ms/winget-manifest.version.${SCHEMA_VERSION}.schema.json

PackageIdentifier: ${PKG_ID}
PackageVersion: ${VERSION}
DefaultLocale: en-US
ManifestType: version
ManifestVersion: ${SCHEMA_VERSION}
EOF

cat > "${MANIFEST_DIR}/${PKG_ID}.installer.yaml" <<EOF
# Created with generate-winget-manifests.sh
# yaml-language-server: \$schema=https://aka.ms/winget-manifest.installer.${SCHEMA_VERSION}.schema.json

PackageIdentifier: ${PKG_ID}
PackageVersion: ${VERSION}
InstallerLocale: en-US
Platform:
  - Windows.Desktop
MinimumOSVersion: 10.0.17763.0
InstallerType: inno
InstallModes:
  - interactive
  - silent
  - silentWithProgress
UpgradeBehavior: install
ProductCode: '${PRODUCT_CODE}'
ReleaseDate: ${RELEASE_DATE}
AppsAndFeaturesEntries:
  - DisplayName: Simple App Manager
    Publisher: Rubens Rainelli
    ProductCode: '${PRODUCT_CODE}'
    InstallerType: inno
Installers:
  - Architecture: x64
    Scope: user
    InstallerUrl: ${INSTALLER_URL}
    InstallerSha256: ${INSTALLER_SHA256}
    InstallerSwitches:
      Custom: /CURRENTUSER
  - Architecture: x64
    Scope: machine
    InstallerUrl: ${INSTALLER_URL}
    InstallerSha256: ${INSTALLER_SHA256}
    InstallerSwitches:
      Custom: /ALLUSERS
ManifestType: installer
ManifestVersion: ${SCHEMA_VERSION}
EOF

cat > "${MANIFEST_DIR}/${PKG_ID}.locale.en-US.yaml" <<EOF
# Created with generate-winget-manifests.sh
# yaml-language-server: \$schema=https://aka.ms/winget-manifest.defaultLocale.${SCHEMA_VERSION}.schema.json

PackageIdentifier: ${PKG_ID}
PackageVersion: ${VERSION}
PackageLocale: en-US
Publisher: Rubens Rainelli
PublisherUrl: ${REPO_URL}
PublisherSupportUrl: ${REPO_URL}/issues
Author: Rubens Rainelli
PackageName: Simple App Manager
PackageUrl: ${REPO_URL}
License: LicenseRef-PEFL-1.0
LicenseUrl: ${REPO_URL}/blob/main/LICENSE
PrivacyUrl: ${PRIVACY_URL}
Copyright: Copyright (c) 2026 Rubens Rainelli
CopyrightUrl: ${REPO_URL}/blob/main/LICENSE
ShortDescription: Visual desktop manager to organize, launch, update, and close npx/bunx/pnpx, Python pip/pipx/uv, CLI, and AppImage apps with one click.
Description: |-
  Simple App Manager is a lightweight 100% Rust desktop application that turns terminal-based tools (npx, bunx, pnpx, Python pip/pipx/uv, CLI daemons, and AppImage apps on Linux) into ordinary desktop apps you can launch, monitor, update, and stop with one click.

  Features include automatic discovery, sequential launchers, silent Windows Start Menu shortcuts with custom icons, local URL and port detection, system tray quick list, optional manual updates, and bilingual English/Italian UI.

  Licensed under the Personal and Educational Free License (PEFL v1.0): free for personal and educational use; corporate or business use requires written authorization.
Moniker: simple-app-manager
Tags:
  - app-launcher
  - app-manager
  - bunx
  - cli
  - desktop
  - egui
  - launcher
  - npx
  - pip
  - pipx
  - pnpx
  - python
  - rust
  - system-tray
  - uv
ReleaseNotesUrl: ${RELEASE_NOTES_URL}
Documentations:
  - DocumentLabel: Documentation
    DocumentUrl: ${DOCS_URL}
ManifestType: defaultLocale
ManifestVersion: ${SCHEMA_VERSION}
EOF

cat > "${MANIFEST_DIR}/${PKG_ID}.locale.it-IT.yaml" <<EOF
# Created with generate-winget-manifests.sh
# yaml-language-server: \$schema=https://aka.ms/winget-manifest.locale.${SCHEMA_VERSION}.schema.json

PackageIdentifier: ${PKG_ID}
PackageVersion: ${VERSION}
PackageLocale: it-IT
Publisher: Rubens Rainelli
PublisherUrl: ${REPO_URL}
PublisherSupportUrl: ${REPO_URL}/issues
Author: Rubens Rainelli
PackageName: Simple App Manager
PackageUrl: ${REPO_URL}
License: LicenseRef-PEFL-1.0
LicenseUrl: ${REPO_URL}/blob/main/LICENSE.it
PrivacyUrl: ${PRIVACY_URL}
Copyright: Copyright (c) 2026 Rubens Rainelli
CopyrightUrl: ${REPO_URL}/blob/main/LICENSE.it
ShortDescription: Gestore desktop visuale per organizzare, avviare, aggiornare e chiudere con un clic app npx/bunx/pnpx, Python pip/pipx/uv, CLI e AppImage.
Description: |-
  Simple App Manager è un'applicazione desktop leggera scritta al 100% in Rust che trasforma strumenti da terminale (npx, bunx, pnpx, Python pip/pipx/uv, demoni CLI e AppImage su Linux) in normali app desktop da avviare, monitorare, aggiornare e arrestare con un clic.

  Include rilevamento automatico, launcher sequenziali, collegamenti silenziosi nel Menu Start di Windows con icone personalizzate, rilevamento di porte e URL locali, lista rapida nella tray di sistema, aggiornamenti manuali opzionali e interfaccia bilingue Italiano/Inglese.

  Distribuito con licenza Personal and Educational Free License (PEFL v1.0): gratuito per uso privato e didattico; uso aziendale o business vietato senza autorizzazione scritta.
ReleaseNotesUrl: ${RELEASE_NOTES_URL}
Documentations:
  - DocumentLabel: Documentazione
    DocumentUrl: ${DOCS_URL}
ManifestType: locale
ManifestVersion: ${SCHEMA_VERSION}
EOF

echo "Generated WinGet ${SCHEMA_VERSION} manifests in ${MANIFEST_DIR}"
