#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
version="$(cat ../release-version)"
revision="$(cat ../release-revision)"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ && "$revision" =~ ^[0-9]+$ ]]
product="$(python3 - "$version.$revision" <<'PY'
import sys
import uuid

upgrade = uuid.UUID("24B0E8AB-2B8C-4538-AA6A-292BBA8FD173")
print("{" + str(uuid.uuid5(upgrade, sys.argv[1])).upper() + "}")
PY
)"
printf '%s\n' "$product" > payload/product-code.txt
wixl -a x64 -D "SrezVersion=$version" -D "SrezProduct=$product" -o payload/srez.msi srez.wxs
msibuild payload/srez.msi -i _ForceCodepage.idt -i Shortcut.idt \
  -q "UPDATE Property SET Value = 'INSTALLFOLDER;SREZAUTORUN;ADDLOCAL;SREZPREVIOUS;SREZNEWER' WHERE Property = 'SecureCustomProperties'" \
  -q "INSERT INTO InstallExecuteSequence (Action, Sequence) VALUES ('RemoveShortcuts', 3200)" \
  -q "INSERT INTO InstallExecuteSequence (Action, Sequence) VALUES ('CreateShortcuts', 4500)" \
  -q "INSERT INTO CustomAction (Action, Type, Source, Target) VALUES ('RestoreNativeSnipping', 1106, 'AppExe', '--remove-snipping-policy')" \
  -q "INSERT INTO InstallExecuteSequence (Action, Condition, Sequence) VALUES ('RestoreNativeSnipping', 'REMOVE = \"ALL\" AND NOT UPGRADINGPRODUCTCODE', 3400)" \
  -q "UPDATE File SET Version = '$version.0' WHERE File = 'AppExe'" \
  -q "INSERT INTO RemoveFile (FileKey, Component_, FileName, DirProperty, InstallMode) VALUES ('OldStartLink', 'StartLinkComponent', 'Srez.lnk', 'ProgramMenuFolder', 1)" \
  -q "INSERT INTO RemoveFile (FileKey, Component_, FileName, DirProperty, InstallMode) VALUES ('OldDesktopLink', 'DesktopLinkComponent', 'Srez.lnk', 'DesktopFolder', 1)" \
  -q "UPDATE Component SET Attributes = 260 WHERE Component = 'PersonalState'"
