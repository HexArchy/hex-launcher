; Hex Launcher installer hooks (Tauri NSIS bundle, per-user install).
;
; * Finish page offers a desktop shortcut (checked) and "run Hex Launcher" (checked); a start-menu page offers the menu shortcut.
; * User data lives in %USERPROFILE%\.hex-launcher (library, settings, pictures, optional components). It is never touched
;   by install, upgrade or a normal uninstall. The uninstaller's "delete my data" box is unchecked by default; only when the
;   user ticks it (or passes /DELETEAPPDATA) is that one folder removed. Upgrades (/UPDATE) never remove anything.


!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
  ${AndIf} $PROFILE != ""
    SetShellVarContext current
    RMDir /r "$PROFILE\.hex-launcher"
  ${EndIf}
!macroend

; The installer runs without administrator rights (per-user install), so a folder such as C:\Program Files cannot be
; written: every file then failed with "cannot open file for writing". Before any file is copied the chosen folder is
; tested; when it is not writable the user is told and the app goes to the default per-user folder instead.
!macro NSIS_HOOK_PREINSTALL
  ClearErrors
  CreateDirectory "$INSTDIR"
  FileOpen $R8 "$INSTDIR\.hex-write-test" w
  ${If} ${Errors}
    StrCpy $R9 "$INSTDIR"
    StrCpy $INSTDIR "$LOCALAPPDATA\${PRODUCTNAME}"
    ${IfNot} ${Silent}
      MessageBox MB_OK|MB_ICONINFORMATION "$(dirNotWritable)"
    ${EndIf}
    DetailPrint "Install folder not writable ($R9): using $INSTDIR"
    CreateDirectory "$INSTDIR"
    SetOutPath "$INSTDIR"
  ${Else}
    FileClose $R8
    Delete "$INSTDIR\.hex-write-test"
  ${EndIf}
!macroend

; Dependencies: always fetch Microsoft's WebView2 bootstrapper and run it, even when a runtime is registered, so a
; runtime that is outdated or damaged gets updated/repaired (seen: 0x80080005 on start). Failures are not fatal here:
; the app itself explains WebView2 problems on start.
!macro NSIS_HOOK_POSTINSTALL
  ${If} $UpdateMode <> 1
    DetailPrint "WebView2: download / проверка..."
    Delete "$TEMP\HexWebView2Setup.exe"
    NSISdl::download "https://go.microsoft.com/fwlink/p/?LinkId=2124703" "$TEMP\HexWebView2Setup.exe"
    Pop $R0
    ${If} $R0 == "success"
      DetailPrint "WebView2: install / установка..."
      ExecWait '"$TEMP\HexWebView2Setup.exe" /silent /install' $R1
      DetailPrint "WebView2: exit code $R1"
      Delete "$TEMP\HexWebView2Setup.exe"
    ${Else}
      DetailPrint "WebView2: download failed ($R0)"
    ${EndIf}
  ${EndIf}
!macroend
