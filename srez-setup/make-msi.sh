#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
wixl -a x64 -o payload/srez.msi srez.wxs
msibuild payload/srez.msi -i _ForceCodepage.idt -i Shortcut.idt \
  -q "INSERT INTO InstallExecuteSequence (Action, Sequence) VALUES ('RemoveShortcuts', 3200)" \
  -q "INSERT INTO InstallExecuteSequence (Action, Sequence) VALUES ('CreateShortcuts', 4500)" \
  -q "INSERT INTO CustomAction (Action, Type, Source, Target) VALUES ('RestoreNativeSnipping', 1106, 'AppExe', '--remove-snipping-policy')" \
  -q "INSERT INTO InstallExecuteSequence (Action, Condition, Sequence) VALUES ('RestoreNativeSnipping', 'REMOVE = \"ALL\" AND NOT UPGRADINGPRODUCTCODE', 3400)" \
  -q "UPDATE File SET Version = '0.1.2.0' WHERE File = 'AppExe'" \
  -q "INSERT INTO RemoveFile (FileKey, Component_, FileName, DirProperty, InstallMode) VALUES ('OldStartLink', 'StartLinkComponent', 'Srez.lnk', 'ProgramMenuFolder', 1)" \
  -q "INSERT INTO RemoveFile (FileKey, Component_, FileName, DirProperty, InstallMode) VALUES ('OldDesktopLink', 'DesktopLinkComponent', 'Srez.lnk', 'DesktopFolder', 1)" \
  -q "UPDATE Component SET Attributes = 388 WHERE Component = 'PersonalState'"
