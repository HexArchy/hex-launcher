; Hex Launcher installer hooks (Tauri NSIS bundle, per-user install).
;
; * The desktop shortcut is OPTIONAL: the finish-page box is unchecked by default (the start-menu shortcut is always created).
; * User data lives in %USERPROFILE%\.hex-launcher (library, settings, pictures, optional components). It is never touched
;   by install, upgrade or a normal uninstall. The uninstaller's "delete my data" box is unchecked by default; only when the
;   user ticks it (or passes /DELETEAPPDATA) is that one folder removed. Upgrades (/UPDATE) never remove anything.

!macro NSIS_HOOK_PREFINISHPAGE
  !define MUI_FINISHPAGE_SHOWREADME_NOTCHECKED
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
  ${AndIf} $PROFILE != ""
    SetShellVarContext current
    RMDir /r "$PROFILE\.hex-launcher"
  ${EndIf}
!macroend
